import { useCallback, useEffect, useRef, useState } from "react";
import { Check, HardDrive, RefreshCw, ShieldCheck, Trash2 } from "lucide-react";
import {
  cleanCaches,
  runHealthTool,
  runWingetUpgrade,
  scanCaches,
  scanWingetUpgrades,
} from "../lib/tauri";
import type { ElevationStatus, HardwareProfile } from "../types/hardware";
import type { CacheTarget, WingetUpgradeRow } from "../types/system";
import type { AppNotice } from "./SafetyView";

interface MaintenanceViewProps {
  hardware: HardwareProfile | null;
  elevation: ElevationStatus | null;
  dryRun: boolean;
  onNotify: (notice: AppNotice | null) => void;
}

function formatSize(mb: number): string {
  if (mb >= 1024) {
    return `${(mb / 1024).toFixed(2)} GB`;
  }
  return `${mb.toFixed(1)} MB`;
}

export function MaintenanceView({
  hardware,
  elevation,
  dryRun,
  onNotify,
}: MaintenanceViewProps) {
  const [caches, setCaches] = useState<CacheTarget[]>([]);
  const [selectedCaches, setSelectedCaches] = useState<string[]>([
    "user_temp",
    "shader_cache",
  ]);
  const [loadingCaches, setLoadingCaches] = useState(true);
  const [cacheLog, setCacheLog] = useState<string[] | null>(null);

  const [toolBusy, setToolBusy] = useState<string | null>(null);
  const [toolOutput, setToolOutput] = useState<{
    title: string;
    text: string;
  } | null>(null);

  const [upgrades, setUpgrades] = useState<WingetUpgradeRow[] | null>(null);
  const [scanningApps, setScanningApps] = useState(false);
  const [wingetPreviewLog, setWingetPreviewLog] = useState<string[] | null>(null);

  const mountedRef = useRef(true);
  const cacheSeqRef = useRef(0);
  const wingetSeqRef = useRef(0);
  const toolInFlightRef = useRef(false);
  const wingetInFlightRef = useRef(false);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const isUnElevated = elevation !== null && !elevation.is_elevated;
  const effectiveDryRun = dryRun || isUnElevated;
  const osDriveIsSsd =
    hardware?.storage.media_type.toLowerCase().includes("ssd") ?? false;

  const refreshCaches = useCallback(async () => {
    const seq = ++cacheSeqRef.current;
    setLoadingCaches(true);
    try {
      const list = await scanCaches();
      if (!mountedRef.current || seq !== cacheSeqRef.current) return;
      setCaches(list);
    } catch (err) {
      if (!mountedRef.current || seq !== cacheSeqRef.current) return;
      onNotify({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      if (mountedRef.current && seq === cacheSeqRef.current) {
        setLoadingCaches(false);
      }
    }
  }, [onNotify]);

  useEffect(() => {
    void refreshCaches();
  }, [refreshCaches]);

  const toggleCache = (id: string) => {
    setSelectedCaches((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]
    );
  };

  const activeSelectedCaches = selectedCaches.filter((id) =>
    caches.some((c) => c.id === id)
  );

  const handleCleanCaches = async () => {
    if (toolInFlightRef.current || activeSelectedCaches.length === 0) return;
    toolInFlightRef.current = true;
    setToolBusy("clean");
    try {
      const res = await cleanCaches(activeSelectedCaches, effectiveDryRun);
      if (!mountedRef.current) return;
      setCacheLog(res.entries);
      onNotify({
        tone: "info",
        text: res.dry_run
          ? `Dry-Run cleanup preview: ~${formatSize(res.reclaimed_mb)} estimated across ${activeSelectedCaches.length} target(s).`
          : `Cleanup complete — freed ${formatSize(res.reclaimed_mb)}.`,
      });
      if (!res.dry_run) await refreshCaches();
    } catch (err) {
      if (!mountedRef.current) return;
      onNotify({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      toolInFlightRef.current = false;
      if (mountedRef.current) setToolBusy(null);
    }
  };

  const handleRunHealthTool = async (tool: string, title: string) => {
    if (toolInFlightRef.current) return;
    toolInFlightRef.current = true;
    setToolBusy(tool);
    try {
      const res = await runHealthTool(tool, osDriveIsSsd, effectiveDryRun);
      if (!mountedRef.current) return;
      setToolOutput({ title, text: res.output || "(No output returned)" });
      onNotify({
        tone: res.ok ? "info" : "warn",
        text: res.ok
          ? effectiveDryRun
            ? `${title} dry-run preview generated.`
            : `${title} completed.`
          : `${title}: ${res.output || "failed."}`,
      });
    } catch (err) {
      if (!mountedRef.current) return;
      onNotify({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      toolInFlightRef.current = false;
      if (mountedRef.current) setToolBusy(null);
    }
  };

  const handleScanWinget = async () => {
    if (wingetInFlightRef.current) return;
    wingetInFlightRef.current = true;
    const seq = ++wingetSeqRef.current;
    setScanningApps(true);
    setWingetPreviewLog(null);
    try {
      const rows = await scanWingetUpgrades();
      if (!mountedRef.current || seq !== wingetSeqRef.current) return;
      setUpgrades(rows);
      onNotify({
        tone: "info",
        text:
          rows.length === 0
            ? "All installed winget packages appear up to date."
            : `Found ${rows.length} outdated app(s) via winget (read-only scan).`,
      });
    } catch (err) {
      if (!mountedRef.current || seq !== wingetSeqRef.current) return;
      onNotify({
        tone: "warn",
        text: `winget scan failed: ${
          err instanceof Error ? err.message : String(err)
        }`,
      });
    } finally {
      wingetInFlightRef.current = false;
      if (mountedRef.current) setScanningApps(false);
    }
  };

  const handleUpgrade = async (packageId: string | null) => {
    if (effectiveDryRun) {
      const line = packageId
        ? `[DRY-RUN] Would run: winget upgrade --id ${packageId} --exact`
        : "[DRY-RUN] Would run: winget upgrade --all";
      setWingetPreviewLog((prev) => [line, ...(prev ?? []).slice(0, 4)]);
      return;
    }
    if (toolInFlightRef.current) return;
    toolInFlightRef.current = true;
    setToolBusy(packageId ?? "winget-all");
    try {
      const out = await runWingetUpgrade(packageId, effectiveDryRun);
      if (!mountedRef.current) return;
      setToolOutput({
        title: packageId ? `Upgrade ${packageId}` : "Bulk winget upgrade",
        text: out || "Upgrade finished.",
      });
      await handleScanWinget();
    } catch (err) {
      if (!mountedRef.current) return;
      onNotify({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      toolInFlightRef.current = false;
      if (mountedRef.current) setToolBusy(null);
    }
  };

  const totalSelectedMb = caches
    .filter((c) => selectedCaches.includes(c.id))
    .reduce((sum, c) => sum + c.size_mb, 0);

  return (
    <div className="h-full flex flex-col min-h-0">
      <div className="relative z-10 shrink-0 px-8 pt-6 pb-5 border-b border-white/[0.06] bg-[rgba(14,19,20,0.88)] flex flex-wrap items-start justify-between gap-4">
        <div>
          <div className="text-[13px] text-[#8C999C] mb-1">
            Storage cleanup, health checks &amp; app updates
          </div>
          <h1 className="text-[22px] leading-7 font-semibold text-[#F1F5F4] tracking-[-0.01em]">
            Cleanup &amp; maintenance
          </h1>
          <p className="text-[13.5px] text-[#B0BCBE] mt-1">
            Reclaim cache space safely and run built-in Windows integrity tools.
          </p>
        </div>

        <button
          type="button"
          disabled={loadingCaches}
          onClick={() => void refreshCaches()}
          className="h-8 px-3 rounded-[4px] text-[13.5px] font-medium text-[#B0BCBE] hover:text-[#F1F5F4] hover:bg-white/[0.06] flex items-center gap-1.5 cursor-pointer disabled:opacity-50"
        >
          <RefreshCw
            className={`w-4 h-4 ${loadingCaches ? "animate-spin" : ""}`}
            strokeWidth={1.5}
          />
          <span>Rescan caches</span>
        </button>
      </div>

      <div className="relative z-0 isolate flex-1 min-h-0 overflow-y-auto px-8 pt-4 pb-6">
        <div className="grid grid-cols-1 xl:grid-cols-2 gap-6 items-start">
          {/* LEFT: Cache Scanner + Winget Updates */}
          <div className="min-w-0">
            <section>
              <div className="flex flex-wrap items-center justify-between gap-2 mb-3">
                <h2 className="text-[17px] leading-6 font-semibold text-[#F1F5F4]">
                  Temporary &amp; shader caches
                </h2>
                <span className="text-[13px] text-[#8C999C] tabular-nums">
                  {formatSize(totalSelectedMb)} selected
                </span>
              </div>

              <div className="space-y-2">
                {caches.map((target) => {
                  const checked = selectedCaches.includes(target.id);
                  return (
                    <div
                      key={target.id}
                      className="slate-row px-4 py-3 flex items-start justify-between gap-4"
                    >
                      <div className="flex items-start gap-3 min-w-0 flex-1">
                        <button
                          type="button"
                          aria-pressed={checked}
                          aria-label={`Select ${target.label}`}
                          onClick={() => toggleCache(target.id)}
                          className={`mt-0.5 w-5 h-5 rounded-[4px] border shrink-0 flex items-center justify-center cursor-pointer transition-colors duration-140 ${
                            checked
                              ? "border-[#7FA68F] bg-[#7FA68F] text-[#0E1412]"
                              : "border-white/[0.20] bg-black/25 hover:border-white/[0.35]"
                          }`}
                        >
                          {checked && <Check className="w-3.5 h-3.5" strokeWidth={2.5} />}
                        </button>
                        <div className="min-w-0">
                          <div className="text-[15px] font-medium text-[#F1F5F4]">
                            {target.label}
                            {target.requires_admin && (
                              <span className="text-[12.5px] font-normal text-[#8C999C] ml-2">
                                Admin
                              </span>
                            )}
                          </div>
                          <div className="text-[13px] text-[#B0BCBE] mt-0.5">
                            {target.description}
                          </div>
                          <div className="font-mono-code text-[12.5px] text-[#8C999C] mt-0.5 truncate">
                            {target.path_hint}
                          </div>
                        </div>
                      </div>

                      <div className="text-right shrink-0 tabular-nums">
                        <div className="text-[14.5px] font-medium text-[#F1F5F4]">
                          {formatSize(target.size_mb)}
                        </div>
                        {!target.accessible && (
                          <div className="text-[12.5px] text-[#8C999C]">
                            Restricted
                          </div>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>

              <div className="mt-3 flex items-center justify-end">
                <button
                  type="button"
                  disabled={toolBusy !== null || activeSelectedCaches.length === 0}
                  onClick={() => void handleCleanCaches()}
                  className="h-9 px-4 rounded-[4px] bg-[#7FA68F] hover:bg-[#90B6A0] text-[#0E1412] text-[13.5px] font-semibold flex items-center gap-2 cursor-pointer disabled:opacity-50"
                >
                  <Trash2 className="w-4 h-4" strokeWidth={1.75} />
                  <span>
                    {effectiveDryRun
                      ? "Preview cleanup (Dry-Run)"
                      : "Clean selected caches"}
                  </span>
                </button>
              </div>

              {cacheLog && (
                <div className="mt-3 slate-row px-4 py-3 font-mono-code text-[13.5px] leading-[1.55] text-[#B0BCBE] space-y-1.5">
                  {cacheLog.map((line, i) => (
                    <div key={i}>{line}</div>
                  ))}
                </div>
              )}
            </section>

            {/* Outdated Apps via winget */}
            <section className="mt-7">
              <div className="flex flex-wrap items-center justify-between gap-2 mb-3">
                <h2 className="text-[17px] leading-6 font-semibold text-[#F1F5F4]">
                  Outdated apps (winget)
                </h2>

                <div className="flex items-center gap-2">
                  {upgrades && upgrades.length > 0 && (
                    <button
                      type="button"
                      disabled={toolBusy !== null}
                      onClick={() => void handleUpgrade(null)}
                      className="h-8 px-3 rounded-[4px] border border-white/[0.12] bg-white/[0.06] hover:bg-white/[0.10] text-[#F1F5F4] text-[13px] font-medium cursor-pointer disabled:opacity-50"
                    >
                      {effectiveDryRun ? "Preview all" : "Upgrade all"}
                    </button>
                  )}
                  <button
                    type="button"
                    disabled={scanningApps}
                    onClick={() => void handleScanWinget()}
                    className="h-8 px-3 rounded-[4px] border border-white/[0.12] bg-white/[0.06] hover:bg-white/[0.10] text-[#F1F5F4] text-[13px] font-medium cursor-pointer disabled:opacity-50"
                  >
                    {scanningApps ? "Scanning…" : "Scan updates"}
                  </button>
                </div>
              </div>

              {upgrades === null ? (
                <div className="slate-row px-4 py-5 text-[13.5px] text-[#B0BCBE]">
                  Runs a read-only <span className="font-mono-code">winget upgrade</span> scan to list outdated apps without modifying anything.
                </div>
              ) : upgrades.length === 0 ? (
                <div className="slate-row px-4 py-5 text-[13.5px] text-[#7FA68F]">
                  No outdated winget packages found.
                </div>
              ) : (
                <div className="space-y-2">
                  {upgrades.map((u) => (
                    <div
                      key={u.id}
                      className="slate-row px-4 py-3 flex items-center justify-between gap-4"
                    >
                      <div className="min-w-0">
                        <div className="text-[14.5px] font-medium text-[#F1F5F4] truncate">
                          {u.name}
                        </div>
                        <div className="text-[13px] text-[#8C999C] tabular-nums mt-0.5 truncate">
                          {u.installed_version} {" -> "} {u.available_version}
                          <span className="text-[#8C999C]/80"> · {u.id}</span>
                        </div>
                      </div>

                      <button
                        type="button"
                        disabled={toolBusy !== null}
                        onClick={() => void handleUpgrade(u.id)}
                        className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium shrink-0 cursor-pointer disabled:opacity-50"
                      >
                        {effectiveDryRun ? "Preview" : "Upgrade"}
                      </button>
                    </div>
                  ))}
                </div>
              )}

              {/* Inline winget Dry-Run preview box */}
              {wingetPreviewLog && wingetPreviewLog.length > 0 && (
                <div className="mt-3 slate-row px-4 py-3 space-y-2">
                  <div className="flex items-center justify-between">
                    <span className="text-[13px] font-medium text-[#8C999C]">
                      winget Dry-Run preview
                    </span>
                    <button
                      type="button"
                      onClick={() => setWingetPreviewLog(null)}
                      className="text-[12.5px] text-[#8C999C] hover:text-[#F1F5F4] cursor-pointer"
                    >
                      Clear
                    </button>
                  </div>
                  <div className="font-mono-code text-[13.5px] leading-[1.55] text-[#B0BCBE] space-y-1">
                    {wingetPreviewLog.map((line, i) => (
                      <div key={i}>{line}</div>
                    ))}
                  </div>
                </div>
              )}
            </section>
          </div>

          {/* RIGHT: Windows Health Tools + SSD TRIM */}
          <div className="min-w-0">
            <section>
              <div className="flex items-baseline justify-between mb-3">
                <h2 className="text-[17px] leading-6 font-semibold text-[#F1F5F4]">
                  Windows health tools
                </h2>
                <span className="text-[13px] text-[#8C999C]">
                  Built-in diagnostics
                </span>
              </div>

              <div className="space-y-2">
                <div className="slate-row px-4 py-3.5 flex items-center justify-between gap-4">
                  <div className="flex items-start gap-3 min-w-0">
                    <ShieldCheck className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5" strokeWidth={1.5} />
                    <div>
                      <div className="text-[15px] font-medium text-[#F1F5F4]">
                        DISM CheckHealth
                      </div>
                      <div className="text-[13px] text-[#B0BCBE] mt-0.5">
                        Fast read-only check for component store corruption.
                      </div>
                    </div>
                  </div>
                  <button
                    type="button"
                    disabled={toolBusy !== null}
                    onClick={() =>
                      void handleRunHealthTool("dism_check", "DISM CheckHealth")
                    }
                    className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium shrink-0 cursor-pointer disabled:opacity-50"
                  >
                    {toolBusy === "dism_check" ? "Running…" : "Run"}
                  </button>
                </div>

                <div className="slate-row px-4 py-3.5 flex items-center justify-between gap-4">
                  <div className="flex items-start gap-3 min-w-0">
                    <ShieldCheck className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5" strokeWidth={1.5} />
                    <div>
                      <div className="text-[15px] font-medium text-[#F1F5F4]">
                        DISM RestoreHealth
                      </div>
                      <div className="text-[13px] text-[#B0BCBE] mt-0.5">
                        Repairs the Windows component store via Windows Update (Admin required).
                      </div>
                    </div>
                  </div>
                  <button
                    type="button"
                    disabled={toolBusy !== null}
                    onClick={() =>
                      void handleRunHealthTool(
                        "dism_restore",
                        "DISM RestoreHealth"
                      )
                    }
                    className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium shrink-0 cursor-pointer disabled:opacity-50"
                  >
                    {toolBusy === "dism_restore" ? "Running…" : "Run"}
                  </button>
                </div>

                <div className="slate-row px-4 py-3.5 flex items-center justify-between gap-4">
                  <div className="flex items-start gap-3 min-w-0">
                    <ShieldCheck className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5" strokeWidth={1.5} />
                    <div>
                      <div className="text-[15px] font-medium text-[#F1F5F4]">
                        System File Checker (sfc /scannow)
                      </div>
                      <div className="text-[13px] text-[#B0BCBE] mt-0.5">
                        Verifies and restores protected Windows system files (Admin required).
                      </div>
                    </div>
                  </div>
                  <button
                    type="button"
                    disabled={toolBusy !== null}
                    onClick={() =>
                      void handleRunHealthTool("sfc_scan", "SFC /scannow")
                    }
                    className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium shrink-0 cursor-pointer disabled:opacity-50"
                  >
                    {toolBusy === "sfc_scan" ? "Running…" : "Run"}
                  </button>
                </div>

                {osDriveIsSsd && (
                  <div className="slate-row px-4 py-3.5 flex items-center justify-between gap-4">
                    <div className="flex items-start gap-3 min-w-0">
                      <HardDrive className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5" strokeWidth={1.5} />
                      <div>
                        <div className="text-[15px] font-medium text-[#F1F5F4]">
                          SSD ReTrim (Drive C:\)
                        </div>
                        <div className="text-[13px] text-[#B0BCBE] mt-0.5">
                          Sends TRIM commands to your {hardware?.storage.media_type} — never defrags SSDs.
                        </div>
                      </div>
                    </div>
                    <button
                      type="button"
                      disabled={toolBusy !== null}
                      onClick={() =>
                        void handleRunHealthTool("ssd_trim", "SSD ReTrim (C:\\)")
                      }
                      className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium shrink-0 cursor-pointer disabled:opacity-50"
                    >
                      {toolBusy === "ssd_trim" ? "Running…" : "Trim"}
                    </button>
                  </div>
                )}
              </div>
            </section>

            {toolOutput && (
              <section className="mt-7">
                <div className="flex items-baseline justify-between mb-3">
                  <h2 className="text-[17px] leading-6 font-semibold text-[#F1F5F4]">
                    {toolOutput.title} output
                  </h2>
                  <button
                    type="button"
                    onClick={() => setToolOutput(null)}
                    className="text-[13px] text-[#8C999C] hover:text-[#F1F5F4] cursor-pointer"
                  >
                    Clear
                  </button>
                </div>
                <pre className="slate-row px-4 py-3.5 font-mono-code text-[13.5px] leading-[1.55] text-[#B0BCBE] whitespace-pre-wrap break-words max-h-[360px] overflow-y-auto">
                  {toolOutput.text}
                </pre>
              </section>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
