import { useCallback, useEffect, useRef, useState } from "react";
import {
  Check,
  ChevronDown,
  ChevronRight,
  Clock,
  Copy,
  ExternalLink,
  FlaskConical,
  FolderOpen,
  History,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import {
  collectDiagnosticInfo,
  deleteSnapshot,
  getSystemRestoreStatus,
  getVesperaDataPath,
  launchSystemRestoreUi,
  listSnapshots,
  openVesperaFolder,
  revertSnapshot,
  simulateVerificationFlow,
} from "../lib/tauri";
import type { ElevationStatus } from "../types/hardware";
import type {
  RevertReport,
  Snapshot,
  SnapshotItem,
  SystemRestoreStatus,
  VerificationState,
} from "../types/safety";

export interface AppNotice {
  tone: "info" | "warn" | "error";
  text: string;
}

interface SafetyViewProps {
  elevation: ElevationStatus | null;
  dryRun: boolean;
  verification: VerificationState | null;
  onVerificationChange: (next: VerificationState) => void;
  onNotify: (notice: AppNotice | null) => void;
  externalRevertReport?: RevertReport | null;
  onClearExternalRevertReport?: () => void;
}

function summarizeItem(item: SnapshotItem): {
  title: string;
  target: string;
  action: string;
} {
  switch (item.kind) {
    case "registry":
      return {
        title: "Registry value",
        target: `${item.hive}\\${item.path}\\${item.name || "(Default)"}`,
        action: item.existed
          ? `Original: ${item.value_type ?? "UNKNOWN"} = ${item.value_data ?? ""}`
          : "Did not exist before — revert deletes this value",
      };
    case "service":
      return {
        title: "Windows service",
        target: item.name,
        action: `Original startup type: ${item.original_start_type}`,
      };
    case "dns":
      return {
        title: "DNS configuration",
        target: item.interface_alias,
        action: item.dhcp
          ? "Original: DHCP (automatic)"
          : `Original servers: ${item.servers.join(", ")}`,
      };
    case "nic_property":
      return {
        title: "Adapter property",
        target: `${item.interface_alias} · ${item.display_name}`,
        action: `Original ${item.keyword} = ${item.original_value}`,
      };
    case "power_cfg":
      return {
        title: "Power configuration",
        target: `powercfg · ${item.setting}`,
        action: `Original value: ${item.original_value}`,
      };
  }
}

export function SafetyView({
  elevation,
  dryRun,
  verification,
  onVerificationChange,
  onNotify,
  externalRevertReport,
  onClearExternalRevertReport,
}: SafetyViewProps) {
  const [snapshots, setSnapshots] = useState<Snapshot[]>([]);
  const [restoreStatus, setRestoreStatus] =
    useState<SystemRestoreStatus | null>(null);
  const [dataPath, setDataPath] = useState<string>("%APPDATA%\\Vespera");
  const [loading, setLoading] = useState<boolean>(true);
  const [busy, setBusy] = useState<boolean>(false);
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const [confirmRevertId, setConfirmRevertId] = useState<string | null>(null);
  const [revertReport, setRevertReport] = useState<RevertReport | null>(null);
  const [copyingDiag, setCopyingDiag] = useState<boolean>(false);
  const [copiedDiag, setCopiedDiag] = useState<boolean>(false);

  const mountedRef = useRef(true);
  const refreshSeqRef = useRef(0);
  const busyInFlightRef = useRef(false);
  const copyTimerRef = useRef<number | null>(null);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
    };
  }, []);

  useEffect(() => {
    if (!confirmRevertId) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setConfirmRevertId(null);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [confirmRevertId]);

  const activeReport = revertReport ?? externalRevertReport ?? null;
  const isUnElevated = elevation !== null && !elevation.is_elevated;
  const effectiveDryRun = dryRun || isUnElevated;

  const refresh = useCallback(async () => {
    const seq = ++refreshSeqRef.current;
    setLoading(true);
    try {
      const [snaps, sr, path] = await Promise.all([
        listSnapshots(),
        getSystemRestoreStatus(),
        getVesperaDataPath(),
      ]);
      if (!mountedRef.current || seq !== refreshSeqRef.current) return;
      setSnapshots(snaps);
      setRestoreStatus(sr);
      setDataPath(path);
    } catch (err) {
      if (!mountedRef.current || seq !== refreshSeqRef.current) return;
      onNotify({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      if (mountedRef.current && seq === refreshSeqRef.current) {
        setLoading(false);
      }
    }
  }, [onNotify]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const handleSimulate = async () => {
    if (busyInFlightRef.current) return;
    busyInFlightRef.current = true;
    setBusy(true);
    try {
      const [snapshot, nextState] = await simulateVerificationFlow();
      if (!mountedRef.current) return;
      onVerificationChange(nextState);
      setExpandedId(snapshot.id);
      await refresh();
      if (!mountedRef.current) return;
      onNotify({
        tone: "info",
        text: `Created simulated snapshot ${snapshot.id} (read-only capture of 4 harmless items) and activated the post-reboot verification banner.`,
      });
    } catch (err) {
      if (!mountedRef.current) return;
      onNotify({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      busyInFlightRef.current = false;
      if (mountedRef.current) setBusy(false);
    }
  };

  const handleRevert = async (snapshot: Snapshot) => {
    if (busyInFlightRef.current) return;
    busyInFlightRef.current = true;
    setBusy(true);
    setConfirmRevertId(null);
    if (onClearExternalRevertReport) onClearExternalRevertReport();
    try {
      const report = await revertSnapshot(snapshot.id, effectiveDryRun);
      if (!mountedRef.current) return;
      setRevertReport(report);
      onNotify({
        tone: "info",
        text: report.dry_run
          ? `Dry-Run revert plan generated for ${snapshot.id} (${report.entries.length} items). No OS settings were modified.`
          : `Live revert completed for ${snapshot.id} (${report.entries.length} items).`,
      });
    } catch (err) {
      if (!mountedRef.current) return;
      onNotify({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      busyInFlightRef.current = false;
      if (mountedRef.current) setBusy(false);
    }
  };

  const handleDelete = async (snapshot: Snapshot) => {
    if (busyInFlightRef.current) return;
    busyInFlightRef.current = true;
    setBusy(true);
    try {
      await deleteSnapshot(snapshot.id);
      if (!mountedRef.current) return;
      if (expandedId === snapshot.id) setExpandedId(null);
      if (revertReport?.snapshot_id === snapshot.id) setRevertReport(null);
      if (externalRevertReport?.snapshot_id === snapshot.id) {
        onClearExternalRevertReport?.();
      }
      await refresh();
      if (!mountedRef.current) return;
      onNotify({
        tone: "info",
        text: `Deleted snapshot ${snapshot.id}.`,
      });
    } catch (err) {
      if (!mountedRef.current) return;
      onNotify({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      busyInFlightRef.current = false;
      if (mountedRef.current) setBusy(false);
    }
  };

  const handleOpenFolder = async () => {
    try {
      await openVesperaFolder();
    } catch (err) {
      onNotify({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    }
  };

  const handleOpenSystemRestore = async () => {
    try {
      await launchSystemRestoreUi();
    } catch (err) {
      onNotify({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    }
  };

  const handleCopyDiagnostics = async () => {
    if (copyingDiag) return;
    setCopyingDiag(true);
    try {
      const markdown = await collectDiagnosticInfo(effectiveDryRun);
      await navigator.clipboard.writeText(markdown);
      if (!mountedRef.current) return;
      setCopiedDiag(true);
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
      copyTimerRef.current = window.setTimeout(() => {
        if (mountedRef.current) setCopiedDiag(false);
      }, 2000);
      onNotify({
        tone: "info",
        text: "Copied sanitized diagnostic info to clipboard.",
      });
    } catch (err) {
      if (!mountedRef.current) return;
      onNotify({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      if (mountedRef.current) setCopyingDiag(false);
    }
  };

  return (
    <div className="h-full flex flex-col min-h-0">
      {/* Header */}
      <div className="shrink-0 px-8 pt-6 pb-5 border-b border-white/[0.06] flex flex-wrap items-start justify-between gap-4">
        <div>
          <div className="text-[13px] text-[#8C999C] mb-1">
            Dual safety net &amp; rollback
          </div>
          <h1 className="text-[22px] leading-7 font-semibold text-[#F1F5F4] tracking-[-0.01em]">
            Rollback &amp; safety
          </h1>
          <p className="text-[13.5px] text-[#B0BCBE] mt-1">
            JSON pre-change snapshots paired with Windows System Restore and post-reboot verification.
          </p>
        </div>

        <button
          type="button"
          onClick={() => void refresh()}
          disabled={loading || busy}
          className="h-8 px-3 rounded-[4px] text-[13.5px] font-medium text-[#B0BCBE] hover:text-[#F1F5F4] hover:bg-white/[0.06] flex items-center gap-1.5 transition-colors duration-140 cursor-pointer disabled:opacity-50"
        >
          <RefreshCw
            className={`w-4 h-4 shrink-0 ${loading ? "animate-spin" : ""}`}
            strokeWidth={1.5}
          />
          <span>Refresh</span>
        </button>
      </div>

      {/* Main Two-Column Body */}
      <div className="flex-1 min-h-0 overflow-y-auto px-8 py-6">
        <div className="grid grid-cols-1 xl:grid-cols-2 gap-6 items-start">
          {/* LEFT COLUMN: Saved JSON Snapshots + Optional Revert Report */}
          <div className="min-w-0">
            <section aria-labelledby="snapshots-heading">
              <div className="flex items-baseline justify-between mb-3">
                <h2
                  id="snapshots-heading"
                  className="text-[17px] leading-6 font-semibold text-[#F1F5F4]"
                >
                  Saved JSON snapshots
                </h2>
                <span className="text-[13px] text-[#8C999C] tabular-nums">
                  {snapshots.length} saved
                </span>
              </div>

              {loading ? (
                <div className="slate-row px-4 py-5 text-[14px] text-[#B0BCBE] flex items-center gap-2.5">
                  <RefreshCw className="w-4 h-4 animate-spin text-[#7FA68F]" strokeWidth={1.5} />
                  <span>Loading snapshots…</span>
                </div>
              ) : snapshots.length === 0 ? (
                <div className="slate-row px-4 py-6 flex items-start gap-3">
                  <History
                    className="w-[18px] h-[18px] text-[#8C999C] shrink-0 mt-0.5"
                    strokeWidth={1.5}
                  />
                  <div>
                    <div className="text-[15px] font-medium text-[#F1F5F4]">
                      No snapshots yet
                    </div>
                    <p className="text-[13.5px] leading-relaxed text-[#B0BCBE] mt-1">
                      Vespera captures a snapshot automatically before applying optimizations. Use the simulator on the right to test the full safety flow without changing Windows.
                    </p>
                  </div>
                </div>
              ) : (
                <div className="space-y-2">
                  {snapshots.map((snap) => {
                    const isExpanded = expandedId === snap.id;
                    const confirming = confirmRevertId === snap.id;
                    const isZeroItem =
                      snap.tweak_count === 0 || snap.items.length === 0;

                    return (
                      <div key={snap.id} className="slate-row overflow-hidden">
                        <div className="px-4 py-3.5 flex flex-wrap items-center justify-between gap-3">
                          <button
                            type="button"
                            onClick={() =>
                              setExpandedId(isExpanded ? null : snap.id)
                            }
                            className="flex items-start gap-2.5 min-w-0 flex-1 text-left cursor-pointer"
                          >
                            {isExpanded ? (
                              <ChevronDown
                                className="w-4 h-4 text-[#B0BCBE] shrink-0 mt-1"
                                strokeWidth={1.5}
                              />
                            ) : (
                              <ChevronRight
                                className="w-4 h-4 text-[#B0BCBE] shrink-0 mt-1"
                                strokeWidth={1.5}
                              />
                            )}
                            <div className="min-w-0">
                              <div className="text-[15px] font-medium text-[#F1F5F4] truncate">
                                {snap.label}
                              </div>
                              <div className="text-[13px] text-[#8C999C] tabular-nums mt-0.5">
                                {new Date(snap.created_at).toLocaleString()}
                                {` · ${snap.tweak_count} items`}
                                {snap.restore_point_seq !== null
                                  ? ` · RP #${snap.restore_point_seq}`
                                  : ""}
                                {snap.simulated ? " · Simulated" : ""}
                              </div>
                            </div>
                          </button>

                          <div className="flex items-center gap-2 shrink-0">
                            {confirming ? (
                              <>
                                <button
                                  type="button"
                                  disabled={busy}
                                  onClick={() => void handleRevert(snap)}
                                  className="h-8 px-3 rounded-[4px] bg-[#7FA68F] hover:bg-[#90B6A0] text-[#0E1412] text-[13px] font-semibold cursor-pointer disabled:opacity-50"
                                >
                                  {effectiveDryRun
                                    ? "Preview revert"
                                    : "Confirm revert"}
                                </button>
                                <button
                                  type="button"
                                  onClick={() => setConfirmRevertId(null)}
                                  className="h-8 px-2.5 rounded-[4px] text-[13px] text-[#B0BCBE] hover:text-[#F1F5F4] hover:bg-white/[0.06] cursor-pointer"
                                >
                                  Cancel
                                </button>
                              </>
                            ) : (
                              <>
                                {isZeroItem ? (
                                  <button
                                    type="button"
                                    disabled={busy}
                                    onClick={() => void handleOpenSystemRestore()}
                                    className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium flex items-center gap-1.5 transition-colors duration-140 cursor-pointer disabled:opacity-50"
                                  >
                                    <ExternalLink
                                      className="w-3.5 h-3.5 text-[#B0BCBE]"
                                      strokeWidth={1.5}
                                    />
                                    <span>System Restore</span>
                                  </button>
                                ) : (
                                  <button
                                    type="button"
                                    disabled={busy}
                                    onClick={() => setConfirmRevertId(snap.id)}
                                    className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium flex items-center gap-1.5 transition-colors duration-140 cursor-pointer disabled:opacity-50"
                                  >
                                    <RotateCcw
                                      className="w-3.5 h-3.5 text-[#B0BCBE]"
                                      strokeWidth={1.5}
                                    />
                                    <span>Revert</span>
                                  </button>
                                )}
                                <button
                                  type="button"
                                  aria-label={`Delete snapshot ${snap.label}`}
                                  disabled={busy}
                                  onClick={() => void handleDelete(snap)}
                                  className="h-8 w-8 rounded-[4px] text-[#8C999C] hover:text-[#E06C65] hover:bg-white/[0.06] flex items-center justify-center transition-colors duration-140 cursor-pointer disabled:opacity-50"
                                >
                                  <Trash2 className="w-4 h-4" strokeWidth={1.5} />
                                </button>
                              </>
                            )}
                          </div>
                        </div>

                        {isExpanded && (
                          <div className="px-4 pb-3.5 pt-2.5 border-t border-white/[0.06] bg-black/20 space-y-2.5">
                            {snap.items.length === 0 ? (
                              <div className="text-[13.5px] leading-[1.55] text-[#B0BCBE]">
                                No registry or service tweak items were captured in this snapshot (restore-point-only record, e.g. from a pre-driver update). Use Windows System Restore (<span className="font-mono-code">rstrui.exe</span>) to roll back.
                              </div>
                            ) : (
                              snap.items.map((item, idx) => {
                                const s = summarizeItem(item);
                                return (
                                  <div
                                    key={`${snap.id}-item-${idx}`}
                                    className="pb-2.5 border-b border-white/[0.06] last:border-b-0 last:pb-0 text-[13.5px] leading-[1.55]"
                                  >
                                    <div className="text-[#8C999C] font-medium">
                                      {s.title}
                                    </div>
                                    <div className="font-mono-code text-[#F1F5F4] break-all mt-0.5">
                                      {s.target}
                                    </div>
                                    <div className="text-[#B0BCBE] mt-0.5">
                                      {s.action}
                                    </div>
                                  </div>
                                );
                              })
                            )}
                          </div>
                        )}
                      </div>
                    );
                  })}
                </div>
              )}
            </section>

            {/* Revert Plan / Execution Log Output */}
            {activeReport && (
              <section aria-labelledby="revert-report-heading" className="mt-7">
                <div className="flex items-baseline justify-between mb-3">
                  <h2
                    id="revert-report-heading"
                    className="text-[17px] leading-6 font-semibold text-[#F1F5F4]"
                  >
                    {activeReport.dry_run
                      ? "Revert preview (Dry-Run)"
                      : "Revert result log"}
                  </h2>
                  <button
                    type="button"
                    onClick={() => {
                      setRevertReport(null);
                      if (onClearExternalRevertReport)
                        onClearExternalRevertReport();
                    }}
                    className="text-[13px] text-[#8C999C] hover:text-[#F1F5F4] cursor-pointer"
                  >
                    Clear log
                  </button>
                </div>

                <div className="slate-row px-4 py-3.5 space-y-3 font-mono-code text-[13.5px] leading-[1.55]">
                  {activeReport.entries.map((entry, idx) => (
                    <div
                      key={`${activeReport.snapshot_id}-${idx}`}
                      className="pb-2.5 border-b border-white/[0.06] last:border-b-0 last:pb-0"
                    >
                      <div>
                        <span
                          className={
                            entry.status === "ERROR"
                              ? "text-[#E06C65]"
                              : entry.status === "OK"
                              ? "text-[#7FA68F]"
                              : "text-[#B0BCBE]"
                          }
                        >
                          [{entry.status}]
                        </span>{" "}
                        <span className="text-[#F1F5F4] break-all">
                          {entry.item_summary}
                        </span>
                      </div>
                      <div className="text-[#B0BCBE] mt-1 pl-2 break-words">
                        {entry.detail}
                      </div>
                    </div>
                  ))}
                </div>
              </section>
            )}
          </div>

          {/* RIGHT COLUMN: System Restore Status & Dev-Mode Test Controls */}
          <div className="min-w-0">
            <section aria-labelledby="system-restore-heading">
              <div className="flex items-baseline justify-between mb-3">
                <h2
                  id="system-restore-heading"
                  className="text-[17px] leading-6 font-semibold text-[#F1F5F4]"
                >
                  System Restore protection
                </h2>
                <span className="text-[13px] text-[#8C999C]">Drive C:\</span>
              </div>

              <div className="space-y-2">
                <div className="slate-row px-4 min-h-[72px] py-3 flex items-center justify-between gap-4">
                  <div className="flex items-start gap-3 min-w-0">
                    <ShieldCheck
                      className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                      strokeWidth={1.5}
                    />
                    <div className="min-w-0">
                      <div className="text-[15px] font-medium text-[#F1F5F4]">
                        Windows System Protection
                      </div>
                      <div className="text-[13.5px] text-[#B0BCBE] mt-0.5">
                        {restoreStatus?.status_note ?? "Checking…"}
                      </div>
                    </div>
                  </div>
                  <span className="text-[14px] text-[#F1F5F4] shrink-0 tabular-nums">
                    {restoreStatus?.protection_enabled ? "Enabled" : "Unknown"}
                  </span>
                </div>

                <div className="slate-row px-4 min-h-[72px] py-3 flex items-center justify-between gap-4">
                  <div className="flex items-start gap-3 min-w-0">
                    <Clock
                      className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                      strokeWidth={1.5}
                    />
                    <div className="min-w-0">
                      <div className="text-[15px] font-medium text-[#F1F5F4]">
                        Post-reboot verification
                      </div>
                      <div className="text-[13.5px] text-[#B0BCBE] mt-0.5 tabular-nums">
                        {verification?.pending
                          ? verification.reboot_detected
                            ? `Pending check after reboot (${verification.pending.snapshot_id})`
                            : `Waiting for next reboot (${verification.pending.snapshot_id})`
                          : "No pending verification"}
                      </div>
                    </div>
                  </div>
                  <span className="text-[13.5px] text-[#8C999C] shrink-0">
                    {verification?.pending
                      ? verification.pending.simulated
                        ? "Simulated"
                        : "Active"
                      : "Idle"}
                  </span>
                </div>

                <div className="slate-row-interactive px-4 min-h-[72px] py-3 flex items-center justify-between gap-4">
                  <div className="flex items-start gap-3 min-w-0">
                    <FolderOpen
                      className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                      strokeWidth={1.5}
                    />
                    <div className="min-w-0">
                      <div className="text-[15px] font-medium text-[#F1F5F4]">
                        Local safety storage
                      </div>
                      <div className="text-[13px] font-mono-code text-[#B0BCBE] truncate mt-0.5">
                        {dataPath}
                      </div>
                    </div>
                  </div>
                  <button
                    type="button"
                    onClick={() => void handleOpenFolder()}
                    className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium shrink-0 transition-colors duration-140 cursor-pointer"
                  >
                    Open folder
                  </button>
                </div>

                <div className="slate-row-interactive px-4 min-h-[72px] py-3 flex items-center justify-between gap-4">
                  <div className="flex items-start gap-3 min-w-0">
                    <ExternalLink
                      className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                      strokeWidth={1.5}
                    />
                    <div className="min-w-0">
                      <div className="text-[15px] font-medium text-[#F1F5F4]">
                        Windows System Restore
                      </div>
                      <div className="text-[13.5px] text-[#B0BCBE] mt-0.5">
                        Launch the native Windows recovery wizard (rstrui.exe).
                      </div>
                    </div>
                  </div>
                  <button
                    type="button"
                    onClick={() => void handleOpenSystemRestore()}
                    className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium shrink-0 transition-colors duration-140 cursor-pointer"
                  >
                    Launch rstrui
                  </button>
                </div>

                <div className="slate-row-interactive px-4 min-h-[72px] py-3 flex items-center justify-between gap-4">
                  <div className="flex items-start gap-3 min-w-0">
                    <Copy
                      className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                      strokeWidth={1.5}
                    />
                    <div className="min-w-0">
                      <div className="text-[15px] font-medium text-[#F1F5F4]">
                        Diagnostic bundle
                      </div>
                      <div className="text-[13.5px] text-[#B0BCBE] mt-0.5">
                        Copy sanitized Markdown info for GitHub bug reports.
                      </div>
                    </div>
                  </div>
                  <button
                    type="button"
                    disabled={copyingDiag}
                    onClick={() => void handleCopyDiagnostics()}
                    className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium inline-flex items-center gap-1.5 shrink-0 transition-colors duration-140 cursor-pointer disabled:opacity-50"
                  >
                    {copiedDiag ? (
                      <>
                        <Check
                          className="w-3.5 h-3.5 text-[#7FA68F]"
                          strokeWidth={2}
                        />
                        <span>Copied</span>
                      </>
                    ) : (
                      <>
                        <Copy
                          className="w-3.5 h-3.5 text-[#B0BCBE]"
                          strokeWidth={1.5}
                        />
                        <span>Copy diagnostic info</span>
                      </>
                    )}
                  </button>
                </div>
              </div>
            </section>

            {/* Dev-Mode Safe Simulation Controls — 28px gap above */}
            <section aria-labelledby="simulation-heading" className="mt-7">
              <div className="flex items-baseline justify-between mb-3">
                <h2
                  id="simulation-heading"
                  className="text-[17px] leading-6 font-semibold text-[#F1F5F4]"
                >
                  Safe test controls
                </h2>
                <span className="text-[13px] text-[#8C999C]">
                  Read-only
                </span>
              </div>

              <div className="slate-row px-4 py-4 flex flex-wrap items-center justify-between gap-4">
                <div className="flex items-start gap-3 min-w-0 flex-1">
                  <FlaskConical
                    className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                    strokeWidth={1.5}
                  />
                  <div className="min-w-0">
                    <div className="text-[15px] font-medium text-[#F1F5F4]">
                      Simulate optimization snapshot &amp; post-reboot check
                    </div>
                    <p className="text-[13.5px] leading-relaxed text-[#B0BCBE] mt-0.5">
                      Captures 4 harmless read-only keys/services to a real JSON snapshot and activates the post-reboot verification banner. Zero Windows settings or real restore points are modified.
                    </p>
                  </div>
                </div>

                {/* Demoted to neutral secondary button */}
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void handleSimulate()}
                  className="h-9 px-4 rounded-[4px] bg-white/[0.06] hover:bg-white/[0.10] border border-white/[0.12] text-[#F1F5F4] text-[13.5px] font-medium transition-colors duration-140 cursor-pointer disabled:opacity-50 shrink-0"
                >
                  Simulate snapshot &amp; reboot check
                </button>
              </div>
            </section>
          </div>
        </div>
      </div>
    </div>
  );
}
