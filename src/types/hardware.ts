export interface ElevationStatus {
  is_elevated: boolean;
  is_debug_build: boolean;
}

export interface OsInfo {
  version: "10" | "11" | string;
  edition_name: string;
  display_version: string;
  build_number: number;
  ubr: number;
  last_boot_time: string;
}

export interface CpuInfo {
  name: string;
  physical_cores: number;
  logical_threads: number;
  max_clock_mhz: number;
}

export interface RamInfo {
  total_gb: number;
  rounded_gb: number;
  tier: "<=8GB" | "16GB" | ">=32GB" | string;
}

export interface GpuInfo {
  name: string;
  vendor: "NVIDIA" | "AMD" | "Intel" | "Unknown" | string;
  vram_mb: number;
  vram_gb: number;
  is_discrete: boolean;
  active: boolean;
  driver_version: string;
  pnp_id: string;
}

export interface StorageInfo {
  system_drive: string;
  model: string;
  media_type: "NVMe SSD" | "SATA SSD" | "SSD" | "HDD" | "Unknown" | string;
  bus_type: string;
  size_gb: number;
}

export interface NetworkAdapterInfo {
  name: string;
  description: string;
  interface_guid: string;
  interface_index: number;
  adapter_type: "Ethernet" | "Wi-Fi" | "Other" | string;
  link_speed: string;
  dns_servers: string[];
}

export interface HardwareProfile {
  os: OsInfo;
  form_factor: "Laptop" | "Desktop" | string;
  has_battery: boolean;
  chassis_types: number[];
  cpu: CpuInfo;
  ram: RamInfo;
  gpus: GpuInfo[];
  gpu_tgp_watts: number | null;
  storage: StorageInfo;
  network: NetworkAdapterInfo;
  detected_at: string;
}

export interface EffectiveProfileOverrides {
  osVersion: "10" | "11";
  formFactor: "Laptop" | "Desktop";
  gpuTgpWatts: number | null;
}

export type NavSection =
  | "hardware"
  | "questionnaire"
  | "review"
  | "apply"
  | "expert"
  | "network"
  | "drivers"
  | "maintenance"
  | "rollback"
  | "settings"
  | "about";
