use std::fs;
use std::time::SystemTime;

use crate::elevation;
use crate::hardware::HardwareProfile;
use crate::safety::{self, PendingVerification};

const MAX_LOG_LINES: usize = 20;

/// Replaces all occurrences of `needle` inside `haystack` ASCII case-insensitively.
fn replace_ascii_ci(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return haystack.to_string();
    }
    let h_bytes = haystack.as_bytes();
    let n_bytes = needle.as_bytes();
    if n_bytes.len() > h_bytes.len() {
        return haystack.to_string();
    }

    let mut out = String::with_capacity(haystack.len());
    let mut i = 0;
    while i + n_bytes.len() <= h_bytes.len() {
        if haystack.is_char_boundary(i)
            && haystack.is_char_boundary(i + n_bytes.len())
            && h_bytes[i..i + n_bytes.len()].eq_ignore_ascii_case(n_bytes)
        {
            out.push_str(replacement);
            i += n_bytes.len();
        } else {
            let ch = haystack[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    if i < haystack.len() {
        out.push_str(&haystack[i..]);
    }
    out
}

/// Redacts any `<Drive>:\Users\<name>\` (or `<Drive>:/Users/<name>/`) segment case-insensitively
/// for any ASCII drive letter (`A`-`Z`), preserving `<DRIVE>:\Users\<redacted>\`.
fn redact_users_paths(input: &str) -> String {
    const PREFIX_LEN: usize = 9; // e.g. "C:\\Users\\"
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;

    while i < bytes.len() {
        let matched = if i + PREFIX_LEN <= bytes.len()
            && input.is_char_boundary(i)
            && input.is_char_boundary(i + PREFIX_LEN)
            && bytes[i].is_ascii_alphabetic()
            && bytes[i + 1] == b':'
            && ((bytes[i + 2] == b'\\' && bytes[i + 8] == b'\\')
                || (bytes[i + 2] == b'/' && bytes[i + 8] == b'/'))
            && bytes[i + 3..i + 8].eq_ignore_ascii_case(b"users")
        {
            Some((bytes[i].to_ascii_uppercase() as char, i + PREFIX_LEN))
        } else {
            None
        };

        if let Some((drive, after_prefix)) = matched {
            let rest = &input[after_prefix..];
            if let Some(sep_offset) = rest.find(['\\', '/']) {
                out.push(drive);
                out.push_str(":\\Users\\<redacted>");
                let sep_char = rest[sep_offset..].chars().next().unwrap();
                out.push(sep_char);
                i = after_prefix + sep_offset + sep_char.len_utf8();
                continue;
            }
        }

        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

/// Scrubs user paths, usernames, and computer names from diagnostic text.
pub fn scrub_diagnostic_text(
    raw: &str,
    username: Option<&str>,
    computername: Option<&str>,
    userprofile: Option<&str>,
    appdata: Option<&str>,
    localappdata: Option<&str>,
) -> String {
    let mut out = raw.to_string();

    if let Some(val) = localappdata.filter(|s| !s.trim().is_empty()) {
        out = replace_ascii_ci(&out, val.trim(), "%LOCALAPPDATA%");
    }
    if let Some(val) = appdata.filter(|s| !s.trim().is_empty()) {
        out = replace_ascii_ci(&out, val.trim(), "%APPDATA%");
    }
    if let Some(val) = userprofile.filter(|s| !s.trim().is_empty()) {
        out = replace_ascii_ci(&out, val.trim(), "%USERPROFILE%");
    }

    out = redact_users_paths(&out);

    if let Some(val) = computername.map(str::trim).filter(|s| s.len() >= 2) {
        out = replace_ascii_ci(&out, val, "<redacted>");
    }
    if let Some(val) = username.map(str::trim).filter(|s| s.len() >= 2) {
        out = replace_ascii_ci(&out, val, "<redacted>");
    }

    out
}

/// Builds a GitHub-issue-ready Markdown diagnostic report with zero NIC GUIDs,
/// adapter names/IPs, serials, machine names, or file paths.
#[allow(clippy::too_many_arguments)]
pub fn build_diagnostic_report(
    version: &str,
    is_debug: bool,
    is_elevated: bool,
    dry_run: bool,
    hardware: Option<&HardwareProfile>,
    snapshot_count: usize,
    pending_verification: Option<&PendingVerification>,
    latest_log_lines: &[String],
) -> String {
    let build_kind = if is_debug { "debug" } else { "release" };
    let elevation_label = if is_elevated { "elevated" } else { "standard" };
    let dry_run_label = if dry_run { "enabled" } else { "disabled" };

    let mut lines = Vec::new();
    lines.push("## Vespera Diagnostic Info".to_string());
    lines.push(format!("- **Version:** v{version} ({build_kind})"));
    lines.push(format!("- **Elevation:** {elevation_label}"));
    lines.push(format!("- **Dry-Run:** {dry_run_label}"));
    lines.push(String::new());

    lines.push("### Hardware Summary".to_string());
    if let Some(hw) = hardware {
        let display_ver = if hw.os.display_version.trim().is_empty() {
            String::new()
        } else {
            format!(" {}", hw.os.display_version.trim())
        };
        lines.push(format!(
            "- **OS:** Windows {} ({}){} — build {}.{}",
            hw.os.version, hw.os.edition_name, display_ver, hw.os.build_number, hw.os.ubr
        ));
        lines.push(format!("- **Form factor:** {}", hw.form_factor));
        lines.push(format!(
            "- **CPU:** {} ({} cores / {} threads)",
            hw.cpu.name, hw.cpu.physical_cores, hw.cpu.logical_threads
        ));
        lines.push(format!(
            "- **RAM:** {} ({} GB)",
            hw.ram.tier, hw.ram.rounded_gb
        ));
        lines.push(format!(
            "- **Storage:** {} ({})",
            hw.storage.media_type, hw.storage.bus_type
        ));
        let gpu_summary = if hw.gpus.is_empty() {
            "None detected".to_string()
        } else {
            hw.gpus
                .iter()
                .map(|g| {
                    let state = if g.active { "active" } else { "inactive" };
                    format!("{} ({state})", g.vendor)
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        lines.push(format!("- **GPU:** {gpu_summary}"));
    } else {
        lines.push("- Hardware scan not cached yet.".to_string());
    }
    lines.push(String::new());

    lines.push("### Safety State".to_string());
    lines.push(format!("- **Snapshots:** {snapshot_count}"));
    let pending_bool = pending_verification.is_some();
    let tracked_rps = pending_verification
        .map(|p| p.all_sequence_numbers().len())
        .unwrap_or(0);
    lines.push(format!(
        "- **Pending verification:** {pending_bool} (tracked restore points: {tracked_rps})"
    ));
    lines.push(String::new());

    lines.push(format!("### Recent Log (last {MAX_LOG_LINES} lines)"));
    if latest_log_lines.is_empty() {
        lines.push("No execution logs yet.".to_string());
    } else {
        lines.push("```text".to_string());
        for line in latest_log_lines {
            lines.push(line.clone());
        }
        lines.push("```".to_string());
    }

    lines.join("\n")
}

fn read_latest_log_tail(max_lines: usize) -> Vec<String> {
    let Ok(dir) = safety::logs_dir() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut newest: Option<(SystemTime, std::path::PathBuf)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("log"))
            != Some(true)
        {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        match &newest {
            Some((best_time, _)) if modified <= *best_time => {}
            _ => newest = Some((modified, path)),
        }
    }

    let Some((_, path)) = newest else {
        return Vec::new();
    };

    let Ok(content) = fs::read_to_string(path) else {
        return Vec::new();
    };

    let all_lines: Vec<&str> = content.lines().collect();
    let start = all_lines.len().saturating_sub(max_lines);
    all_lines[start..].iter().map(|s| s.to_string()).collect()
}

pub fn collect_diagnostic_info(
    dry_run: bool,
    hardware: Option<&HardwareProfile>,
) -> Result<String, String> {
    let status = elevation::check_elevation();
    let snapshot_count = safety::list_snapshots().map(|s| s.len()).unwrap_or(0);
    let pending = safety::load_pending_verification().ok().flatten();
    let log_tail = read_latest_log_tail(MAX_LOG_LINES);

    let report = build_diagnostic_report(
        env!("CARGO_PKG_VERSION"),
        status.is_debug_build,
        status.is_elevated,
        dry_run,
        hardware,
        snapshot_count,
        pending.as_ref(),
        &log_tail,
    );

    let username = std::env::var("USERNAME").ok();
    let computername = std::env::var("COMPUTERNAME").ok();
    let userprofile = std::env::var("USERPROFILE").ok();
    let appdata = std::env::var("APPDATA").ok();
    let localappdata = std::env::var("LOCALAPPDATA").ok();

    Ok(scrub_diagnostic_text(
        &report,
        username.as_deref(),
        computername.as_deref(),
        userprofile.as_deref(),
        appdata.as_deref(),
        localappdata.as_deref(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::{CpuInfo, GpuInfo, NetworkAdapterInfo, OsInfo, RamInfo, StorageInfo};

    #[test]
    fn scrub_diagnostic_text_redacts_paths_and_identities_ci() {
        let raw = "User ALICE on DESKTOP-99 used C:\\Users\\Alice\\AppData\\Local\\Temp and c:\\users\\bob\\notes.txt plus C:\\Users\\Alice\\AppData\\Roaming\\Vespera and C:\\Users\\Alice\\";
        let scrubbed = scrub_diagnostic_text(
            raw,
            Some("alice"),
            Some("desktop-99"),
            Some("C:\\Users\\Alice"),
            Some("C:\\Users\\Alice\\AppData\\Roaming"),
            Some("C:\\Users\\Alice\\AppData\\Local"),
        );

        assert!(!scrubbed.to_lowercase().contains("alice"));
        assert!(!scrubbed.to_lowercase().contains("bob"));
        assert!(!scrubbed.to_lowercase().contains("desktop-99"));
        assert!(scrubbed.contains("%LOCALAPPDATA%\\Temp"));
        assert!(scrubbed.contains("%APPDATA%\\Vespera"));
        assert!(scrubbed.contains("C:\\Users\\<redacted>\\notes.txt"));
        assert!(scrubbed.contains("%USERPROFILE%\\"));
        assert!(scrubbed.contains("<redacted>"));
    }

    #[test]
    fn build_diagnostic_report_omits_network_identifiers_and_paths() {
        let hw = HardwareProfile {
            os: OsInfo {
                version: "11".to_string(),
                edition_name: "Windows 11 Pro".to_string(),
                display_version: "24H2".to_string(),
                build_number: 26100,
                ubr: 3194,
                last_boot_time: "2027-01-01T00:00:00Z".to_string(),
            },
            form_factor: "Laptop".to_string(),
            has_battery: true,
            chassis_types: vec![10],
            cpu: CpuInfo {
                name: "Test CPU".to_string(),
                physical_cores: 8,
                logical_threads: 16,
                max_clock_mhz: 3200,
            },
            ram: RamInfo {
                total_gb: 15.8,
                rounded_gb: 16,
                tier: "16GB".to_string(),
            },
            gpus: vec![GpuInfo {
                name: "Secret GPU Model".to_string(),
                vendor: "NVIDIA".to_string(),
                vram_mb: 8192,
                vram_gb: 8.0,
                is_discrete: true,
                active: true,
                driver_version: "32.0.15.6636".to_string(),
                pnp_id: "PCI\\VEN_10DE&DEV_9999".to_string(),
            }],
            gpu_tgp_watts: Some(105),
            storage: StorageInfo {
                system_drive: "C:".to_string(),
                model: "SECRET-SERIAL-SSD-001".to_string(),
                media_type: "NVMe SSD".to_string(),
                bus_type: "NVMe".to_string(),
                size_gb: 953.0,
            },
            network: NetworkAdapterInfo {
                name: "Secret-WiFi".to_string(),
                description: "Secret Adapter Desc".to_string(),
                interface_guid: "{DEAD-BEEF-1234-5678}".to_string(),
                interface_index: 12,
                adapter_type: "Wi-Fi".to_string(),
                link_speed: "1.2 Gbps".to_string(),
                dns_servers: vec!["10.0.0.1".to_string()],
            },
            detected_at: "2027-01-01T00:00:00Z".to_string(),
        };

        let pending = PendingVerification {
            sequence_number: Some(42),
            sequence_numbers: vec![41, 42],
            snapshot_id: "snap-1".to_string(),
            created_at: "2027-01-01T00:00:00Z".to_string(),
            created_boot_time: "2027-01-01T00:00:00Z".to_string(),
            simulated: false,
        };

        let report = build_diagnostic_report(
            "0.1.2",
            false,
            true,
            true,
            Some(&hw),
            3,
            Some(&pending),
            &["[OK] Applied tweak".to_string()],
        );

        let scrubbed = scrub_diagnostic_text(
            &report,
            Some("AliceUser"),
            Some("MY-LAPTOP"),
            Some("C:\\Users\\AliceUser"),
            Some("C:\\Users\\AliceUser\\AppData\\Roaming"),
            Some("C:\\Users\\AliceUser\\AppData\\Local"),
        );

        assert!(scrubbed.contains("## Vespera Diagnostic Info"));
        assert!(scrubbed.contains("v0.1.2 (release)"));
        assert!(scrubbed.contains("elevated"));
        assert!(scrubbed.contains("Dry-Run:** enabled"));
        assert!(scrubbed.contains("NVIDIA (active)"));
        assert!(scrubbed.contains("Snapshots:** 3"));
        assert!(scrubbed.contains("Pending verification:** true (tracked restore points: 2)"));
        assert!(scrubbed.contains("[OK] Applied tweak"));

        assert!(!scrubbed.contains("{DEAD-BEEF-1234-5678}"));
        assert!(!scrubbed.contains("Secret-WiFi"));
        assert!(!scrubbed.contains("10.0.0.1"));
        assert!(!scrubbed.contains("SECRET-SERIAL-SSD-001"));
        assert!(!scrubbed.contains("PCI\\VEN_10DE&DEV_9999"));
        assert!(!scrubbed.contains("AliceUser"));
    }

    #[test]
    fn redact_users_paths_handles_any_drive_letter() {
        let raw = r"Log at D:\Users\Bob\file.txt and e:/users/carol/notes.log";
        let redacted = redact_users_paths(raw);
        assert_eq!(
            redacted,
            r"Log at D:\Users\<redacted>\file.txt and E:\Users\<redacted>/notes.log"
        );
    }
}
