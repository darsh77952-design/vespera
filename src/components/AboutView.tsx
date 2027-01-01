import { useEffect, useRef, useState } from "react";
import {
  Check,
  Copy,
  ExternalLink,
  FolderOpen,
  RefreshCw,
  ShieldCheck,
} from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  checkForUpdates,
  collectDiagnosticInfo,
  isTauriRuntime,
  openVesperaFolder,
} from "../lib/tauri";
import type { UpdateCheckResult } from "../types/system";
import type { AppNotice } from "./SafetyView";

interface AboutViewProps {
  dryRun: boolean;
  onNotify?: (notice: AppNotice | null) => void;
}

export function AboutView({ dryRun, onNotify }: AboutViewProps) {
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updateResult, setUpdateResult] = useState<UpdateCheckResult | null>(
    null
  );
  const [copyingDiag, setCopyingDiag] = useState(false);
  const [copiedDiag, setCopiedDiag] = useState(false);
  const mountedRef = useRef(true);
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

  const handleOpenFolder = async () => {
    try {
      await openVesperaFolder();
    } catch (err) {
      onNotify?.({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    }
  };

  const handleCheckUpdates = async () => {
    if (checkingUpdate) return;
    setCheckingUpdate(true);
    try {
      const result = await checkForUpdates();
      if (!mountedRef.current) return;
      setUpdateResult(result);
    } catch (err) {
      if (!mountedRef.current) return;
      onNotify?.({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      if (mountedRef.current) {
        setCheckingUpdate(false);
      }
    }
  };

  const handleOpenRelease = async (url: string) => {
    if (!isTauriRuntime()) {
      window.open(url, "_blank", "noopener,noreferrer");
      return;
    }
    try {
      await openUrl(url);
    } catch (err) {
      onNotify?.({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    }
  };

  const handleCopyDiagnostics = async () => {
    if (copyingDiag) return;
    setCopyingDiag(true);
    try {
      const markdown = await collectDiagnosticInfo(dryRun);
      await navigator.clipboard.writeText(markdown);
      if (!mountedRef.current) return;
      setCopiedDiag(true);
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
      copyTimerRef.current = window.setTimeout(() => {
        if (mountedRef.current) setCopiedDiag(false);
      }, 2000);
      onNotify?.({
        tone: "info",
        text: "Copied sanitized diagnostic info to clipboard.",
      });
    } catch (err) {
      if (!mountedRef.current) return;
      onNotify?.({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      if (mountedRef.current) {
        setCopyingDiag(false);
      }
    }
  };

  return (
    <div className="h-full flex flex-col min-h-0">
      <div className="shrink-0 px-8 pt-6 pb-5 border-b border-white/[0.06]">
        <div className="text-[13px] text-[#8C999C] mb-1">v{__APP_VERSION__}</div>
        <h1 className="text-[22px] leading-7 font-semibold text-[#F1F5F4] tracking-[-0.01em]">
          About Vespera
        </h1>
        <p className="text-[13.5px] text-[#B0BCBE] mt-1">
          Hardware-aware Windows 10/11 optimization utility built with Tauri v2, Rust, React, and TypeScript.
        </p>
      </div>

      <div className="flex-1 min-h-0 overflow-y-auto px-8 py-6 max-w-[820px] space-y-2">
        <div className="slate-row px-5 py-4 flex items-start gap-3.5">
          <ShieldCheck
            className="w-[18px] h-[18px] text-[#7FA68F] shrink-0 mt-0.5"
            strokeWidth={1.5}
          />
          <div>
            <div className="text-[15px] font-medium text-[#F1F5F4]">
              Safety design principles
            </div>
            <ul className="text-[13.5px] leading-relaxed text-[#B0BCBE] mt-1.5 space-y-1">
              <li>Dual rollback: instant JSON pre-change snapshots plus Windows System Restore with single-point cleanup after reboot.</li>
              <li>Zero Windows Defender, Security Center, Windows Update servicing, Audio, or core networking disabling.</li>
              <li>Laptop protections preserve Modern Standby, touchpad/Wi-Fi dependencies, and OEM power/fan utilities.</li>
              <li>Dry-Run transparency shows exact live Current -&gt; Planned diffs before touching the OS.</li>
              <li>Zero snake-oil tweaks, zero unofficial driver downloaders, zero flashing console windows.</li>
            </ul>
          </div>
        </div>

        <div className="slate-row px-5 py-4 flex flex-wrap items-center justify-between gap-4">
          <div className="flex items-start gap-3 min-w-0">
            <RefreshCw
              className={`w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5 ${
                checkingUpdate ? "animate-spin" : ""
              }`}
              strokeWidth={1.5}
            />
            <div className="min-w-0">
              <div className="text-[15px] font-medium text-[#F1F5F4]">
                Updates
              </div>
              <div className="text-[13px] text-[#8C999C] mt-0.5">
                Click-only — Vespera never checks for updates in the background.
              </div>
              {updateResult && (
                <div
                  className={`text-[13px] mt-1.5 ${
                    updateResult.update_available
                      ? "text-[#7FA68F]"
                      : "text-[#B0BCBE]"
                  }`}
                >
                  {updateResult.update_available
                    ? `v${updateResult.latest_version} available`
                    : `Up to date (v${updateResult.current_version})`}
                </div>
              )}
            </div>
          </div>

          <div className="flex items-center gap-2 shrink-0">
            {updateResult?.update_available && (
              <button
                type="button"
                onClick={() => void handleOpenRelease(updateResult.release_url)}
                className="h-8 px-3 rounded-[4px] bg-[#7FA68F] hover:bg-[#90B6A0] text-[#0E1412] text-[13px] font-semibold inline-flex items-center gap-1.5 shrink-0 cursor-pointer"
              >
                <ExternalLink className="w-3.5 h-3.5" strokeWidth={1.75} />
                <span>Open release</span>
              </button>
            )}
            <button
              type="button"
              disabled={checkingUpdate}
              onClick={() => void handleCheckUpdates()}
              className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium shrink-0 cursor-pointer disabled:opacity-50"
            >
              {checkingUpdate ? "Checking…" : "Check for updates"}
            </button>
          </div>
        </div>

        <div className="slate-row px-5 py-4 flex flex-wrap items-center justify-between gap-4">
          <div className="flex items-start gap-3 min-w-0">
            <Copy
              className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
              strokeWidth={1.5}
            />
            <div className="min-w-0">
              <div className="text-[15px] font-medium text-[#F1F5F4]">
                Diagnostics &amp; bug reports
              </div>
              <div className="text-[13px] text-[#B0BCBE] mt-0.5">
                Copies a sanitized Markdown summary (redacts usernames, paths, and computer name; omits NIC GUIDs and serials).
              </div>
            </div>
          </div>

          <button
            type="button"
            disabled={copyingDiag}
            onClick={() => void handleCopyDiagnostics()}
            className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium inline-flex items-center gap-1.5 shrink-0 cursor-pointer disabled:opacity-50"
          >
            {copiedDiag ? (
              <>
                <Check className="w-3.5 h-3.5 text-[#7FA68F]" strokeWidth={2} />
                <span>Copied</span>
              </>
            ) : (
              <>
                <Copy className="w-3.5 h-3.5 text-[#B0BCBE]" strokeWidth={1.5} />
                <span>Copy diagnostic info</span>
              </>
            )}
          </button>
        </div>

        <div className="slate-row px-5 py-4 flex items-center justify-between gap-4">
          <div className="flex items-start gap-3">
            <FolderOpen
              className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
              strokeWidth={1.5}
            />
            <div>
              <div className="text-[15px] font-medium text-[#F1F5F4]">
                Local portable data folder
              </div>
              <div className="font-mono-code text-[13px] text-[#B0BCBE] mt-0.5">
                %APPDATA%\Vespera\
              </div>
            </div>
          </div>

          <button
            type="button"
            onClick={() => void handleOpenFolder()}
            className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium shrink-0 cursor-pointer"
          >
            Open folder
          </button>
        </div>
      </div>
    </div>
  );
}
