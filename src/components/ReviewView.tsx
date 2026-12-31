import { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  Check,
  ChevronDown,
  ChevronRight,
  Download,
  Lock,
  RefreshCw,
} from "lucide-react";
import type { NavSection } from "../types/hardware";
import type { EvaluatedTweak, PresetName } from "../types/catalog";
import type { AppNotice } from "./SafetyView";

interface ReviewViewProps {
  tweaks: EvaluatedTweak[];
  loading: boolean;
  error: string | null;
  selectedIds: string[];
  activePreset: PresetName;
  onSelectPreset: (preset: PresetName) => void;
  onToggleTweak: (id: string) => void;
  onReload: () => void;
  onStepSelect: (step: NavSection) => void;
  onBack: () => void;
  onContinue: () => void;
  dryRun: boolean;
  onNotify?: (notice: AppNotice | null) => void;
}

const WIZARD_STEPS: { id: NavSection; label: string }[] = [
  { id: "hardware", label: "1. Hardware profile" },
  { id: "questionnaire", label: "2. Usage & services" },
  { id: "review", label: "3. Review & presets" },
  { id: "apply", label: "4. Apply & log" },
];

const PRESETS: { id: PresetName; desc: string }[] = [
  {
    id: "Minimal Safe",
    desc: "Low-risk privacy, clutter removal, and quality-of-life defaults with zero service risk.",
  },
  {
    id: "Balanced",
    desc: "Recommended everyday mix covering telemetry, unused services, UI cleanup, and memory tuning.",
  },
  {
    id: "Gaming Performance",
    desc: "Adds Game Mode, DVR off, MMCSS priority, HAGS, and eligible SSD/power options.",
  },
  {
    id: "Custom",
    desc: "Manually pick or adjust individual tweaks below.",
  },
];

function riskTextColor(risk: string): string {
  if (risk === "Advanced") return "text-[#E06C65]";
  if (risk === "Moderate") return "text-[#D99B52]";
  return "text-[#7FA68F]";
}

export function ReviewView({
  tweaks,
  loading,
  error,
  selectedIds,
  activePreset,
  onSelectPreset,
  onToggleTweak,
  onReload,
  onStepSelect,
  onBack,
  onContinue,
  dryRun,
  onNotify,
}: ReviewViewProps) {
  const [showLocked, setShowLocked] = useState(false);
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const [showAdvancedModal, setShowAdvancedModal] = useState(false);

  useEffect(() => {
    if (!showAdvancedModal) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setShowAdvancedModal(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [showAdvancedModal]);

  const selectedSet = useMemo(() => new Set(selectedIds), [selectedIds]);

  const categories = useMemo(() => {
    const map = new Map<string, EvaluatedTweak[]>();
    for (const t of tweaks) {
      if (!showLocked && (t.status === "protected" || t.status === "incompatible")) {
        continue;
      }
      const list = map.get(t.category) ?? [];
      list.push(t);
      map.set(t.category, list);
    }
    return Array.from(map.entries());
  }, [tweaks, showLocked]);

  const selectedTweaks = useMemo(
    () => tweaks.filter((t) => selectedSet.has(t.id)),
    [tweaks, selectedSet]
  );
  const alreadyAppliedCount = selectedTweaks.filter((t) => t.already_applied).length;
  const rebootCount = selectedTweaks.filter(
    (t) => t.reboot_required && !t.already_applied
  ).length;
  const advancedSelected = selectedTweaks.filter((t) => t.risk === "Advanced");
  const lockedCount = tweaks.filter(
    (t) => t.status === "protected" || t.status === "incompatible"
  ).length;

  const handleProceed = () => {
    if (advancedSelected.length > 0) {
      setShowAdvancedModal(true);
      return;
    }
    onContinue();
  };

  const triggerDownload = (content: string, mime: string, ext: "txt" | "json") => {
    const dateStamp = new Date().toISOString().slice(0, 10);
    const filename = `vespera-dry-run-plan-${dateStamp}.${ext}`;
    const blob = new Blob([content], { type: mime });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    a.remove();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
    onNotify?.({
      tone: "info",
      text: `Exported dry-run plan (${selectedTweaks.length} selected tweak(s)) as ${filename}.`,
    });
  };

  const handleExportPlan = (format: "txt" | "json") => {
    if (selectedTweaks.length === 0 || loading) return;
    const exportedAt = new Date().toISOString();
    const pendingChangesCount = selectedTweaks.filter(
      (t) => !t.already_applied
    ).length;

    if (format === "json") {
      const payload = {
        version: `v${__APP_VERSION__}`,
        exported_at: exportedAt,
        preset: activePreset,
        summary: {
          selected: selectedTweaks.length,
          pending_changes: pendingChangesCount,
          already_applied: alreadyAppliedCount,
          reboot_required: rebootCount,
        },
        tweaks: selectedTweaks.map((t) => ({
          id: t.id,
          name: t.name,
          category: t.category,
          risk: t.risk,
          reboot_required: t.reboot_required,
          status: t.status,
          already_applied: t.already_applied,
          action_diffs: t.action_diffs.map((d) => ({
            target: d.target,
            current_value: d.current_value,
            planned_value: d.planned_value,
            already_applied: d.already_applied,
          })),
        })),
      };
      triggerDownload(
        JSON.stringify(payload, null, 2),
        "application/json",
        "json"
      );
      return;
    }

    const lines: string[] = [
      `Vespera Dry-Run Plan`,
      `Version: v${__APP_VERSION__}`,
      `Exported: ${exportedAt}`,
      `Preset: ${activePreset}`,
      `Summary: ${selectedTweaks.length} selected | ${pendingChangesCount} pending changes | ${alreadyAppliedCount} already applied | ${rebootCount} require reboot`,
      "",
    ];

    for (const t of selectedTweaks) {
      lines.push(`[${t.id}] ${t.name}`);
      lines.push(
        `  Category: ${t.category} | Risk: ${t.risk} | Reboot: ${
          t.reboot_required ? "yes" : "no"
        } | Status: ${t.status}${t.already_applied ? " (already applied)" : ""}`
      );
      for (const d of t.action_diffs) {
        lines.push(
          `  - ${d.target}: ${d.current_value} -> ${d.planned_value}${
            d.already_applied ? " (no change needed)" : ""
          }`
        );
      }
      lines.push("");
    }

    triggerDownload(lines.join("\n"), "text/plain;charset=utf-8", "txt");
  };

  return (
    <div className="h-full flex flex-col min-h-0 relative">
      {/* Header */}
      <div className="shrink-0 px-8 pt-6 pb-5 border-b border-white/[0.06] flex flex-wrap items-start justify-between gap-4">
        <div className="space-y-2">
          <nav
            aria-label="Setup steps"
            className="flex flex-wrap items-center gap-1.5 text-[13px]"
          >
            {WIZARD_STEPS.map((step, idx) => {
              const isCurrent = step.id === "review";
              return (
                <div key={step.id} className="flex items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() => onStepSelect(step.id)}
                    className={`pb-0.5 border-b-[2px] transition-colors duration-140 cursor-pointer ${
                      isCurrent
                        ? "border-[#7FA68F] text-[#F1F5F4] font-medium"
                        : "border-transparent text-[#8C999C] hover:text-[#B0BCBE]"
                    }`}
                  >
                    {step.label}
                  </button>
                  {idx < WIZARD_STEPS.length - 1 && (
                    <ChevronRight
                      className="w-3.5 h-3.5 text-[#8C999C]/70 shrink-0"
                      strokeWidth={1.5}
                    />
                  )}
                </div>
              );
            })}
          </nav>

          <h1 className="text-[22px] leading-7 font-semibold text-[#F1F5F4] tracking-[-0.01em]">
            Review &amp; presets
          </h1>
          <p className="text-[13.5px] text-[#B0BCBE]">
            Pick a hardware-filtered preset and inspect exact current-to-planned values before continuing.
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => handleExportPlan("txt")}
            disabled={selectedIds.length === 0 || loading}
            className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium flex items-center gap-1.5 transition-colors duration-140 cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed"
          >
            <Download className="w-3.5 h-3.5 text-[#B0BCBE] shrink-0" strokeWidth={1.5} />
            <span>Export .txt</span>
          </button>
          <button
            type="button"
            onClick={() => handleExportPlan("json")}
            disabled={selectedIds.length === 0 || loading}
            className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium flex items-center gap-1.5 transition-colors duration-140 cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed"
          >
            <Download className="w-3.5 h-3.5 text-[#B0BCBE] shrink-0" strokeWidth={1.5} />
            <span>Export .json</span>
          </button>
          <button
            type="button"
            onClick={onReload}
            disabled={loading}
            className="h-8 px-3 rounded-[4px] text-[13.5px] font-medium text-[#B0BCBE] hover:text-[#F1F5F4] hover:bg-white/[0.06] flex items-center gap-1.5 transition-colors duration-140 cursor-pointer disabled:opacity-50"
          >
            <RefreshCw
              className={`w-4 h-4 shrink-0 ${loading ? "animate-spin" : ""}`}
              strokeWidth={1.5}
            />
            <span>Refresh states</span>
          </button>
        </div>
      </div>

      {/* Body */}
      <div className="flex-1 min-h-0 overflow-y-auto px-8 py-6">
        {/* Preset Selector Strip */}
        <section aria-labelledby="presets-heading">
          <div className="flex flex-wrap items-baseline justify-between gap-2 mb-3">
            <h2
              id="presets-heading"
              className="text-[17px] leading-6 font-semibold text-[#F1F5F4]"
            >
              Presets
            </h2>
            <label className="flex items-center gap-2 text-[13.5px] text-[#B0BCBE] cursor-pointer select-none">
              <input
                type="checkbox"
                checked={showLocked}
                onChange={(e) => setShowLocked(e.target.checked)}
                className="accent-[#7FA68F] w-4 h-4 cursor-pointer"
              />
              <span>
                Show protected &amp; incompatible ({lockedCount})
              </span>
            </label>
          </div>

          <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-4 gap-2">
            {PRESETS.map((preset) => {
              const active = activePreset === preset.id;
              return (
                <button
                  key={preset.id}
                  type="button"
                  aria-pressed={active}
                  onClick={() => onSelectPreset(preset.id)}
                  className={`text-left px-4 py-3 rounded-[6px] border transition-colors duration-140 cursor-pointer ${
                    active
                      ? "bg-[rgba(127,166,143,0.12)] border-[rgba(127,166,143,0.42)]"
                      : "bg-white/[0.045] hover:bg-white/[0.07] border-white/[0.075]"
                  }`}
                >
                  <div className="text-[15px] font-medium text-[#F1F5F4]">
                    {preset.id}
                  </div>
                  <p className="text-[13px] leading-relaxed text-[#B0BCBE] mt-1">
                    {preset.desc}
                  </p>
                </button>
              );
            })}
          </div>
        </section>

        {error && (
          <div className="mt-6 px-4 py-3 slate-row text-[13.5px] text-[#E06C65]">
            {error}
          </div>
        )}

        {loading && tweaks.length === 0 ? (
          <div className="mt-7 slate-row px-4 py-6 flex items-center gap-3 text-[14px] text-[#B0BCBE]">
            <RefreshCw className="w-4 h-4 animate-spin text-[#7FA68F]" strokeWidth={1.5} />
            <span>Evaluating catalog against live Windows settings…</span>
          </div>
        ) : (
          <div className="mt-7 space-y-7">
            {categories.map(([category, items]) => {
              const catSelected = items.filter((t) => selectedSet.has(t.id)).length;
              return (
                <section key={category}>
                  <div className="flex items-baseline justify-between mb-3">
                    <h2 className="text-[17px] leading-6 font-semibold text-[#F1F5F4]">
                      {category}
                    </h2>
                    <span className="text-[13px] text-[#8C999C] tabular-nums">
                      {catSelected} of {items.length} selected
                    </span>
                  </div>

                  <div className="space-y-2">
                    {items.map((tweak) => {
                      const locked =
                        tweak.status === "protected" ||
                        tweak.status === "incompatible";
                      const checked = selectedSet.has(tweak.id);
                      const isExpanded = expandedId === tweak.id;

                      return (
                        <div
                          key={tweak.id}
                          className={`slate-row overflow-hidden ${
                            locked ? "opacity-70" : ""
                          }`}
                        >
                          <div className="px-4 py-3.5 flex items-start justify-between gap-4">
                            <div className="flex items-start gap-3 min-w-0 flex-1">
                              <button
                                type="button"
                                disabled={locked}
                                aria-pressed={checked}
                                aria-label={`Select ${tweak.name}`}
                                onClick={() => onToggleTweak(tweak.id)}
                                className={`mt-0.5 w-5 h-5 rounded-[4px] border shrink-0 flex items-center justify-center transition-colors duration-140 ${
                                  locked
                                    ? "border-white/[0.10] bg-black/20 cursor-not-allowed"
                                    : checked
                                    ? "border-[#7FA68F] bg-[#7FA68F] text-[#0E1412] cursor-pointer"
                                    : "border-white/[0.20] bg-black/25 hover:border-white/[0.35] cursor-pointer"
                                }`}
                              >
                                {locked ? (
                                  <Lock className="w-3 h-3 text-[#8C999C]" strokeWidth={1.75} />
                                ) : checked ? (
                                  <Check className="w-3.5 h-3.5" strokeWidth={2.5} />
                                ) : null}
                              </button>

                              <div className="min-w-0 flex-1">
                                <div className="flex flex-wrap items-baseline gap-x-3 gap-y-0.5">
                                  <span className="text-[15px] font-medium text-[#F1F5F4]">
                                    {tweak.name}
                                  </span>
                                  <span
                                    className={`text-[13px] font-medium ${riskTextColor(
                                      tweak.risk
                                    )}`}
                                  >
                                    {tweak.risk}
                                  </span>
                                  {tweak.reboot_required && (
                                    <span className="text-[13px] text-[#8C999C]">
                                      Reboot
                                    </span>
                                  )}
                                  {tweak.already_applied && (
                                    <span className="text-[13px] text-[#7FA68F]">
                                      Already applied
                                    </span>
                                  )}
                                  {locked && (
                                    <span className="text-[13px] text-[#8C999C]">
                                      {tweak.status === "protected"
                                        ? "Protected"
                                        : "Incompatible"}
                                    </span>
                                  )}
                                </div>

                                <p className="text-[13.5px] leading-relaxed text-[#B0BCBE] mt-0.5">
                                  {tweak.description}
                                </p>

                                {tweak.reason.trim().length > 0 && (
                                  <div className="text-[13px] italic text-[#8C999C] mt-1">
                                    {tweak.reason}
                                  </div>
                                )}
                              </div>
                            </div>

                            <button
                              type="button"
                              onClick={() =>
                                setExpandedId(isExpanded ? null : tweak.id)
                              }
                              className="h-8 px-2.5 rounded-[4px] text-[13px] text-[#B0BCBE] hover:text-[#F1F5F4] hover:bg-white/[0.06] flex items-center gap-1 shrink-0 cursor-pointer transition-colors duration-140"
                            >
                              <span>Details</span>
                              {isExpanded ? (
                                <ChevronDown className="w-4 h-4" strokeWidth={1.5} />
                              ) : (
                                <ChevronRight className="w-4 h-4" strokeWidth={1.5} />
                              )}
                            </button>
                          </div>

                          {isExpanded && (
                            <div className="px-4 py-3 border-t border-white/[0.06] bg-black/25 space-y-2.5 font-mono-code text-[13.5px] leading-[1.55]">
                              <div className="text-[#8C999C]">
                                {tweak.technical_summary}
                              </div>
                              {tweak.action_diffs.map((diff, idx) => (
                                <div
                                  key={`${tweak.id}-diff-${idx}`}
                                  className="pt-2 border-t border-white/[0.05] first:border-t-0 first:pt-0"
                                >
                                  <div className="text-[#F1F5F4] break-all">
                                    {diff.target}
                                  </div>
                                  <div className="text-[#B0BCBE] mt-0.5">
                                    Current: {diff.current_value} {" -> "} Planned:{" "}
                                    {diff.planned_value}
                                    {diff.already_applied ? " (no change needed)" : ""}
                                  </div>
                                </div>
                              ))}
                            </div>
                          )}
                        </div>
                      );
                    })}
                  </div>
                </section>
              );
            })}
          </div>
        )}
      </div>

      {/* Docked Bottom Summary Bar */}
      <footer className="h-[58px] shrink-0 px-8 border-t border-white/[0.06] bg-[rgba(12,16,17,0.45)] flex items-center justify-between gap-4">
        <div className="flex items-center gap-4 min-w-0">
          <button
            type="button"
            onClick={onBack}
            className="h-9 px-3.5 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13.5px] font-medium flex items-center gap-2 transition-colors duration-140 cursor-pointer shrink-0"
          >
            <ArrowLeft className="w-4 h-4 shrink-0" strokeWidth={1.5} />
            <span>Back</span>
          </button>

          <span className="text-[13.5px] text-[#B0BCBE] tabular-nums truncate">
            <span className="text-[#F1F5F4] font-medium">
              {selectedTweaks.length} selected
            </span>
            {` · ${alreadyAppliedCount} already applied · ${rebootCount} ${
              rebootCount === 1 ? "requires reboot" : "require reboot"
            }`}
          </span>
        </div>

        <button
          type="button"
          disabled={selectedTweaks.length === 0}
          onClick={handleProceed}
          className="h-9 px-4 rounded-[4px] bg-[#7FA68F] hover:bg-[#90B6A0] text-[#0E1412] text-[13.5px] font-semibold flex items-center gap-2 transition-colors duration-140 cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed shrink-0"
        >
          <span>{dryRun ? "Preview Dry-Run" : "Continue to Apply"}</span>
          <ArrowRight className="w-4 h-4 shrink-0" strokeWidth={1.75} />
        </button>
      </footer>

      {/* Advanced Tweak Confirmation Modal */}
      {showAdvancedModal && (
        <div
          className="fixed inset-0 z-50 bg-black/60 flex items-center justify-center p-6"
          onClick={(e) => {
            if (e.target === e.currentTarget) setShowAdvancedModal(false);
          }}
        >
          <div
            role="dialog"
            aria-modal="true"
            aria-labelledby="advanced-modal-title"
            className="w-full max-w-[540px] max-h-[calc(100vh-3rem)] flex flex-col bg-[#161D1E] border border-white/[0.14] rounded-[6px] p-6 gap-4"
          >
            <div className="flex items-start gap-3 shrink-0">
              <AlertTriangle
                className="w-5 h-5 text-[#E06C65] shrink-0 mt-0.5"
                strokeWidth={1.5}
              />
              <div>
                <h3
                  id="advanced-modal-title"
                  className="text-[17px] font-semibold text-[#F1F5F4]"
                >
                  Review Advanced tweaks before continuing
                </h3>
                <p className="text-[13.5px] leading-relaxed text-[#B0BCBE] mt-1">
                  You selected {advancedSelected.length} Advanced tweak(s). These can affect power draw, battery life, or game behavior on specific hardware. Every change stays reversible via JSON snapshot.
                </p>
              </div>
            </div>

            <div className="space-y-2 min-h-0 flex-1 overflow-y-auto">
              {advancedSelected.map((t) => (
                <div key={t.id} className="slate-row px-3.5 py-2.5">
                  <div className="text-[14.5px] font-medium text-[#F1F5F4]">
                    {t.name}
                  </div>
                  <div className="text-[13px] text-[#B0BCBE] mt-0.5">
                    {t.description}
                  </div>
                </div>
              ))}
            </div>

            <div className="flex items-center justify-end gap-2 pt-2 border-t border-white/[0.08] shrink-0">
              <button
                type="button"
                onClick={() => setShowAdvancedModal(false)}
                className="h-9 px-3.5 rounded-[4px] border border-white/[0.12] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13.5px] font-medium cursor-pointer"
              >
                Go back
              </button>
              <button
                type="button"
                onClick={() => {
                  setShowAdvancedModal(false);
                  onContinue();
                }}
                className="h-9 px-4 rounded-[4px] bg-[#7FA68F] hover:bg-[#90B6A0] text-[#0E1412] text-[13.5px] font-semibold cursor-pointer"
              >
                I understand, continue
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
