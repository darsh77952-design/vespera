export type SnapshotItem =
  | {
      kind: "registry";
      hive: string;
      path: string;
      name: string;
      existed: boolean;
      value_type: string | null;
      value_data: string | null;
    }
  | {
      kind: "service";
      name: string;
      original_start_type: string;
    }
  | {
      kind: "dns";
      interface_alias: string;
      dhcp: boolean;
      servers: string[];
    }
  | {
      kind: "nic_property";
      interface_alias: string;
      keyword: string;
      display_name: string;
      original_value: string;
    }
  | {
      kind: "power_cfg";
      setting: string;
      original_value: string;
    };

export interface Snapshot {
  id: string;
  file_name: string;
  created_at: string;
  label: string;
  dry_run: boolean;
  simulated: boolean;
  tweak_count: number;
  restore_point_seq: number | null;
  items: SnapshotItem[];
}

export interface PendingVerification {
  sequence_number: number | null;
  sequence_numbers?: number[];
  snapshot_id: string;
  created_at: string;
  created_boot_time: string;
  simulated: boolean;
}

export interface VerificationState {
  pending: PendingVerification | null;
  reboot_detected: boolean;
  current_boot_time: string;
}

export interface SystemRestoreStatus {
  protection_enabled: boolean;
  access_denied: boolean;
  restore_point_count: number;
  latest_sequence: number | null;
  latest_description: string | null;
  status_note: string;
}

export interface RevertEntry {
  status: "DRY-RUN" | "OK" | "SKIPPED" | "ERROR" | string;
  item_summary: string;
  detail: string;
}

export interface RevertReport {
  snapshot_id: string;
  dry_run: boolean;
  entries: RevertEntry[];
}

export interface VerificationActionResult {
  ok: boolean;
  simulated: boolean;
  message: string;
}
