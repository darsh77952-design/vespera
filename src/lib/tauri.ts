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
  UpdateCheckResult,
  VesperaProfile,
  WingetUpgradeRow,
} from "../types/system";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function isDevMock(): boolean {
  return import.meta.env.DEV && !isTauriRuntime();
}

// ---------------------------------------------------------------------------
// Dev-only mock IPC state (strictly gated behind import.meta.env.DEV && !Tauri)
// Dead-code eliminated in production builds; never used in real Tauri runtime.
// ---------------------------------------------------------------------------

function createDevMockState() {
  const now = new Date().toISOString();
  const earlier = new Date(Date.now() - 3 * 60 * 60 * 1000).toISOString();
  const driverSnapTime = new Date(Date.now() - 45 * 60 * 1000).toISOString();

  const hardware: HardwareProfile = {
    os: {
      version: "11",
      edition_name: "Windows 11 Home",
      display_version: "24H2",
      build_number: 26100,
      ubr: 3194,
      last_boot_time: now,
    },
    form_factor: "Laptop",
    has_battery: true,
    chassis_types: [10],
    cpu: {
      name: "Intel(R) Core(TM) i7-13700HX",
      physical_cores: 16,
      logical_threads: 24,
      max_clock_mhz: 2100,
    },
    ram: {
      total_gb: 15.7,
      rounded_gb: 16,
      tier: "16GB",
    },
    gpus: [
      {
        name: "NVIDIA GeForce RTX 4060 Laptop GPU",
        vendor: "NVIDIA",
        vram_mb: 8188,
        vram_gb: 8.0,
        is_discrete: true,
        active: true,
        driver_version: "32.0.15.6636",
        pnp_id: "PCI\\VEN_10DE&DEV_28E0",
      },
      {
        name: "Intel(R) UHD Graphics",
        vendor: "Intel",
        vram_mb: 128,
        vram_gb: 0.1,
        is_discrete: false,
        active: true,
        driver_version: "31.0.101.5186",
        pnp_id: "PCI\\VEN_8086&DEV_A788",
      },
    ],
    gpu_tgp_watts: 105,
    storage: {
      system_drive: "C:",
      model: "SAMSUNG MZVL41T0HBLB-00BL2",
      media_type: "NVMe SSD",
      bus_type: "NVMe",
      size_gb: 953.9,
    },
    network: {
      name: "Wi-Fi",
      description: "Intel(R) Wi-Fi 6E AX211 160MHz",
      interface_guid: "{00000000-0000-0000-0000-000000000001}",
      interface_index: 12,
      adapter_type: "Wi-Fi",
      link_speed: "1.2 Gbps",
      dns_servers: ["1.1.1.1", "1.0.0.1"],
    },
    detected_at: now,
  };

  const baseTweaks: EvaluatedTweak[] = [
    {
      id: "telemetry_basic",
      name: "Reduce diagnostic telemetry",
      category: "Privacy & Telemetry",
      description: "Limits optional Windows diagnostic data collection to the minimum level supported on Home/Pro.",
      technical_summary: "HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection\\AllowTelemetry = 1",
      risk: "Safe",
      reboot_required: false,
      os_support: "both",
      status: "recommended",
      reason: "Safe across all Windows 10/11 devices with zero feature impact.",
      presets: ["Minimal Safe", "Balanced", "Gaming Performance"],
      already_applied: false,
      actions: [
        {
          kind: "registry",
          hive: "HKLM",
          path: "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection",
          name: "AllowTelemetry",
          value_type: "REG_DWORD",
          value: "1",
        },
      ],
      action_diffs: [
        {
          target: "HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection\\AllowTelemetry",
          current_value: "3",
          planned_value: "1",
          already_applied: false,
        },
      ],
    },
    {
      id: "bing_search_off",
      name: "Disable Start menu web search",
      category: "UI & Clutter",
      description: "Keeps Windows Search fast and local by stopping Bing web suggestions inside the Start menu.",
      technical_summary: "HKCU\\Software\\Policies\\Microsoft\\Windows\\Explorer\\DisableSearchBoxSuggestions = 1",
      risk: "Safe",
      reboot_required: false,
      os_support: "both",
      status: "recommended",
      reason: "",
      presets: ["Minimal Safe", "Balanced", "Gaming Performance"],
      already_applied: true,
      actions: [
        {
          kind: "registry",
          hive: "HKCU",
          path: "Software\\Policies\\Microsoft\\Windows\\Explorer",
          name: "DisableSearchBoxSuggestions",
          value_type: "REG_DWORD",
          value: "1",
        },
      ],
      action_diffs: [
        {
          target: "HKCU\\Software\\Policies\\Microsoft\\Windows\\Explorer\\DisableSearchBoxSuggestions",
          current_value: "1",
          planned_value: "1",
          already_applied: true,
        },
      ],
    },
    {
      id: "game_mode_on",
      name: "Enable Windows Game Mode",
      category: "Gaming & Latency",
      description: "Helps stabilize frame pacing by prioritizing the active game and pausing background update installs.",
      technical_summary: "HKCU\\Software\\Microsoft\\GameBar\\AutoGameModeEnabled = 1",
      risk: "Safe",
      reboot_required: false,
      os_support: "both",
      status: "recommended",
      reason: "",
      presets: ["Balanced", "Gaming Performance"],
      already_applied: false,
      actions: [
        {
          kind: "registry",
          hive: "HKCU",
          path: "Software\\Microsoft\\GameBar",
          name: "AutoGameModeEnabled",
          value_type: "REG_DWORD",
          value: "1",
        },
      ],
      action_diffs: [
        {
          target: "HKCU\\Software\\Microsoft\\GameBar\\AutoGameModeEnabled",
          current_value: "0",
          planned_value: "1",
          already_applied: false,
        },
      ],
    },
    {
      id: "hags_enable",
      name: "Hardware-accelerated GPU scheduling",
      category: "Gaming & Latency",
      description: "Offloads GPU scheduling to dedicated VRAM logic; useful for DLSS Frame Generation on RTX 40-series GPUs.",
      technical_summary: "HKLM\\SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers\\HwSchMode = 2",
      risk: "Moderate",
      reboot_required: true,
      os_support: "both",
      status: "available",
      reason: "Dedicated GPU detected.",
      presets: ["Gaming Performance"],
      already_applied: false,
      actions: [
        {
          kind: "registry",
          hive: "HKLM",
          path: "SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers",
          name: "HwSchMode",
          value_type: "REG_DWORD",
          value: "2",
        },
      ],
      action_diffs: [
        {
          target: "HKLM\\SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers\\HwSchMode",
          current_value: "1",
          planned_value: "2",
          already_applied: false,
        },
      ],
    },
    {
      id: "gpu_max_perf",
      name: "Force PCIe / GPU maximum performance",
      category: "Power & Thermals",
      description: "Prevents GPU downclocking during light workloads. Increases idle power draw and laptop battery drain.",
      technical_summary: "powercfg ASPM = 0 (Off)",
      risk: "Advanced",
      reboot_required: false,
      os_support: "both",
      status: "available",
      reason: "Advanced option — review thermals and battery impact before applying.",
      presets: [],
      already_applied: false,
      actions: [
        {
          kind: "power_cfg",
          setting: "SUB_PCIEXPRESS ASPM",
          value: "0",
        },
      ],
      action_diffs: [
        {
          target: "powercfg · SUB_PCIEXPRESS ASPM",
          current_value: "1",
          planned_value: "0",
          already_applied: false,
        },
      ],
    },
    {
      id: "print_spooler_off",
      name: "Disable Print Spooler service",
      category: "Services",
      description: "Stops the background Print Spooler service on machines that never print or use Print to PDF.",
      technical_summary: "Service Spooler -> Disabled",
      risk: "Moderate",
      reboot_required: false,
      os_support: "both",
      status: "protected",
      reason: "Protected because you indicated you use a printer or Print to PDF.",
      presets: [],
      already_applied: false,
      actions: [
        {
          kind: "service",
          name: "Spooler",
          start_type: "Disabled",
        },
      ],
      action_diffs: [
        {
          target: "Service · Spooler",
          current_value: "Automatic",
          planned_value: "Disabled",
          already_applied: false,
        },
      ],
    },
    {
      id: "win10_timeline_off",
      name: "Disable Windows 10 Timeline",
      category: "UI & Clutter",
      description: "Removes Activity History Timeline sync on Windows 10.",
      technical_summary: "HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\System\\EnableActivityFeed = 0",
      risk: "Safe",
      reboot_required: false,
      os_support: "win10",
      status: "incompatible",
      reason: "Not applicable on Windows 11.",
      presets: [],
      already_applied: false,
      actions: [
        {
          kind: "registry",
          hive: "HKLM",
          path: "SOFTWARE\\Policies\\Microsoft\\Windows\\System",
          name: "EnableActivityFeed",
          value_type: "REG_DWORD",
          value: "0",
        },
      ],
      action_diffs: [
        {
          target: "HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\System\\EnableActivityFeed",
          current_value: "1",
          planned_value: "0",
          already_applied: false,
        },
      ],
    },
  ];

  const snapshots: Snapshot[] = [
    {
      id: "snap-20261229-driver",
      file_name: "snap-20261229-driver.json",
      created_at: driverSnapTime,
      label: "Pre-Driver Update (1 package(s))",
      dry_run: false,
      simulated: true,
      tweak_count: 0,
      restore_point_seq: 42,
      items: [],
    },
    {
      id: "snap-20261229-0900",
      file_name: "snap-20261229-0900.json",
      created_at: earlier,
      label: "Balanced Optimization Run",
      dry_run: true,
      simulated: true,
      tweak_count: 2,
      restore_point_seq: 41,
      items: [
        {
          kind: "registry",
          hive: "HKLM",
          path: "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection",
          name: "AllowTelemetry",
          existed: true,
          value_type: "REG_DWORD",
          value_data: "3",
        },
        {
          kind: "service",
          name: "DiagTrack",
          original_start_type: "Automatic",
        },
      ],
    },
  ];

  const mockBannerMode =
    typeof window !== "undefined"
      ? new URLSearchParams(window.location.search).get("mockBanner")
      : null;

  let verification: VerificationState =
    mockBannerMode === "driver"
      ? {
          pending: {
            sequence_number: 42,
            snapshot_id: "snap-20261229-driver",
            created_at: driverSnapTime,
            created_boot_time: earlier,
            simulated: true,
          },
          reboot_detected: true,
          current_boot_time: now,
        }
      : mockBannerMode === "tweaks"
      ? {
          pending: {
            sequence_number: 41,
            snapshot_id: "snap-20261229-0900",
            created_at: earlier,
            created_boot_time: earlier,
            simulated: true,
          },
          reboot_detected: true,
          current_boot_time: now,
        }
      : {
          pending: null,
          reboot_detected: false,
          current_boot_time: now,
        };

  const adapters: ActiveAdapterDetail[] = [
    {
      name: "Wi-Fi",
      description: "Intel(R) Wi-Fi 6E AX211 160MHz",
      adapter_type: "Wi-Fi",
      link_speed: "1.2 Gbps",
      dhcp: false,
      ipv4_dns: ["1.1.1.1", "1.0.0.1"],
      ipv6_dns: ["2606:4700:4700::1111"],
      is_default_route: true,
    },
    {
      name: "Ethernet",
      description: "Realtek Gaming 2.5GbE Family Controller",
      adapter_type: "Ethernet",
      link_speed: "1.0 Gbps",
      dhcp: true,
      ipv4_dns: ["192.168.1.1"],
      ipv6_dns: [],
      is_default_route: false,
    },
  ];

  const pendingDriverUpdate: PendingDriverUpdate = {
    update_id: "wua-intel-net-23.100",
    title: "Intel - net - 23.100.1.1",
    driver_model: "Intel(R) Wi-Fi 6E AX211 160MHz",
    driver_manufacturer: "Intel",
    driver_class: "Network",
    driver_ver_date: "2026-10-14",
    max_download_size_bytes: 18 * 1024 * 1024,
    is_downloaded: false,
    reboot_required: true,
  };

  const drivers: DriverInventoryItem[] = [
    {
      category: "Graphics",
      device_name: "NVIDIA GeForce RTX 4060 Laptop GPU",
      provider: "NVIDIA",
      version: "32.0.15.6636",
      driver_date: "2026-11-28",
      age_label: "1 mo old",
      active: true,
      status: "up_to_date",
      available_update: null,
    },
    {
      category: "Network",
      device_name: "Intel(R) Wi-Fi 6E AX211 160MHz",
      provider: "Intel",
      version: "23.80.1.3",
      driver_date: "2025-07-04",
      age_label: "17 mo old",
      active: true,
      status: "aging",
      available_update: null,
    },
    {
      category: "Audio",
      device_name: "Realtek(R) Audio",
      provider: "Realtek",
      version: "6.0.9685.1",
      driver_date: "2026-08-12",
      age_label: "4 mo old",
      active: true,
      status: "up_to_date",
      available_update: null,
    },
    {
      category: "Storage",
      device_name: "Standard NVM Express Controller",
      provider: "Microsoft",
      version: "10.0.26100.2454",
      driver_date: "2026-06-21",
      age_label: "6 mo old",
      active: true,
      status: "up_to_date",
      available_update: null,
    },
  ];

  const caches: CacheTarget[] = [
    {
      id: "user_temp",
      label: "User temporary files",
      description: "App installer leftovers and stale temporary files created under your profile.",
      path_hint: "%LOCALAPPDATA%\\Temp",
      size_bytes: 642 * 1024 * 1024,
      size_mb: 642.0,
      requires_admin: false,
      accessible: true,
    },
    {
      id: "shader_cache",
      label: "DirectX & GPU shader caches",
      description: "Compiled shaders rebuilt automatically on next game launch.",
      path_hint: "%LOCALAPPDATA%\\D3DSCache",
      size_bytes: 318 * 1024 * 1024,
      size_mb: 318.4,
      requires_admin: false,
      accessible: true,
    },
    {
      id: "win_update_cache",
      label: "Windows Update download cache",
      description: "Previously downloaded update payloads that are no longer needed.",
      path_hint: "C:\\Windows\\SoftwareDistribution\\Download",
      size_bytes: 1210 * 1024 * 1024,
      size_mb: 1210.0,
      requires_admin: true,
      accessible: true,
    },
  ];

  return {
    hardware,
    baseTweaks,
    snapshots,
    getVerification: () => verification,
    setVerification: (next: VerificationState) => {
      verification = next;
    },
    adapters,
    pendingDriverUpdate,
    drivers,
    caches,
  };
}

let devMockState: ReturnType<typeof createDevMockState> | null = null;
function getDevMock() {
  if (!devMockState) {
    devMockState = createDevMockState();
  }
  return devMockState;
}

// ---------------------------------------------------------------------------
// IPC wrappers
// ---------------------------------------------------------------------------

export async function getElevationStatus(): Promise<ElevationStatus> {
  if (isDevMock()) {
    return { is_elevated: false, is_debug_build: true };
  }
  if (!isTauriRuntime()) {
    return { is_elevated: false, is_debug_build: true };
  }
  return invoke<ElevationStatus>("get_elevation_status");
}

export async function detectHardware(): Promise<HardwareProfile> {
  if (isDevMock()) {
    const hw = getDevMock().hardware;
    return { ...hw, detected_at: new Date().toISOString() };
  }
  if (!isTauriRuntime()) {
    throw new Error(
      "Tauri backend is not attached. Run this app inside the Vespera desktop window (npm run tauri dev)."
    );
  }
  return invoke<HardwareProfile>("detect_hardware");
}

export async function listSnapshots(): Promise<Snapshot[]> {
  if (isDevMock()) return [...getDevMock().snapshots];
  if (!isTauriRuntime()) return [];
  return invoke<Snapshot[]>("list_snapshots");
}

export async function deleteSnapshot(id: string): Promise<void> {
  if (isDevMock()) {
    const state = getDevMock();
    const idx = state.snapshots.findIndex((s) => s.id === id);
    if (idx !== -1) state.snapshots.splice(idx, 1);
    return;
  }
  if (!isTauriRuntime()) return;
  return invoke<void>("delete_snapshot", { id });
}

export async function revertSnapshot(
  id: string,
  dryRun: boolean
): Promise<RevertReport> {
  if (isDevMock()) {
    const snap = getDevMock().snapshots.find((s) => s.id === id);
    if (!snap) throw new Error(`Snapshot ${id} not found.`);
    return {
      snapshot_id: id,
      dry_run: dryRun,
      entries:
        snap.items.length === 0
          ? [
              {
                status: "SKIPPED",
                item_summary: snap.label,
                detail:
                  "This snapshot has 0 tweak items (restore-point-only). Use Windows System Restore (rstrui.exe) to roll back.",
              },
            ]
          : snap.items.map((item) => ({
              status: dryRun ? "DRY-RUN" : "OK",
              item_summary:
                item.kind === "registry"
                  ? `${item.hive}\\${item.path}\\${item.name}`
                  : item.kind === "service"
                  ? `Service · ${item.name}`
                  : item.kind,
              detail: dryRun
                ? "Mock preview: would restore original value."
                : "Mock revert applied.",
            })),
    };
  }
  if (!isTauriRuntime()) {
    throw new Error("Tauri backend is not attached.");
  }
  return invoke<RevertReport>("revert_snapshot", { id, dryRun });
}

export async function getVerificationState(): Promise<VerificationState> {
  if (isDevMock()) {
    return getDevMock().getVerification();
  }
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
  if (isDevMock()) {
    const state = getDevMock();
    state.setVerification({
      pending: null,
      reboot_detected: false,
      current_boot_time: new Date().toISOString(),
    });
    return {
      ok: true,
      simulated: true,
      message: "Verification cleared (mock mode — no real restore point modified).",
    };
  }
  if (!isTauriRuntime()) {
    throw new Error("Tauri backend is not attached.");
  }
  return invoke<VerificationActionResult>("confirm_verification_ok");
}

export async function getSystemRestoreStatus(): Promise<SystemRestoreStatus> {
  if (isDevMock()) {
    return {
      protection_enabled: true,
      access_denied: false,
      restore_point_count: 2,
      latest_sequence: 42,
      latest_description: "Vespera Pre-Driver Update",
      status_note: "Mock status (dev browser preview — 2 restore points).",
    };
  }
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
  if (isDevMock()) {
    const state = getDevMock();
    const id = `snap-sim-${Date.now()}`;
    const createdAt = new Date().toISOString();
    const snap: Snapshot = {
      id,
      file_name: `${id}.json`,
      created_at: createdAt,
      label: "Simulated Safety Check",
      dry_run: true,
      simulated: true,
      tweak_count: 4,
      restore_point_seq: null,
      items: [
        {
          kind: "registry",
          hive: "HKCU",
          path: "Control Panel\\Desktop",
          name: "MenuShowDelay",
          existed: true,
          value_type: "REG_SZ",
          value_data: "400",
        },
        {
          kind: "registry",
          hive: "HKCU",
          path: "Software\\Microsoft\\GameBar",
          name: "AutoGameModeEnabled",
          existed: true,
          value_type: "REG_DWORD",
          value_data: "0",
        },
        {
          kind: "service",
          name: "DiagTrack",
          original_start_type: "Automatic",
        },
        {
          kind: "power_cfg",
          setting: "SUB_SLEEP STANDBYIDLE",
          original_value: "900",
        },
      ],
    };
    state.snapshots.unshift(snap);
    const nextState: VerificationState = {
      pending: {
        sequence_number: null,
        snapshot_id: id,
        created_at: createdAt,
        created_boot_time: createdAt,
        simulated: true,
      },
      reboot_detected: true,
      current_boot_time: createdAt,
    };
    state.setVerification(nextState);
    return [snap, nextState];
  }
  if (!isTauriRuntime()) {
    throw new Error("Tauri backend is not attached.");
  }
  return invoke<[Snapshot, VerificationState]>("simulate_verification_flow");
}

export async function openVesperaFolder(): Promise<void> {
  if (isDevMock() || !isTauriRuntime()) return;
  return invoke<void>("open_vespera_folder");
}

export async function launchSystemRestoreUi(): Promise<void> {
  if (isDevMock() || !isTauriRuntime()) return;
  return invoke<void>("launch_system_restore_ui");
}

export async function openLogsFolder(): Promise<void> {
  if (isDevMock() || !isTauriRuntime()) return;
  return invoke<void>("open_logs_folder");
}

export async function listActiveAdapters(): Promise<ActiveAdapterDetail[]> {
  if (isDevMock()) return getDevMock().adapters;
  return invoke<ActiveAdapterDetail[]>("list_active_adapters");
}

export async function getActiveAdapterDetail(): Promise<ActiveAdapterDetail> {
  if (isDevMock()) return getDevMock().adapters[0];
  return invoke<ActiveAdapterDetail>("get_active_adapter_detail");
}

export async function benchmarkDns(
  currentDns: string[]
): Promise<DnsBenchmarkRow[]> {
  if (isDevMock()) {
    const curPrimary = currentDns[0] ?? "1.1.1.1";
    return [
      {
        id: "cloudflare",
        label: "Cloudflare",
        primary: "1.1.1.1",
        secondary: "1.0.0.1",
        is_current: curPrimary === "1.1.1.1",
        avg_ms: 11.4,
        min_ms: 10.2,
        successes: 3,
        probes: 3,
        is_fastest: true,
      },
      {
        id: "google",
        label: "Google Public DNS",
        primary: "8.8.8.8",
        secondary: "8.8.4.4",
        is_current: curPrimary === "8.8.8.8",
        avg_ms: 18.7,
        min_ms: 17.5,
        successes: 3,
        probes: 3,
        is_fastest: false,
      },
      {
        id: "quad9",
        label: "Quad9",
        primary: "9.9.9.9",
        secondary: "149.112.112.112",
        is_current: curPrimary === "9.9.9.9",
        avg_ms: 23.1,
        min_ms: 21.8,
        successes: 3,
        probes: 3,
        is_fastest: false,
      },
    ];
  }
  return invoke<DnsBenchmarkRow[]>("benchmark_dns", { currentDns });
}

export async function applyDnsServers(
  interfaceAlias: string,
  servers: string[],
  resetDhcp: boolean,
  dryRun: boolean
): Promise<DnsApplyResult> {
  if (isDevMock()) {
    return {
      dry_run: dryRun,
      snapshot_id: null,
      message: resetDhcp
        ? `[DRY-RUN] Would reset DNS on '${interfaceAlias}' to DHCP automatic.`
        : `[DRY-RUN] Would set DNS on '${interfaceAlias}' to ${servers.join(", ")}.`,
    };
  }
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
  if (isDevMock()) {
    return [
      {
        keyword: "*EEE",
        display_name: "Energy-Efficient Ethernet",
        current_value: "Enabled",
        valid_display_values: ["Enabled", "Disabled"],
        valid_registry_values: ["1", "0"],
        note: `Adapter ${interfaceAlias} · Power saving feature.`,
      },
      {
        keyword: "*FlowControl",
        display_name: "Flow Control",
        current_value: "Rx & Tx Enabled",
        valid_display_values: ["Disabled", "Tx Enabled", "Rx Enabled", "Rx & Tx Enabled"],
        valid_registry_values: ["0", "1", "2", "3"],
        note: "May add minor latency under heavy burst traffic.",
      },
    ];
  }
  return invoke<NicPropertyInfo[]>("list_nic_properties", { interfaceAlias });
}

export async function setNicProperty(
  interfaceAlias: string,
  keyword: string,
  displayValue: string,
  dryRun: boolean
): Promise<DnsApplyResult> {
  if (isDevMock()) {
    return {
      dry_run: dryRun,
      snapshot_id: null,
      message: `[DRY-RUN] Would set ${keyword} on '${interfaceAlias}' to '${displayValue}'.`,
    };
  }
  return invoke<DnsApplyResult>("set_nic_property", {
    interfaceAlias,
    keyword,
    displayValue,
    dryRun,
  });
}

export async function flushDnsCache(dryRun: boolean): Promise<DnsApplyResult> {
  if (isDevMock()) {
    return {
      dry_run: dryRun,
      snapshot_id: null,
      message: "[DRY-RUN] Would run ipconfig /flushdns.",
    };
  }
  return invoke<DnsApplyResult>("flush_dns_cache", { dryRun });
}

export async function scanDrivers(): Promise<DriverScanResult> {
  if (isDevMock()) {
    return {
      manufacturer: "LENOVO",
      model: "Legion Pro 5 (Mock Preview)",
      drivers: getDevMock().drivers,
      official_links: [
        {
          label: "NVIDIA Drivers",
          note: "Game Ready & Studio releases",
          url: "https://www.nvidia.com/drivers/",
        },
        {
          label: "Intel Driver & Support Assistant",
          note: "Wi-Fi, Bluetooth & integrated graphics",
          url: "https://www.intel.com/content/www/us/en/support/detect.html",
        },
      ],
    };
  }
  return invoke<DriverScanResult>("scan_drivers");
}

export async function checkPendingDriverUpdates(): Promise<PendingDriverUpdate[]> {
  if (isDevMock()) return [getDevMock().pendingDriverUpdate];
  return invoke<PendingDriverUpdate[]>("check_pending_driver_updates");
}

export async function checkAndMatchDrivers(
  driversList: DriverInventoryItem[]
): Promise<DriverUpdateCheckResult> {
  if (isDevMock()) {
    const upd = getDevMock().pendingDriverUpdate;
    const matched = driversList.map((d) =>
      d.category === "Network"
        ? { ...d, status: "update_available", available_update: upd }
        : d
    );
    return {
      drivers: matched,
      pending_updates: [upd],
      unmatched_updates: [],
      update_available_count: 1,
    };
  }
  return invoke<DriverUpdateCheckResult>("check_and_match_drivers", {
    driversList,
  });
}

export async function installDriverUpdates(
  updateIds: string[],
  dryRun: boolean
): Promise<DriverInstallReport> {
  if (isDevMock()) {
    return {
      dry_run: dryRun,
      forced_dry_run_reason: dryRun
        ? "Dev mock preview — no Windows Update driver installs performed."
        : null,
      restore_point_seq: null,
      reboot_required: true,
      entries: updateIds.map((id) => ({
        status: "DRY-RUN",
        update_id: id,
        title: `Mock driver update (${id})`,
        detail: "Would create a System Restore point and install via Windows Update Agent.",
        hresult: null,
        reboot_required: true,
      })),
    };
  }
  return invoke<DriverInstallReport>("install_driver_updates", {
    updateIds,
    dryRun,
  });
}

export async function scanCaches(): Promise<CacheTarget[]> {
  if (isDevMock()) return getDevMock().caches;
  return invoke<CacheTarget[]>("scan_caches");
}

export async function cleanCaches(
  targetIds: string[],
  dryRun: boolean
): Promise<CacheCleanReport> {
  if (isDevMock()) {
    const selected = getDevMock().caches.filter((c) => targetIds.includes(c.id));
    const total = selected.reduce((sum, c) => sum + c.size_mb, 0);
    return {
      dry_run: dryRun,
      reclaimed_mb: total,
      entries: selected.map(
        (c) => `[DRY-RUN] Would clean ${c.label} (~${c.size_mb.toFixed(1)} MB) at ${c.path_hint}`
      ),
    };
  }
  return invoke<CacheCleanReport>("clean_caches", { targetIds, dryRun });
}

export async function runHealthTool(
  tool: string,
  osDriveIsSsd: boolean,
  dryRun: boolean
): Promise<HealthToolResult> {
  if (isDevMock()) {
    return {
      tool,
      ok: true,
      output: `[DEV MOCK] ${dryRun ? "[DRY-RUN] " : ""}${tool} (osDriveIsSsd=${String(osDriveIsSsd)}): No OS command executed.`,
    };
  }
  return invoke<HealthToolResult>("run_health_tool", {
    tool,
    osDriveIsSsd,
    dryRun,
  });
}

export async function scanWingetUpgrades(): Promise<WingetUpgradeRow[]> {
  if (isDevMock()) {
    return [
      {
        name: "7-Zip",
        id: "7zip.7zip",
        installed_version: "24.08",
        available_version: "24.09",
      },
      {
        name: "Git",
        id: "Git.Git",
        installed_version: "2.47.0",
        available_version: "2.47.1",
      },
    ];
  }
  return invoke<WingetUpgradeRow[]>("scan_winget_upgrades");
}

export async function runWingetUpgrade(
  packageId: string | null,
  dryRun: boolean
): Promise<string> {
  if (isDevMock()) {
    return `[DRY-RUN] Would run winget upgrade ${packageId ?? "--all"}${dryRun ? "" : " (dev mock)"}`;
  }
  return invoke<string>("run_winget_upgrade", { packageId, dryRun });
}

export async function exportProfileJson(
  osVersionOverride: string | null,
  formFactorOverride: string | null,
  gpuTgpWatts: number | null,
  answers: QuestionnaireAnswers,
  selectedTweakIds: string[]
): Promise<string> {
  if (isDevMock()) {
    const profile: VesperaProfile = {
      schema_version: 1,
      exported_at: new Date().toISOString(),
      os_version_override: osVersionOverride,
      form_factor_override: formFactorOverride,
      gpu_tgp_watts: gpuTgpWatts,
      answers,
      selected_tweak_ids: selectedTweakIds,
    };
    return JSON.stringify(profile, null, 2);
  }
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
  if (isDevMock()) {
    const parsed = JSON.parse(rawJson) as VesperaProfile;
    const known = new Set(getDevMock().baseTweaks.map((t) => t.id));
    const accepted_ids: string[] = [];
    const dropped_protected: string[] = [];
    const dropped_unknown: string[] = [];
    for (const id of parsed.selected_tweak_ids ?? []) {
      const t = getDevMock().baseTweaks.find((x) => x.id === id);
      if (!known.has(id) || !t) {
        dropped_unknown.push(id);
      } else if (
        t.status === "protected" ||
        (t.os_support === "win10" && ctx.os_version === "11")
      ) {
        dropped_protected.push(id);
      } else {
        accepted_ids.push(id);
      }
    }
    return {
      profile: parsed,
      accepted_ids,
      dropped_protected,
      dropped_unknown,
    };
  }
  return invoke<ProfileImportResult>("import_profile_json", { rawJson, ctx });
}

export async function getVesperaDataPath(): Promise<string> {
  if (isDevMock() || !isTauriRuntime()) return "%APPDATA%\\Vespera";
  return invoke<string>("get_vespera_data_path");
}

export async function evaluateCatalog(
  ctx: ProfileContext,
  answers: QuestionnaireAnswers
): Promise<EvaluatedTweak[]> {
  if (isDevMock()) {
    return getDevMock().baseTweaks.map((t) => {
      if (t.id === "print_spooler_off") {
        return {
          ...t,
          status: answers.uses_printer ? "protected" : "available",
          reason: answers.uses_printer
            ? "Protected because you indicated you use a printer or Print to PDF."
            : "",
        };
      }
      if (t.id === "win10_timeline_off") {
        const isWin10 = ctx.os_version === "10";
        return {
          ...t,
          status: isWin10 ? "available" : "incompatible",
          reason: isWin10 ? "" : "Not applicable on Windows 11.",
        };
      }
      return t;
    });
  }
  if (!isTauriRuntime()) return [];
  return invoke<EvaluatedTweak[]>("evaluate_catalog", { ctx, answers });
}

export async function executeTweaks(
  tweakIds: string[],
  _ctx: ProfileContext,
  _answers: QuestionnaireAnswers,
  dryRun: boolean
): Promise<ApplyReport> {
  if (isDevMock()) {
    const selected = getDevMock().baseTweaks.filter((t) =>
      tweakIds.includes(t.id)
    );
    const entries = selected.map((t) => ({
      status: t.already_applied ? "SKIP" : dryRun ? "DRY-RUN" : "OK",
      tweak_id: t.id,
      tweak_name: t.name,
      target: t.action_diffs[0]?.target ?? t.technical_summary,
      detail: t.already_applied
        ? "Already matches planned value."
        : `Current: ${t.action_diffs[0]?.current_value ?? "N/A"} -> Planned: ${
            t.action_diffs[0]?.planned_value ?? "N/A"
          }`,
    }));
    const skipped_count = entries.filter((e) => e.status === "SKIP").length;
    const applied_count = entries.length - skipped_count;
    return {
      dry_run: dryRun,
      forced_dry_run_reason: dryRun
        ? "Dev mock preview — zero OS changes made."
        : null,
      snapshot_id: null,
      restore_point_seq: null,
      restore_point_warning: null,
      log_path: null,
      reboot_required: selected.some((t) => t.reboot_required && !t.already_applied),
      applied_count,
      skipped_count,
      error_count: 0,
      entries,
    };
  }
  if (!isTauriRuntime()) {
    throw new Error("Tauri backend is not attached.");
  }
  return invoke<ApplyReport>("execute_tweaks", {
    tweakIds,
    ctx: _ctx,
    answers: _answers,
    dryRun,
  });
}

export async function checkForUpdates(): Promise<UpdateCheckResult> {
  if (isDevMock()) {
    return {
      current_version: __APP_VERSION__,
      latest_version: __APP_VERSION__,
      update_available: false,
      release_url: "https://github.com/darsh77952-design/vespera/releases/latest",
      published_at: null,
    };
  }
  if (!isTauriRuntime()) {
    throw new Error("Tauri backend is not attached.");
  }
  return invoke<UpdateCheckResult>("check_for_updates");
}

export async function collectDiagnosticInfo(dryRun: boolean): Promise<string> {
  if (isDevMock()) {
    return [
      "## Vespera Diagnostic Info",
      `- **Version:** v${__APP_VERSION__} (debug)`,
      "- **Elevation:** standard",
      `- **Dry-Run:** ${dryRun ? "enabled" : "disabled"}`,
      "",
      "### Hardware Summary",
      "- **OS:** Windows 11 (Windows 11 Home) 24H2 — build 26100.3194",
      "- **Form factor:** Laptop",
      "- **CPU:** Intel(R) Core(TM) i7-13700HX (16 cores / 24 threads)",
      "- **RAM:** 16GB (16 GB)",
      "- **Storage:** NVMe SSD (NVMe)",
      "- **GPU:** NVIDIA (active), Intel (active)",
      "",
      "### Safety State",
      `- **Snapshots:** ${getDevMock().snapshots.length}`,
      "- **Pending verification:** false (tracked restore points: 0)",
      "",
      "### Recent Log (last 20 lines)",
      "No execution logs yet.",
    ].join("\n");
  }
  if (!isTauriRuntime()) {
    throw new Error("Tauri backend is not attached.");
  }
  return invoke<string>("collect_diagnostic_info", { dryRun });
}
