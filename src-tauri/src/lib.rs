pub mod apply;
pub mod catalog;
pub mod diagnostics;
pub mod drivers;
pub mod elevation;
pub mod hardware;
pub mod maintenance;
pub mod network;
pub mod process;
pub mod profiles;
pub mod safety;
pub mod updates;

use std::sync::Mutex;
use tauri::State;

use apply::ApplyReport;
use catalog::{EvaluatedTweak, ProfileContext, QuestionnaireAnswers};
use drivers::{
    DriverInstallReport, DriverInventoryItem, DriverScanResult, DriverUpdateCheckResult,
    PendingDriverUpdate,
};
use elevation::ElevationStatus;
use hardware::HardwareProfile;
use maintenance::{CacheCleanReport, CacheTarget, HealthToolResult, WingetUpgradeRow};
use network::{ActiveAdapterDetail, DnsApplyResult, DnsBenchmarkRow, NicPropertyInfo};
use profiles::ProfileImportResult;
use safety::{
    RevertReport, Snapshot, SystemRestoreStatus, VerificationActionResult, VerificationState,
};
use updates::UpdateCheckResult;

pub struct AppState {
    pub hardware_cache: Mutex<Option<HardwareProfile>>,
}

#[tauri::command]
fn get_elevation_status() -> ElevationStatus {
    elevation::check_elevation()
}

#[tauri::command]
async fn detect_hardware(state: State<'_, AppState>) -> Result<HardwareProfile, String> {
    let profile = tokio::task::spawn_blocking(hardware::detect_hardware)
        .await
        .map_err(|e| format!("Hardware detection task panicked: {e}"))??;

    if let Ok(mut cache) = state.hardware_cache.lock() {
        *cache = Some(profile.clone());
    }

    Ok(profile)
}

#[tauri::command]
fn get_cached_hardware(state: State<'_, AppState>) -> Option<HardwareProfile> {
    state.hardware_cache.lock().ok().and_then(|c| c.clone())
}

#[tauri::command]
async fn evaluate_catalog(
    ctx: ProfileContext,
    answers: QuestionnaireAnswers,
) -> Result<Vec<EvaluatedTweak>, String> {
    tokio::task::spawn_blocking(move || catalog::evaluate_catalog(&ctx, &answers))
        .await
        .map_err(|e| format!("Catalog evaluation panicked: {e}"))?
}

#[tauri::command]
async fn execute_tweaks(
    tweak_ids: Vec<String>,
    ctx: ProfileContext,
    answers: QuestionnaireAnswers,
    dry_run: bool,
) -> Result<ApplyReport, String> {
    tokio::task::spawn_blocking(move || apply::execute_tweaks(tweak_ids, &ctx, &answers, dry_run))
        .await
        .map_err(|e| format!("Apply task panicked: {e}"))?
}

#[tauri::command]
fn list_snapshots() -> Result<Vec<Snapshot>, String> {
    safety::list_snapshots()
}

#[tauri::command]
fn delete_snapshot(id: String) -> Result<(), String> {
    safety::delete_snapshot(&id)
}

#[tauri::command]
async fn revert_snapshot(id: String, dry_run: bool) -> Result<RevertReport, String> {
    tokio::task::spawn_blocking(move || safety::revert_snapshot(&id, dry_run))
        .await
        .map_err(|e| format!("Revert task panicked: {e}"))?
}

#[tauri::command]
async fn get_verification_state() -> Result<VerificationState, String> {
    tokio::task::spawn_blocking(safety::get_verification_state)
        .await
        .map_err(|e| format!("Verification state task panicked: {e}"))?
}

#[tauri::command]
async fn confirm_verification_ok() -> Result<VerificationActionResult, String> {
    tokio::task::spawn_blocking(safety::confirm_verification_ok)
        .await
        .map_err(|e| format!("Verification confirmation task panicked: {e}"))?
}

#[tauri::command]
async fn get_system_restore_status() -> Result<SystemRestoreStatus, String> {
    tokio::task::spawn_blocking(safety::get_system_restore_status)
        .await
        .map_err(|e| format!("System Restore status task panicked: {e}"))
}

#[tauri::command]
async fn simulate_verification_flow() -> Result<(Snapshot, VerificationState), String> {
    tokio::task::spawn_blocking(safety::simulate_verification_flow)
        .await
        .map_err(|e| format!("Simulation task panicked: {e}"))?
}

#[tauri::command]
fn open_vespera_folder() -> Result<(), String> {
    safety::open_vespera_folder()
}

#[tauri::command]
fn open_logs_folder() -> Result<(), String> {
    safety::open_logs_folder()
}

#[tauri::command]
fn launch_system_restore_ui() -> Result<(), String> {
    safety::launch_system_restore_ui()
}

#[tauri::command]
fn get_vespera_data_path() -> Result<String, String> {
    safety::ensure_storage_dirs().map(|p| p.to_string_lossy().to_string())
}

// --- Network & DNS ---
#[tauri::command]
async fn list_active_adapters() -> Result<Vec<ActiveAdapterDetail>, String> {
    tokio::task::spawn_blocking(network::list_active_adapters)
        .await
        .map_err(|e| format!("Adapter list query panicked: {e}"))?
}

#[tauri::command]
async fn get_active_adapter_detail() -> Result<ActiveAdapterDetail, String> {
    tokio::task::spawn_blocking(network::get_active_adapter_detail)
        .await
        .map_err(|e| format!("Adapter query panicked: {e}"))?
}

#[tauri::command]
async fn benchmark_dns(current_dns: Vec<String>) -> Result<Vec<DnsBenchmarkRow>, String> {
    network::benchmark_dns(current_dns).await
}

#[tauri::command]
async fn apply_dns_servers(
    interface_alias: String,
    servers: Vec<String>,
    reset_dhcp: bool,
    dry_run: bool,
) -> Result<DnsApplyResult, String> {
    tokio::task::spawn_blocking(move || {
        network::apply_dns_servers(&interface_alias, servers, reset_dhcp, dry_run)
    })
    .await
    .map_err(|e| format!("DNS apply task panicked: {e}"))?
}

#[tauri::command]
async fn list_nic_properties(interface_alias: String) -> Result<Vec<NicPropertyInfo>, String> {
    tokio::task::spawn_blocking(move || network::list_nic_properties(&interface_alias))
        .await
        .map_err(|e| format!("NIC property scan panicked: {e}"))?
}

#[tauri::command]
async fn set_nic_property(
    interface_alias: String,
    keyword: String,
    display_value: String,
    dry_run: bool,
) -> Result<DnsApplyResult, String> {
    tokio::task::spawn_blocking(move || {
        network::set_nic_property(&interface_alias, &keyword, &display_value, dry_run)
    })
    .await
    .map_err(|e| format!("NIC property update panicked: {e}"))?
}

#[tauri::command]
async fn flush_dns_cache(dry_run: bool) -> Result<DnsApplyResult, String> {
    tokio::task::spawn_blocking(move || network::flush_dns_cache(dry_run))
        .await
        .map_err(|e| format!("Flush DNS panicked: {e}"))?
}

// --- Drivers ---
#[tauri::command]
async fn scan_drivers() -> Result<DriverScanResult, String> {
    tokio::task::spawn_blocking(drivers::scan_drivers)
        .await
        .map_err(|e| format!("Driver scan panicked: {e}"))?
}

#[tauri::command]
async fn check_pending_driver_updates() -> Result<Vec<PendingDriverUpdate>, String> {
    tokio::task::spawn_blocking(drivers::check_pending_driver_updates)
        .await
        .map_err(|e| format!("WU driver check panicked: {e}"))?
}

#[tauri::command]
async fn check_and_match_drivers(
    drivers_list: Vec<DriverInventoryItem>,
) -> Result<DriverUpdateCheckResult, String> {
    tokio::task::spawn_blocking(move || drivers::check_and_match_drivers(drivers_list))
        .await
        .map_err(|e| format!("Driver update match panicked: {e}"))?
}

#[tauri::command]
async fn install_driver_updates(
    update_ids: Vec<String>,
    dry_run: bool,
) -> Result<DriverInstallReport, String> {
    tokio::task::spawn_blocking(move || drivers::install_driver_updates(update_ids, dry_run))
        .await
        .map_err(|e| format!("Driver install task panicked: {e}"))?
}

// --- Maintenance ---
#[tauri::command]
async fn scan_caches() -> Result<Vec<CacheTarget>, String> {
    tokio::task::spawn_blocking(maintenance::scan_caches)
        .await
        .map_err(|e| format!("Cache scan panicked: {e}"))
}

#[tauri::command]
async fn clean_caches(target_ids: Vec<String>, dry_run: bool) -> Result<CacheCleanReport, String> {
    tokio::task::spawn_blocking(move || maintenance::clean_caches(target_ids, dry_run))
        .await
        .map_err(|e| format!("Cache clean panicked: {e}"))
}

#[tauri::command]
async fn run_health_tool(
    tool: String,
    os_drive_is_ssd: bool,
    dry_run: bool,
) -> Result<HealthToolResult, String> {
    tokio::task::spawn_blocking(move || {
        maintenance::run_health_tool(&tool, os_drive_is_ssd, dry_run)
    })
    .await
    .map_err(|e| format!("Health tool panicked: {e}"))?
}

#[tauri::command]
async fn scan_winget_upgrades() -> Result<Vec<WingetUpgradeRow>, String> {
    tokio::task::spawn_blocking(maintenance::scan_winget_upgrades)
        .await
        .map_err(|e| format!("Winget scan panicked: {e}"))?
}

#[tauri::command]
async fn run_winget_upgrade(
    package_id: Option<String>,
    dry_run: bool,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || maintenance::run_winget_upgrade(package_id, dry_run))
        .await
        .map_err(|e| format!("Winget upgrade panicked: {e}"))?
}

// --- Profiles ---
#[tauri::command]
fn export_profile_json(
    os_version_override: Option<String>,
    form_factor_override: Option<String>,
    gpu_tgp_watts: Option<u32>,
    answers: QuestionnaireAnswers,
    selected_tweak_ids: Vec<String>,
) -> Result<String, String> {
    profiles::export_profile_json(
        os_version_override,
        form_factor_override,
        gpu_tgp_watts,
        answers,
        selected_tweak_ids,
    )
}

#[tauri::command]
async fn import_profile_json(
    raw_json: String,
    ctx: ProfileContext,
) -> Result<ProfileImportResult, String> {
    tokio::task::spawn_blocking(move || profiles::validate_and_import_profile(&raw_json, &ctx))
        .await
        .map_err(|e| format!("Profile import panicked: {e}"))?
}

// --- Updates & Diagnostics ---
#[tauri::command]
async fn check_for_updates() -> Result<UpdateCheckResult, String> {
    tokio::task::spawn_blocking(updates::check_for_updates)
        .await
        .map_err(|e| format!("Update check panicked: {e}"))?
}

#[tauri::command]
async fn collect_diagnostic_info(
    dry_run: bool,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let cached_hw = state.hardware_cache.lock().ok().and_then(|c| c.clone());
    tokio::task::spawn_blocking(move || {
        diagnostics::collect_diagnostic_info(dry_run, cached_hw.as_ref())
    })
    .await
    .map_err(|e| format!("Diagnostic collection panicked: {e}"))?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = safety::ensure_storage_dirs();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(AppState {
            hardware_cache: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            get_elevation_status,
            detect_hardware,
            get_cached_hardware,
            evaluate_catalog,
            execute_tweaks,
            list_snapshots,
            delete_snapshot,
            revert_snapshot,
            get_verification_state,
            confirm_verification_ok,
            get_system_restore_status,
            simulate_verification_flow,
            open_vespera_folder,
            open_logs_folder,
            launch_system_restore_ui,
            get_vespera_data_path,
            list_active_adapters,
            get_active_adapter_detail,
            benchmark_dns,
            apply_dns_servers,
            list_nic_properties,
            set_nic_property,
            flush_dns_cache,
            scan_drivers,
            check_pending_driver_updates,
            check_and_match_drivers,
            install_driver_updates,
            scan_caches,
            clean_caches,
            run_health_tool,
            scan_winget_upgrades,
            run_winget_upgrade,
            export_profile_json,
            import_profile_json,
            check_for_updates,
            collect_diagnostic_info,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Vespera");
}
