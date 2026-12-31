import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Copy, Minus, Square, X } from "lucide-react";
import { isTauriRuntime } from "../lib/tauri";

interface TitlebarProps {
  dryRun: boolean;
}

export function Titlebar({ dryRun }: TitlebarProps) {
  const [isMaximized, setIsMaximized] = useState(true);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    const win = getCurrentWindow();
    let disposed = false;
    let unlisten: (() => void) | undefined;

    void win.isMaximized().then((max) => {
      if (!disposed) setIsMaximized(max);
    }).catch(() => {});

    void win
      .onResized(() => {
        void win.isMaximized().then((max) => {
          if (!disposed) setIsMaximized(max);
        }).catch(() => {});
      })
      .then((fn) => {
        if (disposed) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {});

    return () => {
      disposed = true;
      if (unlisten) unlisten();
    };
  }, []);

  const handleMinimize = () => {
    if (!isTauriRuntime()) return;
    void getCurrentWindow().minimize().catch(() => {});
  };

  const handleToggleMaximize = () => {
    if (!isTauriRuntime()) return;
    const win = getCurrentWindow();
    void win
      .toggleMaximize()
      .then(() => win.isMaximized().then(setIsMaximized))
      .catch(() => {});
  };

  const handleClose = () => {
    if (!isTauriRuntime()) return;
    void getCurrentWindow().close().catch(() => {});
  };

  return (
    <header
      data-tauri-drag-region
      onDoubleClick={handleToggleMaximize}
      className="h-9 shrink-0 w-full flex items-center justify-between bg-[rgba(12,16,17,0.52)] border-b border-white/[0.06] select-none"
    >
      {/* Left: Brand Mark + Version */}
      <div
        data-tauri-drag-region
        className="flex items-center gap-2.5 pl-4 h-full min-w-0"
      >
        <svg
          width="14"
          height="14"
          viewBox="0 0 16 16"
          fill="none"
          aria-hidden="true"
          className="shrink-0 pointer-events-none"
        >
          <path
            d="M2.5 3.5L8 12.75L13.5 3.5"
            stroke="#7FA68F"
            strokeWidth="2"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
        <span
          data-tauri-drag-region
          className="text-[13px] font-semibold text-[#F1F5F4] leading-none"
        >
          Vespera
        </span>
        <span
          data-tauri-drag-region
          className="text-[12.5px] text-[#8C999C] tabular-nums leading-none"
        >
          v{__APP_VERSION__}
        </span>
      </div>

      {/* Right: Non-interactive Dry-Run Indicator + Native Window Controls */}
      <div className="flex items-center h-full shrink-0">
        <div
          data-tauri-drag-region
          className="flex items-center gap-2 pr-4 h-full text-[13px] text-[#B0BCBE]"
        >
          <span
            aria-hidden="true"
            className={`w-1.5 h-1.5 rounded-full shrink-0 pointer-events-none ${
              dryRun ? "bg-[#7FA68F]" : "bg-[#D99B52]"
            }`}
          />
          <span className="pointer-events-none">
            {dryRun ? "Dry-Run" : "Live"}
          </span>
        </div>

        <div className="flex items-center h-full" data-tauri-drag-region="false">
          <button
            type="button"
            aria-label="Minimize window"
            data-tauri-drag-region="false"
            onMouseDown={(e) => e.stopPropagation()}
            onDoubleClick={(e) => e.stopPropagation()}
            onClick={handleMinimize}
            className="w-[46px] h-9 flex items-center justify-center text-[#A0ACAE] hover:bg-white/[0.08] hover:text-[#F1F5F4] transition-colors duration-100 cursor-pointer"
          >
            <Minus className="w-3.5 h-3.5" strokeWidth={1.5} />
          </button>

          <button
            type="button"
            aria-label={isMaximized ? "Restore window" : "Maximize window"}
            data-tauri-drag-region="false"
            onMouseDown={(e) => e.stopPropagation()}
            onDoubleClick={(e) => e.stopPropagation()}
            onClick={handleToggleMaximize}
            className="w-[46px] h-9 flex items-center justify-center text-[#A0ACAE] hover:bg-white/[0.08] hover:text-[#F1F5F4] transition-colors duration-100 cursor-pointer"
          >
            {isMaximized ? (
              <Copy className="w-3 h-3 -scale-x-100" strokeWidth={1.5} />
            ) : (
              <Square className="w-3 h-3" strokeWidth={1.5} />
            )}
          </button>

          <button
            type="button"
            aria-label="Close window"
            data-tauri-drag-region="false"
            onMouseDown={(e) => e.stopPropagation()}
            onDoubleClick={(e) => e.stopPropagation()}
            onClick={handleClose}
            className="w-[46px] h-9 flex items-center justify-center text-[#A0ACAE] hover:bg-[#C42B1C] hover:text-white transition-colors duration-100 cursor-pointer"
          >
            <X className="w-3.5 h-3.5" strokeWidth={1.5} />
          </button>
        </div>
      </div>
    </header>
  );
}
