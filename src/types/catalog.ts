import type { HardwareProfile } from "./hardware";

export type TweakAction =
  | {
      kind: "registry";
      hive: string;
      path: string;
      name: string;
      value_type: string;
      value: string;
    }
  | {
      kind: "service";
      name: string;
      start_type: string;
    }
  | {
      kind: "power_cfg";
      setting: string;
      value: string;
    };

export interface ActionDiffPreview {
  target: string;
  current_value: string;
  planned_value: string;
  already_applied: boolean;
}

export interface EvaluatedTweak {
  id: string;
  name: string;
  category: string;
  description: string;
  technical_summary: string;
  risk: "Safe" | "Moderate" | "Advanced" | string;
  reboot_required: boolean;
  os_support: "win10" | "win11" | "both" | string;
  status: "recommended" | "available" | "protected" | "incompatible" | string;
  reason: string;
  presets: string[];
  already_applied: boolean;
  actions: TweakAction[];
  action_diffs: ActionDiffPreview[];
}

export interface QuestionnaireAnswers {
  primary_use: "Gaming" | "Work / Study" | "Everyday" | "Heavy multitasking / Dev";
  uses_printer: boolean;
  uses_xbox: boolean;
  uses_bluetooth: boolean;
  uses_store_apps: boolean;
  uses_onedrive: boolean;
  uses_phone_link: boolean;
  uses_virtualization: boolean;
  battery_life_priority: boolean;
}

export const DEFAULT_QUESTIONNAIRE: QuestionnaireAnswers = {
  primary_use: "Everyday",
  uses_printer: true,
  uses_xbox: false,
  uses_bluetooth: true,
  uses_store_apps: true,
  uses_onedrive: false,
  uses_phone_link: false,
  uses_virtualization: false,
  battery_life_priority: true,
};

export interface ProfileContext {
  os_version: string;
  form_factor: string;
  gpu_tgp_watts: number | null;
  hardware: HardwareProfile;
}

export interface ApplyLogEntry {
  status: "DRY-RUN" | "OK" | "SKIP" | "ERROR" | string;
  tweak_id: string;
  tweak_name: string;
  target: string;
  detail: string;
}

export interface ApplyReport {
  dry_run: boolean;
  forced_dry_run_reason: string | null;
  snapshot_id: string | null;
  restore_point_seq: number | null;
  restore_point_warning: string | null;
  log_path: string | null;
  reboot_required: boolean;
  applied_count: number;
  skipped_count: number;
  error_count: number;
  entries: ApplyLogEntry[];
}

export type PresetName =
  | "Minimal Safe"
  | "Balanced"
  | "Gaming Performance"
  | "Custom";
