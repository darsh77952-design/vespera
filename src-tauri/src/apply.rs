use std::collections::HashMap;
use std::fs;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

use crate::catalog::{
    evaluate_catalog, is_forbidden_registry_path, is_forbidden_service, ProfileContext,
    QuestionnaireAnswers, TweakAction,
};
use crate::elevation::check_elevation;
use crate::process::run_hidden;
use crate::safety::{
    apply_powercfg_value, capture_powercfg_state, capture_registry_state, capture_service_state,
    capture_snapshot, create_restore_point, ensure_storage_dirs, get_last_boot_time, logs_dir,
    read_action_diff_bridge, save_pending_verification, PendingVerification, SnapshotItem,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyLogEntry {
    /// "DRY-RUN" | "OK" | "SKIP" | "ERROR"
    pub status: String,
    pub tweak_id: String,
    pub tweak_name: String,
    pub target: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyReport {
    pub dry_run: bool,
    pub forced_dry_run_reason: Option<String>,
    pub snapshot_id: Option<String>,
    pub restore_point_seq: Option<u32>,
    pub log_path: Option<String>,
    pub reboot_required: bool,
    pub applied_count: usize,
    pub skipped_count: usize,
    pub error_count: usize,
    pub entries: Vec<ApplyLogEntry>,
}

fn open_hive(hive: &str) -> Result<RegKey, String> {
    match hive.to_uppercase().as_str() {
        "HKLM" | "HKEY_LOCAL_MACHINE" => Ok(RegKey::predef(HKEY_LOCAL_MACHINE)),
        "HKCU" | "HKEY_CURRENT_USER" => Ok(RegKey::predef(HKEY_CURRENT_USER)),
        other => Err(format!("Unsupported hive: {other}")),
    }
}

fn execute_action(action: &TweakAction, override_value: Option<&str>) -> Result<String, String> {
    match action {
        TweakAction::Registry {
            hive,
            path,
            name,
            value_type,
            value,
            ..
        } => {
            let effective_val = override_value.unwrap_or(value.as_str());
            if is_forbidden_registry_path(path) {
                return Err(format!("Blocked by safety guardrail: {hive}\\{path}"));
            }
            let root = open_hive(hive)?;
            let (key, _) = root
                .create_subkey(path)
                .map_err(|e| format!("Failed to open/create key {hive}\\{path}: {e}"))?;
            match value_type.as_str() {
                "REG_DWORD" => {
                    let num: u32 = effective_val
                        .parse()
                        .map_err(|e| format!("Invalid REG_DWORD '{effective_val}': {e}"))?;
                    key.set_value(name, &num)
                        .map_err(|e| format!("Failed writing REG_DWORD: {e}"))?;
                }
                "REG_QWORD" => {
                    let num: u64 = effective_val
                        .parse()
                        .map_err(|e| format!("Invalid REG_QWORD '{effective_val}': {e}"))?;
                    key.set_value(name, &num)
                        .map_err(|e| format!("Failed writing REG_QWORD: {e}"))?;
                }
                "REG_SZ" => {
                    key.set_value(name, &effective_val)
                        .map_err(|e| format!("Failed writing REG_SZ: {e}"))?;
                }
                other => return Err(format!("Unsupported registry value type: {other}")),
            }
            Ok(format!("Wrote {value_type} = {effective_val}"))
        }
        TweakAction::Service { name, start_type } => {
            if is_forbidden_service(name) {
                return Err(format!("Blocked by safety guardrail: service {name}"));
            }
            let sc_mode = match start_type.as_str() {
                "Automatic" => "auto",
                "AutomaticDelayedStart" => "delayed-auto",
                "Manual" => "demand",
                "Disabled" => "disabled",
                other => return Err(format!("Unsupported service start type: {other}")),
            };
            run_hidden("sc.exe", &["config", name, &format!("start={sc_mode}")])?;
            Ok(format!("Set service startup to {start_type}"))
        }
        TweakAction::PowerCfg { setting, value } => {
            apply_powercfg_value(setting, value)?;
            Ok(format!("Applied powercfg {setting} = {value}"))
        }
    }
}

fn capture_action_snapshot(action: &TweakAction) -> Result<SnapshotItem, String> {
    match action {
        TweakAction::Registry {
            hive, path, name, ..
        } => capture_registry_state(hive, path, name),
        TweakAction::Service { name, .. } => capture_service_state(name),
        TweakAction::PowerCfg { setting, .. } => capture_powercfg_state(setting),
    }
}

fn write_log_file(report: &ApplyReport) -> Result<String, String> {
    ensure_storage_dirs()?;
    let stamp = Utc::now().format("%Y%m%d_%H%M%S").to_string();
    let path = logs_dir()?.join(format!("apply_{stamp}.log"));

    let mut lines = vec![
        format!("Vespera Execution Log ({})", Utc::now().to_rfc3339()),
        format!(
            "Mode: {}",
            if report.dry_run { "DRY-RUN" } else { "LIVE" }
        ),
        format!(
            "Snapshot: {}",
            report.snapshot_id.as_deref().unwrap_or("none")
        ),
        format!(
            "Restore Point Seq: {}",
            report
                .restore_point_seq
                .map(|s| s.to_string())
                .unwrap_or_else(|| "none".to_string())
        ),
        String::new(),
    ];

    for entry in &report.entries {
        lines.push(format!(
            "[{}] {} | {} | {}",
            entry.status, entry.tweak_name, entry.target, entry.detail
        ));
    }

    fs::write(&path, lines.join("\n"))
        .map_err(|e| format!("Failed to write execution log: {e}"))?;
    Ok(path.to_string_lossy().to_string())
}

pub fn execute_tweaks(
    tweak_ids: Vec<String>,
    ctx: &ProfileContext,
    answers: &QuestionnaireAnswers,
    requested_dry_run: bool,
) -> Result<ApplyReport, String> {
    let elevated = check_elevation().is_elevated;
    let (dry_run, forced_reason) = if !requested_dry_run && !elevated {
        (
            true,
            Some(
                "Not running as Administrator — forced Dry-Run simulation. Zero OS changes made."
                    .to_string(),
            ),
        )
    } else {
        (requested_dry_run, None)
    };

    let evaluated = evaluate_catalog(ctx, answers)?;
    let selected: Vec<_> = evaluated
        .into_iter()
        .filter(|t| tweak_ids.iter().any(|id| id == &t.id))
        .collect();

    if selected.is_empty() {
        return Ok(ApplyReport {
            dry_run,
            forced_dry_run_reason: forced_reason,
            snapshot_id: None,
            restore_point_seq: None,
            log_path: None,
            reboot_required: false,
            applied_count: 0,
            skipped_count: 0,
            error_count: 0,
            entries: vec![],
        });
    }

    let mut entries = Vec::new();
    let mut applied_count = 0usize;
    let mut skipped_count = 0usize;
    let mut error_count = 0usize;
    let mut reboot_required = false;

    // Track which actions are eligible & not already applied
    let mut pending_actions: Vec<(&str, &str, bool, &TweakAction, String, String, Option<String>)> =
        Vec::new();
    let mut power_cache: HashMap<String, Result<String, String>> = HashMap::new();

    for tweak in &selected {
        // Hard blocklist check before anything executes
        let blocked = tweak.actions.iter().find_map(|a| match a {
            TweakAction::Service { name, .. } if is_forbidden_service(name) => {
                Some(format!("Protected system service '{name}'"))
            }
            TweakAction::Registry { path, .. } if is_forbidden_registry_path(path) => {
                Some(format!("Protected registry path '{path}'"))
            }
            _ => None,
        });
        if let Some(reason) = blocked {
            error_count += 1;
            entries.push(ApplyLogEntry {
                status: "ERROR".to_string(),
                tweak_id: tweak.id.clone(),
                tweak_name: tweak.name.clone(),
                target: tweak.id.clone(),
                detail: format!("Blocked by safety guardrail: {reason}"),
            });
            continue;
        }

        if tweak.status == "incompatible" {
            skipped_count += 1;
            entries.push(ApplyLogEntry {
                status: "SKIP".to_string(),
                tweak_id: tweak.id.clone(),
                tweak_name: tweak.name.clone(),
                target: tweak.id.clone(),
                detail: format!("Incompatible — {}", tweak.reason),
            });
            continue;
        }

        for action in &tweak.actions {
            let diff = read_action_diff_bridge(action, &ctx.hardware, &mut power_cache);
            if diff.already_applied {
                skipped_count += 1;
                entries.push(ApplyLogEntry {
                    status: "SKIP".to_string(),
                    tweak_id: tweak.id.clone(),
                    tweak_name: tweak.name.clone(),
                    target: diff.target,
                    detail: diff.skip_reason.unwrap_or_else(|| {
                        format!("Already applied (Current: {})", diff.current_value)
                    }),
                });
            } else {
                pending_actions.push((
                    &tweak.id,
                    &tweak.name,
                    tweak.reboot_required,
                    action,
                    diff.target,
                    format!("Current: {} -> Planned: {}", diff.current_value, diff.planned_value),
                    diff.resolved_write_value,
                ));
            }
        }
    }

    // Dry-Run Mode: zero OS modifications, zero real restore points, zero pending_verification.json
    if dry_run {
        for (id, name, needs_reboot, _action, target, diff_text, _override) in pending_actions {
            if needs_reboot {
                reboot_required = true;
            }
            applied_count += 1;
            entries.push(ApplyLogEntry {
                status: "DRY-RUN".to_string(),
                tweak_id: id.to_string(),
                tweak_name: name.to_string(),
                target,
                detail: diff_text,
            });
        }

        return Ok(ApplyReport {
            dry_run: true,
            forced_dry_run_reason: forced_reason,
            snapshot_id: None,
            restore_point_seq: None,
            log_path: None,
            reboot_required,
            applied_count,
            skipped_count,
            error_count,
            entries,
        });
    }

    // Live Elevated Mode: capture JSON snapshot + create System Restore point BEFORE editing
    let mut snapshot_items = Vec::with_capacity(pending_actions.len());
    for (_, _, _, action, _, _, _) in &pending_actions {
        if let Ok(item) = capture_action_snapshot(action) {
            snapshot_items.push(item);
        }
    }

    let restore_point_seq = if !pending_actions.is_empty() {
        create_restore_point("Vespera Pre-Optimization").ok()
    } else {
        None
    };

    let snapshot = if !snapshot_items.is_empty() {
        let snap = capture_snapshot(
            format!("Pre-Apply ({} tweak(s))", selected.len()),
            false,
            false,
            restore_point_seq,
            snapshot_items,
        )?;
        Some(snap)
    } else {
        None
    };

    for (id, name, needs_reboot, action, target, diff_text, override_val) in pending_actions {
        match execute_action(action, override_val.as_deref()) {
            Ok(res) => {
                if needs_reboot {
                    reboot_required = true;
                }
                applied_count += 1;
                entries.push(ApplyLogEntry {
                    status: "OK".to_string(),
                    tweak_id: id.to_string(),
                    tweak_name: name.to_string(),
                    target,
                    detail: format!("{diff_text} ({res})"),
                });
            }
            Err(err) => {
                error_count += 1;
                entries.push(ApplyLogEntry {
                    status: "ERROR".to_string(),
                    tweak_id: id.to_string(),
                    tweak_name: name.to_string(),
                    target,
                    detail: err,
                });
            }
        }
    }

    if let (Some(snap), Some(seq)) = (&snapshot, restore_point_seq) {
        if let Ok(boot_time) = get_last_boot_time() {
            let pending = PendingVerification {
                sequence_number: Some(seq),
                snapshot_id: snap.id.clone(),
                created_at: Utc::now().to_rfc3339(),
                created_boot_time: boot_time,
                simulated: false,
            };
            let _ = save_pending_verification(&pending);
        }
    }

    let mut report = ApplyReport {
        dry_run: false,
        forced_dry_run_reason: None,
        snapshot_id: snapshot.map(|s| s.id),
        restore_point_seq,
        log_path: None,
        reboot_required,
        applied_count,
        skipped_count,
        error_count,
        entries,
    };

    if let Ok(log_path) = write_log_file(&report) {
        report.log_path = Some(log_path);
    }

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::{
        CpuInfo, GpuInfo, HardwareProfile, NetworkAdapterInfo, OsInfo, RamInfo, StorageInfo,
    };

    fn test_ctx() -> ProfileContext {
        ProfileContext {
            os_version: "11".to_string(),
            form_factor: "Laptop".to_string(),
            gpu_tgp_watts: None,
            hardware: HardwareProfile {
                os: OsInfo {
                    version: "11".to_string(),
                    edition_name: "Windows 11 Home".to_string(),
                    display_version: "24H2".to_string(),
                    build_number: 26100,
                    ubr: 1,
                    last_boot_time: "2026-12-22T10:00:00Z".to_string(),
                },
                form_factor: "Laptop".to_string(),
                has_battery: true,
                chassis_types: vec![10],
                cpu: CpuInfo {
                    name: "Test".to_string(),
                    physical_cores: 8,
                    logical_threads: 16,
                    max_clock_mhz: 2600,
                },
                ram: RamInfo {
                    total_gb: 16.0,
                    rounded_gb: 16,
                    tier: "16GB".to_string(),
                },
                gpus: vec![GpuInfo {
                    name: "RTX 4050".to_string(),
                    vendor: "NVIDIA".to_string(),
                    vram_mb: 6141,
                    vram_gb: 6.0,
                    is_discrete: true,
                    active: false,
                    driver_version: "32.0".to_string(),
                    pnp_id: r"PCI\VEN_10DE&DEV_28E1".to_string(),
                }],
                gpu_tgp_watts: None,
                storage: StorageInfo {
                    system_drive: "C:\\".to_string(),
                    model: "NVMe".to_string(),
                    media_type: "NVMe SSD".to_string(),
                    bus_type: "NVMe".to_string(),
                    size_gb: 512.0,
                },
                network: NetworkAdapterInfo {
                    name: "Wi-Fi".to_string(),
                    description: "Wi-Fi".to_string(),
                    interface_guid: "{0}".to_string(),
                    interface_index: 1,
                    adapter_type: "Wi-Fi".to_string(),
                    link_speed: "650 Mbps".to_string(),
                    dns_servers: vec![],
                },
                detected_at: "2026-12-22T10:00:00Z".to_string(),
            },
        }
    }

    #[test]
    fn dry_run_returns_diff_plan_without_snapshot_or_restore_point() {
        let report = execute_tweaks(
            vec!["advertising_id_off".to_string(), "svchost_split_threshold".to_string()],
            &test_ctx(),
            &QuestionnaireAnswers::default(),
            true,
        )
        .expect("dry run must succeed");
        assert!(report.dry_run);
        assert!(report.snapshot_id.is_none());
        assert!(report.restore_point_seq.is_none());
        assert!(!report.entries.is_empty());
        for entry in &report.entries {
            assert!(
                entry.status == "DRY-RUN" || entry.status == "SKIP",
                "unexpected status in dry-run: {}",
                entry.status
            );
        }
    }

    #[test]
    fn guardrails_reject_forbidden_actions() {
        assert!(execute_action(
            &TweakAction::Service {
                name: "WinDefend".to_string(),
                start_type: "Disabled".to_string(),
            },
            None,
        )
        .is_err());
        assert!(execute_action(
            &TweakAction::Service {
                name: "WlanSvc".to_string(),
                start_type: "Disabled".to_string(),
            },
            None,
        )
        .is_err());
        assert!(execute_action(
            &TweakAction::Registry {
                hive: "HKLM".to_string(),
                path: r"SOFTWARE\Policies\Microsoft\Windows Defender".to_string(),
                name: "DisableAntiSpyware".to_string(),
                value_type: "REG_DWORD".to_string(),
                value: "1".to_string(),
                compare: None,
                bit_mask: None,
            },
            None,
        )
        .is_err());
    }
}
