import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Titlebar } from "./components/Titlebar";
import { IconRail } from "./components/IconRail";
import { HardwareProfileView } from "./components/HardwareProfileView";
import { UsageView } from "./components/UsageView";
import { ReviewView } from "./components/ReviewView";
import { ApplyView } from "./components/ApplyView";
import { TweaksView } from "./components/TweaksView";
import { SafetyView, type AppNotice } from "./components/SafetyView";
import { NetworkView } from "./components/NetworkView";
import { DriversView } from "./components/DriversView";
import { MaintenanceView } from "./components/MaintenanceView";
import { SettingsView } from "./components/SettingsView";
import { AboutView } from "./components/AboutView";
import { PostRebootBanner } from "./components/PostRebootBanner";
import {
  confirmVerificationOk,
  detectHardware,
  evaluateCatalog,
  executeTweaks,
  getElevationStatus,
  getVerificationState,
  launchSystemRestoreUi,
  listSnapshots,
  isTauriRuntime,
  revertSnapshot,
} from "./lib/tauri";
import type {
  EffectiveProfileOverrides,
  ElevationStatus,
  HardwareProfile,
  NavSection,
} from "./types/hardware";
import {
  DEFAULT_QUESTIONNAIRE,
  type ApplyReport,
  type EvaluatedTweak,
  type PresetName,
  type ProfileContext,
  type QuestionnaireAnswers,
} from "./types/catalog";
import type { RevertReport, Snapshot, VerificationState } from "./types/safety";
import type { ProfileImportResult } from "./types/system";

function computePresetIds(
  tweaks: EvaluatedTweak[],
  preset: PresetName
): string[] {
  if (preset === "Custom") return [];
  return tweaks
    .filter(
      (t) =>
        t.status !== "protected" &&
        t.status !== "incompatible" &&
        t.presets.includes(preset)
    )
    .map((t) => t.id);
}

export default function App() {
  const [activeSection, setActiveSection] = useState<NavSection>("hardware");
  const [dryRun, setDryRun] = useState<boolean>(true);
  const [elevation, setElevation] = useState<ElevationStatus | null>(null);
  const [hardware, setHardware] = useState<HardwareProfile | null>(null);
  const [isScanning, setIsScanning] = useState<boolean>(true);
  const [scanError, setScanError] = useState<string | null>(null);
  const [overrides, setOverrides] = useState<EffectiveProfileOverrides>({
    osVersion: "11",
    formFactor: "Desktop",
    gpuTgpWatts: null,
  });

  // Shared Milestone 3 state (synced across Setup Step 3 and Tweaks rail tab)
  const [answers, setAnswers] = useState<QuestionnaireAnswers>(
    DEFAULT_QUESTIONNAIRE
  );
  const [catalog, setCatalog] = useState<EvaluatedTweak[]>([]);
  const [catalogLoading, setCatalogLoading] = useState<boolean>(false);
  const [catalogError, setCatalogError] = useState<string | null>(null);
  const [activePreset, setActivePreset] = useState<PresetName>("Balanced");
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const hasInitRef = useRef<boolean>(false);
  const catalogDebounceStartedRef = useRef<boolean>(false);

  const [applyReport, setApplyReport] = useState<ApplyReport | null>(null);
  const [applyRunning, setApplyRunning] = useState<boolean>(false);
  const [applyError, setApplyError] = useState<string | null>(null);

  const [notice, setNotice] = useState<AppNotice | null>(null);

  const [verification, setVerification] = useState<VerificationState | null>(
    null
  );
  const [pendingSnapshot, setPendingSnapshot] = useState<
    Snapshot | null | undefined
  >(undefined);
  const [bannerDismissed, setBannerDismissed] = useState<boolean>(false);
  const [bannerBusy, setBannerBusy] = useState<boolean>(false);
  const [externalRevertReport, setExternalRevertReport] =
    useState<RevertReport | null>(null);

  const scanSeqRef = useRef(0);
  const catalogSeqRef = useRef(0);
  const verificationSeqRef = useRef(0);
  const applyInFlightRef = useRef(false);
  const bannerInFlightRef = useRef(false);

  const profileContext: ProfileContext | null = useMemo(() => {
    if (!hardware) return null;
    return {
      os_version: overrides.osVersion,
      form_factor: overrides.formFactor,
      gpu_tgp_watts: overrides.gpuTgpWatts,
      hardware,
    };
  }, [hardware, overrides]);

  const runScan = useCallback(async () => {
    const seq = ++scanSeqRef.current;
    setIsScanning(true);
    setScanError(null);
    try {
      const profile = await detectHardware();
      if (seq !== scanSeqRef.current) return;
      setHardware(profile);
      setOverrides((prev) => ({
        ...prev,
        osVersion: profile.os.version === "10" ? "10" : "11",
        formFactor: profile.form_factor === "Laptop" ? "Laptop" : "Desktop",
      }));
    } catch (err) {
      if (seq !== scanSeqRef.current) return;
      setScanError(err instanceof Error ? err.message : String(err));
    } finally {
      if (seq === scanSeqRef.current) {
        setIsScanning(false);
      }
    }
  }, []);

  const refreshCatalog = useCallback(
    async (ctx: ProfileContext | null, ans: QuestionnaireAnswers) => {
      if (!ctx) return;
      const seq = ++catalogSeqRef.current;
      setCatalogLoading(true);
      setCatalogError(null);
      try {
        const evaluated = await evaluateCatalog(ctx, ans);
        if (seq !== catalogSeqRef.current) return;
        setCatalog(evaluated);
        if (!hasInitRef.current) {
          hasInitRef.current = true;
          setSelectedIds(computePresetIds(evaluated, "Balanced"));
        } else {
          setSelectedIds((prev) => {
            const allowed = new Set(
              evaluated
                .filter(
                  (t) =>
                    t.status !== "protected" && t.status !== "incompatible"
                )
                .map((t) => t.id)
            );
            return prev.filter((id) => allowed.has(id));
          });
        }
      } catch (err) {
        if (seq !== catalogSeqRef.current) return;
        setCatalogError(err instanceof Error ? err.message : String(err));
      } finally {
        if (seq === catalogSeqRef.current) {
          setCatalogLoading(false);
        }
      }
    },
    []
  );

  const refreshVerification = useCallback(async () => {
    const seq = ++verificationSeqRef.current;
    try {
      const state = await getVerificationState();
      if (seq !== verificationSeqRef.current) return;
      setVerification(state);
      if (!state.pending) {
        setPendingSnapshot(undefined);
        return;
      }
      try {
        const snaps = await listSnapshots();
        if (seq !== verificationSeqRef.current) return;
        const found = snaps.find((s) => s.id === state.pending?.snapshot_id) ?? null;
        setPendingSnapshot(found);
      } catch {
        if (seq !== verificationSeqRef.current) return;
        setPendingSnapshot(undefined);
      }
    } catch {
      // Ignore quietly if unavailable
    }
  }, []);

  useEffect(() => {
    void (async () => {
      try {
        const status = await getElevationStatus();
        setElevation(status);
        // Flip Dry-Run OFF by default when launched elevated in release builds;
        // lock ON when un-elevated in dev/standard mode.
        setDryRun(!status.is_elevated);
      } catch {
        setElevation({ is_elevated: false, is_debug_build: true });
        setDryRun(true);
      }
    })();
    void runScan();
    void refreshVerification();
  }, [runScan, refreshVerification]);

  // Clear transient action notices whenever switching rail tabs or wizard steps
  // (PostRebootBanner intentionally stays persistent across tabs).
  useEffect(() => {
    setNotice(null);
  }, [activeSection]);

  useEffect(() => {
    if (!profileContext) return;
    if (!catalogDebounceStartedRef.current) {
      catalogDebounceStartedRef.current = true;
      void refreshCatalog(profileContext, answers);
      return;
    }
    const timer = window.setTimeout(() => {
      void refreshCatalog(profileContext, answers);
    }, 180);
    return () => {
      window.clearTimeout(timer);
    };
  }, [profileContext, answers, refreshCatalog]);

  const handleSelectPreset = (preset: PresetName) => {
    setActivePreset(preset);
    if (preset !== "Custom") {
      setSelectedIds(computePresetIds(catalog, preset));
    }
  };

  const handleToggleTweak = (id: string) => {
    const target = catalog.find((t) => t.id === id);
    if (
      target &&
      (target.status === "protected" || target.status === "incompatible")
    ) {
      return;
    }
    setActivePreset("Custom");
    setSelectedIds((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]
    );
  };

  const handleImportApplied = (result: ProfileImportResult) => {
    setAnswers(result.profile.answers);
    if (
      result.profile.os_version_override === "10" ||
      result.profile.os_version_override === "11"
    ) {
      setOverrides((prev) => ({
        ...prev,
        osVersion: result.profile.os_version_override as "10" | "11",
      }));
    }
    if (
      result.profile.form_factor_override === "Laptop" ||
      result.profile.form_factor_override === "Desktop"
    ) {
      setOverrides((prev) => ({
        ...prev,
        formFactor: result.profile.form_factor_override as "Laptop" | "Desktop",
      }));
    }
    if (result.profile.gpu_tgp_watts !== null) {
      setOverrides((prev) => ({
        ...prev,
        gpuTgpWatts: result.profile.gpu_tgp_watts,
      }));
    }
    setActivePreset("Custom");
    setSelectedIds(result.accepted_ids);
  };

  const handleRunApply = async (runDryRun: boolean) => {
    if (!profileContext || applyInFlightRef.current) return;
    applyInFlightRef.current = true;
    setApplyRunning(true);
    setApplyError(null);
    try {
      const report = await executeTweaks(
        selectedIds,
        profileContext,
        answers,
        runDryRun
      );
      setApplyReport(report);
      if (!report.dry_run) {
        await refreshVerification();
        await refreshCatalog(profileContext, answers);
      }
      setNotice({
        tone: report.error_count > 0 ? "warn" : "info",
        text: report.dry_run
          ? `Dry-Run complete: ${report.applied_count} planned, ${report.skipped_count} already applied/skipped. Zero OS changes made.`
          : `Applied ${report.applied_count} change(s), ${report.skipped_count} skipped, ${report.error_count} error(s).`,
      });
    } catch (err) {
      setApplyError(err instanceof Error ? err.message : String(err));
    } finally {
      applyInFlightRef.current = false;
      setApplyRunning(false);
    }
  };

  const handleConfirmOk = async () => {
    if (bannerInFlightRef.current) return;
    bannerInFlightRef.current = true;
    setBannerBusy(true);
    try {
      const result = await confirmVerificationOk();
      setNotice({ tone: "info", text: result.message });
      await refreshVerification();
    } catch (err) {
      setNotice({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      bannerInFlightRef.current = false;
      setBannerBusy(false);
    }
  };

  const handleBannerRevert = async () => {
    if (!verification?.pending || bannerInFlightRef.current) return;
    bannerInFlightRef.current = true;
    setBannerBusy(true);
    try {
      const isUnElevated = elevation !== null && !elevation.is_elevated;
      const report = await revertSnapshot(
        verification.pending.snapshot_id,
        dryRun || isUnElevated
      );
      setExternalRevertReport(report);
      setActiveSection("rollback");
    } catch (err) {
      setNotice({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      bannerInFlightRef.current = false;
      setBannerBusy(false);
    }
  };

  const handleBannerSystemRestore = async () => {
    try {
      await launchSystemRestoreUi();
    } catch (err) {
      setNotice({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    }
  };

  const selectedTweaks = useMemo(() => {
    const set = new Set(selectedIds);
    return catalog.filter((t) => set.has(t.id));
  }, [catalog, selectedIds]);

  const isWin11Mica =
    isTauriRuntime() && hardware !== null && hardware.os.build_number >= 22000;

  return (
    <div
      className={`h-screen w-screen overflow-hidden flex flex-col text-[#F1F5F4] transition-colors duration-200 ${
        isWin11Mica ? "bg-[rgba(18,23,24,0.78)]" : "bg-[#121718]"
      }`}
    >
      <Titlebar dryRun={dryRun} />

      <div className="flex-1 min-h-0 flex overflow-hidden">
        <IconRail activeSection={activeSection} onSelect={setActiveSection} />

        <main className="flex-1 min-w-0 min-h-0 flex flex-col overflow-hidden">
          {verification && !bannerDismissed && (
            <PostRebootBanner
              state={verification}
              pendingSnapshot={pendingSnapshot}
              busy={bannerBusy}
              onConfirmOk={() => void handleConfirmOk()}
              onRevert={() => void handleBannerRevert()}
              onRemindLater={() => setBannerDismissed(true)}
              onOpenSystemRestore={() => void handleBannerSystemRestore()}
            />
          )}

          {notice && (
            <div
              className={`shrink-0 mx-8 mt-3 px-4 py-2.5 rounded-[6px] border border-white/[0.08] bg-white/[0.045] flex items-center justify-between gap-4 text-[13.5px] ${
                notice.tone === "error"
                  ? "text-[#E06C65]"
                  : notice.tone === "warn"
                  ? "text-[#D99B52]"
                  : "text-[#B0BCBE]"
              }`}
            >
              <span>{notice.text}</span>
              <button
                type="button"
                onClick={() => setNotice(null)}
                className="text-[13px] text-[#8C999C] hover:text-[#F1F5F4] cursor-pointer shrink-0"
              >
                Dismiss
              </button>
            </div>
          )}

          <div className="flex-1 min-h-0 overflow-hidden">
            {activeSection === "hardware" ? (
              <HardwareProfileView
                hardware={hardware}
                overrides={overrides}
                onOverridesChange={setOverrides}
                elevation={elevation}
                dryRun={dryRun}
                isScanning={isScanning}
                error={scanError}
                onRescan={() => void runScan()}
                onStepSelect={setActiveSection}
                onContinue={() => setActiveSection("questionnaire")}
              />
            ) : activeSection === "questionnaire" ? (
              <UsageView
                answers={answers}
                onChange={setAnswers}
                formFactor={overrides.formFactor}
                onStepSelect={setActiveSection}
                onBack={() => setActiveSection("hardware")}
                onContinue={() => setActiveSection("review")}
              />
            ) : activeSection === "review" ? (
              <ReviewView
                tweaks={catalog}
                loading={catalogLoading}
                error={catalogError}
                selectedIds={selectedIds}
                activePreset={activePreset}
                onSelectPreset={handleSelectPreset}
                onToggleTweak={handleToggleTweak}
                onReload={() => void refreshCatalog(profileContext, answers)}
                onStepSelect={setActiveSection}
                onBack={() => setActiveSection("questionnaire")}
                onContinue={() => setActiveSection("apply")}
                dryRun={dryRun || (elevation !== null && !elevation.is_elevated)}
                onNotify={setNotice}
              />
            ) : activeSection === "apply" ? (
              <ApplyView
                selectedTweaks={selectedTweaks}
                elevation={elevation}
                dryRun={dryRun}
                onToggleDryRun={() => {
                  if (elevation?.is_elevated) setDryRun((prev) => !prev);
                }}
                report={applyReport}
                running={applyRunning}
                error={applyError}
                onRun={(d) => void handleRunApply(d)}
                onStepSelect={setActiveSection}
                onBack={() => setActiveSection("review")}
                onOpenSafety={() => setActiveSection("rollback")}
                onNotify={setNotice}
              />
            ) : activeSection === "expert" ? (
              <TweaksView
                tweaks={catalog}
                loading={catalogLoading}
                error={catalogError}
                selectedIds={selectedIds}
                onToggleTweak={handleToggleTweak}
                onReload={() => void refreshCatalog(profileContext, answers)}
                onGoToReview={() => setActiveSection("review")}
              />
            ) : activeSection === "network" ? (
              <NetworkView
                elevation={elevation}
                dryRun={dryRun}
                onNotify={setNotice}
              />
            ) : activeSection === "drivers" ? (
              <DriversView
                elevation={elevation}
                dryRun={dryRun}
                onNotify={setNotice}
                onRefreshVerification={refreshVerification}
              />
            ) : activeSection === "maintenance" ? (
              <MaintenanceView
                hardware={hardware}
                elevation={elevation}
                dryRun={dryRun}
                onNotify={setNotice}
              />
            ) : activeSection === "rollback" ? (
              <SafetyView
                elevation={elevation}
                dryRun={dryRun}
                verification={verification}
                onVerificationChange={(next) => {
                  setVerification(next);
                  setBannerDismissed(false);
                  void refreshVerification();
                }}
                onNotify={setNotice}
                externalRevertReport={externalRevertReport}
                onClearExternalRevertReport={() =>
                  setExternalRevertReport(null)
                }
              />
            ) : activeSection === "settings" ? (
              <SettingsView
                overrides={overrides}
                answers={answers}
                selectedIds={selectedIds}
                profileContext={profileContext}
                onImportApplied={handleImportApplied}
                onNotify={setNotice}
              />
            ) : (
              <AboutView
                dryRun={dryRun || (elevation !== null && !elevation.is_elevated)}
                onNotify={setNotice}
              />
            )}
          </div>
        </main>
      </div>
    </div>
  );
}
