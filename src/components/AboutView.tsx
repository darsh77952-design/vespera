import { FolderOpen, ShieldCheck } from "lucide-react";
import { openVesperaFolder } from "../lib/tauri";
import type { AppNotice } from "./SafetyView";

interface AboutViewProps {
  onNotify?: (notice: AppNotice | null) => void;
}

export function AboutView({ onNotify }: AboutViewProps) {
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
