import type { QuestionnaireAnswers } from "./catalog";

export interface ActiveAdapterDetail {
  name: string;
  description: string;
  adapter_type: string;
  link_speed: string;
  dhcp: boolean;
  ipv4_dns: string[];
  ipv6_dns: string[];
  is_default_route: boolean;
}

export interface DnsBenchmarkRow {
  id: string;
  label: string;
  primary: string;
  secondary: string | null;
  is_current: boolean;
  avg_ms: number | null;
  min_ms: number | null;
  successes: number;
  probes: number;
  is_fastest: boolean;
}

export interface NicPropertyInfo {
  keyword: string;
  display_name: string;
  current_value: string;
  valid_display_values: string[];
  valid_registry_values: string[];
  note: string;
}

export interface DnsApplyResult {
  dry_run: boolean;
  snapshot_id: string | null;
  message: string;
}

export interface PendingDriverUpdate {
  update_id: string;
  title: string;
  driver_model: string;
  driver_manufacturer: string;
  driver_class: string;
  driver_ver_date: string;
  max_download_size_bytes: number;
  is_downloaded: boolean;
  reboot_required: boolean;
}

export interface DriverInventoryItem {
  category: string;
  device_name: string;
  provider: string;
  version: string;
  driver_date: string;
  age_label: string;
  active: boolean;
  status: "update_available" | "aging" | "up_to_date" | string;
  available_update: PendingDriverUpdate | null;
}

export interface OfficialPortalLink {
  label: string;
  note: string;
  url: string;
}

export interface DriverScanResult {
  manufacturer: string;
  model: string;
  drivers: DriverInventoryItem[];
  official_links: OfficialPortalLink[];
}

export interface DriverUpdateCheckResult {
  drivers: DriverInventoryItem[];
  pending_updates: PendingDriverUpdate[];
  unmatched_updates: PendingDriverUpdate[];
  update_available_count: number;
}

export interface DriverInstallEntry {
  status: "DRY-RUN" | "OK" | "SKIP" | "ERROR" | string;
  update_id: string;
  title: string;
  detail: string;
  hresult: string | null;
  reboot_required: boolean;
}

export interface DriverInstallReport {
  dry_run: boolean;
  forced_dry_run_reason: string | null;
  restore_point_seq: number | null;
  reboot_required: boolean;
  entries: DriverInstallEntry[];
}

export interface CacheTarget {
  id: string;
  label: string;
  description: string;
  path_hint: string;
  size_bytes: number;
  size_mb: number;
  requires_admin: boolean;
  accessible: boolean;
}

export interface CacheCleanReport {
  dry_run: boolean;
  reclaimed_mb: number;
  entries: string[];
}

export interface HealthToolResult {
  tool: string;
  ok: boolean;
  output: string;
}

export interface WingetUpgradeRow {
  name: string;
  id: string;
  installed_version: string;
  available_version: string;
}

export interface VesperaProfile {
  schema_version: number;
  exported_at: string;
  os_version_override: string | null;
  form_factor_override: string | null;
  gpu_tgp_watts: number | null;
  answers: QuestionnaireAnswers;
  selected_tweak_ids: string[];
}

export interface ProfileImportResult {
  profile: VesperaProfile;
  accepted_ids: string[];
  dropped_protected: string[];
  dropped_unknown: string[];
}

export interface UpdateCheckResult {
  current_version: string;
  latest_version: string;
  update_available: boolean;
  release_url: string;
  published_at: string | null;
}
