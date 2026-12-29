import { useEffect, useRef, useState } from "react";
import { Download, FolderOpen, Upload } from "lucide-react";
import {
  exportProfileJson,
  getVesperaDataPath,
  importProfileJson,
  openLogsFolder,
  openVesperaFolder,
} from "../lib/tauri";
import type { EffectiveProfileOverrides } from "../types/hardware";
import type { ProfileContext, QuestionnaireAnswers } from "../types/catalog";
import type { ProfileImportResult } from "../types/system";
import type { AppNotice } from "./SafetyView";

interface SettingsViewProps {
  overrides: EffectiveProfileOverrides;
  answers: QuestionnaireAnswers;
  selectedIds: string[];
  profileContext: ProfileContext | null;
  onImportApplied: (result: ProfileImportResult) => void;
  onNotify: (notice: AppNotice | null) => void;
}

export function SettingsView({
  overrides,
  answers,
  selectedIds,
  profileContext,
  onImportApplied,
  onNotify,
}: SettingsViewProps) {
  const fileRef = useRef<HTMLInputElement | null>(null);
  const mountedRef = useRef(true);
  const exportInFlightRef = useRef(false);
  const importInFlightRef = useRef(false);
  const [includeOverrides, setIncludeOverrides] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [importing, setImporting] = useState(false);
  const [lastImport, setLastImport] = useState<ProfileImportResult | null>(null);
  const [dataPath, setDataPath] = useState<string>("%APPDATA%\\Vespera");

  useEffect(() => {
    mountedRef.current = true;
    void getVesperaDataPath()
      .then((path) => {
        if (mountedRef.current) setDataPath(path);
      })
      .catch(() => {});
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const handleExport = async () => {
    if (exportInFlightRef.current) return;
    exportInFlightRef.current = true;
    setExporting(true);
    try {
      const json = await exportProfileJson(
        includeOverrides ? overrides.osVersion : null,
        includeOverrides ? overrides.formFactor : null,
        includeOverrides ? overrides.gpuTgpWatts : null,
        answers,
        selectedIds
      );
      const blob = new Blob([json], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `vespera-profile-${new Date().toISOString().slice(0, 10)}.json`;
      document.body.appendChild(a);
      a.click();
      a.remove();
      window.setTimeout(() => URL.revokeObjectURL(url), 1000);
      if (mountedRef.current) {
        onNotify({
          tone: "info",
          text: `Exported shareable profile with ${selectedIds.length} selected tweak(s) — zero hardware IDs or NIC GUIDs included.`,
        });
      }
    } catch (err) {
      if (mountedRef.current) {
        onNotify({
          tone: "error",
          text: err instanceof Error ? err.message : String(err),
        });
      }
    } finally {
      exportInFlightRef.current = false;
      if (mountedRef.current) setExporting(false);
    }
  };

  const handleFileChange = async (file: File | undefined) => {
    if (!file || !profileContext || importInFlightRef.current) return;
    importInFlightRef.current = true;
    setImporting(true);
    try {
      const raw = await file.text();
      const result = await importProfileJson(raw, profileContext);
      if (!mountedRef.current) return;
      setLastImport(result);
      onImportApplied(result);
      onNotify({
        tone:
          result.dropped_protected.length > 0 || result.dropped_unknown.length > 0
            ? "warn"
            : "info",
        text: `Imported ${result.accepted_ids.length} compatible tweak(s) (${result.dropped_protected.length} protected/incompatible skipped, ${result.dropped_unknown.length} unknown dropped).`,
      });
    } catch (err) {
      if (mountedRef.current) {
        onNotify({
          tone: "error",
          text: err instanceof Error ? err.message : String(err),
        });
      }
    } finally {
      importInFlightRef.current = false;
      if (mountedRef.current) setImporting(false);
      if (fileRef.current) fileRef.current.value = "";
    }
  };

  const handleOpenVesperaFolder = async () => {
    try {
      await openVesperaFolder();
    } catch (err) {
      if (mountedRef.current) {
        onNotify({
          tone: "error",
          text: err instanceof Error ? err.message : String(err),
        });
      }
    }
  };

  const handleOpenLogsFolder = async () => {
    try {
      await openLogsFolder();
    } catch (err) {
      if (mountedRef.current) {
        onNotify({
          tone: "error",
          text: err instanceof Error ? err.message : String(err),
        });
      }
    }
  };

  return (
    <div className="h-full flex flex-col min-h-0">
      <div className="relative z-10 shrink-0 px-8 pt-6 pb-5 border-b border-white/[0.06] bg-[rgba(14,19,20,0.88)]">
        <div className="text-[13px] text-[#8C999C] mb-1">
          Portable profiles &amp; storage paths
        </div>
        <h1 className="text-[22px] leading-7 font-semibold text-[#F1F5F4] tracking-[-0.01em]">
          Settings
        </h1>
        <p className="text-[13.5px] text-[#B0BCBE] mt-1">
          Export or import shareable JSON optimization profiles and inspect local Vespera storage.
        </p>
      </div>

      <div className="relative z-0 isolate flex-1 min-h-0 overflow-y-auto px-8 pt-4 pb-6">
        <div className="grid grid-cols-1 xl:grid-cols-2 gap-6 items-start">
          {/* LEFT: Portable Config Profiles */}
          <section className="min-w-0">
            <div className="flex items-baseline justify-between mb-3">
              <h2 className="text-[17px] leading-6 font-semibold text-[#F1F5F4]">
                Config profile export &amp; import
              </h2>
              <span className="text-[13px] text-[#8C999C]">Schema v1</span>
            </div>

            <div className="space-y-2">
              <div className="slate-row px-4 py-4 space-y-3">
                <div>
                  <div className="text-[15px] font-medium text-[#F1F5F4]">
                    Export current selection
                  </div>
                  <p className="text-[13.5px] text-[#B0BCBE] mt-0.5">
                    Saves your Step 2 questionnaire answers and {selectedIds.length} selected tweak(s). Machine-specific hardware IDs and NIC GUIDs are never exported.
                  </p>
                </div>

                <label className="flex items-center gap-2 text-[13.5px] text-[#B0BCBE] cursor-pointer select-none">
                  <input
                    type="checkbox"
                    checked={includeOverrides}
                    onChange={(e) => setIncludeOverrides(e.target.checked)}
                    className="accent-[#7FA68F] w-4 h-4 cursor-pointer"
                  />
                  <span>Include manual OS/form-factor/TGP overrides</span>
                </label>

                <button
                  type="button"
                  disabled={exporting}
                  onClick={() => void handleExport()}
                  className="h-9 px-4 rounded-[4px] bg-[#7FA68F] hover:bg-[#90B6A0] text-[#0E1412] text-[13.5px] font-semibold inline-flex items-center gap-2 cursor-pointer disabled:opacity-50"
                >
                  <Download className="w-4 h-4" strokeWidth={1.75} />
                  <span>{exporting ? "Exporting…" : "Export profile (.json)"}</span>
                </button>
              </div>

              <div className="slate-row px-4 py-4 space-y-3">
                <div>
                  <div className="text-[15px] font-medium text-[#F1F5F4]">
                    Import profile
                  </div>
                  <p className="text-[13.5px] text-[#B0BCBE] mt-0.5">
                    Validates JSON schema and re-evaluates every tweak against your current PC so desktop-only or protected items stay locked.
                  </p>
                </div>

                <input
                  ref={fileRef}
                  type="file"
                  accept=".json,application/json"
                  className="hidden"
                  onChange={(e) => void handleFileChange(e.target.files?.[0])}
                />

                <button
                  type="button"
                  disabled={!profileContext || importing}
                  onClick={() => fileRef.current?.click()}
                  className="h-9 px-4 rounded-[4px] border border-white/[0.12] bg-white/[0.06] hover:bg-white/[0.10] text-[#F1F5F4] text-[13.5px] font-medium inline-flex items-center gap-2 cursor-pointer disabled:opacity-50"
                >
                  <Upload className="w-4 h-4 text-[#B0BCBE]" strokeWidth={1.5} />
                  <span>{importing ? "Importing…" : "Choose profile (.json)"}</span>
                </button>
              </div>

              {lastImport && (
                <div className="slate-row px-4 py-3.5 text-[13.5px] leading-relaxed text-[#B0BCBE] space-y-1">
                  <div className="text-[#F1F5F4] font-medium">
                    Last import summary
                  </div>
                  <div>Accepted: {lastImport.accepted_ids.length} tweak(s)</div>
                  {lastImport.dropped_protected.length > 0 && (
                    <div className="text-[#D99B52]">
                      Protected / incompatible skipped:{" "}
                      {lastImport.dropped_protected.join(", ")}
                    </div>
                  )}
                  {lastImport.dropped_unknown.length > 0 && (
                    <div className="text-[#8C999C]">
                      Unknown IDs dropped: {lastImport.dropped_unknown.join(", ")}
                    </div>
                  )}
                </div>
              )}
            </div>
          </section>

          {/* RIGHT: Local Portable Storage Paths */}
          <section className="min-w-0">
            <div className="flex items-baseline justify-between mb-3">
              <h2 className="text-[17px] leading-6 font-semibold text-[#F1F5F4]">
                Local storage
              </h2>
              <span className="text-[13px] text-[#8C999C]">Portable data</span>
            </div>

            <div className="space-y-2">
              <div className="slate-row px-4 py-4 flex items-center justify-between gap-4">
                <div className="flex items-start gap-3 min-w-0">
                  <FolderOpen
                    className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                    strokeWidth={1.5}
                  />
                  <div className="min-w-0">
                    <div className="text-[15px] font-medium text-[#F1F5F4]">
                      Vespera data folder
                    </div>
                    <div className="font-mono-code text-[13px] text-[#B0BCBE] truncate mt-0.5">
                      {dataPath}
                    </div>
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => void handleOpenVesperaFolder()}
                  className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium shrink-0 cursor-pointer"
                >
                  Open folder
                </button>
              </div>

              <div className="slate-row px-4 py-4 flex items-center justify-between gap-4">
                <div className="flex items-start gap-3 min-w-0">
                  <FolderOpen
                    className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                    strokeWidth={1.5}
                  />
                  <div className="min-w-0">
                    <div className="text-[15px] font-medium text-[#F1F5F4]">
                      Execution logs folder
                    </div>
                    <div className="font-mono-code text-[13px] text-[#B0BCBE] truncate mt-0.5">
                      {dataPath}\logs
                    </div>
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => void handleOpenLogsFolder()}
                  className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium shrink-0 cursor-pointer"
                >
                  Open logs
                </button>
              </div>
            </div>
          </section>
        </div>
      </div>
    </div>
  );
}
