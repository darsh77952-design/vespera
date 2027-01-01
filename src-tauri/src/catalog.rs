use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

use crate::hardware::HardwareProfile;
use crate::safety::{capture_powercfg_state, capture_registry_state, capture_service_state, SnapshotItem};

const CATALOG_JSON: &str = include_str!("../data/tweaks_catalog.json");

/// Hardcoded safety blocklist — Vespera refuses to disable or tamper with these services.
pub const FORBIDDEN_SERVICES: &[&str] = &[
    "rpcss",
    "rpceptmapper",
    "dcomlaunch",
    "lsm",
    "samss",
    "profsvc",
    "power",
    "cryptsvc",
    "winmgmt",
    "dhcp",
    "dnscache",
    "nlasvc",
    "netprofm",
    "nsi",
    "wlansvc",
    "eventlog",
    "bfe",
    "mpssvc",
    "windefend",
    "wdnissvc",
    "wdnisdrv",
    "wdfilter",
    "wdboot",
    "mdcoresvc",
    "sense",
    "securityhealthservice",
    "wscsvc",
    "trustedinstaller",
    "wuauserv",
    "usosvc",
    "bits",
    "audiosrv",
    "audioendpointbuilder",
];

fn normalize_registry_path(path: &str) -> String {
    let slash_norm = path.trim().replace('/', "\\");
    let mut collapsed = String::with_capacity(slash_norm.len());
    let mut prev_sep = false;
    for ch in slash_norm.chars() {
        if ch == '\\' {
            if !prev_sep {
                collapsed.push('\\');
            }
            prev_sep = true;
        } else {
            collapsed.push(ch);
            prev_sep = false;
        }
    }
    collapsed.trim_matches('\\').to_lowercase()
}

pub(crate) fn is_valid_service_name(service_name: &str) -> bool {
    let s = service_name.trim();
    !s.is_empty()
        && s.len() <= 256
        && s != "."
        && s != ".."
        && !s.starts_with('-')
        && !s.starts_with('/')
        && !s.contains('\\')
        && !s.contains('/')
        && !s.contains('\0')
        && !s.contains('\r')
        && !s.contains('\n')
        && !s.contains("..")
}

pub fn is_forbidden_service(service_name: &str) -> bool {
    let norm = normalize_registry_path(service_name);
    if norm.is_empty() {
        return false;
    }
    let last_segment = norm.rsplit('\\').next().unwrap_or(norm.as_str());
    FORBIDDEN_SERVICES
        .iter()
        .any(|s| *s == norm || *s == last_segment)
}

pub fn is_forbidden_registry_path(path: &str) -> bool {
    let norm = normalize_registry_path(path);
    if norm.is_empty() {
        return false;
    }
    if norm.contains("windows defender")
        || norm.contains("windowsdefender")
        || norm.contains("microsoft defender")
        || norm.contains("security center")
        || norm.contains("securitycenter")
        || norm.contains("securityhealth")
        || norm.contains("windowsupdate")
        || norm.contains("windows update")
    {
        return true;
    }

    let segments: Vec<&str> = norm.split('\\').collect();
    for pair in segments.windows(2) {
        if pair[0] == "services" && FORBIDDEN_SERVICES.contains(&pair[1]) {
            return true;
        }
    }
    false
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TweakAction {
    Registry {
        hive: String,
        path: String,
        name: String,
        value_type: String,
        value: String,
        #[serde(default)]
        compare: Option<String>,
        #[serde(default)]
        bit_mask: Option<u32>,
    },
    Service {
        name: String,
        start_type: String,
    },
    PowerCfg {
        setting: String,
        value: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TweakConditions {
    #[serde(default)]
    pub ram_tiers: Vec<String>,
    #[serde(default)]
    pub storage_media: Vec<String>,
    #[serde(default)]
    pub requires_dgpu: bool,
    #[serde(default)]
    pub battery_warning_on_laptop: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TweakDefinition {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub technical_summary: String,
    /// "Safe" | "Moderate" | "Advanced"
    pub risk: String,
    pub reboot_required: bool,
    /// "win10" | "win11" | "both"
    pub os_support: String,
    #[serde(default)]
    pub conditions: TweakConditions,
    #[serde(default)]
    pub questionnaire_deps: Vec<String>,
    #[serde(default)]
    pub presets: Vec<String>,
    pub actions: Vec<TweakAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestionnaireAnswers {
    /// "Gaming" | "Work / Study" | "Everyday" | "Heavy multitasking / Dev"
    pub primary_use: String,
    pub uses_printer: bool,
    pub uses_xbox: bool,
    pub uses_bluetooth: bool,
    pub uses_store_apps: bool,
    pub uses_onedrive: bool,
    pub uses_phone_link: bool,
    pub uses_virtualization: bool,
    pub battery_life_priority: bool,
}

impl Default for QuestionnaireAnswers {
    fn default() -> Self {
        Self {
            primary_use: "Everyday".to_string(),
            uses_printer: true,
            uses_xbox: false,
            uses_bluetooth: true,
            uses_store_apps: true,
            uses_onedrive: false,
            uses_phone_link: false,
            uses_virtualization: false,
            battery_life_priority: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileContext {
    pub os_version: String,
    pub form_factor: String,
    pub gpu_tgp_watts: Option<u32>,
    pub hardware: HardwareProfile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionDiffPreview {
    pub target: String,
    pub current_value: String,
    pub planned_value: String,
    pub already_applied: bool,
    #[serde(default)]
    pub skip_reason: Option<String>,
    #[serde(default)]
    pub resolved_write_value: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvaluatedTweak {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub technical_summary: String,
    pub risk: String,
    pub reboot_required: bool,
    pub os_support: String,
    /// "recommended" | "available" | "protected" | "incompatible"
    pub status: String,
    pub reason: String,
    pub presets: Vec<String>,
    pub already_applied: bool,
    pub actions: Vec<TweakAction>,
    pub action_diffs: Vec<ActionDiffPreview>,
}

static CATALOG_CACHE: OnceLock<Result<Vec<TweakDefinition>, String>> = OnceLock::new();

pub fn load_catalog_ref() -> Result<&'static [TweakDefinition], String> {
    CATALOG_CACHE
        .get_or_init(|| {
            serde_json::from_str(CATALOG_JSON)
                .map_err(|e| format!("Failed to parse bundled tweaks_catalog.json: {e}"))
        })
        .as_deref()
        .map_err(Clone::clone)
}

pub fn load_catalog() -> Result<Vec<TweakDefinition>, String> {
    load_catalog_ref().map(|c| c.to_vec())
}

/// Computes SvcHostSplitThresholdInKB dynamically from detected physical RAM.
/// Uses usable/installed rounded GB * 1024 * 1024 KB (minimum 4 GB).
pub fn compute_ram_kb(hardware: &HardwareProfile) -> u64 {
    let gb = (hardware.ram.rounded_gb as u64).max(4);
    gb * 1024 * 1024
}

pub fn resolve_tokens(raw: &str, hardware: &HardwareProfile) -> String {
    raw.replace("{{RAM_KB}}", &compute_ram_kb(hardware).to_string())
}

fn questionnaire_dep_triggered(dep: &str, answers: &QuestionnaireAnswers) -> Option<&'static str> {
    match dep {
        "uses_printer" if answers.uses_printer => {
            Some("Protected because you indicated you use a printer.")
        }
        "uses_xbox" if answers.uses_xbox => {
            Some("Protected because you use Xbox / Game Pass.")
        }
        "uses_bluetooth" if answers.uses_bluetooth => {
            Some("Protected because you use Bluetooth devices.")
        }
        "uses_store_apps" if answers.uses_store_apps => {
            Some("Protected because you use Microsoft Store apps.")
        }
        "uses_onedrive" if answers.uses_onedrive => {
            Some("Protected because you use OneDrive.")
        }
        "uses_phone_link" if answers.uses_phone_link => {
            Some("Protected because you use Phone Link.")
        }
        "uses_virtualization" if answers.uses_virtualization => {
            Some("Protected because you use Hyper-V / WSL2 / virtualization.")
        }
        "battery_life_priority" if answers.battery_life_priority => {
            Some("Protected to preserve laptop battery life.")
        }
        _ => None,
    }
}

pub fn evaluate_tweak_status(
    tweak: &TweakDefinition,
    ctx: &ProfileContext,
    answers: &QuestionnaireAnswers,
) -> (String, String) {
    // 1. OS compatibility check
    match tweak.os_support.to_ascii_lowercase().as_str() {
        "win11" if ctx.os_version != "11" => {
            return (
                "incompatible".to_string(),
                "Requires Windows 11 (current target is Windows 10).".to_string(),
            );
        }
        "win10" if ctx.os_version != "10" => {
            return (
                "incompatible".to_string(),
                "Windows 10 only (not needed on Windows 11).".to_string(),
            );
        }
        _ => {}
    }

    // 2. dGPU check (counts inactive Eco-mode dGPUs too!)
    let has_dgpu = ctx.hardware.gpus.iter().any(|g| g.is_discrete);
    if tweak.conditions.requires_dgpu && !has_dgpu {
        return (
            "incompatible".to_string(),
            "Requires a dedicated GPU (integrated graphics only detected).".to_string(),
        );
    }

    // 3. Storage media condition (SysMain / NTFS last access)
    if !tweak.conditions.storage_media.is_empty() {
        let is_ssd = ctx
            .hardware
            .storage
            .media_type
            .to_lowercase()
            .contains("ssd");
        let is_hdd = ctx
            .hardware
            .storage
            .media_type
            .to_lowercase()
            .contains("hdd");
        let wants_ssd = tweak
            .conditions
            .storage_media
            .iter()
            .any(|m| m.eq_ignore_ascii_case("SSD"));
        if wants_ssd && is_hdd {
            return (
                "protected".to_string(),
                "Protected on HDD systems because prefetching helps mechanical drive speed."
                    .to_string(),
            );
        }
        if wants_ssd && !is_ssd {
            return (
                "available".to_string(),
                "Storage media type could not be confirmed as SSD; optional.".to_string(),
            );
        }
    }

    // 4. Questionnaire protection dependencies
    for dep in &tweak.questionnaire_deps {
        // battery_life_priority only applies when form factor is Laptop
        if dep == "battery_life_priority" && ctx.form_factor != "Laptop" {
            continue;
        }
        if let Some(reason) = questionnaire_dep_triggered(dep, answers) {
            return ("protected".to_string(), reason.to_string());
        }
    }

    // 5. Low-TGP laptop warning for power/graphics tweaks
    let in_range_tgp = ctx.gpu_tgp_watts.filter(|w| *w >= 15 && *w <= 600);
    if ctx.form_factor == "Laptop"
        && tweak.conditions.battery_warning_on_laptop
        && matches!(in_range_tgp, Some(w) if w < 60)
    {
        return (
            "available".to_string(),
            format!(
                "Low-TGP laptop ({} W): optional with battery and thermal drain trade-off.",
                in_range_tgp.unwrap()
            ),
        );
    }

    // 6. RAM tier recommendation filtering
    if !tweak.conditions.ram_tiers.is_empty() {
        let tier_match = tweak
            .conditions
            .ram_tiers
            .iter()
            .any(|t| t == &ctx.hardware.ram.tier);
        if !tier_match {
            return (
                "available".to_string(),
                format!(
                    "Designed mainly for {} RAM; optional on your {} tier.",
                    tweak.conditions.ram_tiers.join("/"),
                    ctx.hardware.ram.tier
                ),
            );
        }
    }

    // 7. Compute recommended vs available
    let is_laptop_battery_warn =
        ctx.form_factor == "Laptop" && tweak.conditions.battery_warning_on_laptop;

    if is_laptop_battery_warn {
        return (
            "available".to_string(),
            "Optional on laptops — increases idle power draw and battery drain.".to_string(),
        );
    }

    if tweak.id == "svchost_split_threshold"
        && (ctx.hardware.ram.tier == "<=8GB" || ctx.hardware.ram.tier == "16GB")
    {
        return (
            "recommended".to_string(),
            format!(
                "Will match SvcHost threshold dynamically to {} GB ({} KB).",
                ctx.hardware.ram.rounded_gb,
                compute_ram_kb(&ctx.hardware)
            ),
        );
    }

    if tweak.id == "hags_enable" && has_dgpu {
        let inactive_note = if ctx
            .hardware
            .gpus
            .iter()
            .any(|g| g.is_discrete && !g.active)
        {
            " (applies once dGPU wakes from Eco mode)"
        } else {
            ""
        };
        if answers.primary_use == "Gaming" {
            return (
                "recommended".to_string(),
                format!("Recommended for dedicated GPU gaming workloads{inactive_note}."),
            );
        }
        return (
            "available".to_string(),
            format!("Optional dedicated GPU scheduling feature{inactive_note}."),
        );
    }

    if tweak.risk == "Safe"
        && (tweak.presets.iter().any(|p| p == "Minimal Safe" || p == "Balanced"))
    {
        return ("recommended".to_string(), String::new());
    }

    if answers.primary_use == "Gaming"
        && tweak.presets.iter().any(|p| p == "Gaming Performance")
        && tweak.risk != "Advanced"
    {
        return (
            "recommended".to_string(),
            "Recommended for your Gaming profile.".to_string(),
        );
    }

    if ctx.hardware.ram.tier == "<=8GB"
        && (tweak.id == "trim_window_animations" || tweak.id == "transparency_effects_off")
    {
        return (
            "recommended".to_string(),
            "Recommended for 8 GB RAM systems to reduce compositor overhead.".to_string(),
        );
    }

    (
        "available".to_string(),
        String::new(),
    )
}

/// Pure, testable comparison logic preventing regressions on already-tuned systems.
pub fn evaluate_registry_comparison(
    current_type: &str,
    current_raw: &str,
    target_type: &str,
    target_raw: &str,
    compare: Option<&str>,
    bit_mask: Option<u32>,
) -> (bool, String, Option<String>, Option<String>) {
    // Returns (already_applied, planned_display, skip_reason, resolved_write_value)
    let type_matches = current_type.eq_ignore_ascii_case(target_type);
    match compare {
        Some("lte") if type_matches => {
            if let (Ok(cur), Ok(tgt)) = (current_raw.trim().parse::<u64>(), target_raw.trim().parse::<u64>()) {
                if cur <= tgt {
                    return (
                        true,
                        format!("{target_type} = {target_raw}"),
                        Some(format!("Already faster/lower (Current: {cur} <= Target: {tgt})")),
                        None,
                    );
                }
            }
        }
        Some("gte") if type_matches => {
            if let (Ok(cur), Ok(tgt)) = (current_raw.trim().parse::<u64>(), target_raw.trim().parse::<u64>()) {
                if cur >= tgt {
                    return (
                        true,
                        format!("{target_type} = {target_raw}"),
                        Some(format!("Already grouped/higher (Current: {cur} >= Target: {tgt})")),
                        None,
                    );
                }
            }
        }
        Some("bit_clear") if type_matches => {
            if let Some(mask) = bit_mask.filter(|m| *m != 0) {
                if let Ok(cur) = current_raw.trim().parse::<u32>() {
                    if (cur & mask) == 0 {
                        return (
                            true,
                            format!("{target_type} (clear bit mask {mask})"),
                            Some(format!("Already clear (Current: {cur}, mask {mask} bit is 0)")),
                            None,
                        );
                    }
                    let updated = cur & !mask;
                    return (
                        false,
                        format!("{target_type} = {updated} (cleared mask {mask}, preserving other bits)"),
                        None,
                        Some(updated.to_string()),
                    );
                }
            }
        }
        _ => {}
    }

    let same = type_matches && current_raw == target_raw;
    (
        same,
        format!("{target_type} = {target_raw}"),
        if same {
            Some(format!("Already applied (Current: {current_type} = {current_raw})"))
        } else {
            None
        },
        Some(target_raw.to_string()),
    )
}

/// Pure, testable service comparison — never downgrades Disabled back to Manual.
pub fn evaluate_service_comparison(current: &str, target: &str) -> (bool, Option<String>) {
    if current.eq_ignore_ascii_case(target) {
        return (true, Some(format!("Already applied (Current: {current})")));
    }
    if target.eq_ignore_ascii_case("Manual") && current.eq_ignore_ascii_case("Disabled") {
        return (
            true,
            Some("Already stricter (Current: Disabled — will not revert to Manual)".to_string()),
        );
    }
    (false, None)
}

pub fn read_action_diff(
    action: &TweakAction,
    hardware: &HardwareProfile,
    power_cache: &mut HashMap<String, Result<String, String>>,
) -> ActionDiffPreview {
    match action {
        TweakAction::Registry {
            hive,
            path,
            name,
            value_type,
            value,
            compare,
            bit_mask,
        } => {
            let resolved = resolve_tokens(value, hardware);
            let display_name = if name.is_empty() {
                "(Default)".to_string()
            } else {
                name.clone()
            };
            let target = format!(r"{hive}\{path} -> {display_name}");
            match capture_registry_state(hive, path, name) {
                Ok(SnapshotItem::Registry {
                    existed: false, ..
                }) => ActionDiffPreview {
                    target,
                    current_value: "Not set (absent)".to_string(),
                    planned_value: format!("{value_type} = {resolved}"),
                    already_applied: false,
                    skip_reason: None,
                    resolved_write_value: Some(resolved),
                },
                Ok(SnapshotItem::Registry {
                    existed: true,
                    value_type: Some(cur_t),
                    value_data: Some(cur_v),
                    ..
                }) => {
                    let (already_applied, planned_value, skip_reason, resolved_write_value) =
                        evaluate_registry_comparison(
                            &cur_t,
                            &cur_v,
                            value_type,
                            &resolved,
                            compare.as_deref(),
                            *bit_mask,
                        );
                    ActionDiffPreview {
                        target,
                        current_value: format!("{cur_t} = {cur_v}"),
                        planned_value,
                        already_applied,
                        skip_reason,
                        resolved_write_value,
                    }
                }
                Ok(_) => ActionDiffPreview {
                    target,
                    current_value: "Unknown".to_string(),
                    planned_value: format!("{value_type} = {resolved}"),
                    already_applied: false,
                    skip_reason: None,
                    resolved_write_value: Some(resolved),
                },
                Err(e) => ActionDiffPreview {
                    target,
                    current_value: format!("Unreadable ({e})"),
                    planned_value: format!("{value_type} = {resolved}"),
                    already_applied: false,
                    skip_reason: None,
                    resolved_write_value: Some(resolved),
                },
            }
        }
        TweakAction::Service { name, start_type } => {
            let target = format!("Service {name}");
            match capture_service_state(name) {
                Ok(SnapshotItem::Service {
                    original_start_type,
                    ..
                }) => {
                    let (same, skip_reason) =
                        evaluate_service_comparison(&original_start_type, start_type);
                    ActionDiffPreview {
                        target,
                        current_value: original_start_type,
                        planned_value: start_type.clone(),
                        already_applied: same,
                        skip_reason,
                        resolved_write_value: Some(start_type.clone()),
                    }
                }
                _ => ActionDiffPreview {
                    target,
                    current_value: "Not installed".to_string(),
                    planned_value: start_type.clone(),
                    already_applied: true,
                    skip_reason: Some("Service not installed on this edition".to_string()),
                    resolved_write_value: None,
                },
            }
        }
        TweakAction::PowerCfg { setting, value } => {
            let target = format!("PowerCfg -> {setting}");
            let cached = power_cache
                .entry(setting.clone())
                .or_insert_with(|| match capture_powercfg_state(setting) {
                    Ok(SnapshotItem::PowerCfg { original_value, .. }) => Ok(original_value),
                    Err(e) => Err(e),
                    _ => Err("Unknown".to_string()),
                });
            match cached {
                Ok(cur) => {
                    let same = cur.eq_ignore_ascii_case(value);
                    ActionDiffPreview {
                        target,
                        current_value: cur.clone(),
                        planned_value: value.clone(),
                        already_applied: same,
                        skip_reason: if same {
                            Some(format!("Already applied (Current: {cur})"))
                        } else {
                            None
                        },
                        resolved_write_value: Some(value.clone()),
                    }
                }
                Err(e) => ActionDiffPreview {
                    target,
                    current_value: format!("Unavailable ({e})"),
                    planned_value: value.clone(),
                    already_applied: false,
                    skip_reason: None,
                    resolved_write_value: Some(value.clone()),
                },
            }
        }
    }
}

pub fn evaluate_catalog(
    ctx: &ProfileContext,
    answers: &QuestionnaireAnswers,
) -> Result<Vec<EvaluatedTweak>, String> {
    let catalog = load_catalog_ref()?;
    let mut power_cache: HashMap<String, Result<String, String>> = HashMap::new();
    let mut out = Vec::with_capacity(catalog.len());

    for tweak in catalog {
        let (status, reason) = evaluate_tweak_status(tweak, ctx, answers);
        let resolved_actions: Vec<TweakAction> = tweak
            .actions
            .iter()
            .map(|a| match a {
                TweakAction::Registry {
                    hive,
                    path,
                    name,
                    value_type,
                    value,
                    compare,
                    bit_mask,
                } => TweakAction::Registry {
                    hive: hive.clone(),
                    path: path.clone(),
                    name: name.clone(),
                    value_type: value_type.clone(),
                    value: resolve_tokens(value, &ctx.hardware),
                    compare: compare.clone(),
                    bit_mask: *bit_mask,
                },
                other => other.clone(),
            })
            .collect();

        let action_diffs: Vec<ActionDiffPreview> = resolved_actions
            .iter()
            .map(|a| read_action_diff(a, &ctx.hardware, &mut power_cache))
            .collect();

        let already_applied =
            !action_diffs.is_empty() && action_diffs.iter().all(|d| d.already_applied);

        let tech_summary = resolve_tokens(&tweak.technical_summary, &ctx.hardware);

        out.push(EvaluatedTweak {
            id: tweak.id.clone(),
            name: tweak.name.clone(),
            category: tweak.category.clone(),
            description: tweak.description.clone(),
            technical_summary: tech_summary,
            risk: tweak.risk.clone(),
            reboot_required: tweak.reboot_required,
            os_support: tweak.os_support.clone(),
            status,
            reason,
            presets: tweak.presets.clone(),
            already_applied,
            actions: resolved_actions,
            action_diffs,
        });
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::{CpuInfo, GpuInfo, NetworkAdapterInfo, OsInfo, RamInfo, StorageInfo};

    fn sample_hardware(rounded_gb: u32, tier: &str, media: &str, has_dgpu: bool) -> HardwareProfile {
        let mut gpus = vec![GpuInfo {
            name: "Intel(R) UHD Graphics".to_string(),
            vendor: "Intel".to_string(),
            vram_mb: 2048,
            vram_gb: 2.0,
            is_discrete: false,
            active: true,
            driver_version: "32.0".to_string(),
            pnp_id: r"PCI\VEN_8086&DEV_A78B".to_string(),
        }];
        if has_dgpu {
            gpus.insert(
                0,
                GpuInfo {
                    name: "NVIDIA GeForce RTX 4050 Laptop GPU".to_string(),
                    vendor: "NVIDIA".to_string(),
                    vram_mb: 6141,
                    vram_gb: 6.0,
                    is_discrete: true,
                    active: false,
                    driver_version: "32.0".to_string(),
                    pnp_id: r"PCI\VEN_10DE&DEV_28E1".to_string(),
                },
            );
        }
        HardwareProfile {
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
                name: "Test CPU".to_string(),
                physical_cores: 8,
                logical_threads: 16,
                max_clock_mhz: 2600,
            },
            ram: RamInfo {
                total_gb: rounded_gb as f64,
                rounded_gb,
                tier: tier.to_string(),
            },
            gpus,
            gpu_tgp_watts: None,
            storage: StorageInfo {
                system_drive: "C:\\".to_string(),
                model: "Test Disk".to_string(),
                media_type: media.to_string(),
                bus_type: "NVMe".to_string(),
                size_gb: 512.0,
            },
            network: NetworkAdapterInfo {
                name: "Wi-Fi".to_string(),
                description: "Test Wi-Fi".to_string(),
                interface_guid: "{0}".to_string(),
                interface_index: 1,
                adapter_type: "Wi-Fi".to_string(),
                link_speed: "650 Mbps".to_string(),
                dns_servers: vec![],
            },
            detected_at: "2026-12-22T10:00:00Z".to_string(),
        }
    }

    #[test]
    fn catalog_loads_cleanly_with_35_to_45_tweaks_and_zero_forbidden_targets() {
        let catalog = load_catalog().expect("catalog JSON must parse cleanly");
        assert!(
            (35..=45).contains(&catalog.len()),
            "expected 35-45 tweaks, got {}",
            catalog.len()
        );

        let mut ids = std::collections::HashSet::new();
        for tweak in &catalog {
            assert!(ids.insert(&tweak.id), "duplicate tweak id: {}", tweak.id);
            assert!(
                matches!(tweak.risk.as_str(), "Safe" | "Moderate" | "Advanced"),
                "invalid risk level for {}: {}",
                tweak.id,
                tweak.risk
            );
            assert!(
                matches!(tweak.os_support.as_str(), "win10" | "win11" | "both"),
                "invalid os_support for {}: {}",
                tweak.id,
                tweak.os_support
            );
            assert!(!tweak.actions.is_empty(), "empty actions for {}", tweak.id);

            for action in &tweak.actions {
                match action {
                    TweakAction::Service { name, .. } => {
                        assert!(
                            !is_forbidden_service(name),
                            "FORBIDDEN service '{name}' in tweak '{}'",
                            tweak.id
                        );
                    }
                    TweakAction::Registry { path, .. } => {
                        assert!(
                            !is_forbidden_registry_path(path),
                            "FORBIDDEN registry path '{path}' in tweak '{}'",
                            tweak.id
                        );
                    }
                    TweakAction::PowerCfg { .. } => {}
                }
            }
        }
    }

    #[test]
    fn dynamic_ram_kb_resolves_from_host_ram_not_hardcoded_8gb() {
        let hw16 = sample_hardware(16, "16GB", "NVMe SSD", true);
        let hw32 = sample_hardware(32, ">=32GB", "NVMe SSD", true);
        assert_eq!(compute_ram_kb(&hw16), 16 * 1024 * 1024);
        assert_eq!(compute_ram_kb(&hw32), 32 * 1024 * 1024);
        assert_eq!(
            resolve_tokens("{{RAM_KB}}", &hw16),
            (16 * 1024 * 1024).to_string()
        );
    }

    #[test]
    fn no_regression_rules_prevent_downgrading_tuned_systems() {
        // 1. Disabled service must not revert to Manual
        let (skip_svc, reason_svc) = evaluate_service_comparison("Disabled", "Manual");
        assert!(skip_svc);
        assert!(reason_svc.unwrap_or_default().contains("Already stricter"));
        assert!(!evaluate_service_comparison("Automatic", "Manual").0);

        // 2. MenuShowDelay 0 <= 100 skipped
        let (skip_menu, reason_menu, _) = {
            let (s, _, r, _) = evaluate_registry_comparison("REG_SZ", "0", "REG_SZ", "100", Some("lte"), None);
            (s, r, ())
        };
        assert!(skip_menu);
        assert!(reason_menu.unwrap_or_default().contains("0 <= Target: 100"));
        assert!(!evaluate_registry_comparison("REG_SZ", "400", "REG_SZ", "100", Some("lte"), None).0);

        // 3. SystemResponsiveness 0 <= 10 skipped
        assert!(evaluate_registry_comparison("REG_DWORD", "0", "REG_DWORD", "10", Some("lte"), None).0);
        assert!(!evaluate_registry_comparison("REG_DWORD", "20", "REG_DWORD", "10", Some("lte"), None).0);

        // 4. StickyKeys bit 4 clear preserves unrelated user bits
        let (skip_clear, _, _, _) =
            evaluate_registry_comparison("REG_SZ", "386", "REG_SZ", "506", Some("bit_clear"), Some(4));
        assert!(skip_clear, "386 already has bit 4 clear");
        let (skip_active, _, _, write_val) =
            evaluate_registry_comparison("REG_SZ", "390", "REG_SZ", "506", Some("bit_clear"), Some(4));
        assert!(!skip_active, "390 has bit 4 set");
        assert_eq!(write_val.as_deref(), Some("386"), "must only clear bit 4 and keep user bits");

        // 5. SvcHostSplitThresholdInKB >= RAM_KB skipped
        let ram16 = (16 * 1024 * 1024).to_string();
        assert!(
            evaluate_registry_comparison("REG_DWORD", "67108864", "REG_DWORD", &ram16, Some("gte"), None).0
        );
        assert!(
            !evaluate_registry_comparison("REG_DWORD", "3670016", "REG_DWORD", &ram16, Some("gte"), None).0
        );
    }

    #[test]
    fn branching_protects_printer_and_hdd_and_handles_inactive_dgpu() {
        let catalog = load_catalog().unwrap();
        let spooler = catalog.iter().find(|t| t.id == "svc_print_spooler_disable").unwrap();
        let sysmain = catalog.iter().find(|t| t.id == "svc_sysmain_ssd").unwrap();
        let hags = catalog.iter().find(|t| t.id == "hags_enable").unwrap();
        let copilot = catalog.iter().find(|t| t.id == "win11_copilot_off").unwrap();

        let answers = QuestionnaireAnswers {
            uses_printer: true,
            primary_use: "Gaming".to_string(),
            ..Default::default()
        };

        let ctx_win11_dgpu_hdd = ProfileContext {
            os_version: "11".to_string(),
            form_factor: "Laptop".to_string(),
            gpu_tgp_watts: None,
            hardware: sample_hardware(16, "16GB", "HDD", true),
        };
        assert_eq!(evaluate_tweak_status(spooler, &ctx_win11_dgpu_hdd, &answers).0, "protected");
        assert_eq!(evaluate_tweak_status(sysmain, &ctx_win11_dgpu_hdd, &answers).0, "protected");
        // Inactive Eco-mode dGPU still counts as dGPU!
        assert_eq!(evaluate_tweak_status(hags, &ctx_win11_dgpu_hdd, &answers).0, "recommended");

        let ctx_win10_igpu = ProfileContext {
            os_version: "10".to_string(),
            form_factor: "Laptop".to_string(),
            gpu_tgp_watts: None,
            hardware: sample_hardware(16, "16GB", "NVMe SSD", false),
        };
        assert_eq!(evaluate_tweak_status(copilot, &ctx_win10_igpu, &answers).0, "incompatible");
        assert_eq!(evaluate_tweak_status(hags, &ctx_win10_igpu, &answers).0, "incompatible");
    }

    #[test]
    fn audit_all_43_tweaks_schema_os_laptop_and_guardrails() {
        let catalog = load_catalog().expect("catalog JSON must parse cleanly");
        assert_eq!(catalog.len(), 43, "expected exactly 43 tweaks in catalog");

        let valid_presets = ["Minimal Safe", "Balanced", "Gaming Performance"];
        let valid_deps = [
            "uses_printer",
            "uses_xbox",
            "uses_bluetooth",
            "uses_store_apps",
            "uses_onedrive",
            "uses_phone_link",
            "uses_virtualization",
            "battery_life_priority",
        ];
        let valid_power_settings = [
            "active_scheme",
            "usb_selective_suspend_ac",
            "pcie_aspm_ac",
        ];
        let hw = sample_hardware(16, "16GB", "NVMe SSD", true);

        for tweak in &catalog {
            assert!(!tweak.name.trim().is_empty(), "empty name for {}", tweak.id);
            assert!(!tweak.category.trim().is_empty(), "empty category for {}", tweak.id);
            assert!(!tweak.description.trim().is_empty(), "empty description for {}", tweak.id);
            assert!(
                !tweak.technical_summary.trim().is_empty(),
                "empty technical_summary for {}",
                tweak.id
            );
            for preset in &tweak.presets {
                assert!(
                    valid_presets.contains(&preset.as_str()),
                    "unknown preset '{preset}' in {}",
                    tweak.id
                );
            }
            for dep in &tweak.questionnaire_deps {
                assert!(
                    valid_deps.contains(&dep.as_str()),
                    "unknown questionnaire dep '{dep}' in {}",
                    tweak.id
                );
            }
            // All Power & Latency tweaks must carry laptop battery protection
            if tweak.category == "Power & Latency" {
                assert!(
                    tweak.conditions.battery_warning_on_laptop,
                    "Power tweak '{}' must set battery_warning_on_laptop",
                    tweak.id
                );
                assert!(
                    tweak.questionnaire_deps.iter().any(|d| d == "battery_life_priority"),
                    "Power tweak '{}' must depend on battery_life_priority",
                    tweak.id
                );
            }
            // All win11_* tweaks must be gated to win11
            if tweak.id.starts_with("win11_") {
                assert_eq!(
                    tweak.os_support, "win11",
                    "Win11 tweak '{}' must have os_support=win11",
                    tweak.id
                );
            }

            for action in &tweak.actions {
                match action {
                    TweakAction::Registry {
                        hive,
                        path,
                        value_type,
                        value,
                        compare,
                        bit_mask,
                        ..
                    } => {
                        assert!(
                            matches!(hive.as_str(), "HKLM" | "HKCU"),
                            "unexpected hive '{hive}' in {}",
                            tweak.id
                        );
                        assert!(!path.trim().is_empty(), "empty registry path in {}", tweak.id);
                        assert!(
                            !is_forbidden_registry_path(path),
                            "forbidden registry path '{path}' in {}",
                            tweak.id
                        );
                        let resolved = resolve_tokens(value, &hw);
                        match value_type.as_str() {
                            "REG_DWORD" => {
                                assert!(
                                    resolved.parse::<u32>().is_ok(),
                                    "invalid REG_DWORD '{resolved}' in {}",
                                    tweak.id
                                );
                            }
                            "REG_QWORD" => {
                                assert!(
                                    resolved.parse::<u64>().is_ok(),
                                    "invalid REG_QWORD '{resolved}' in {}",
                                    tweak.id
                                );
                            }
                            "REG_SZ" => {}
                            other => panic!("unexpected value_type '{other}' in {}", tweak.id),
                        }
                        if let Some(cmp) = compare.as_deref() {
                            assert!(
                                matches!(cmp, "lte" | "gte" | "bit_clear"),
                                "unknown compare '{cmp}' in {}",
                                tweak.id
                            );
                            if cmp == "bit_clear" {
                                assert!(
                                    matches!(bit_mask, Some(m) if *m != 0),
                                    "bit_clear without non-zero bit_mask in {}",
                                    tweak.id
                                );
                            }
                        }
                    }
                    TweakAction::Service { name, start_type } => {
                        assert!(
                            is_valid_service_name(name),
                            "invalid service name '{name}' in {}",
                            tweak.id
                        );
                        assert!(
                            !is_forbidden_service(name),
                            "forbidden service '{name}' in {}",
                            tweak.id
                        );
                        assert!(
                            matches!(
                                start_type.as_str(),
                                "Automatic" | "AutomaticDelayedStart" | "Manual" | "Disabled"
                            ),
                            "invalid start_type '{start_type}' in {}",
                            tweak.id
                        );
                    }
                    TweakAction::PowerCfg { setting, .. } => {
                        assert!(
                            valid_power_settings.contains(&setting.as_str()),
                            "unknown powercfg setting '{setting}' in {}",
                            tweak.id
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn guardrails_block_casing_slash_and_alternate_path_bypasses() {
        for svc in [
            "WinDefend",
            "windefend",
            "  WINDEFEND  ",
            "WdNisSvc",
            "WDNISDRV",
            "WdFilter",
            "WdBoot",
            "MDCoreSvc",
            "Sense",
            "SENSE",
            "wuauserv",
            "WuAuServ",
            "wscsvc",
            "WSCSVC",
            "SecurityHealthService",
            "AudioSrv",
            "AudioEndpointBuilder",
            "WlanSvc",
            r"SYSTEM\CurrentControlSet\Services\WinDefend",
            "SYSTEM/CurrentControlSet/Services/wuauserv",
            r"SYSTEM\\ControlSet001\\Services\\Sense",
        ] {
            assert!(is_forbidden_service(svc), "service '{svc}' must be blocked");
        }

        for path in [
            r"SOFTWARE\Policies\Microsoft\Windows Defender",
            "software/policies/microsoft/windows defender/spynet",
            r"SOFTWARE\Policies\Microsoft\WindowsDefender",
            r"SOFTWARE\Microsoft\Security Center\Svc",
            r"SOFTWARE\Microsoft\SecurityCenter",
            r"SOFTWARE\Microsoft\SecurityHealth",
            r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU",
            r"SYSTEM\CurrentControlSet\Services\WinDefend",
            "SYSTEM/CurrentControlSet/Services/WdNisSvc/Parameters",
            r"SYSTEM\\ControlSet001\\Services\\Sense",
            r"SYSTEM\ControlSet002\Services\wuauserv",
            r"SYSTEM\CurrentControlSet\Services\wscsvc",
            r"SYSTEM\CurrentControlSet\Services\WlanSvc",
            r"SYSTEM\CurrentControlSet\Services\AudioSrv",
            r"SYSTEM\CurrentControlSet\Services\AudioEndpointBuilder",
            r"SYSTEM\CurrentControlSet\Services\SecurityHealthService",
        ] {
            assert!(is_forbidden_registry_path(path), "registry path '{path}' must be blocked");
        }

        // Legitimate paths/services must still be allowed
        assert!(!is_forbidden_service("DiagTrack"));
        assert!(!is_forbidden_service("Spooler"));
        assert!(!is_forbidden_service("SysMain"));
        assert!(!is_forbidden_registry_path(
            r"SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization"
        ));
        assert!(!is_forbidden_registry_path(
            r"SOFTWARE\Policies\Microsoft\Windows\DataCollection"
        ));
    }

    #[test]
    fn hags_eco_dgpu_and_svchost_notes_visible_under_gaming_profile() {
        let catalog = load_catalog().unwrap();
        let hags = catalog.iter().find(|t| t.id == "hags_enable").unwrap();
        let svchost = catalog.iter().find(|t| t.id == "svchost_split_threshold").unwrap();
        let answers = QuestionnaireAnswers {
            primary_use: "Gaming".to_string(),
            ..Default::default()
        };
        let ctx = ProfileContext {
            os_version: "11".to_string(),
            form_factor: "Laptop".to_string(),
            gpu_tgp_watts: None,
            hardware: sample_hardware(16, "16GB", "NVMe SSD", true),
        };
        let (hags_status, hags_reason) = evaluate_tweak_status(hags, &ctx, &answers);
        assert_eq!(hags_status, "recommended");
        assert!(
            hags_reason.contains("Eco mode"),
            "expected Eco mode note, got: {hags_reason}"
        );
        let (svc_status, svc_reason) = evaluate_tweak_status(svchost, &ctx, &answers);
        assert_eq!(svc_status, "recommended");
        assert!(
            svc_reason.contains("16 GB"),
            "expected dynamic RAM KB note, got: {svc_reason}"
        );
    }

    #[test]
    fn registry_comparison_type_mismatch_and_zero_bitmask_edge_cases() {
        // Wrong type must NOT be treated as already applied by lte/gte/bit_clear
        assert!(
            !evaluate_registry_comparison("REG_SZ", "0", "REG_DWORD", "10", Some("lte"), None).0
        );
        assert!(
            !evaluate_registry_comparison("REG_SZ", "99999999", "REG_DWORD", "16777216", Some("gte"), None).0
        );
        assert!(
            !evaluate_registry_comparison("REG_DWORD", "506", "REG_SZ", "506", Some("bit_clear"), Some(4)).0
        );
        // bit_mask == 0 or None must NOT blindly skip when values differ
        assert!(
            !evaluate_registry_comparison("REG_SZ", "510", "REG_SZ", "506", Some("bit_clear"), Some(0)).0
        );
        assert!(
            !evaluate_registry_comparison("REG_SZ", "510", "REG_SZ", "506", Some("bit_clear"), None).0
        );
    }

    #[test]
    fn laptop_battery_protection_gates_all_power_tweaks() {
        let catalog = load_catalog().unwrap();
        let power_tweaks: Vec<_> = catalog
            .iter()
            .filter(|t| t.category == "Power & Latency")
            .collect();
        assert_eq!(power_tweaks.len(), 3);

        let laptop_ctx = ProfileContext {
            os_version: "11".to_string(),
            form_factor: "Laptop".to_string(),
            gpu_tgp_watts: Some(45),
            hardware: sample_hardware(16, "16GB", "NVMe SSD", true),
        };
        let battery_on = QuestionnaireAnswers {
            battery_life_priority: true,
            primary_use: "Gaming".to_string(),
            ..Default::default()
        };
        let battery_off = QuestionnaireAnswers {
            battery_life_priority: false,
            primary_use: "Gaming".to_string(),
            ..Default::default()
        };

        for t in power_tweaks {
            assert_eq!(
                evaluate_tweak_status(t, &laptop_ctx, &battery_on).0,
                "protected",
                "{} must be protected when battery_life_priority=true on laptop",
                t.id
            );
            let (st, reason) = evaluate_tweak_status(t, &laptop_ctx, &battery_off);
            assert_eq!(st, "available", "{} must stay available (not auto-recommended) on low-TGP laptop", t.id);
            assert!(reason.contains("45 W"), "expected low-TGP warning for {}, got: {reason}", t.id);
        }
    }

    #[test]
    fn mmcss_games_priority_gte_prevents_downgrade() {
        let catalog = load_catalog().unwrap();
        let mmcss = catalog.iter().find(|t| t.id == "mmcss_games_priority").unwrap();
        for action in &mmcss.actions {
            if let TweakAction::Registry { name, compare, .. } = action {
                if name == "GPU Priority" || name == "Priority" {
                    assert_eq!(
                        compare.as_deref(),
                        Some("gte"),
                        "{name} must use gte to avoid downgrading higher user priorities"
                    );
                }
            }
        }
        assert!(evaluate_registry_comparison("REG_DWORD", "8", "REG_DWORD", "6", Some("gte"), None).0);
        assert!(!evaluate_registry_comparison("REG_DWORD", "2", "REG_DWORD", "6", Some("gte"), None).0);
    }
}
