import { invoke } from "@tauri-apps/api/core";
import type { ElevationStatus, HardwareProfile } from "../types/hardware";
import type {
  ApplyReport,
  EvaluatedTweak,
  ProfileContext,
  QuestionnaireAnswers,
} from "../types/catalog";
import type {
  RevertReport,
  Snapshot,
  SystemRestoreStatus,
  VerificationActionResult,
  VerificationState,
} from "../types/safety";
import type {
  ActiveAdapterDetail,
  CacheCleanReport,
  CacheTarget,
  DnsApplyResult,
  DnsBenchmarkRow,
  DriverInstallReport,
  DriverInventoryItem,
  DriverScanResult,
  DriverUpdateCheckResult,
  HealthToolResult,
  NicPropertyInfo,
  PendingDriverUpdate,
  ProfileImportResult,
  WingetUpgradeRow,
} from "../types/system";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function getElevationStatus(): Promise<ElevationStatus> {
  if (!isTauriRuntime()) {
    return { is_elevated: false, is_debug_build: true };
  }
  return invoke<ElevationStatus>("get_elevation_status");
}

export async function detectHardware(): Promise<HardwareProfile> {
  if (!isTauriRuntime()) {
    throw new Error(
      "Tauri backend is not attached. Run this app inside the Vespera desktop window (npm run tauri dev)."
    );
  }
  return invoke<HardwareProfile>("detect_hardware");
}

export async function listSnapshots(): Promise<Snapshot[]> {
  if (!isTauriRuntime()) return [];
  return invoke<Snapshot[]>("list_snapshots");
}

export async function deleteSnapshot(id: string): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>("delete_snapshot", { id });
}

export async function revertSnapshot(
  id: string,
  dryRun: boolean
): Promise<RevertReport> {
  if (!isTauriRuntime()) {
    throw new Error("Tauri backend is not attached.");
  }
  return invoke<RevertReport>("revert_snapshot", { id, dryRun });
}

export async function getVerificationState(): Promise<VerificationState> {
  if (!isTauriRuntime()) {
    return {
      pending: null,
      reboot_detected: false,
      current_boot_time: new Date().toISOString(),
    };
  }
  return invoke<VerificationState>("get_verification_state");
}

export async function confirmVerificationOk(): Promise<VerificationActionResult> {
  if (!isTauriRuntime()) {
    throw new Error("Tauri backend is not attached.");
  }
  return invoke<VerificationActionResult>("confirm_verification_ok");
}

export async function getSystemRestoreStatus(): Promise<SystemRestoreStatus> {
  if (!isTauriRuntime()) {
    return {
      protection_enabled: false,
      access_denied: true,
      restore_point_count: 0,
      latest_sequence: null,
      latest_description: null,
      status_note: "Desktop backend not attached.",
    };
  }
  return invoke<SystemRestoreStatus>("get_system_restore_status");
}

export async function simulateVerificationFlow(): Promise<
  [Snapshot, VerificationState]
> {
  if (!isTauriRuntime()) {
    throw new Error("Tauri backend is not attached.");
  }
  return invoke<[Snapshot, VerificationState]>("simulate_verification_flow");
}

export async function openVesperaFolder(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>("open_vespera_folder");
}

export async function launchSystemRestoreUi(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>("launch_system_restore_ui");
}

export async function openLogsFolder(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>("open_logs_folder");
}

export async function listActiveAdapters(): Promise<ActiveAdapterDetail[]> {
  return invoke<ActiveAdapterDetail[]>("list_active_adapters");
}

export async function getActiveAdapterDetail(): Promise<ActiveAdapterDetail> {
  return invoke<ActiveAdapterDetail>("get_active_adapter_detail");
}

export async function benchmarkDns(
  currentDns: string[]
): Promise<DnsBenchmarkRow[]> {
  return invoke<DnsBenchmarkRow[]>("benchmark_dns", { currentDns });
}

export async function applyDnsServers(
  interfaceAlias: string,
  servers: string[],
  resetDhcp: boolean,
  dryRun: boolean
): Promise<DnsApplyResult> {
  return invoke<DnsApplyResult>("apply_dns_servers", {
    interfaceAlias,
    servers,
    resetDhcp,
    dryRun,
  });
}

export async function listNicProperties(
  interfaceAlias: string
): Promise<NicPropertyInfo[]> {
  return invoke<NicPropertyInfo[]>("list_nic_properties", { interfaceAlias });
}

export async function setNicProperty(
  interfaceAlias: string,
  keyword: string,
  displayValue: string,
  dryRun: boolean
): Promise<DnsApplyResult> {
  return invoke<DnsApplyResult>("set_nic_property", {
    interfaceAlias,
    keyword,
    displayValue,
    dryRun,
  });
}

export async function flushDnsCache(dryRun: boolean): Promise<DnsApplyResult> {
  return invoke<DnsApplyResult>("flush_dns_cache", { dryRun });
}

export async function scanDrivers(): Promise<DriverScanResult> {
  return invoke<DriverScanResult>("scan_drivers");
}

export async function checkPendingDriverUpdates(): Promise<PendingDriverUpdate[]> {
  return invoke<PendingDriverUpdate[]>("check_pending_driver_updates");
}

export async function checkAndMatchDrivers(
  driversList: DriverInventoryItem[]
): Promise<DriverUpdateCheckResult> {
  return invoke<DriverUpdateCheckResult>("check_and_match_drivers", {
    driversList,
  });
}

export async function installDriverUpdates(
  updateIds: string[],
  dryRun: boolean
): Promise<DriverInstallReport> {
  return invoke<DriverInstallReport>("install_driver_updates", {
    updateIds,
    dryRun,
  });
}

export async function scanCaches(): Promise<CacheTarget[]> {
  return invoke<CacheTarget[]>("scan_caches");
}

export async function cleanCaches(
  targetIds: string[],
  dryRun: boolean
): Promise<CacheCleanReport> {
  return invoke<CacheCleanReport>("clean_caches", { targetIds, dryRun });
}

export async function runHealthTool(
  tool: string,
  osDriveIsSsd: boolean
): Promise<HealthToolResult> {
  return invoke<HealthToolResult>("run_health_tool", { tool, osDriveIsSsd });
}

export async function scanWingetUpgrades(): Promise<WingetUpgradeRow[]> {
  return invoke<WingetUpgradeRow[]>("scan_winget_upgrades");
}

export async function runWingetUpgrade(
  packageId: string | null
): Promise<string> {
  return invoke<string>("run_winget_upgrade", { packageId });
}

export async function exportProfileJson(
  osVersionOverride: string | null,
  formFactorOverride: string | null,
  gpuTgpWatts: number | null,
  answers: QuestionnaireAnswers,
  selectedTweakIds: string[]
): Promise<string> {
  return invoke<string>("export_profile_json", {
    osVersionOverride,
    formFactorOverride,
    gpuTgpWatts,
    answers,
    selectedTweakIds,
  });
}

export async function importProfileJson(
  rawJson: string,
  ctx: ProfileContext
): Promise<ProfileImportResult> {
  return invoke<ProfileImportResult>("import_profile_json", { rawJson, ctx });
}

export async function getVesperaDataPath(): Promise<string> {
  if (!isTauriRuntime()) return "%APPDATA%\\Vespera";
  return invoke<string>("get_vespera_data_path");
}

export async function evaluateCatalog(
  ctx: ProfileContext,
  answers: QuestionnaireAnswers
): Promise<EvaluatedTweak[]> {
  if (!isTauriRuntime()) return [];
  return invoke<EvaluatedTweak[]>("evaluate_catalog", { ctx, answers });
}

export async function executeTweaks(
  tweakIds: string[],
  ctx: ProfileContext,
  answers: QuestionnaireAnswers,
  dryRun: boolean
): Promise<ApplyReport> {
  if (!isTauriRuntime()) {
    throw new Error("Tauri backend is not attached.");
  }
  return invoke<ApplyReport>("execute_tweaks", {
    tweakIds,
    ctx,
    answers,
    dryRun,
  });
}
