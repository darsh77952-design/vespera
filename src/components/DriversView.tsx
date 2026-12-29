import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Download, ExternalLink, RefreshCw } from "lucide-react";
import {
  checkAndMatchDrivers,
  installDriverUpdates,
  isTauriRuntime,
  scanDrivers,
} from "../lib/tauri";
import type { ElevationStatus } from "../types/hardware";
import type {
  DriverInstallReport,
  DriverInventoryItem,
  DriverScanResult,
  PendingDriverUpdate,
} from "../types/system";
import type { AppNotice } from "./SafetyView";

interface DriversViewProps {
  elevation: ElevationStatus | null;
  dryRun: boolean;
  onNotify: (notice: AppNotice | null) => void;
  onRefreshVerification: () => Promise<void>;
}

function formatBytesMb(bytes: number): string {
  if (!bytes || bytes <= 0) return "Size unknown";
  const mb = bytes / (1024 * 1024);
  if (mb >= 1024) return `${(mb / 1024).toFixed(2)} GB`;
  if (mb < 0.1) return "<0.1 MB";
  return `${mb.toFixed(1)} MB`;
}

function logStatusColor(status: string): string {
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

export function DriversView({
  elevation,
  dryRun,
  onNotify,
  onRefreshVerification,
}: DriversViewProps) {
  const [scan, setScan] = useState<DriverScanResult | null>(null);
  const [drivers, setDrivers] = useState<DriverInventoryItem[]>([]);
  const [pendingUpdates, setPendingUpdates] = useState<
    PendingDriverUpdate[] | null
  >(null);
  const [unmatchedIds, setUnmatchedIds] = useState<Set<string>>(new Set());
  const [loading, setLoading] = useState(true);
  const [checkingWu, setCheckingWu] = useState(false);
  const [wuError, setWuError] = useState<string | null>(null);
  const [installingKey, setInstallingKey] = useState<string | null>(null);
  const [installReport, setInstallReport] =
    useState<DriverInstallReport | null>(null);

  const mountedRef = useRef(true);
  const scanSeqRef = useRef(0);
  const wuSeqRef = useRef(0);
  const installInFlightRef = useRef(false);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const isUnElevated = elevation !== null && !elevation.is_elevated;
  const effectiveDryRun = dryRun || isUnElevated;

  const runWuCheck = useCallback(async (localDrivers: DriverInventoryItem[]) => {
    const seq = ++wuSeqRef.current;
    setCheckingWu(true);
    setWuError(null);
    try {
      const matched = await checkAndMatchDrivers(localDrivers);
      if (!mountedRef.current || seq !== wuSeqRef.current) return;
      setDrivers(matched.drivers);
      setPendingUpdates(matched.pending_updates);
      setUnmatchedIds(
        new Set(matched.unmatched_updates.map((u) => u.update_id))
      );
    } catch (err) {
      if (!mountedRef.current || seq !== wuSeqRef.current) return;
      setWuError(err instanceof Error ? err.message : String(err));
      setPendingUpdates(null);
    } finally {
      if (mountedRef.current && seq === wuSeqRef.current) {
        setCheckingWu(false);
      }
    }
  }, []);

  const loadDrivers = useCallback(async () => {
    const seq = ++scanSeqRef.current;
    wuSeqRef.current += 1;
    setLoading(true);
    setWuError(null);
    setPendingUpdates(null);
    try {
      const data = await scanDrivers();
      if (!mountedRef.current || seq !== scanSeqRef.current) return;
      setScan(data);
      setDrivers(data.drivers);
      setLoading(false);
      // Automatically trigger non-blocking Windows Update driver check alongside local inventory
      void runWuCheck(data.drivers);
    } catch (err) {
      if (!mountedRef.current || seq !== scanSeqRef.current) return;
      setLoading(false);
      onNotify({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    }
  }, [onNotify, runWuCheck]);

  useEffect(() => {
    void loadDrivers();
  }, [loadDrivers]);

  const handleInstall = async (updateIds: string[], busyKey: string) => {
    if (updateIds.length === 0 || installInFlightRef.current) return;
    installInFlightRef.current = true;
    setInstallingKey(busyKey);
    try {
      const report = await installDriverUpdates(updateIds, effectiveDryRun);
      if (!mountedRef.current) return;
      setInstallReport(report);

      if (!report.dry_run) {
        const errors = report.entries.filter((e) => e.status === "ERROR").length;
        const ok = report.entries.filter((e) => e.status === "OK").length;
        onNotify({
          tone: errors > 0 ? "warn" : "info",
          text: `Windows Update driver install finished: ${ok} succeeded, ${errors} failed.${
            report.reboot_required ? " Restart required to finish activation." : ""
          }`,
        });
        if (report.reboot_required) {
          await onRefreshVerification();
        }
        if (mountedRef.current) {
          await runWuCheck(drivers);
        }
      }
    } catch (err) {
      if (!mountedRef.current) return;
      onNotify({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      installInFlightRef.current = false;
      if (mountedRef.current) setInstallingKey(null);
    }
  };

  const handleOpenLink = async (url: string) => {
    try {
      if (import.meta.env.DEV && !isTauriRuntime()) {
        onNotify({
          tone: "info",
          text: `[DEV MOCK] Would open external link: ${url}`,
        });
        return;
      }
      await openUrl(url);
    } catch (err) {
      if (!mountedRef.current) return;
      onNotify({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    }
  };

  const totalPending = pendingUpdates?.length ?? 0;
  const agingCount = useMemo(
    () => drivers.filter((d) => d.status === "aging").length,
    [drivers]
  );

  const summaryStatus = checkingWu ? (
    <span className="text-[13.5px] text-[#B0BCBE] flex items-center gap-2">
      <RefreshCw className="w-3.5 h-3.5 animate-spin text-[#7FA68F]" strokeWidth={1.5} />
      <span>Checking Windows Update for newer drivers…</span>
    </span>
  ) : wuError ? (
    <span className="text-[13.5px] text-[#D99B52]">
      Windows Update check unavailable
    </span>
  ) : pendingUpdates !== null && totalPending > 0 ? (
    <span className="text-[13.5px] text-[#7FA68F] font-medium tabular-nums">
      {totalPending} {totalPending === 1 ? "update" : "updates"} available
    </span>
  ) : pendingUpdates !== null ? (
    <span className="text-[13.5px] text-[#B0BCBE]">
      All checked drivers up to date
      {agingCount > 0 ? ` · ${agingCount} aging` : ""}
    </span>
  ) : null;

  return (
    <div className="h-full flex flex-col min-h-0">
      {/* Fixed Header with clean divider seam */}
      <div className="relative z-10 shrink-0 px-8 pt-6 pb-5 border-b border-white/[0.06] bg-[rgba(14,19,20,0.88)] flex flex-wrap items-start justify-between gap-4">
        <div>
          <div className="flex flex-wrap items-center gap-x-3 gap-y-1 mb-1">
            <span className="text-[13px] text-[#8C999C]">
              Windows Update &amp; official vendor sources
            </span>
            {summaryStatus && (
              <>
                <span className="text-[#8C999C]/50">·</span>
                {summaryStatus}
              </>
            )}
          </div>
          <h1 className="text-[22px] leading-7 font-semibold text-[#F1F5F4] tracking-[-0.01em]">
            Driver checker
          </h1>
          <p className="text-[13.5px] text-[#B0BCBE] mt-1">
            Detects pending official Microsoft Windows Update drivers and supports safe, restore-point-backed installs.
          </p>
        </div>

        <button
          type="button"
          disabled={loading || checkingWu || installingKey !== null}
          onClick={() => void loadDrivers()}
          className="h-8 px-3 rounded-[4px] text-[13.5px] font-medium text-[#B0BCBE] hover:text-[#F1F5F4] hover:bg-white/[0.06] flex items-center gap-1.5 cursor-pointer disabled:opacity-50"
        >
          <RefreshCw
            className={`w-4 h-4 ${loading || checkingWu ? "animate-spin" : ""}`}
            strokeWidth={1.5}
          />
          <span>Rescan</span>
        </button>
      </div>

      {/* Scrollable Body */}
      <div className="relative z-0 isolate flex-1 min-h-0 overflow-y-auto px-8 pt-4 pb-6">
        <div className="grid grid-cols-1 xl:grid-cols-[minmax(0,1.25fr)_minmax(0,0.95fr)] gap-6 items-start">
          {/* LEFT COLUMN: Installed Core Drivers */}
          <section className="min-w-0">
            <div className="flex items-baseline justify-between mb-3">
              <h2 className="text-[17px] leading-6 font-semibold text-[#F1F5F4]">
                Installed core drivers
              </h2>
              <span className="text-[13px] text-[#8C999C] tabular-nums">
                {loading && drivers.length === 0
                  ? "Scanning…"
                  : `${drivers.length} devices`}
              </span>
            </div>

            {loading && drivers.length === 0 ? (
              <div className="slate-row px-4 py-6 flex items-center gap-3 text-[14px] text-[#B0BCBE]">
                <RefreshCw
                  className="w-4 h-4 animate-spin text-[#7FA68F]"
                  strokeWidth={1.5}
                />
                <span>
                  Scanning signed GPU, network, audio, storage, and chipset drivers…
                </span>
              </div>
            ) : (
              <div className="space-y-2">
                {drivers.map((d, idx) => {
                  const upd = d.available_update;
                  const isInstalling =
                    upd !== null && installingKey === upd.update_id;

                  return (
                    <div
                      key={`${d.category}-${d.device_name}-${idx}`}
                      className={`px-4 py-3.5 rounded-[6px] border space-y-2.5 ${
                        d.status === "update_available"
                          ? "bg-[rgba(127,166,143,0.09)] border-[rgba(127,166,143,0.38)]"
                          : "bg-white/[0.045] border-white/[0.075]"
                      }`}
                    >
                      <div className="flex items-start justify-between gap-4">
                        <div className="min-w-0">
                          <div className="flex flex-wrap items-baseline gap-x-2.5 gap-y-0.5 text-[13px]">
                            <span className="text-[#8C999C]">
                              {d.category} · {d.provider}
                              {!d.active ? " · Inactive (Eco mode)" : ""}
                            </span>
                            {d.status === "update_available" ? (
                              <span className="text-[#7FA68F] font-medium">
                                Update available
                              </span>
                            ) : d.status === "aging" ? (
                              <span className="text-[#D99B52] font-medium">
                                Check vendor
                              </span>
                            ) : (
                              <span className="text-[#8C999C]">Up to date</span>
                            )}
                          </div>
                          <div className="text-[15px] font-medium text-[#F1F5F4] truncate mt-0.5">
                            {d.device_name}
                          </div>
                        </div>

                        <div className="text-right shrink-0 tabular-nums">
                          <div className="text-[14px] text-[#F1F5F4]">
                            {d.version || "Unknown"}
                          </div>
                          <div className="text-[13px] text-[#8C999C]">
                            {d.driver_date || "Date N/A"} · {d.age_label}
                          </div>
                        </div>
                      </div>

                      {upd && (
                        <div className="pt-2.5 border-t border-white/[0.08] flex flex-wrap items-center justify-between gap-3">
                          <div className="min-w-0 flex-1">
                            <div className="text-[13.5px] text-[#F1F5F4] truncate">
                              {upd.title}
                            </div>
                            <div className="text-[13px] text-[#B0BCBE] tabular-nums mt-0.5">
                              {upd.driver_ver_date || "Date N/A"}
                              {` · ${formatBytesMb(upd.max_download_size_bytes)}`}
                              {upd.is_downloaded ? " · Downloaded" : ""}
                              {upd.reboot_required ? " · Reboot likely" : ""}
                            </div>
                          </div>

                          <button
                            type="button"
                            disabled={installingKey !== null}
                            onClick={() =>
                              void handleInstall([upd.update_id], upd.update_id)
                            }
                            className={`h-8 px-3 rounded-[4px] text-[13px] font-semibold flex items-center gap-1.5 shrink-0 cursor-pointer disabled:opacity-50 ${
                              effectiveDryRun
                                ? "border border-white/[0.14] bg-white/[0.07] hover:bg-white/[0.11] text-[#F1F5F4]"
                                : "bg-[#7FA68F] hover:bg-[#90B6A0] text-[#0E1412]"
                            }`}
                          >
                            <Download className="w-3.5 h-3.5" strokeWidth={1.75} />
                            <span>
                              {isInstalling
                                ? "Working…"
                                : effectiveDryRun
                                ? "Preview"
                                : "Download & Install"}
                            </span>
                          </button>
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>
            )}
          </section>

          {/* RIGHT COLUMN: Windows Update Driver Check + Official Portals */}
          <div className="min-w-0">
            <section>
              <div className="flex flex-wrap items-center justify-between gap-2 mb-3">
                <h2 className="text-[17px] leading-6 font-semibold text-[#F1F5F4]">
                  Windows Update driver check
                </h2>

                {pendingUpdates && pendingUpdates.length > 1 && (
                  <button
                    type="button"
                    disabled={installingKey !== null}
                    onClick={() =>
                      void handleInstall(
                        pendingUpdates.map((u) => u.update_id),
                        "all"
                      )
                    }
                    className={`h-8 px-3.5 rounded-[4px] text-[13px] font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-50 ${
                      effectiveDryRun
                        ? "border border-white/[0.14] bg-white/[0.07] hover:bg-white/[0.11] text-[#F1F5F4]"
                        : "bg-[#7FA68F] hover:bg-[#90B6A0] text-[#0E1412]"
                    }`}
                  >
                    <Download className="w-3.5 h-3.5" strokeWidth={1.75} />
                    <span>
                      {installingKey === "all"
                        ? "Working…"
                        : effectiveDryRun
                        ? "Preview all updates"
                        : "Install all updates"}
                    </span>
                  </button>
                )}
              </div>

              {checkingWu && pendingUpdates === null ? (
                <div className="slate-row px-4 py-5 text-[13.5px] text-[#B0BCBE] flex items-center gap-2.5">
                  <RefreshCw
                    className="w-4 h-4 animate-spin text-[#7FA68F]"
                    strokeWidth={1.5}
                  />
                  <span>Checking Windows Update for newer drivers…</span>
                </div>
              ) : wuError ? (
                <div className="slate-row px-4 py-4 text-[13.5px] text-[#D99B52] space-y-1">
                  <div className="font-medium">
                    Could not reach Windows Update
                  </div>
                  <div className="text-[#B0BCBE] break-words">{wuError}</div>
                </div>
              ) : pendingUpdates === null ? (
                <div className="slate-row px-4 py-5 text-[13.5px] leading-relaxed text-[#B0BCBE]">
                  Waiting for local hardware driver scan before checking Windows Update.
                </div>
              ) : pendingUpdates.length === 0 ? (
                <div className="slate-row px-4 py-5 text-[13.5px] text-[#7FA68F]">
                  No pending driver updates found on Windows Update.
                </div>
              ) : (
                <div className="space-y-2">
                  {pendingUpdates.map((u) => {
                    const isUnmatched = unmatchedIds.has(u.update_id);
                    const isInstalling = installingKey === u.update_id;

                    return (
                      <div
                        key={u.update_id}
                        className="slate-row px-4 py-3.5 flex flex-wrap items-center justify-between gap-3"
                      >
                        <div className="min-w-0 flex-1">
                          <div className="text-[14.5px] font-medium text-[#F1F5F4]">
                            {u.title}
                          </div>
                          <div className="text-[13px] text-[#B0BCBE] mt-0.5 tabular-nums">
                            {u.driver_class}
                            {u.driver_ver_date ? ` · ${u.driver_ver_date}` : ""}
                            {` · ${formatBytesMb(u.max_download_size_bytes)}`}
                            {u.reboot_required ? " · Reboot" : ""}
                            {isUnmatched ? " · Other device" : ""}
                          </div>
                        </div>

                        <button
                          type="button"
                          disabled={installingKey !== null}
                          onClick={() =>
                            void handleInstall([u.update_id], u.update_id)
                          }
                          className={`h-8 px-3 rounded-[4px] text-[13px] font-medium shrink-0 cursor-pointer disabled:opacity-50 ${
                            effectiveDryRun
                              ? "border border-white/[0.12] bg-white/[0.06] hover:bg-white/[0.10] text-[#F1F5F4]"
                              : "bg-[#7FA68F] hover:bg-[#90B6A0] text-[#0E1412] font-semibold"
                          }`}
                        >
                          {isInstalling
                            ? "Working…"
                            : effectiveDryRun
                            ? "Preview"
                            : "Install"}
                        </button>
                      </div>
                    );
                  })}
                </div>
              )}

              {/* Inline Dry-Run / Install Log Block */}
              {installReport && (
                <div className="mt-3 slate-row px-4 py-3.5 space-y-2.5">
                  <div className="flex items-center justify-between">
                    <span className="text-[13px] font-medium text-[#8C999C]">
                      {installReport.dry_run
                        ? "Driver install preview (Dry-Run)"
                        : "Driver install log"}
                      {installReport.restore_point_seq !== null
                        ? ` · RP #${installReport.restore_point_seq}`
                        : ""}
                    </span>
                    <button
                      type="button"
                      onClick={() => setInstallReport(null)}
                      className="text-[12.5px] text-[#8C999C] hover:text-[#F1F5F4] cursor-pointer"
                    >
                      Clear
                    </button>
                  </div>

                  {installReport.forced_dry_run_reason && (
                    <div className="text-[13px] text-[#D99B52]">
                      {installReport.forced_dry_run_reason}
                    </div>
                  )}

                  {!installReport.dry_run && installReport.reboot_required && (
                    <div className="text-[13px] text-[#7FA68F]">
                      Restart Windows manually when ready to finish activating the updated driver(s).
                    </div>
                  )}

                  <div className="font-mono-code text-[13.5px] leading-[1.55] space-y-2">
                    {installReport.entries.map((entry, idx) => (
                      <div
                        key={`${entry.update_id}-${idx}`}
                        className="pb-2 border-b border-white/[0.06] last:border-b-0 last:pb-0"
                      >
                        <div>
                          <span className={logStatusColor(entry.status)}>
                            [{entry.status}]
                          </span>{" "}
                          <span className="text-[#F1F5F4]">{entry.title}</span>
                        </div>
                        <div className="text-[#B0BCBE] mt-0.5 pl-2">
                          {entry.detail}
                        </div>
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </section>

            {/* Official Download Portals — 28px gap above */}
            <section className="mt-7">
              <div className="flex items-baseline justify-between mb-2">
                <h2 className="text-[17px] leading-6 font-semibold text-[#F1F5F4]">
                  Official download portals
                </h2>
                <span className="text-[13px] text-[#8C999C] truncate">
                  {scan?.manufacturer || ""}
                </span>
              </div>
              <p className="text-[13px] text-[#8C999C] mb-3">
                Day-1 Game Ready, Studio, and Adrenalin graphics drivers arrive on vendor sites before Windows Update.
              </p>

              <div className="space-y-2">
                {scan?.official_links.map((link) => (
                  <div
                    key={link.url}
                    className="slate-row-interactive px-4 py-3.5 flex items-center justify-between gap-4"
                  >
                    <div className="min-w-0">
                      <div className="text-[15px] font-medium text-[#F1F5F4]">
                        {link.label}
                      </div>
                      <div className="text-[13px] text-[#B0BCBE] mt-0.5">
                        {link.note}
                      </div>
                    </div>

                    <button
                      type="button"
                      onClick={() => void handleOpenLink(link.url)}
                      className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium flex items-center gap-1.5 shrink-0 cursor-pointer"
                    >
                      <span>Open</span>
                      <ExternalLink
                        className="w-3.5 h-3.5 text-[#B0BCBE]"
                        strokeWidth={1.5}
                      />
                    </button>
                  </div>
                ))}
              </div>
            </section>
          </div>
        </div>
      </div>
    </div>
  );
}
