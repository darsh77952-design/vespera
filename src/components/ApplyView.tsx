import { useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowLeft,
  Check,
  ChevronRight,
  Copy,
  FolderOpen,
  Info,
  Play,
  RefreshCw,
  ShieldCheck,
} from "lucide-react";
import { openLogsFolder } from "../lib/tauri";
import type { ElevationStatus, NavSection } from "../types/hardware";
import type { ApplyReport, EvaluatedTweak } from "../types/catalog";
import type { AppNotice } from "./SafetyView";

interface ApplyViewProps {
  selectedTweaks: EvaluatedTweak[];
  elevation: ElevationStatus | null;
  dryRun: boolean;
  onToggleDryRun: () => void;
  report: ApplyReport | null;
  running: boolean;
  error: string | null;
  onRun: (runDryRun: boolean) => void;
  onStepSelect: (step: NavSection) => void;
  onBack: () => void;
  onOpenSafety: () => void;
  onNotify?: (notice: AppNotice | null) => void;
}

const WIZARD_STEPS: { id: NavSection; label: string }[] = [
  { id: "hardware", label: "1. Hardware profile" },
  { id: "questionnaire", label: "2. Usage & services" },
  { id: "review", label: "3. Review & presets" },
  { id: "apply", label: "4. Apply & log" },
];

type LogFilter = "all" | "active" | "skipped" | "errors";

function statusColor(status: string): string {
  switch (status) {
    case "OK":
      return "text-[#7FA68F]";
    case "ERROR":
      return "text-[#E06C65]";
    case "SKIP":
      return "text-[#8C999C]";
    default:
      return "text-[#B0BCBE]";
  }
}

function statusSortRank(status: string): number {
  switch (status) {
    case "ERROR":
      return 0;
    case "DRY-RUN":
    case "OK":
      return 1;
    default:
      return 2;
  }
}

export function ApplyView({
  selectedTweaks,
  elevation,
  dryRun,
  onToggleDryRun,
  report,
  running,
  error,
  onRun,
  onStepSelect,
  onBack,
  onOpenSafety,
  onNotify,
}: ApplyViewProps) {
  const [copied, setCopied] = useState(false);
  const [filter, setFilter] = useState<LogFilter>("all");
  const copyTimerRef = useRef<number | null>(null);

  useEffect(() => {
    setFilter("all");
  }, [report]);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
    };
  }, []);

  const isUnElevated = elevation !== null && !elevation.is_elevated;
  const effectiveDryRun = dryRun || isUnElevated;
  const pendingReboot = selectedTweaks.some(
    (t) => t.reboot_required && !t.already_applied
  );

  // Sort Errors & Planned/Applied above Skipped entries
  const sortedEntries = useMemo(() => {
    if (!report) return [];
    return [...report.entries].sort(
      (a, b) => statusSortRank(a.status) - statusSortRank(b.status)
    );
  }, [report]);

  const filteredEntries = useMemo(() => {
    return sortedEntries.filter((e) => {
      if (filter === "errors") return e.status === "ERROR";
      if (filter === "active") return e.status === "DRY-RUN" || e.status === "OK";
      if (filter === "skipped") return e.status === "SKIP";
      return true;
    });
  }, [sortedEntries, filter]);

  const activeLabel = report?.dry_run ? "Planned" : "Applied";
  const countErrors = sortedEntries.filter((e) => e.status === "ERROR").length;
  const countActive = sortedEntries.filter(
    (e) => e.status === "DRY-RUN" || e.status === "OK"
  ).length;
  const countSkipped = sortedEntries.filter((e) => e.status === "SKIP").length;

  const handleCopyLog = async () => {
    if (!report) return;
    const text = filteredEntries
      .map((e) => `[${e.status}] ${e.tweak_name} | ${e.target} | ${e.detail}`)
      .join("\n");
    try {
      await navigator.clipboard.writeText(text);
      setCopied(true);
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
      copyTimerRef.current = window.setTimeout(() => {
        setCopied(false);
        copyTimerRef.current = null;
      }, 1800);
    } catch {
      onNotify?.({
        tone: "warn",
        text: "Could not copy log to clipboard.",
      });
    }
  };

  const handleOpenLogs = async () => {
    try {
      await openLogsFolder();
    } catch (err) {
      onNotify?.({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    }
  };

  return (
    <div className="h-full flex flex-col min-h-0">
      {/* Header */}
      <div className="shrink-0 px-8 pt-6 pb-5 border-b border-white/[0.06] space-y-2">
        <nav
          aria-label="Setup steps"
          className="flex flex-wrap items-center gap-1.5 text-[13px]"
        >
          {WIZARD_STEPS.map((step, idx) => {
            const isCurrent = step.id === "apply";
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
          Apply &amp; execution log
        </h1>
        <p className="text-[13.5px] text-[#B0BCBE]">
          {effectiveDryRun
            ? "Dry-Run is active — running below simulates every action against live Windows values without making any changes."
            : "Live elevated mode — Vespera will capture a JSON snapshot and create a System Restore point before modifying settings."}
        </p>
      </div>

      {/* Body */}
      <div className="flex-1 min-h-0 overflow-y-auto px-8 py-6 space-y-7">
        {/* Reboot reminder banner after a live run (never auto-reboots) */}
        {report && !report.dry_run && report.reboot_required && (
          <div className="px-4 py-3 rounded-[6px] border border-[rgba(127,166,143,0.40)] bg-[rgba(127,166,143,0.10)] flex items-center gap-3 text-[13.5px] text-[#F1F5F4]">
            <Info className="w-4 h-4 text-[#7FA68F] shrink-0" strokeWidth={1.5} />
            <span>
              One or more applied changes require a restart to take full effect. Restart Windows manually when you are ready — Vespera will check in after your reboot.
            </span>
          </div>
        )}

        {/* Summary Row Tiles */}
        <div className="grid grid-cols-1 md:grid-cols-3 gap-2">
          <div className="slate-row px-4 py-3.5">
            <div className="text-[13px] text-[#8C999C]">Selected tweaks</div>
            <div className="text-[18px] font-semibold text-[#F1F5F4] tabular-nums mt-0.5">
              {selectedTweaks.length}
            </div>
            <div className="text-[13px] text-[#B0BCBE] mt-0.5">
              {pendingReboot
                ? "Includes changes requiring reboot"
                : "No reboot expected"}
            </div>
          </div>

          <div className="slate-row px-4 py-3.5">
            <div className="text-[13px] text-[#8C999C]">Execution mode</div>
            <div className="text-[18px] font-semibold text-[#F1F5F4] mt-0.5">
              {effectiveDryRun ? "Dry-Run simulation" : "Live apply"}
            </div>
            {isUnElevated ? (
              <div className="text-[13px] text-[#B0BCBE] mt-0.5">
                Locked to Dry-Run (standard privilege)
              </div>
            ) : (
              <label className="mt-1 flex items-center gap-2 text-[13px] text-[#B0BCBE] cursor-pointer select-none">
                <input
                  type="checkbox"
                  checked={dryRun}
                  onChange={onToggleDryRun}
                  className="accent-[#7FA68F] w-3.5 h-3.5 cursor-pointer"
                />
                <span>Simulate with Dry-Run first</span>
              </label>
            )}
          </div>

          <div className="slate-row px-4 py-3.5">
            <div className="text-[13px] text-[#8C999C]">Safety net</div>
            <div className="text-[18px] font-semibold text-[#F1F5F4] mt-0.5">
              {effectiveDryRun ? "No writes performed" : "Snapshot + Restore Point"}
            </div>
            <div className="text-[13px] text-[#B0BCBE] mt-0.5">
              {effectiveDryRun
                ? "Zero changes to registry, services, or restore points"
                : "Stored in %APPDATA%\\Vespera\\"}
            </div>
          </div>
        </div>

        {error && (
          <div className="slate-row px-4 py-3 text-[13.5px] text-[#E06C65]">
            {error}
          </div>
        )}

        {/* Log Output */}
        <section aria-labelledby="execution-log-heading">
          <div className="flex flex-wrap items-center justify-between gap-3 mb-3">
            <div className="flex flex-wrap items-baseline gap-4">
              <h2
                id="execution-log-heading"
                className="text-[17px] leading-6 font-semibold text-[#F1F5F4]"
              >
                Execution log
              </h2>

              {report && (
                <div
                  role="tablist"
                  aria-label="Filter log entries"
                  className="flex items-center gap-3 text-[13px]"
                >
                  {(
                    [
                      { id: "all", label: `All (${sortedEntries.length})` },
                      { id: "active", label: `${activeLabel} (${countActive})` },
                      { id: "skipped", label: `Skipped (${countSkipped})` },
                      { id: "errors", label: `Errors (${countErrors})` },
                    ] as const
                  ).map((tab) => (
                    <button
                      key={tab.id}
                      type="button"
                      role="tab"
                      aria-selected={filter === tab.id}
                      onClick={() => setFilter(tab.id)}
                      className={`pb-0.5 border-b-[2px] tabular-nums transition-colors duration-140 cursor-pointer ${
                        filter === tab.id
                          ? "border-[#7FA68F] text-[#F1F5F4] font-medium"
                          : "border-transparent text-[#8C999C] hover:text-[#B0BCBE]"
                      }`}
                    >
                      {tab.label}
                    </button>
                  ))}
                </div>
              )}
            </div>

            <div className="flex flex-wrap items-center gap-2">
              {report && (
                <button
                  type="button"
                  onClick={() => void handleCopyLog()}
                  className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium flex items-center gap-1.5 cursor-pointer"
                >
                  {copied ? (
                    <Check className="w-3.5 h-3.5 text-[#7FA68F]" strokeWidth={2} />
                  ) : (
                    <Copy className="w-3.5 h-3.5 text-[#B0BCBE]" strokeWidth={1.5} />
                  )}
                  <span>{copied ? "Copied" : "Copy log"}</span>
                </button>
              )}

              <button
                type="button"
                onClick={() => void handleOpenLogs()}
                className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium flex items-center gap-1.5 cursor-pointer"
              >
                <FolderOpen className="w-3.5 h-3.5 text-[#B0BCBE]" strokeWidth={1.5} />
                <span>Open logs folder</span>
              </button>

              <button
                type="button"
                onClick={onOpenSafety}
                className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium flex items-center gap-1.5 cursor-pointer"
              >
                <ShieldCheck className="w-3.5 h-3.5 text-[#B0BCBE]" strokeWidth={1.5} />
                <span>Open Safety tab</span>
              </button>
            </div>
          </div>

          {!report ? (
            <div className="slate-row px-4 py-6 text-[13.5px] leading-relaxed text-[#B0BCBE]">
              Click{" "}
              <span className="text-[#F1F5F4] font-medium">
                {effectiveDryRun ? "Run Dry-Run Preview" : "Apply Selected Tweaks"}
              </span>{" "}
              below to inspect exact live{" "}
              <span className="font-mono-code">Current -&gt; Planned</span> entries for all{" "}
              {selectedTweaks.length} selected tweak(s).
            </div>
          ) : (
            <div className="space-y-3">
              {report.forced_dry_run_reason && (
                <div className="slate-row px-4 py-2.5 text-[13.5px] text-[#D99B52]">
                  {report.forced_dry_run_reason}
                </div>
              )}

              {report.restore_point_warning && (
                <div className="slate-row px-4 py-2.5 text-[13.5px] text-[#D99B52]">
                  System Restore point warning: {report.restore_point_warning}
                </div>
              )}

              <div className="slate-row px-5 py-4 space-y-3 font-mono-code text-[13.5px] leading-[1.55] max-h-[460px] overflow-y-auto">
                {filteredEntries.length === 0 ? (
                  <div className="text-[#B0BCBE]">
                    No entries match the current filter.
                  </div>
                ) : (
                  filteredEntries.map((entry, idx) => (
                    <div
                      key={`${entry.tweak_id}-${idx}`}
                      className="pb-2.5 border-b border-white/[0.06] last:border-b-0 last:pb-0"
                    >
                      <div>
                        <span className={statusColor(entry.status)}>
                          [{entry.status}]
                        </span>{" "}
                        <span className="text-[#F1F5F4]">{entry.tweak_name}</span>
                      </div>
                      <div className="text-[#8C999C] break-all mt-0.5 pl-2">
                        {entry.target}
                      </div>
                      <div className="text-[#B0BCBE] mt-0.5 pl-2 break-words">
                        {entry.detail}
                      </div>
                    </div>
                  ))
                )}
              </div>
            </div>
          )}
        </section>
      </div>

      {/* Docked Bottom Action Bar */}
      <footer className="h-[58px] shrink-0 px-8 border-t border-white/[0.06] bg-[rgba(12,16,17,0.45)] flex items-center justify-between gap-4">
        <button
          type="button"
          onClick={onBack}
          className="h-9 px-3.5 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13.5px] font-medium flex items-center gap-2 transition-colors duration-140 cursor-pointer shrink-0"
        >
          <ArrowLeft className="w-4 h-4 shrink-0" strokeWidth={1.5} />
          <span>Back to Review</span>
        </button>

        <div className="flex items-center gap-2 shrink-0">
          {!effectiveDryRun && (
            <button
              type="button"
              disabled={running || selectedTweaks.length === 0}
              onClick={() => onRun(true)}
              className="h-9 px-3.5 rounded-[4px] border border-white/[0.12] bg-white/[0.06] hover:bg-white/[0.10] text-[#F1F5F4] text-[13.5px] font-medium cursor-pointer disabled:opacity-45"
            >
              Dry-Run first
            </button>
          )}
          <button
            type="button"
            disabled={running || selectedTweaks.length === 0}
            onClick={() => onRun(effectiveDryRun)}
            className="h-9 px-4 rounded-[4px] bg-[#7FA68F] hover:bg-[#90B6A0] text-[#0E1412] text-[13.5px] font-semibold flex items-center gap-2 transition-colors duration-140 cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed"
          >
            {running ? (
              <RefreshCw className="w-4 h-4 animate-spin shrink-0" strokeWidth={1.75} />
            ) : (
              <Play className="w-4 h-4 shrink-0" strokeWidth={1.75} />
            )}
            <span>
              {running
                ? "Running…"
                : effectiveDryRun
                ? "Run Dry-Run Preview"
                : "Apply Selected Tweaks"}
            </span>
          </button>
        </div>
      </footer>
    </div>
  );
}
