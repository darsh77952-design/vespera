use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_BINARY};
use winreg::{RegKey, RegValue};

use crate::catalog::{
    evaluate_catalog, is_forbidden_registry_path, is_forbidden_service, is_valid_service_name,
    ProfileContext, QuestionnaireAnswers, TweakAction,
};
use crate::elevation::check_elevation;
use crate::process::run_hidden;
use crate::safety::{
    apply_powercfg_value, capture_powercfg_state, capture_registry_state, capture_service_state,
    capture_snapshot, create_restore_point, delete_snapshot, ensure_storage_dirs,
    get_last_boot_time, hex_to_bytes, logs_dir, read_action_diff_bridge, save_pending_verification,
    write_file_atomic, PendingVerification, Snapshot, SnapshotItem,
};

static LOG_COUNTER: AtomicU64 = AtomicU64::new(0);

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
    pub restore_point_warning: Option<String>,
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
                "REG_BINARY" => {
                    let bytes = hex_to_bytes(effective_val)?;
                    let rv = RegValue {
                        bytes,
                        vtype: REG_BINARY,
                    };
                    key.set_raw_value(name, &rv)
                        .map_err(|e| format!("Failed writing REG_BINARY: {e}"))?;
                }
                other => return Err(format!("Unsupported registry value type: {other}")),
            }
            Ok(format!("Wrote {value_type} = {effective_val}"))
        }
        TweakAction::Service { name, start_type } => {
            if !is_valid_service_name(name) {
                return Err(format!("Invalid service name '{name}'"));
            }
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
    let now = Utc::now();
    let stamp = now.format("%Y%m%d_%H%M%S").to_string();
    let seq = LOG_COUNTER.fetch_add(1, Ordering::Relaxed);
    let short_id = format!("{:06x}", (now.timestamp_subsec_micros() ^ seq as u32) & 0xFF_FFFF);
    let path = logs_dir()?.join(format!("apply_{stamp}_{short_id}.log"));

    let mut lines = vec![
        format!("Vespera Execution Log ({})", now.to_rfc3339()),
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
        format!(
            "Restore Point Warning: {}",
            report.restore_point_warning.as_deref().unwrap_or("none")
        ),
        String::new(),
    ];

    for entry in &report.entries {
        lines.push(format!(
            "[{}] {} | {} | {}",
            entry.status, entry.tweak_name, entry.target, entry.detail
        ));
    }

    write_file_atomic(&path, lines.join("\n").as_bytes())
        .map_err(|e| format!("Failed to write execution log: {e}"))?;
    Ok(path.to_string_lossy().to_string())
}

type PendingAction<'a> = (&'a str, &'a str, bool, &'a TweakAction, String, String, Option<String>);

struct LiveRunOutcome {
    snapshot: Option<Snapshot>,
    restore_point_seq: Option<u32>,
    restore_point_warning: Option<String>,
}

#[allow(clippy::too_many_arguments)]
fn run_live_actions_with<FC, FR, FS, FE>(
    selected_count: usize,
    pending_actions: Vec<PendingAction<'_>>,
    entries: &mut Vec<ApplyLogEntry>,
    applied_count: &mut usize,
    error_count: &mut usize,
    reboot_required: &mut bool,
    mut capture_fn: FC,
    mut restore_point_fn: FR,
    mut save_snapshot_fn: FS,
    mut exec_fn: FE,
) -> Result<LiveRunOutcome, String>
where
    FC: FnMut(&TweakAction) -> Result<SnapshotItem, String>,
    FR: FnMut(&str) -> Result<u32, String>,
    FS: FnMut(String, Option<u32>, Vec<SnapshotItem>) -> Result<Snapshot, String>,
    FE: FnMut(&TweakAction, Option<&str>) -> Result<String, String>,
{
    // Capture pre-change state for every pending action FIRST.
    // Never mutate an action whose pre-change state could not be captured!
    let mut capturable_actions = Vec::with_capacity(pending_actions.len());
    let mut snapshot_items = Vec::with_capacity(pending_actions.len());

    for item in pending_actions {
        let (id, name, _needs_reboot, action, target, _diff_text, _override_val) = &item;
        match capture_fn(action) {
            Ok(snap_item) => {
                snapshot_items.push(snap_item);
                capturable_actions.push(item);
            }
            Err(err) => {
                *error_count += 1;
                entries.push(ApplyLogEntry {
                    status: "ERROR".to_string(),
                    tweak_id: (*id).to_string(),
                    tweak_name: (*name).to_string(),
                    target: target.clone(),
                    detail: format!("Skipped (failed to capture pre-change snapshot): {err}"),
                });
            }
        }
    }

    if capturable_actions.is_empty() {
        return Ok(LiveRunOutcome {
            snapshot: None,
            restore_point_seq: None,
            restore_point_warning: None,
        });
    }

    let (restore_point_seq, restore_point_warning) = match restore_point_fn("Vespera Pre-Optimization") {
        Ok(seq) => (Some(seq), None),
        Err(err) => (None, Some(err)),
    };

    // Persist the pre-change snapshot BEFORE executing any mutation.
    let snapshot = save_snapshot_fn(
        format!("Pre-Apply ({selected_count} tweak(s))"),
        restore_point_seq,
        snapshot_items,
    )?;

    for (id, name, needs_reboot, action, target, diff_text, override_val) in capturable_actions {
        match exec_fn(action, override_val.as_deref()) {
            Ok(res) => {
                if needs_reboot {
                    *reboot_required = true;
                }
                *applied_count += 1;
                entries.push(ApplyLogEntry {
                    status: "OK".to_string(),
                    tweak_id: id.to_string(),
                    tweak_name: name.to_string(),
                    target,
                    detail: format!("{diff_text} ({res})"),
                });
            }
            Err(err) => {
                *error_count += 1;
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

    Ok(LiveRunOutcome {
        snapshot: Some(snapshot),
        restore_point_seq,
        restore_point_warning,
    })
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
            restore_point_warning: None,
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
    let mut pending_actions: Vec<PendingAction<'_>> = Vec::new();
    let mut power_cache: HashMap<String, Result<String, String>> = HashMap::new();

    for tweak in &selected {
        // Hard blocklist check before anything executes
        let blocked = tweak.actions.iter().find_map(|a| match a {
            TweakAction::Service { name, .. } if !is_valid_service_name(name) => {
                Some(format!("Invalid service name '{name}'"))
            }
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
            restore_point_warning: None,
            log_path: None,
            reboot_required,
            applied_count,
            skipped_count,
            error_count,
            entries,
        });
    }

    // Live Elevated Mode: capture JSON snapshot + create System Restore point BEFORE editing
    let LiveRunOutcome {
        mut snapshot,
        restore_point_seq,
        restore_point_warning,
    } = run_live_actions_with(
        selected.len(),
        pending_actions,
        &mut entries,
        &mut applied_count,
        &mut error_count,
        &mut reboot_required,
        capture_action_snapshot,
        create_restore_point,
        |label, rp_seq, items| capture_snapshot(label, false, false, rp_seq, items),
        execute_action,
    )?;

    if applied_count == 0 {
        if let Some(ref snap) = snapshot {
            let _ = delete_snapshot(&snap.id);
        }
        snapshot = None;
    }

    if let (Some(snap), Some(seq)) = (&snapshot, restore_point_seq) {
        if let Ok(boot_time) = get_last_boot_time() {
            let pending = PendingVerification {
                sequence_number: Some(seq),
                sequence_numbers: vec![seq],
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
        restore_point_warning,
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
        assert!(execute_action(
            &TweakAction::Service {
                name: "wscsvc".to_string(),
                start_type: "Disabled".to_string(),
            },
            None,
        )
        .is_err());
        assert!(execute_action(
            &TweakAction::Service {
                name: "  SENSE  ".to_string(),
                start_type: "Disabled".to_string(),
            },
            None,
        )
        .is_err());
        assert!(execute_action(
            &TweakAction::Registry {
                hive: "HKLM".to_string(),
                path: "SYSTEM/ControlSet001/Services/wuauserv".to_string(),
                name: "Start".to_string(),
                value_type: "REG_DWORD".to_string(),
                value: "4".to_string(),
                compare: None,
                bit_mask: None,
            },
            None,
        )
        .is_err());
        assert!(execute_action(
            &TweakAction::Service {
                name: "../WinDefend".to_string(),
                start_type: "Disabled".to_string(),
            },
            None,
        )
        .is_err());
    }

    #[test]
    fn partial_failure_preserves_pre_change_snapshot_and_reverts_cleanly() {
        let a1 = TweakAction::Registry {
            hive: "HKCU".to_string(),
            path: r"SOFTWARE\Vespera\Mock".to_string(),
            name: "Flag1".to_string(),
            value_type: "REG_DWORD".to_string(),
            value: "0".to_string(),
            compare: None,
            bit_mask: None,
        };
        let a2 = TweakAction::Registry {
            hive: "HKCU".to_string(),
            path: r"SOFTWARE\Vespera\Mock".to_string(),
            name: "Flag2".to_string(),
            value_type: "REG_DWORD".to_string(),
            value: "0".to_string(),
            compare: None,
            bit_mask: None,
        };
        let a3 = TweakAction::Registry {
            hive: "HKCU".to_string(),
            path: r"SOFTWARE\Vespera\Mock".to_string(),
            name: "Flag3New".to_string(),
            value_type: "REG_DWORD".to_string(),
            value: "1".to_string(),
            compare: None,
            bit_mask: None,
        };

        let pending = vec![
            ("t1", "Tweak 1", false, &a1, "Flag1".to_string(), "1 -> 0".to_string(), Some("0".to_string())),
            ("t2", "Tweak 2", true, &a2, "Flag2".to_string(), "1 -> 0".to_string(), Some("0".to_string())),
            ("t3", "Tweak 3", false, &a3, "Flag3New".to_string(), "absent -> 1".to_string(), Some("1".to_string())),
        ];

        let mut entries = Vec::new();
        let mut applied_count = 0usize;
        let mut error_count = 0usize;
        let mut reboot_required = false;
        let events: std::cell::RefCell<Vec<&'static str>> = std::cell::RefCell::new(Vec::new());
        let mut captured_idx = 0usize;
        let mut exec_idx = 0usize;

        let LiveRunOutcome {
            snapshot,
            restore_point_seq: rp_seq,
            restore_point_warning: rp_warn,
        } = run_live_actions_with(
            3,
            pending,
            &mut entries,
            &mut applied_count,
            &mut error_count,
            &mut reboot_required,
            |action| {
                captured_idx += 1;
                events.borrow_mut().push("capture");
                if let TweakAction::Registry { hive, path, name, .. } = action {
                    Ok(SnapshotItem::Registry {
                        hive: hive.clone(),
                        path: path.clone(),
                        name: name.clone(),
                        existed: captured_idx != 3,
                        value_type: if captured_idx != 3 { Some("REG_DWORD".to_string()) } else { None },
                        value_data: if captured_idx != 3 { Some("1".to_string()) } else { None },
                    })
                } else {
                    Err("unexpected".to_string())
                }
            },
            |_desc| {
                events.borrow_mut().push("restore_point");
                Ok(101)
            },
            |label, rp, items| {
                events.borrow_mut().push("save_snapshot");
                Ok(crate::safety::build_snapshot(label, false, true, rp, items))
            },
            |_action, _val| {
                exec_idx += 1;
                events.borrow_mut().push("exec");
                if exec_idx == 2 {
                    Err("Simulated mid-run write failure".to_string())
                } else {
                    Ok("OK".to_string())
                }
            },
        )
        .expect("partial failure must still return report with snapshot");

        // Snapshot MUST be persisted before any exec runs
        let events = events.into_inner();
        let save_pos = events.iter().position(|&e| e == "save_snapshot").unwrap();
        let first_exec_pos = events.iter().position(|&e| e == "exec").unwrap();
        assert!(save_pos < first_exec_pos, "snapshot must be saved before first mutation");

        assert_eq!(rp_seq, Some(101));
        assert!(rp_warn.is_none());
        assert_eq!(applied_count, 2);
        assert_eq!(error_count, 1);
        assert!(!reboot_required, "failed tweak must not flip reboot_required");
        let snap = snapshot.expect("snapshot must be saved even on partial failure");
        assert_eq!(snap.items.len(), 3);

        // 1-click revert accurately restores every item without crashing on untouched items
        let revert_entries = crate::safety::revert_items_with(&snap.items, false, |item| match item {
            SnapshotItem::Registry { existed: false, .. } => Ok("Already absent — OK".to_string()),
            SnapshotItem::Registry { existed: true, value_data: Some(v), .. } => {
                assert_eq!(v, "1");
                Ok("Restored to 1".to_string())
            }
            _ => Err("unexpected".to_string()),
        });
        assert_eq!(revert_entries.len(), 3);
        assert!(revert_entries.iter().all(|e| e.status == "OK"));
    }

    #[test]
    fn capture_failure_blocks_execution_of_uncaptured_action() {
        let a1 = TweakAction::Registry {
            hive: "HKCU".to_string(),
            path: r"SOFTWARE\Vespera\Mock".to_string(),
            name: "Unreadable".to_string(),
            value_type: "REG_DWORD".to_string(),
            value: "0".to_string(),
            compare: None,
            bit_mask: None,
        };
        let a2 = TweakAction::Registry {
            hive: "HKCU".to_string(),
            path: r"SOFTWARE\Vespera\Mock".to_string(),
            name: "Readable".to_string(),
            value_type: "REG_DWORD".to_string(),
            value: "0".to_string(),
            compare: None,
            bit_mask: None,
        };

        let pending = vec![
            ("t1", "Unreadable", false, &a1, "Unreadable".to_string(), "?".to_string(), Some("0".to_string())),
            ("t2", "Readable", false, &a2, "Readable".to_string(), "1 -> 0".to_string(), Some("0".to_string())),
        ];

        let mut entries = Vec::new();
        let mut applied_count = 0usize;
        let mut error_count = 0usize;
        let mut reboot_required = false;
        let mut executed_names = Vec::new();

        let LiveRunOutcome { snapshot, .. } = run_live_actions_with(
            2,
            pending,
            &mut entries,
            &mut applied_count,
            &mut error_count,
            &mut reboot_required,
            |action| match action {
                TweakAction::Registry { name, .. } if name == "Unreadable" => {
                    Err("Access denied".to_string())
                }
                TweakAction::Registry { hive, path, name, .. } => Ok(SnapshotItem::Registry {
                    hive: hive.clone(),
                    path: path.clone(),
                    name: name.clone(),
                    existed: true,
                    value_type: Some("REG_DWORD".to_string()),
                    value_data: Some("1".to_string()),
                }),
                _ => Err("unexpected".to_string()),
            },
            |_desc| Ok(102),
            |label, rp, items| Ok(crate::safety::build_snapshot(label, false, true, rp, items)),
            |action, _val| {
                if let TweakAction::Registry { name, .. } = action {
                    executed_names.push(name.clone());
                }
                Ok("OK".to_string())
            },
        )
        .unwrap();

        assert_eq!(executed_names, vec!["Readable"], "uncaptured action must NEVER execute");
        assert_eq!(applied_count, 1);
        assert_eq!(error_count, 1);
        assert_eq!(snapshot.unwrap().items.len(), 1);
    }

    #[test]
    fn ci_elevated_hkcu_roundtrip() {
        if std::env::var("VESPERA_CI_ELEVATED_TEST").as_deref() != Ok("1") {
            return;
        }

        const TEST_KEY: &str = r"Software\VesperaCITest";

        struct CleanupGuard {
            tmp_dir: std::path::PathBuf,
        }
        impl Drop for CleanupGuard {
            fn drop(&mut self) {
                let hkcu = RegKey::predef(HKEY_CURRENT_USER);
                let _ = hkcu.delete_subkey_all(TEST_KEY);
                let _ = std::fs::remove_dir_all(&self.tmp_dir);
            }
        }

        let tmp_dir = std::env::temp_dir().join(format!(
            "vespera-ci-elevated-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let _guard = CleanupGuard {
            tmp_dir: tmp_dir.clone(),
        };

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let _ = hkcu.delete_subkey_all(TEST_KEY);
        let (key, _) = hkcu
            .create_subkey(TEST_KEY)
            .expect("create HKCU\\Software\\VesperaCITest");
        key.set_value("ExistingDword", &42u32).unwrap();
        key.set_value("ExistingQword", &0x1_0000_0005u64).unwrap();
        key.set_raw_value(
            "ExistingBin",
            &RegValue {
                bytes: vec![0xDE, 0xAD, 0xBE, 0xEF],
                vtype: REG_BINARY,
            },
        )
        .unwrap();

        let actions = vec![
            TweakAction::Registry {
                hive: "HKCU".to_string(),
                path: TEST_KEY.to_string(),
                name: "ExistingDword".to_string(),
                value_type: "REG_DWORD".to_string(),
                value: "7".to_string(),
                compare: None,
                bit_mask: None,
            },
            TweakAction::Registry {
                hive: "HKCU".to_string(),
                path: TEST_KEY.to_string(),
                name: "ExistingQword".to_string(),
                value_type: "REG_QWORD".to_string(),
                value: "9".to_string(),
                compare: None,
                bit_mask: None,
            },
            TweakAction::Registry {
                hive: "HKCU".to_string(),
                path: TEST_KEY.to_string(),
                name: "ExistingBin".to_string(),
                value_type: "REG_BINARY".to_string(),
                value: "0102".to_string(),
                compare: None,
                bit_mask: None,
            },
            TweakAction::Registry {
                hive: "HKCU".to_string(),
                path: TEST_KEY.to_string(),
                name: "NewSz".to_string(),
                value_type: "REG_SZ".to_string(),
                value: "Vespera-CI".to_string(),
                compare: None,
                bit_mask: None,
            },
        ];

        // 1. Capture exact pre-change states
        let captured: Vec<SnapshotItem> = actions
            .iter()
            .map(|a| capture_action_snapshot(a).expect("capture pre-state"))
            .collect();

        // 2. Save atomic JSON snapshot BEFORE any mutation
        let snap = crate::safety::build_snapshot(
            "CI Elevated HKCU Round-Trip".to_string(),
            false,
            false,
            None,
            captured,
        );
        let snap_path = crate::safety::save_snapshot_in_dir(&tmp_dir, &snap)
            .expect("atomic save snapshot");

        // 3. Apply all mutations
        for action in &actions {
            execute_action(action, None).expect("apply action");
        }
        assert_eq!(key.get_value::<u32, _>("ExistingDword").unwrap(), 7);
        assert_eq!(key.get_value::<u64, _>("ExistingQword").unwrap(), 9);
        assert_eq!(
            key.get_raw_value("ExistingBin").unwrap().bytes,
            vec![0x01, 0x02]
        );
        assert_eq!(key.get_value::<String, _>("NewSz").unwrap(), "Vespera-CI");

        // 4. Reload snapshot from disk and 1-click revert every item
        let raw = std::fs::read_to_string(&snap_path).expect("read snapshot json");
        let reloaded: Snapshot = serde_json::from_str(&raw).expect("parse snapshot json");
        assert_eq!(reloaded.items.len(), 4);
        for item in &reloaded.items {
            crate::safety::apply_revert_item(item).expect("revert item");
        }

        // 5. Assert exact restored state and missing-before-apply deletion
        assert_eq!(key.get_value::<u32, _>("ExistingDword").unwrap(), 42);
        assert_eq!(
            key.get_value::<u64, _>("ExistingQword").unwrap(),
            0x1_0000_0005u64
        );
        assert_eq!(
            key.get_raw_value("ExistingBin").unwrap().bytes,
            vec![0xDE, 0xAD, 0xBE, 0xEF]
        );
        assert_eq!(
            key.get_value::<String, _>("NewSz")
                .expect_err("NewSz must be deleted on revert")
                .kind(),
            std::io::ErrorKind::NotFound
        );

        // 6. Clean up the test subkey explicitly and confirm absence
        drop(key);
        hkcu.delete_subkey_all(TEST_KEY)
            .expect("delete HKCU\\Software\\VesperaCITest");
        assert_eq!(
            hkcu.open_subkey(TEST_KEY)
                .expect_err("VesperaCITest key must not remain")
                .kind(),
            std::io::ErrorKind::NotFound
        );
    }
}
