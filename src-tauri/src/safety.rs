use std::fs;
use std::path::PathBuf;

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use winreg::enums::{
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_BINARY, REG_DWORD, REG_QWORD,
    REG_SZ,
};
use winreg::RegKey;
use winreg::RegValue;

use crate::elevation::check_elevation;
use crate::process::{run_hidden, run_powershell};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SnapshotItem {
    Registry {
        hive: String,
        path: String,
        name: String,
        existed: bool,
        value_type: Option<String>,
        value_data: Option<String>,
    },
    Service {
        name: String,
        original_start_type: String,
    },
    Dns {
        interface_alias: String,
        dhcp: bool,
        servers: Vec<String>,
    },
    NicProperty {
        interface_alias: String,
        keyword: String,
        display_name: String,
        original_value: String,
    },
    PowerCfg {
        /// "active_scheme" | "usb_selective_suspend_ac" | "pcie_aspm_ac"
        setting: String,
        original_value: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub id: String,
    pub file_name: String,
    pub created_at: String,
    pub label: String,
    pub dry_run: bool,
    pub simulated: bool,
    pub tweak_count: usize,
    pub restore_point_seq: Option<u32>,
    pub items: Vec<SnapshotItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingVerification {
    pub sequence_number: Option<u32>,
    pub snapshot_id: String,
    pub created_at: String,
    pub created_boot_time: String,
    pub simulated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerificationState {
    pub pending: Option<PendingVerification>,
    pub reboot_detected: bool,
    pub current_boot_time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemRestoreStatus {
    pub protection_enabled: bool,
    pub access_denied: bool,
    pub restore_point_count: u32,
    pub latest_sequence: Option<u32>,
    pub latest_description: Option<String>,
    pub status_note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevertEntry {
    /// "DRY-RUN" | "OK" | "SKIPPED" | "ERROR"
    pub status: String,
    pub item_summary: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevertReport {
    pub snapshot_id: String,
    pub dry_run: bool,
    pub entries: Vec<RevertEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerificationActionResult {
    pub ok: bool,
    pub simulated: bool,
    pub message: String,
}

fn ps_escape(s: &str) -> String {
    s.replace('\'', "''")
}

fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 96
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub fn vespera_root_dir() -> Result<PathBuf, String> {
    let appdata = std::env::var_os("APPDATA")
        .ok_or_else(|| "APPDATA environment variable is not set".to_string())?;
    Ok(PathBuf::from(appdata).join("Vespera"))
}

pub fn snapshots_dir() -> Result<PathBuf, String> {
    Ok(vespera_root_dir()?.join("snapshots"))
}

pub fn logs_dir() -> Result<PathBuf, String> {
    Ok(vespera_root_dir()?.join("logs"))
}

pub fn pending_verification_path() -> Result<PathBuf, String> {
    Ok(vespera_root_dir()?.join("pending_verification.json"))
}

pub fn ensure_storage_dirs() -> Result<PathBuf, String> {
    let root = vespera_root_dir()?;
    fs::create_dir_all(root.join("snapshots"))
        .map_err(|e| format!("Failed to create snapshots directory: {e}"))?;
    fs::create_dir_all(root.join("logs"))
        .map_err(|e| format!("Failed to create logs directory: {e}"))?;
    Ok(root)
}

pub fn open_vespera_folder() -> Result<(), String> {
    let root = ensure_storage_dirs()?;
    let path_str = root.to_string_lossy().to_string();
    // explorer.exe often exits with code 1 even on success, so spawn detached.
    let mut cmd = std::process::Command::new("explorer.exe");
    cmd.arg(&path_str);
    cmd.spawn()
        .map_err(|e| format!("Failed to open Vespera folder: {e}"))?;
    Ok(())
}

pub fn open_logs_folder() -> Result<(), String> {
    let _ = ensure_storage_dirs()?;
    let dir = logs_dir()?;
    let mut cmd = std::process::Command::new("explorer.exe");
    cmd.arg(dir.to_string_lossy().to_string());
    cmd.spawn()
        .map_err(|e| format!("Failed to open logs folder: {e}"))?;
    Ok(())
}

pub fn launch_system_restore_ui() -> Result<(), String> {
    let mut cmd = std::process::Command::new("rstrui.exe");
    cmd.spawn()
        .map_err(|e| format!("Failed to launch Windows System Restore (rstrui.exe): {e}"))?;
    Ok(())
}

fn open_hive(hive: &str) -> Result<RegKey, String> {
    match hive.to_uppercase().as_str() {
        "HKLM" | "HKEY_LOCAL_MACHINE" => Ok(RegKey::predef(HKEY_LOCAL_MACHINE)),
        "HKCU" | "HKEY_CURRENT_USER" => Ok(RegKey::predef(HKEY_CURRENT_USER)),
        other => Err(format!("Unsupported registry hive: {other}")),
    }
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join("")
}

fn hex_to_bytes(hex: &str) -> Result<Vec<u8>, String> {
    let clean = hex.trim();
    if clean.len() % 2 != 0 {
        return Err("Invalid hex binary string length".to_string());
    }
    (0..clean.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&clean[i..i + 2], 16)
                .map_err(|e| format!("Invalid hex byte at offset {i}: {e}"))
        })
        .collect()
}

/// Read-only capture of a registry value's exact pre-change state.
pub fn capture_registry_state(hive: &str, path: &str, name: &str) -> Result<SnapshotItem, String> {
    let root = open_hive(hive)?;
    let key = match root.open_subkey_with_flags(path, KEY_READ) {
        Ok(k) => k,
        Err(_) => {
            return Ok(SnapshotItem::Registry {
                hive: hive.to_uppercase(),
                path: path.to_string(),
                name: name.to_string(),
                existed: false,
                value_type: None,
                value_data: None,
            });
        }
    };

    match key.get_raw_value(name) {
        Ok(raw) => {
            let (value_type, value_data) = match raw.vtype {
                REG_DWORD => {
                    let mut buf = [0u8; 4];
                    if raw.bytes.len() >= 4 {
                        buf.copy_from_slice(&raw.bytes[..4]);
                    }
                    ("REG_DWORD".to_string(), u32::from_le_bytes(buf).to_string())
                }
                REG_QWORD => {
                    let mut buf = [0u8; 8];
                    if raw.bytes.len() >= 8 {
                        buf.copy_from_slice(&raw.bytes[..8]);
                    }
                    ("REG_QWORD".to_string(), u64::from_le_bytes(buf).to_string())
                }
                REG_SZ => {
                    let s: String = key.get_value(name).unwrap_or_default();
                    ("REG_SZ".to_string(), s)
                }
                REG_BINARY => ("REG_BINARY".to_string(), bytes_to_hex(&raw.bytes)),
                other => (format!("{other:?}"), bytes_to_hex(&raw.bytes)),
            };

            Ok(SnapshotItem::Registry {
                hive: hive.to_uppercase(),
                path: path.to_string(),
                name: name.to_string(),
                existed: true,
                value_type: Some(value_type),
                value_data: Some(value_data),
            })
        }
        Err(_) => Ok(SnapshotItem::Registry {
            hive: hive.to_uppercase(),
            path: path.to_string(),
            name: name.to_string(),
            existed: false,
            value_type: None,
            value_data: None,
        }),
    }
}

/// Read-only capture of a Windows service's exact startup type via registry.
pub fn capture_service_state(service_name: &str) -> Result<SnapshotItem, String> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let path = format!(r"SYSTEM\CurrentControlSet\Services\{service_name}");
    let key = hklm
        .open_subkey_with_flags(&path, KEY_READ)
        .map_err(|e| format!("Service '{service_name}' not found or unreadable: {e}"))?;

    let start: u32 = key.get_value("Start").unwrap_or(3);
    let delayed: u32 = key.get_value("DelayedAutostart").unwrap_or(0);

    let start_type = match (start, delayed) {
        (2, 1) => "AutomaticDelayedStart",
        (2, _) => "Automatic",
        (3, _) => "Manual",
        (4, _) => "Disabled",
        _ => "Manual",
    }
    .to_string();

    Ok(SnapshotItem::Service {
        name: service_name.to_string(),
        original_start_type: start_type,
    })
}

/// Read-only capture of DNS configuration for a network interface alias.
pub fn capture_dns_state(interface_alias: &str) -> Result<SnapshotItem, String> {
    let alias_esc = ps_escape(interface_alias);
    let script = format!(
        r#"$ErrorActionPreference = 'SilentlyContinue'
$dns = Get-DnsClientServerAddress -InterfaceAlias '{alias_esc}' -AddressFamily IPv4
$iface = Get-NetAdapter -Name '{alias_esc}'
$regPath = "HKLM:\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\$($iface.InterfaceGuid)"
$ns = (Get-ItemProperty -Path $regPath -Name NameServer -ErrorAction SilentlyContinue).NameServer
$isDhcp = [string]::IsNullOrWhiteSpace($ns)
[ordered]@{{
    dhcp = $isDhcp
    servers = @($dns.ServerAddresses)
}} | ConvertTo-Json -Compress"#
    );
    let raw = run_powershell(&script)?;
    let v: serde_json::Value =
        serde_json::from_str(&raw).map_err(|e| format!("Failed to parse DNS state JSON: {e}"))?;
    let dhcp = v["dhcp"].as_bool().unwrap_or(true);
    let servers = v["servers"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();

    Ok(SnapshotItem::Dns {
        interface_alias: interface_alias.to_string(),
        dhcp,
        servers,
    })
}

/// Read-only capture of a NIC advanced property.
pub fn capture_nic_property_state(
    interface_alias: &str,
    keyword: &str,
) -> Result<SnapshotItem, String> {
    let alias_esc = ps_escape(interface_alias);
    let kw_esc = ps_escape(keyword);
    let script = format!(
        r#"$ErrorActionPreference = 'Stop'
$prop = Get-NetAdapterAdvancedProperty -Name '{alias_esc}' -RegistryKeyword '{kw_esc}' | Select-Object -First 1
[ordered]@{{
    display_name = [string]$prop.DisplayName
    value = [string]$prop.RegistryValue
}} | ConvertTo-Json -Compress"#
    );
    let raw = run_powershell(&script)?;
    let v: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|e| format!("Failed to parse NIC property JSON: {e}"))?;

    Ok(SnapshotItem::NicProperty {
        interface_alias: interface_alias.to_string(),
        keyword: keyword.to_string(),
        display_name: v["display_name"].as_str().unwrap_or(keyword).to_string(),
        original_value: v["value"].as_str().unwrap_or("").to_string(),
    })
}

/// Read-only capture of a Windows powercfg setting.
pub fn capture_powercfg_state(setting: &str) -> Result<SnapshotItem, String> {
    let original_value = read_powercfg_value(setting)?;
    Ok(SnapshotItem::PowerCfg {
        setting: setting.to_string(),
        original_value,
    })
}

fn parse_powercfg_ac_index(output: &str) -> Option<String> {
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.to_lowercase().contains("current ac power setting index") {
            if let Some(hex_part) = trimmed.split(':').nth(1) {
                let clean = hex_part.trim().trim_start_matches("0x").trim_start_matches("0X");
                if let Ok(val) = u32::from_str_radix(clean, 16) {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

fn parse_powercfg_scheme_guid(output: &str) -> Option<String> {
    for token in output.split_whitespace() {
        let cleaned = token.trim_matches(|c: char| !c.is_ascii_hexdigit() && c != '-');
        if cleaned.len() == 36
            && cleaned.chars().nth(8) == Some('-')
            && cleaned.chars().nth(13) == Some('-')
            && cleaned.chars().nth(18) == Some('-')
            && cleaned.chars().nth(23) == Some('-')
        {
            return Some(cleaned.to_lowercase());
        }
    }
    None
}

pub fn read_powercfg_value(setting: &str) -> Result<String, String> {
    match setting {
        "active_scheme" => {
            let out = run_hidden("powercfg.exe", &["/getactivescheme"])?;
            parse_powercfg_scheme_guid(&out)
                .ok_or_else(|| format!("Unable to parse active power scheme GUID from: {out}"))
        }
        "usb_selective_suspend_ac" => {
            let out = run_hidden(
                "powercfg.exe",
                &[
                    "/query",
                    "SCHEME_CURRENT",
                    "2a737441-1930-4402-8d77-b2bebba308a3",
                    "48e6b7a6-50f5-4782-a5d4-53bb8f07e226",
                ],
            )?;
            parse_powercfg_ac_index(&out)
                .ok_or_else(|| "Unable to parse USB Selective Suspend AC index".to_string())
        }
        "pcie_aspm_ac" => {
            let out = run_hidden(
                "powercfg.exe",
                &[
                    "/query",
                    "SCHEME_CURRENT",
                    "501a4d13-42af-4429-9fd1-a8218c268e20",
                    "ee12f906-d277-404b-b6da-e5fa1a576df5",
                ],
            )?;
            parse_powercfg_ac_index(&out)
                .ok_or_else(|| "Unable to parse PCIe ASPM AC index".to_string())
        }
        other => Err(format!("Unsupported powercfg setting: {other}")),
    }
}

pub fn apply_powercfg_value(setting: &str, value: &str) -> Result<(), String> {
    match setting {
        "active_scheme" => {
            run_hidden("powercfg.exe", &["/setactive", value])?;
            Ok(())
        }
        "usb_selective_suspend_ac" => {
            run_hidden(
                "powercfg.exe",
                &[
                    "/setacvalueindex",
                    "SCHEME_CURRENT",
                    "2a737441-1930-4402-8d77-b2bebba308a3",
                    "48e6b7a6-50f5-4782-a5d4-53bb8f07e226",
                    value,
                ],
            )?;
            run_hidden("powercfg.exe", &["/setactive", "SCHEME_CURRENT"])?;
            Ok(())
        }
        "pcie_aspm_ac" => {
            run_hidden(
                "powercfg.exe",
                &[
                    "/setacvalueindex",
                    "SCHEME_CURRENT",
                    "501a4d13-42af-4429-9fd1-a8218c268e20",
                    "ee12f906-d277-404b-b6da-e5fa1a576df5",
                    value,
                ],
            )?;
            run_hidden("powercfg.exe", &["/setactive", "SCHEME_CURRENT"])?;
            Ok(())
        }
        other => Err(format!("Unsupported powercfg setting: {other}")),
    }
}

fn save_snapshot(snapshot: &Snapshot) -> Result<PathBuf, String> {
    ensure_storage_dirs()?;
    let path = snapshots_dir()?.join(&snapshot.file_name);
    let json = serde_json::to_string_pretty(snapshot)
        .map_err(|e| format!("Failed to serialize snapshot: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("Failed to write snapshot file: {e}"))?;
    Ok(path)
}

pub fn capture_snapshot(
    label: String,
    dry_run: bool,
    simulated: bool,
    restore_point_seq: Option<u32>,
    items: Vec<SnapshotItem>,
) -> Result<Snapshot, String> {
    let now = Utc::now();
    let stamp = now.format("%Y%m%d_%H%M%S").to_string();
    let short_id = format!("{:06x}", (now.timestamp_subsec_micros()) & 0xFF_FFFF);
    let id = format!("{stamp}_{short_id}");
    let file_name = format!("snapshot_{id}.json");

    let snapshot = Snapshot {
        id,
        file_name,
        created_at: now.to_rfc3339(),
        label,
        dry_run,
        simulated,
        tweak_count: items.len(),
        restore_point_seq,
        items,
    };

    save_snapshot(&snapshot)?;
    Ok(snapshot)
}

fn find_snapshot_path(id: &str) -> Result<PathBuf, String> {
    if !is_valid_id(id) {
        return Err("Invalid snapshot identifier".to_string());
    }
    let dir = snapshots_dir()?;
    let direct = dir.join(format!("snapshot_{id}.json"));
    if direct.exists() {
        return Ok(direct);
    }
    // Fallback scan for any JSON file matching id field
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(raw) = fs::read_to_string(&p) {
                    if let Ok(snap) = serde_json::from_str::<Snapshot>(&raw) {
                        if snap.id == id {
                            return Ok(p);
                        }
                    }
                }
            }
        }
    }
    Err(format!("Snapshot '{id}' not found"))
}

pub fn list_snapshots() -> Result<Vec<Snapshot>, String> {
    ensure_storage_dirs()?;
    let dir = snapshots_dir()?;
    let mut snapshots = Vec::new();
    let entries = fs::read_dir(&dir).map_err(|e| format!("Failed to read snapshots dir: {e}"))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(snap) = serde_json::from_str::<Snapshot>(&raw) {
                snapshots.push(snap);
            }
        }
    }
    snapshots.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(snapshots)
}

pub fn delete_snapshot(id: &str) -> Result<(), String> {
    let path = find_snapshot_path(id)?;
    fs::remove_file(&path).map_err(|e| format!("Failed to delete snapshot: {e}"))?;
    Ok(())
}

/// Builds a human-readable revert action description without modifying the OS.
pub fn describe_revert_item(item: &SnapshotItem) -> (String, String) {
    match item {
        SnapshotItem::Registry {
            hive,
            path,
            name,
            existed,
            value_type,
            value_data,
        } => {
            let label_name = if name.is_empty() { "(Default)" } else { name.as_str() };
            let summary = format!(r"{hive}\{path} -> {label_name}");
            if !existed {
                if name.is_empty() {
                    (summary, "Delete subkey (did not exist before)".to_string())
                } else {
                    (summary, "Delete value (did not exist before)".to_string())
                }
            } else {
                let vt = value_type.as_deref().unwrap_or("UNKNOWN");
                let vd = value_data.as_deref().unwrap_or("");
                (summary, format!("Restore {vt} = {vd}"))
            }
        }
        SnapshotItem::Service {
            name,
            original_start_type,
        } => (
            format!("Service {name}"),
            format!("Restore startup type to {original_start_type}"),
        ),
        SnapshotItem::Dns {
            interface_alias,
            dhcp,
            servers,
        } => {
            let summary = format!("DNS ({interface_alias})");
            if *dhcp {
                (summary, "Reset DNS servers to DHCP (automatic)".to_string())
            } else {
                (
                    summary,
                    format!("Restore static DNS: {}", servers.join(", ")),
                )
            }
        }
        SnapshotItem::NicProperty {
            interface_alias,
            keyword,
            display_name,
            original_value,
        } => (
            format!("NIC {interface_alias} -> {display_name}"),
            format!("Restore {keyword} = {original_value}"),
        ),
        SnapshotItem::PowerCfg {
            setting,
            original_value,
        } => (
            format!("PowerCfg -> {setting}"),
            format!("Restore value = {original_value}"),
        ),
    }
}

fn apply_revert_item(item: &SnapshotItem) -> Result<String, String> {
    match item {
        SnapshotItem::Registry {
            hive,
            path,
            name,
            existed,
            value_type,
            value_data,
        } => {
            let root = open_hive(hive)?;
            if !existed {
                if name.is_empty() {
                    let _ = root.delete_subkey(path);
                    return Ok("Deleted subkey cleanly (was absent beforehand)".to_string());
                }
                if let Ok(key) = root.open_subkey_with_flags(path, KEY_WRITE) {
                    let _ = key.delete_value(name);
                    return Ok("Deleted value cleanly (was absent beforehand)".to_string());
                }
                return Ok("Key already absent — nothing to delete".to_string());
            }

            let (key, _) = root
                .create_subkey(path)
                .map_err(|e| format!("Failed to open/create registry key: {e}"))?;
            let vt = value_type.as_deref().unwrap_or("REG_SZ");
            let vd = value_data.as_deref().unwrap_or("");

            match vt {
                "REG_DWORD" => {
                    let num: u32 = vd
                        .parse()
                        .map_err(|e| format!("Invalid REG_DWORD value '{vd}': {e}"))?;
                    key.set_value(name, &num)
                        .map_err(|e| format!("Failed to write REG_DWORD: {e}"))?;
                }
                "REG_QWORD" => {
                    let num: u64 = vd
                        .parse()
                        .map_err(|e| format!("Invalid REG_QWORD value '{vd}': {e}"))?;
                    key.set_value(name, &num)
                        .map_err(|e| format!("Failed to write REG_QWORD: {e}"))?;
                }
                "REG_SZ" => {
                    key.set_value(name, &vd)
                        .map_err(|e| format!("Failed to write REG_SZ: {e}"))?;
                }
                "REG_BINARY" => {
                    let bytes = hex_to_bytes(vd)?;
                    let rv = RegValue {
                        bytes,
                        vtype: REG_BINARY,
                    };
                    key.set_raw_value(name, &rv)
                        .map_err(|e| format!("Failed to write REG_BINARY: {e}"))?;
                }
                other => return Err(format!("Unsupported registry restore type: {other}")),
            }
            Ok(format!("Restored {vt} = {vd}"))
        }
        SnapshotItem::Service {
            name,
            original_start_type,
        } => {
            let sc_mode = match original_start_type.as_str() {
                "Automatic" => "auto",
                "AutomaticDelayedStart" => "delayed-auto",
                "Manual" => "demand",
                "Disabled" => "disabled",
                other => return Err(format!("Unknown service start type: {other}")),
            };
            run_hidden("sc.exe", &["config", name, &format!("start={sc_mode}")])?;
            Ok(format!("Restored startup type to {original_start_type}"))
        }
        SnapshotItem::Dns {
            interface_alias,
            dhcp,
            servers,
        } => {
            let alias_esc = ps_escape(interface_alias);
            let script = if *dhcp {
                format!(
                    "Set-DnsClientServerAddress -InterfaceAlias '{alias_esc}' -ResetServerAddresses"
                )
            } else {
                let list = servers
                    .iter()
                    .map(|s| format!("'{}'", ps_escape(s)))
                    .collect::<Vec<_>>()
                    .join(",");
                format!(
                    "Set-DnsClientServerAddress -InterfaceAlias '{alias_esc}' -ServerAddresses @({list})"
                )
            };
            run_powershell(&script)?;
            Ok(if *dhcp {
                "Reset DNS to DHCP".to_string()
            } else {
                format!("Restored DNS to {}", servers.join(", "))
            })
        }
        SnapshotItem::NicProperty {
            interface_alias,
            keyword,
            display_name,
            original_value,
        } => {
            let alias_esc = ps_escape(interface_alias);
            let kw_esc = ps_escape(keyword);
            let val_esc = ps_escape(original_value);
            let script = format!(
                "Set-NetAdapterAdvancedProperty -Name '{alias_esc}' -RegistryKeyword '{kw_esc}' -RegistryValue '{val_esc}' -NoRestart"
            );
            run_powershell(&script)?;
            Ok(format!("Restored {display_name} = {original_value}"))
        }
        SnapshotItem::PowerCfg {
            setting,
            original_value,
        } => {
            apply_powercfg_value(setting, original_value)?;
            Ok(format!("Restored {setting} = {original_value}"))
        }
    }
}

pub fn revert_snapshot(id: &str, dry_run: bool) -> Result<RevertReport, String> {
    let path = find_snapshot_path(id)?;
    let raw = fs::read_to_string(&path).map_err(|e| format!("Failed to read snapshot: {e}"))?;
    let snapshot: Snapshot =
        serde_json::from_str(&raw).map_err(|e| format!("Failed to parse snapshot JSON: {e}"))?;

    if !dry_run && !check_elevation().is_elevated {
        return Err(
            "Administrator privileges are required to perform a live revert. Use Dry-Run mode to inspect the revert plan."
                .to_string(),
        );
    }

    let mut entries = Vec::with_capacity(snapshot.items.len());
    for item in &snapshot.items {
        let (summary, plan) = describe_revert_item(item);
        if dry_run {
            entries.push(RevertEntry {
                status: "DRY-RUN".to_string(),
                item_summary: summary,
                detail: plan,
            });
        } else {
            match apply_revert_item(item) {
                Ok(detail) => entries.push(RevertEntry {
                    status: "OK".to_string(),
                    item_summary: summary,
                    detail,
                }),
                Err(err) => entries.push(RevertEntry {
                    status: "ERROR".to_string(),
                    item_summary: summary,
                    detail: err,
                }),
            }
        }
    }

    Ok(RevertReport {
        snapshot_id: snapshot.id,
        dry_run,
        entries,
    })
}

/// Reads current UTC boot timestamp cleanly via CIM (zero wmic).
pub fn get_last_boot_time() -> Result<String, String> {
    let script = r#"$os = Get-CimInstance Win32_OperatingSystem
if ($os -and $os.LastBootUpTime) {
    $os.LastBootUpTime.ToUniversalTime().ToString('o')
} else {
    ''
}"#;
    let out = run_powershell(script)?;
    if out.is_empty() {
        return Err("Could not read LastBootUpTime from CIM".to_string());
    }
    Ok(out)
}

/// Pure helper comparing snapshot boot time against current OS boot time.
pub fn is_reboot_detected(created_boot_time: &str, current_boot_time: &str) -> bool {
    if created_boot_time.is_empty() || current_boot_time.is_empty() {
        return false;
    }
    match (
        DateTime::parse_from_rfc3339(created_boot_time),
        DateTime::parse_from_rfc3339(current_boot_time),
    ) {
        (Ok(created), Ok(current)) => (current - created).num_seconds() >= 1,
        _ => created_boot_time != current_boot_time,
    }
}

pub fn load_pending_verification() -> Result<Option<PendingVerification>, String> {
    let path = pending_verification_path()?;
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&path)
        .map_err(|e| format!("Failed to read pending_verification.json: {e}"))?;
    let pending: PendingVerification = serde_json::from_str(&raw)
        .map_err(|e| format!("Failed to parse pending_verification.json: {e}"))?;
    Ok(Some(pending))
}

pub fn save_pending_verification(pending: &PendingVerification) -> Result<(), String> {
    ensure_storage_dirs()?;
    let path = pending_verification_path()?;
    let json = serde_json::to_string_pretty(pending)
        .map_err(|e| format!("Failed to serialize pending verification: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("Failed to write pending_verification.json: {e}"))?;
    Ok(())
}

pub fn clear_pending_verification() -> Result<(), String> {
    let path = pending_verification_path()?;
    if path.exists() {
        fs::remove_file(&path)
            .map_err(|e| format!("Failed to remove pending_verification.json: {e}"))?;
    }
    Ok(())
}

pub fn get_verification_state() -> Result<VerificationState, String> {
    let pending = load_pending_verification()?;
    let current_boot_time = get_last_boot_time().unwrap_or_else(|_| Utc::now().to_rfc3339());
    let reboot_detected = pending
        .as_ref()
        .map(|p| is_reboot_detected(&p.created_boot_time, &current_boot_time))
        .unwrap_or(false);

    Ok(VerificationState {
        pending,
        reboot_detected,
        current_boot_time,
    })
}

/// Read-only status check for Windows System Protection on C:\.
pub fn get_system_restore_status() -> SystemRestoreStatus {
    let elevated = check_elevation().is_elevated;
    if !elevated {
        // Read-only registry hint for whether System Restore is disabled globally
        let disabled_sr = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(
                r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\SystemRestore",
                KEY_READ,
            )
            .and_then(|k| k.get_value::<u32, _>("DisableSR"))
            .unwrap_or(0);

        return SystemRestoreStatus {
            protection_enabled: disabled_sr == 0,
            access_denied: true,
            restore_point_count: 0,
            latest_sequence: None,
            latest_description: None,
            status_note:
                "Standard privilege — listing restore points requires administrator access."
                    .to_string(),
        };
    }

    let script = r#"$ErrorActionPreference = 'Stop'
$rps = @(Get-ComputerRestorePoint | Sort-Object SequenceNumber -Descending)
$latest = $rps | Select-Object -First 1
$disabled = (Get-ItemProperty -Path 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\SystemRestore' -Name DisableSR -ErrorAction SilentlyContinue).DisableSR
[ordered]@{
    protection_enabled = ($disabled -ne 1)
    count = $rps.Count
    latest_seq = if ($latest) { [int]$latest.SequenceNumber } else { $null }
    latest_desc = if ($latest) { [string]$latest.Description } else { $null }
} | ConvertTo-Json -Compress"#;

    match run_powershell(script) {
        Ok(raw) => {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                let count = v["count"].as_u64().unwrap_or(0) as u32;
                let latest_seq = v["latest_seq"].as_u64().map(|n| n as u32);
                let latest_desc = v["latest_desc"].as_str().map(|s| s.to_string());
                let enabled = v["protection_enabled"].as_bool().unwrap_or(true);
                SystemRestoreStatus {
                    protection_enabled: enabled,
                    access_denied: false,
                    restore_point_count: count,
                    latest_sequence: latest_seq,
                    latest_description: latest_desc,
                    status_note: if count == 0 {
                        "No restore points found yet.".to_string()
                    } else {
                        format!("{count} restore point(s) available on C:\\.")
                    },
                }
            } else {
                SystemRestoreStatus {
                    protection_enabled: false,
                    access_denied: false,
                    restore_point_count: 0,
                    latest_sequence: None,
                    latest_description: None,
                    status_note: "Unable to parse restore point output.".to_string(),
                }
            }
        }
        Err(err) => SystemRestoreStatus {
            protection_enabled: false,
            access_denied: err.to_lowercase().contains("access"),
            restore_point_count: 0,
            latest_sequence: None,
            latest_description: None,
            status_note: err,
        },
    }
}

/// Creates a real Windows System Restore point, bypassing the 24h cooldown safely
/// inside a try/finally block, and returns the exact newly created SequenceNumber.
pub fn create_restore_point(description: &str) -> Result<u32, String> {
    if !check_elevation().is_elevated {
        return Err(
            "Administrator privileges are required to create a Windows System Restore point."
                .to_string(),
        );
    }

    let desc_esc = ps_escape(description);
    let script = format!(
        r#"$ErrorActionPreference = 'Stop'
Enable-ComputerRestore -Drive 'C:\' -ErrorAction SilentlyContinue

$srKey = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\SystemRestore'
$freqName = 'SystemRestorePointCreationFrequency'
$hadFreq = $false
$origFreq = $null
$prop = Get-ItemProperty -Path $srKey -Name $freqName -ErrorAction SilentlyContinue
if ($null -ne $prop) {{
    $hadFreq = $true
    $origFreq = $prop.$freqName
}}

try {{
    New-ItemProperty -Path $srKey -Name $freqName -PropertyType DWord -Value 0 -Force | Out-Null
    Checkpoint-Computer -Description '{desc_esc}' -RestorePointType 'MODIFY_SETTINGS'
    $latest = Get-ComputerRestorePoint | Sort-Object SequenceNumber -Descending | Select-Object -First 1
    if (-not $latest) {{
        throw 'Restore point creation completed, but no SequenceNumber was returned.'
    }}
    [string]$latest.SequenceNumber
}} finally {{
    if ($hadFreq) {{
        Set-ItemProperty -Path $srKey -Name $freqName -Value $origFreq -ErrorAction SilentlyContinue
    }} else {{
        Remove-ItemProperty -Path $srKey -Name $freqName -ErrorAction SilentlyContinue
    }}
}}"#
    );

    let out = run_powershell(&script)?;
    out.trim()
        .parse::<u32>()
        .map_err(|e| format!("Failed to parse restore point SequenceNumber '{out}': {e}"))
}

/// Safely deletes ONLY Vespera's single restore point using Win32 SRRemoveRestorePoint.
pub fn remove_restore_point(sequence_number: u32) -> Result<(), String> {
    if !check_elevation().is_elevated {
        return Err(
            "Administrator privileges are required to remove a Windows System Restore point."
                .to_string(),
        );
    }

    let script = format!(
        r#"$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class SrClientNative {{
    [DllImport("SrClient.dll", SetLastError = true)]
    public static extern int SRRemoveRestorePoint(uint dwRPNum);
}}
"@
$rc = [SrClientNative]::SRRemoveRestorePoint({sequence_number})
if ($rc -ne 0) {{
    throw "SRRemoveRestorePoint({sequence_number}) failed with Win32 error code $rc"
}}
'OK'"#
    );

    run_powershell(&script)?;
    Ok(())
}

/// Handles "Yes, everything works" on the Post-Reboot Verification banner.
pub fn confirm_verification_ok() -> Result<VerificationActionResult, String> {
    let pending = load_pending_verification()?
        .ok_or_else(|| "No pending verification record found.".to_string())?;

    if pending.simulated {
        clear_pending_verification()?;
        return Ok(VerificationActionResult {
            ok: true,
            simulated: true,
            message: "Simulated cleanup complete: skipped SRRemoveRestorePoint, cleared pending verification, and kept the JSON snapshot.".to_string(),
        });
    }

    if let Some(seq) = pending.sequence_number {
        remove_restore_point(seq)?;
        clear_pending_verification()?;
        Ok(VerificationActionResult {
            ok: true,
            simulated: false,
            message: format!(
                "Removed Vespera restore point #{seq} and kept snapshot {} permanently for instant rollback.",
                pending.snapshot_id
            ),
        })
    } else {
        clear_pending_verification()?;
        Ok(VerificationActionResult {
            ok: true,
            simulated: false,
            message: "Cleared pending verification (no restore point sequence was recorded)."
                .to_string(),
        })
    }
}

/// Safe Dev-Mode simulator: performs read-only captures of 3 harmless keys/services,
/// writes a real JSON snapshot marked `simulated: true`, and sets pending_verification.json
/// with a past boot timestamp so the Post-Reboot Verification banner activates immediately.
pub fn simulate_verification_flow() -> Result<(Snapshot, VerificationState), String> {
    let mut items = Vec::new();

    if let Ok(item) = capture_registry_state(
        "HKCU",
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "AppsUseLightTheme",
    ) {
        items.push(item);
    }

    if let Ok(item) = capture_registry_state(
        "HKCU",
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
        "TaskbarDa",
    ) {
        items.push(item);
    }

    if let Ok(svc) = capture_service_state("Spooler") {
        items.push(svc);
    }

    // Also include a harmless non-existent example key so the revert viewer demonstrates
    // "Delete value (did not exist before)" behavior.
    if let Ok(missing) = capture_registry_state(
        "HKCU",
        r"SOFTWARE\Vespera\SimulationTest",
        "ExampleNewValue",
    ) {
        items.push(missing);
    }

    let snapshot = capture_snapshot(
        "Simulated Pre-Optimization Snapshot".to_string(),
        true,
        true,
        Some(9999),
        items,
    )?;

    let current_boot = get_last_boot_time().unwrap_or_else(|_| Utc::now().to_rfc3339());
    let past_boot = DateTime::parse_from_rfc3339(&current_boot)
        .map(|dt| (dt.with_timezone(&Utc) - Duration::minutes(10)).to_rfc3339())
        .unwrap_or_else(|_| (Utc::now() - Duration::minutes(10)).to_rfc3339());

    let pending = PendingVerification {
        sequence_number: Some(9999),
        snapshot_id: snapshot.id.clone(),
        created_at: Utc::now().to_rfc3339(),
        created_boot_time: past_boot,
        simulated: true,
    };
    save_pending_verification(&pending)?;

    let state = VerificationState {
        pending: Some(pending),
        reboot_detected: true,
        current_boot_time: current_boot,
    };

    Ok((snapshot, state))
}

/// Re-exports catalog's read-only action diff helper to avoid circular calls.
pub fn read_action_diff_bridge(
    action: &crate::catalog::TweakAction,
    hardware: &crate::hardware::HardwareProfile,
    power_cache: &mut std::collections::HashMap<String, Result<String, String>>,
) -> crate::catalog::ActionDiffPreview {
    crate::catalog::read_action_diff(action, hardware, power_cache)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_json_roundtrip_all_variants() {
        let snap = Snapshot {
            id: "20261222_120000_abcdef".to_string(),
            file_name: "snapshot_20261222_120000_abcdef.json".to_string(),
            created_at: "2026-12-22T12:00:00Z".to_string(),
            label: "Unit Test Snapshot".to_string(),
            dry_run: true,
            simulated: true,
            tweak_count: 4,
            restore_point_seq: Some(42),
            items: vec![
                SnapshotItem::Registry {
                    hive: "HKCU".to_string(),
                    path: r"SOFTWARE\Example".to_string(),
                    name: "ExistingFlag".to_string(),
                    existed: true,
                    value_type: Some("REG_DWORD".to_string()),
                    value_data: Some("1".to_string()),
                },
                SnapshotItem::Registry {
                    hive: "HKCU".to_string(),
                    path: r"SOFTWARE\Example".to_string(),
                    name: "NewFlag".to_string(),
                    existed: false,
                    value_type: None,
                    value_data: None,
                },
                SnapshotItem::Service {
                    name: "Spooler".to_string(),
                    original_start_type: "Automatic".to_string(),
                },
                SnapshotItem::Dns {
                    interface_alias: "Wi-Fi".to_string(),
                    dhcp: false,
                    servers: vec!["8.8.8.8".to_string(), "8.8.4.4".to_string()],
                },
                SnapshotItem::NicProperty {
                    interface_alias: "Ethernet".to_string(),
                    keyword: "*EEE".to_string(),
                    display_name: "Energy-Efficient Ethernet".to_string(),
                    original_value: "1".to_string(),
                },
            ],
        };

        let json = serde_json::to_string_pretty(&snap).expect("serialize");
        let parsed: Snapshot = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed.id, snap.id);
        assert_eq!(parsed.items, snap.items);
        assert_eq!(parsed.restore_point_seq, Some(42));
    }

    #[test]
    fn missing_registry_key_revert_plan_marks_delete() {
        let missing = SnapshotItem::Registry {
            hive: "HKCU".to_string(),
            path: r"SOFTWARE\Vespera\Test".to_string(),
            name: "AddedKey".to_string(),
            existed: false,
            value_type: None,
            value_data: None,
        };
        let (_, missing_action) = describe_revert_item(&missing);
        assert!(
            missing_action.to_lowercase().contains("delete"),
            "expected delete action for non-existent pre-state, got: {missing_action}"
        );

        let existing = SnapshotItem::Registry {
            hive: "HKCU".to_string(),
            path: r"SOFTWARE\Vespera\Test".to_string(),
            name: "OldKey".to_string(),
            existed: true,
            value_type: Some("REG_DWORD".to_string()),
            value_data: Some("1".to_string()),
        };
        let (_, existing_action) = describe_revert_item(&existing);
        assert!(
            existing_action.contains("Restore REG_DWORD = 1"),
            "expected restore action, got: {existing_action}"
        );
    }

    #[test]
    fn boot_time_comparison_detects_reboot() {
        let boot_a = "2026-12-22T10:00:00Z";
        let boot_same = "2026-12-22T10:00:00Z";
        let boot_newer = "2026-12-22T10:15:00Z";
        let boot_older = "2026-12-22T09:50:00Z";

        assert!(!is_reboot_detected(boot_a, boot_same));
        assert!(is_reboot_detected(boot_a, boot_newer));
        assert!(!is_reboot_detected(boot_a, boot_older));
        assert!(!is_reboot_detected("", boot_newer));
        assert!(!is_reboot_detected(boot_a, ""));
    }

    #[test]
    fn snapshot_id_validation_blocks_traversal() {
        assert!(is_valid_id("20261222_120000_abcdef"));
        assert!(!is_valid_id("../secret"));
        assert!(!is_valid_id(r"foo\bar"));
        assert!(!is_valid_id(""));
        assert!(!is_valid_id("a/b"));
    }

    #[test]
    fn hex_roundtrip_works_for_reg_binary() {
        let data = vec![0x00, 0x7F, 0xA5, 0xFF];
        let hex = bytes_to_hex(&data);
        assert_eq!(hex, "007FA5FF");
        assert_eq!(hex_to_bytes(&hex).unwrap(), data);
    }
}
