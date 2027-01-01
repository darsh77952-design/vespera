use std::collections::HashSet;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::catalog::{evaluate_catalog, load_catalog_ref, ProfileContext, QuestionnaireAnswers};

pub const PROFILE_SCHEMA_VERSION: u32 = 1;

/// Machine-independent shareable Vespera profile (zero hardware IDs, zero NIC GUIDs).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VesperaProfile {
    pub schema_version: u32,
    pub exported_at: String,
    #[serde(default)]
    pub os_version_override: Option<String>,
    #[serde(default)]
    pub form_factor_override: Option<String>,
    #[serde(default)]
    pub gpu_tgp_watts: Option<u32>,
    pub answers: QuestionnaireAnswers,
    pub selected_tweak_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileImportResult {
    pub profile: VesperaProfile,
    pub accepted_ids: Vec<String>,
    pub dropped_protected: Vec<String>,
    pub dropped_unknown: Vec<String>,
}

pub fn export_profile_json(
    os_version_override: Option<String>,
    form_factor_override: Option<String>,
    gpu_tgp_watts: Option<u32>,
    answers: QuestionnaireAnswers,
    selected_tweak_ids: Vec<String>,
) -> Result<String, String> {
    let profile = VesperaProfile {
        schema_version: PROFILE_SCHEMA_VERSION,
        exported_at: Utc::now().to_rfc3339(),
        os_version_override,
        form_factor_override,
        gpu_tgp_watts: gpu_tgp_watts.filter(|w| *w >= 15 && *w <= 600),
        answers,
        selected_tweak_ids,
    };

    serde_json::to_string_pretty(&profile)
        .map_err(|e| format!("Failed to serialize profile JSON: {e}"))
}

/// Strictly validates schema & re-evaluates against the CURRENT host hardware/OS
/// so importing a desktop profile onto a laptop never unlocks protected tweaks.
pub fn validate_and_import_profile(
    raw_json: &str,
    ctx: &ProfileContext,
) -> Result<ProfileImportResult, String> {
    let clean_json = raw_json.strip_prefix('\u{feff}').unwrap_or(raw_json);
    let mut parsed: VesperaProfile = serde_json::from_str(clean_json)
        .map_err(|e| format!("Invalid profile JSON format: {e}"))?;

    if parsed.schema_version != PROFILE_SCHEMA_VERSION {
        return Err(format!(
            "Unsupported profile schema_version {} (expected {PROFILE_SCHEMA_VERSION}).",
            parsed.schema_version
        ));
    }

    parsed.gpu_tgp_watts = parsed.gpu_tgp_watts.filter(|w| *w >= 15 && *w <= 600);

    let catalog = load_catalog_ref()?;
    let known_ids: HashSet<&str> = catalog.iter().map(|t| t.id.as_str()).collect();
    let evaluated = evaluate_catalog(ctx, &parsed.answers)?;

    let mut seen = HashSet::new();
    let mut accepted_ids = Vec::new();
    let mut dropped_protected = Vec::new();
    let mut dropped_unknown = Vec::new();

    for id in &parsed.selected_tweak_ids {
        if !seen.insert(id.clone()) {
            continue;
        }
        if !known_ids.contains(id.as_str()) {
            dropped_unknown.push(id.clone());
            continue;
        }
        if let Some(eval) = evaluated.iter().find(|t| &t.id == id) {
            if eval.status == "protected" || eval.status == "incompatible" {
                dropped_protected.push(id.clone());
            } else {
                accepted_ids.push(id.clone());
            }
        }
    }

    Ok(ProfileImportResult {
        profile: parsed,
        accepted_ids,
        dropped_protected,
        dropped_unknown,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::{
        CpuInfo, GpuInfo, HardwareProfile, NetworkAdapterInfo, OsInfo, RamInfo, StorageInfo,
    };

    fn laptop_ctx() -> ProfileContext {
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
                    name: "CPU".to_string(),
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
                    name: "Intel UHD".to_string(),
                    vendor: "Intel".to_string(),
                    vram_mb: 2048,
                    vram_gb: 2.0,
                    is_discrete: false,
                    active: true,
                    driver_version: "32.0".to_string(),
                    pnp_id: r"PCI\VEN_8086&DEV_A78B".to_string(),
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
    fn profile_roundtrip_and_host_reevaluation_drops_incompatible_and_unknown() {
        let answers = QuestionnaireAnswers {
            uses_printer: true,
            battery_life_priority: true,
            ..Default::default()
        };
        let json = export_profile_json(
            Some("11".into()),
            Some("Desktop".into()),
            None,
            answers,
            vec![
                "advertising_id_off".into(),
                "svc_print_spooler_disable".into(),
                "power_plan_high_perf".into(),
                "hags_enable".into(),
                "fake_nonexistent_tweak".into(),
            ],
        )
        .expect("export should succeed");

        let imported = validate_and_import_profile(&json, &laptop_ctx())
            .expect("import should succeed");

        assert_eq!(imported.accepted_ids, vec!["advertising_id_off"]);
        assert!(imported.dropped_protected.contains(&"svc_print_spooler_disable".to_string()));
        assert!(imported.dropped_protected.contains(&"power_plan_high_perf".to_string()));
        assert!(imported.dropped_protected.contains(&"hags_enable".to_string()));
        assert_eq!(imported.dropped_unknown, vec!["fake_nonexistent_tweak"]);
    }

    #[test]
    fn import_strips_bom_dedups_ids_and_filters_out_of_range_tgp() {
        let with_bom = "\u{feff}{\"schema_version\":1,\"exported_at\":\"2026\",\"gpu_tgp_watts\":9999,\"answers\":{\"primary_use\":\"Everyday\",\"uses_printer\":true,\"uses_xbox\":false,\"uses_bluetooth\":true,\"uses_store_apps\":true,\"uses_onedrive\":false,\"uses_phone_link\":false,\"uses_virtualization\":false,\"battery_life_priority\":true},\"selected_tweak_ids\":[\"advertising_id_off\",\"advertising_id_off\"]}";
        let imported = validate_and_import_profile(with_bom, &laptop_ctx())
            .expect("BOM-prefixed JSON should import cleanly");
        assert_eq!(imported.accepted_ids, vec!["advertising_id_off"]);
        assert!(imported.profile.gpu_tgp_watts.is_none());
    }

    #[test]
    fn invalid_profile_schema_is_rejected() {
        assert!(validate_and_import_profile("not json", &laptop_ctx()).is_err());
        let bad_ver = r#"{"schema_version":99,"exported_at":"2026","answers":{"primary_use":"Everyday","uses_printer":true,"uses_xbox":false,"uses_bluetooth":true,"uses_store_apps":true,"uses_onedrive":false,"uses_phone_link":false,"uses_virtualization":false,"battery_life_priority":true},"selected_tweak_ids":[]}"#;
        assert!(validate_and_import_profile(bad_ver, &laptop_ctx()).is_err());
    }
}
