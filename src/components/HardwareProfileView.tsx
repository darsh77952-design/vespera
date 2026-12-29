import { useEffect, useState } from "react";
import {
  AlertCircle,
  ArrowRight,
  Cable,
  ChevronRight,
  Cpu,
  HardDrive,
  Info,
  Laptop,
  MemoryStick,
  Monitor,
  MonitorSmartphone,
  Network,
  RefreshCw,
  ShieldCheck,
  Wifi,
  X,
  Zap,
} from "lucide-react";
import type {
  EffectiveProfileOverrides,
  ElevationStatus,
  GpuInfo,
  HardwareProfile,
  NavSection,
} from "../types/hardware";

interface HardwareProfileViewProps {
  hardware: HardwareProfile | null;
  overrides: EffectiveProfileOverrides;
  onOverridesChange: (next: EffectiveProfileOverrides) => void;
  elevation: ElevationStatus | null;
  dryRun: boolean;
  isScanning: boolean;
  error: string | null;
  onRescan: () => void;
  onStepSelect: (step: NavSection) => void;
  onContinue: () => void;
}

const WIZARD_STEPS: { id: NavSection; label: string }[] = [
  { id: "hardware", label: "1. Hardware profile" },
  { id: "questionnaire", label: "2. Usage & services" },
  { id: "review", label: "3. Review & presets" },
  { id: "apply", label: "4. Apply & log" },
];

function getMemoryRule(tier: string, roundedGb: number) {
  if (tier === "<=8GB") {
    return {
      title: `Memory relief (${roundedGb} GB tier)`,
      body: "Trims visual animations, disables Copilot and widgets, and adjusts service splitting to recover usable RAM.",
    };
  }
  if (tier === "16GB") {
    return {
      title: `Balanced tuning (${roundedGb} GB tier)`,
      body: "Targets telemetry, background overlays, and unused optional services while preserving normal app caching.",
    };
  }
  return {
    title: `Headroom mode (${roundedGb} GB tier)`,
    body: "Skips aggressive memory-saving tweaks since capacity is ample; focuses on lower background activity and latency.",
  };
}

function getDeviceRule(formFactor: "Laptop" | "Desktop") {
  if (formFactor === "Laptop") {
    return {
      title: "Laptop protections active",
      body: "Preserves Modern Standby, touchpad and Wi-Fi dependencies, and OEM power utilities. Battery warnings stay enabled.",
    };
  }
  return {
    title: "Desktop power tuning unlocked",
    body: "Allows desktop-safe tweaks like disabling USB selective suspend, PCIe link-state power management, and NIC EEE.",
  };
}

function getGraphicsRule(
  hardware: HardwareProfile,
  tgpWatts: number | null,
  formFactor: "Laptop" | "Desktop"
) {
  const discreteGpu = hardware.gpus.find((g) => g.is_discrete);
  const integratedGpu = hardware.gpus.find((g) => !g.is_discrete);
  if (!discreteGpu) {
    return {
      title: "Integrated graphics profile",
      body: "Hides forced max-performance GPU power flags and focuses on overlay cleanup and freeing shared system memory.",
    };
  }
  const hybridNote = integratedGpu
    ? !discreteGpu.active
      ? ` ${shortGpuName(discreteGpu.name)} is in Eco mode with ${integratedGpu.vendor} active; dGPU rules still apply.`
      : ` Paired with ${integratedGpu.name}.`
    : "";

  const inRangeTgp =
    tgpWatts !== null && tgpWatts >= 15 && tgpWatts <= 600 ? tgpWatts : null;

  if (formFactor === "Laptop" && inRangeTgp !== null && inRangeTgp < 60) {
    return {
      title: `Low-TGP GPU rule (${inRangeTgp} W)`,
      body: `Warns against max-performance power flags to prevent thermal throttling; prioritizes overlay and RAM cleanup.${hybridNote}`,
    };
  }
  if (formFactor === "Laptop" && inRangeTgp === null) {
    return {
      title: "Dedicated GPU (TGP unspecified)",
      body: `Surfaces HAGS and shader cache options without assuming high wattage headroom.${hybridNote}`,
    };
  }
  return {
    title:
      inRangeTgp !== null
        ? `Dedicated GPU rule (${inRangeTgp} W)`
        : "Desktop dedicated GPU rule",
    body: `Surfaces HAGS toggle, shader cache tuning, and optional low-latency interrupt tweaks.${hybridNote}`,
  };
}

function shortGpuName(name: string): string {
  return name
    .replace(/NVIDIA GeForce /i, "")
    .replace(/ Laptop GPU/i, "")
    .replace(/AMD Radeon /i, "")
    .trim();
}

function formatVram(gpu: GpuInfo): string {
  if (gpu.vram_gb >= 1) return `${gpu.vram_gb.toFixed(1)} GB`;
  if (gpu.vram_mb > 0) return `${gpu.vram_mb} MB`;
  return "Shared";
}

export function HardwareProfileView({
  hardware,
  overrides,
  onOverridesChange,
  elevation,
  dryRun,
  isScanning,
  error,
  onRescan,
  onStepSelect,
  onContinue,
}: HardwareProfileViewProps) {
  const [tgpDraft, setTgpDraft] = useState<string>(
    overrides.gpuTgpWatts !== null ? String(overrides.gpuTgpWatts) : ""
  );

  useEffect(() => {
    if (overrides.gpuTgpWatts !== null) {
      setTgpDraft(String(overrides.gpuTgpWatts));
    }
  }, [overrides.gpuTgpWatts]);

  const isUnElevated = elevation !== null && !elevation.is_elevated;
  const parsedDraft = tgpDraft === "" ? null : Number(tgpDraft);
  const tgpOutOfRange =
    parsedDraft !== null && (parsedDraft < 15 || parsedDraft > 600);

  const handleTgpChange = (raw: string) => {
    const digitsOnly = raw.replace(/\D/g, "").slice(0, 4);
    setTgpDraft(digitsOnly);
    if (digitsOnly === "") {
      onOverridesChange({ ...overrides, gpuTgpWatts: null });
      return;
    }
    const num = Number(digitsOnly);
    if (Number.isFinite(num) && num >= 15 && num <= 600) {
      onOverridesChange({ ...overrides, gpuTgpWatts: num });
    } else {
      onOverridesChange({ ...overrides, gpuTgpWatts: null });
    }
  };

  const handleClearTgp = () => {
    setTgpDraft("");
    onOverridesChange({ ...overrides, gpuTgpWatts: null });
  };

  const topHeader = (
    <div className="shrink-0 px-8 pt-6 pb-5 border-b border-white/[0.06] space-y-3">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="space-y-2 min-w-0">
          <nav
            aria-label="Setup steps"
            className="flex flex-wrap items-center gap-1.5 text-[13px]"
          >
            {WIZARD_STEPS.map((step, idx) => {
              const isCurrent = step.id === "hardware";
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
            Hardware profile
          </h1>
        </div>

        <button
          type="button"
          onClick={onRescan}
          disabled={isScanning}
          title="Re-scan system hardware"
          className="h-8 px-3 rounded-[4px] text-[13.5px] font-medium text-[#B0BCBE] hover:text-[#F1F5F4] hover:bg-white/[0.06] flex items-center gap-1.5 transition-colors duration-140 disabled:opacity-50 cursor-pointer disabled:cursor-not-allowed shrink-0"
        >
          <RefreshCw
            className={`w-4 h-4 shrink-0 ${isScanning ? "animate-spin" : ""}`}
            strokeWidth={1.5}
          />
          <span>Re-scan</span>
        </button>
      </div>

      {isUnElevated && (
        <div className="px-3.5 py-2 rounded-[6px] bg-white/[0.035] border border-white/[0.075] flex items-center gap-2 text-[13.5px] text-[#B0BCBE]">
          <Info className="w-4 h-4 text-[#D99B52] shrink-0" strokeWidth={1.5} />
          <span>
            Dev mode — standard privilege: Apply disabled, Dry-Run active
          </span>
        </div>
      )}
    </div>
  );

  if (isScanning && !hardware) {
    return (
      <div className="h-full flex flex-col min-h-0">
        {topHeader}
        <div className="flex-1 flex items-center justify-center px-8">
          <div className="flex items-center gap-3 text-[14.5px] text-[#B0BCBE]">
            <RefreshCw
              className="w-4 h-4 animate-spin text-[#7FA68F]"
              strokeWidth={1.5}
            />
            <span>Detecting system hardware…</span>
          </div>
        </div>
      </div>
    );
  }

  if (error && !hardware) {
    return (
      <div className="h-full flex flex-col min-h-0">
        {topHeader}
        <div className="flex-1 px-8 py-6">
          <div className="slate-row max-w-[760px] p-5 flex items-start justify-between gap-4">
            <div className="flex items-start gap-3">
              <AlertCircle
                className="w-4 h-4 text-[#E06C65] shrink-0 mt-0.5"
                strokeWidth={1.5}
              />
              <div>
                <div className="text-[15px] font-medium text-[#F1F5F4]">
                  Hardware detection failed
                </div>
                <div className="text-[13.5px] leading-relaxed text-[#B0BCBE] mt-1 font-mono-code break-all">
                  {error}
                </div>
              </div>
            </div>
            <button
              type="button"
              onClick={onRescan}
              className="h-8 px-3.5 rounded-[4px] bg-white/[0.07] hover:bg-white/[0.11] border border-white/[0.12] text-[13.5px] font-medium text-[#F1F5F4] shrink-0 cursor-pointer transition-colors duration-140"
            >
              Retry
            </button>
          </div>
        </div>
      </div>
    );
  }

  if (!hardware) return null;

  const detectedOsMismatch =
    hardware.os.version === "10" || hardware.os.version === "11"
      ? overrides.osVersion !== hardware.os.version
      : false;
  const detectedFormMismatch = overrides.formFactor !== hardware.form_factor;
  const primaryAdapterIsWifi = hardware.network.adapter_type === "Wi-Fi";
  const discreteGpu = hardware.gpus.find((g) => g.is_discrete) ?? null;

  const memoryRule = getMemoryRule(hardware.ram.tier, hardware.ram.rounded_gb);
  const deviceRule = getDeviceRule(overrides.formFactor);
  const graphicsRule = getGraphicsRule(
    hardware,
    overrides.gpuTgpWatts,
    overrides.formFactor
  );

  const targetParts = [
    `Windows ${overrides.osVersion}`,
    overrides.formFactor,
    `${hardware.ram.rounded_gb} GB`,
  ];
  if (discreteGpu) {
    const label = shortGpuName(discreteGpu.name);
    targetParts.push(discreteGpu.active ? label : `${label} (Eco)`);
  }
  if (overrides.gpuTgpWatts !== null) {
    targetParts.push(`${overrides.gpuTgpWatts} W`);
  }

  return (
    <div className="h-full flex flex-col min-h-0">
      {topHeader}

      <div className="flex-1 min-h-0 overflow-y-auto px-8 py-6">
        {error && (
          <div className="mb-5 px-3.5 py-2.5 slate-row text-[13.5px] text-[#D99B52] flex items-center gap-2">
            <AlertCircle className="w-4 h-4 shrink-0" strokeWidth={1.5} />
            <span className="truncate">Last re-scan failed: {error}</span>
          </div>
        )}

        <div className="grid grid-cols-1 xl:grid-cols-2 gap-6 items-start">
          {/* LEFT COLUMN */}
          <div className="min-w-0">
            <section aria-labelledby="confirm-setup-heading">
              <div className="flex items-baseline justify-between mb-3">
                <h2
                  id="confirm-setup-heading"
                  className="text-[17px] leading-6 font-semibold text-[#F1F5F4]"
                >
                  Confirm setup
                </h2>
                <span className="text-[13px] text-[#8C999C]">
                  Editable overrides
                </span>
              </div>

              <div className="space-y-2">
                {/* Row 1: Windows version */}
                <div className="slate-row-interactive px-4 min-h-[72px] py-3 flex items-center justify-between gap-4">
                  <div className="flex items-start gap-3 min-w-0">
                    <MonitorSmartphone
                      className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                      strokeWidth={1.5}
                    />
                    <div className="min-w-0">
                      <div className="text-[15px] font-medium text-[#F1F5F4]">
                        Windows version
                      </div>
                      <div className="text-[13.5px] text-[#B0BCBE] tabular-nums truncate">
                        {hardware.os.edition_name}
                        {hardware.os.display_version
                          ? ` ${hardware.os.display_version}`
                          : ""}
                        {` · Build ${hardware.os.build_number}.${hardware.os.ubr}`}
                        {detectedOsMismatch
                          ? ` · Override (detected Win ${hardware.os.version})`
                          : ""}
                      </div>
                    </div>
                  </div>

                  <div
                    role="group"
                    aria-label="Target Windows version"
                    className="p-0.5 rounded-[4px] border border-white/[0.08] bg-black/25 flex items-center gap-0.5 shrink-0"
                  >
                    {(["10", "11"] as const).map((ver) => (
                      <button
                        key={ver}
                        type="button"
                        aria-pressed={overrides.osVersion === ver}
                        onClick={() =>
                          onOverridesChange({ ...overrides, osVersion: ver })
                        }
                        className={`h-8 px-3.5 rounded-[3px] text-[13.5px] font-medium transition-colors duration-140 cursor-pointer ${
                          overrides.osVersion === ver
                            ? "bg-[rgba(127,166,143,0.14)] border border-[rgba(127,166,143,0.42)] text-[#F1F5F4]"
                            : "border border-transparent text-[#B0BCBE] hover:text-[#F1F5F4]"
                        }`}
                      >
                        Win {ver}
                      </button>
                    ))}
                  </div>
                </div>

                {/* Row 2: Device type */}
                <div className="slate-row-interactive px-4 min-h-[72px] py-3 flex items-center justify-between gap-4">
                  <div className="flex items-start gap-3 min-w-0">
                    {overrides.formFactor === "Laptop" ? (
                      <Laptop
                        className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                        strokeWidth={1.5}
                      />
                    ) : (
                      <Monitor
                        className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                        strokeWidth={1.5}
                      />
                    )}
                    <div className="min-w-0">
                      <div className="text-[15px] font-medium text-[#F1F5F4]">
                        Device type
                      </div>
                      <div className="text-[13.5px] text-[#B0BCBE] tabular-nums truncate">
                        {hardware.has_battery ? "Battery detected" : "No battery"}
                        {hardware.chassis_types.length > 0
                          ? ` · Chassis ${hardware.chassis_types.join(", ")}`
                          : ""}
                        {detectedFormMismatch
                          ? ` · Override (detected ${hardware.form_factor})`
                          : ""}
                      </div>
                    </div>
                  </div>

                  <div
                    role="group"
                    aria-label="Device form factor"
                    className="p-0.5 rounded-[4px] border border-white/[0.08] bg-black/25 flex items-center gap-0.5 shrink-0"
                  >
                    {(["Laptop", "Desktop"] as const).map((ff) => (
                      <button
                        key={ff}
                        type="button"
                        aria-pressed={overrides.formFactor === ff}
                        onClick={() =>
                          onOverridesChange({ ...overrides, formFactor: ff })
                        }
                        className={`h-8 px-3.5 rounded-[3px] text-[13.5px] font-medium transition-colors duration-140 cursor-pointer ${
                          overrides.formFactor === ff
                            ? "bg-[rgba(127,166,143,0.14)] border border-[rgba(127,166,143,0.42)] text-[#F1F5F4]"
                            : "border border-transparent text-[#B0BCBE] hover:text-[#F1F5F4]"
                        }`}
                      >
                        {ff}
                      </button>
                    ))}
                  </div>
                </div>

                {/* Row 3: Graphics power limit (TGP) — W unit cleanly outside box */}
                <div className="slate-row-interactive px-4 min-h-[72px] py-3 flex flex-wrap items-center justify-between gap-4">
                  <div className="flex items-start gap-3 min-w-0 flex-1">
                    <Zap
                      className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                      strokeWidth={1.5}
                    />
                    <div className="min-w-0">
                      <label
                        htmlFor="gpu-tgp"
                        className="text-[15px] font-medium text-[#F1F5F4] block"
                      >
                        Graphics power limit (TGP)
                      </label>
                      <div className="text-[13.5px] text-[#B0BCBE]">
                        Optional — only needed for gaming laptops. Leave blank if unsure.
                      </div>
                      {tgpOutOfRange && (
                        <div className="text-[13px] text-[#D99B52] mt-0.5 tabular-nums">
                          Enter a value between 15 and 600 W (ignored for rules until in range).
                        </div>
                      )}
                    </div>
                  </div>

                  <div className="flex items-center gap-2 shrink-0">
                    <div className="relative flex items-center">
                      <input
                        id="gpu-tgp"
                        type="text"
                        inputMode="numeric"
                        placeholder="e.g. 105"
                        value={tgpDraft}
                        onChange={(e) => handleTgpChange(e.target.value)}
                        className={`w-[108px] h-8 pl-3 ${
                          tgpDraft !== "" ? "pr-8" : "pr-3"
                        } rounded-[4px] border bg-black/25 text-[14.5px] tabular-nums text-[#F1F5F4] placeholder:text-[#8C999C] transition-colors duration-140 ${
                          tgpOutOfRange
                            ? "border-[#D99B52]/50"
                            : "border-white/[0.10] hover:border-white/[0.18]"
                        }`}
                      />
                      {tgpDraft !== "" && (
                        <button
                          type="button"
                          aria-label="Clear TGP value"
                          onClick={handleClearTgp}
                          className="absolute right-1.5 w-5 h-5 flex items-center justify-center rounded-[3px] text-[#8C999C] hover:text-[#F1F5F4] hover:bg-white/[0.08] cursor-pointer"
                        >
                          <X className="w-3.5 h-3.5" strokeWidth={1.75} />
                        </button>
                      )}
                    </div>
                    <span className="text-[14px] font-medium text-[#8C999C] select-none w-4">
                      W
                    </span>
                  </div>
                </div>
              </div>
            </section>

            {/* Tailoring Rules — 28px gap above */}
            <section aria-labelledby="tailoring-rules-heading" className="mt-7">
              <div className="flex items-baseline justify-between mb-3">
                <h2
                  id="tailoring-rules-heading"
                  className="text-[17px] leading-6 font-semibold text-[#F1F5F4]"
                >
                  Tailoring rules
                </h2>
                <span className="text-[13px] text-[#8C999C]">
                  Applied in Steps 2–3
                </span>
              </div>

              <div className="space-y-2">
                <div className="slate-row px-4 min-h-[72px] py-3 flex items-start gap-3">
                  <MemoryStick
                    className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                    strokeWidth={1.5}
                  />
                  <div className="min-w-0">
                    <div className="text-[14.5px] font-medium text-[#F1F5F4]">
                      {memoryRule.title}
                    </div>
                    <p className="text-[13.5px] leading-relaxed text-[#B0BCBE] mt-0.5">
                      {memoryRule.body}
                    </p>
                  </div>
                </div>

                <div className="slate-row px-4 min-h-[72px] py-3 flex items-start gap-3">
                  <ShieldCheck
                    className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                    strokeWidth={1.5}
                  />
                  <div className="min-w-0">
                    <div className="text-[14.5px] font-medium text-[#F1F5F4]">
                      {deviceRule.title}
                    </div>
                    <p className="text-[13.5px] leading-relaxed text-[#B0BCBE] mt-0.5">
                      {deviceRule.body}
                    </p>
                  </div>
                </div>

                <div className="slate-row px-4 min-h-[72px] py-3 flex items-start gap-3">
                  <Zap
                    className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                    strokeWidth={1.5}
                  />
                  <div className="min-w-0">
                    <div className="text-[14.5px] font-medium text-[#F1F5F4]">
                      {graphicsRule.title}
                    </div>
                    <p className="text-[13.5px] leading-relaxed text-[#B0BCBE] mt-0.5">
                      {graphicsRule.body}
                    </p>
                  </div>
                </div>
              </div>
            </section>
          </div>

          {/* RIGHT COLUMN: Detected hardware (6 individual rows) */}
          <section aria-labelledby="detected-hardware-heading" className="min-w-0">
            <div className="flex items-baseline justify-between mb-3">
              <h2
                id="detected-hardware-heading"
                className="text-[17px] leading-6 font-semibold text-[#F1F5F4]"
              >
                Detected hardware
              </h2>
              <span className="text-[13px] text-[#8C999C] tabular-nums">
                Scanned {new Date(hardware.detected_at).toLocaleTimeString()}
              </span>
            </div>

            <div className="space-y-2">
              <div className="slate-row-interactive px-4 min-h-[72px] py-3 flex items-center justify-between gap-4">
                <div className="flex items-start gap-3 min-w-0">
                  <Cpu
                    className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                    strokeWidth={1.5}
                  />
                  <div className="min-w-0">
                    <div className="text-[13px] text-[#8C999C]">Processor</div>
                    <div className="text-[15px] font-medium text-[#F1F5F4] truncate">
                      {hardware.cpu.name}
                    </div>
                  </div>
                </div>
                <div className="text-right shrink-0 tabular-nums">
                  <div className="text-[14.5px] text-[#F1F5F4]">
                    {hardware.cpu.physical_cores}C / {hardware.cpu.logical_threads}T
                  </div>
                  <div className="text-[13px] text-[#8C999C]">
                    {(hardware.cpu.max_clock_mhz / 1000).toFixed(2)} GHz base
                  </div>
                </div>
              </div>

              <div className="slate-row-interactive px-4 min-h-[72px] py-3 flex items-center justify-between gap-4">
                <div className="flex items-start gap-3 min-w-0">
                  <MemoryStick
                    className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                    strokeWidth={1.5}
                  />
                  <div className="min-w-0">
                    <div className="text-[13px] text-[#8C999C]">Memory</div>
                    <div className="text-[15px] font-medium text-[#F1F5F4] tabular-nums">
                      {hardware.ram.total_gb.toFixed(1)} GB installed
                    </div>
                  </div>
                </div>
                <div className="text-right shrink-0 tabular-nums">
                  <div className="text-[14.5px] text-[#F1F5F4]">
                    {hardware.ram.tier} tier
                  </div>
                  <div className="text-[13px] text-[#8C999C]">
                    {hardware.ram.rounded_gb} GB usable
                  </div>
                </div>
              </div>

              <div className="slate-row-interactive px-4 min-h-[72px] py-3 flex items-center justify-between gap-4">
                <div className="flex items-start gap-3 min-w-0">
                  <HardDrive
                    className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                    strokeWidth={1.5}
                  />
                  <div className="min-w-0">
                    <div className="text-[13px] text-[#8C999C]">
                      System drive ({hardware.storage.system_drive})
                    </div>
                    <div className="text-[15px] font-medium text-[#F1F5F4] truncate">
                      {hardware.storage.model}
                    </div>
                  </div>
                </div>
                <div className="text-right shrink-0 tabular-nums">
                  <div className="text-[14.5px] text-[#F1F5F4]">
                    {hardware.storage.size_gb > 0
                      ? `${hardware.storage.size_gb.toFixed(0)} GB`
                      : "Unknown size"}
                  </div>
                  <div className="text-[13px] text-[#8C999C]">
                    {hardware.storage.media_type}
                  </div>
                </div>
              </div>

              {hardware.gpus.length === 0 ? (
                <div className="slate-row px-4 min-h-[72px] py-3 flex items-center gap-3">
                  <Zap
                    className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0"
                    strokeWidth={1.5}
                  />
                  <div>
                    <div className="text-[13px] text-[#8C999C]">Graphics</div>
                    <div className="text-[14.5px] text-[#B0BCBE]">
                      No physical graphics adapter detected
                    </div>
                  </div>
                </div>
              ) : (
                hardware.gpus.map((gpu, idx) => (
                  <div
                    key={`${gpu.name}-${gpu.pnp_id}-${idx}`}
                    className="slate-row-interactive px-4 min-h-[72px] py-3 flex items-center justify-between gap-4"
                  >
                    <div className="flex items-start gap-3 min-w-0">
                      <Zap
                        className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                        strokeWidth={1.5}
                      />
                      <div className="min-w-0">
                        <div className="text-[13px] text-[#8C999C]">
                          {gpu.is_discrete ? "Dedicated GPU" : "Integrated GPU"}
                          {!gpu.active ? " · Inactive (Eco mode)" : ""}
                        </div>
                        <div className="text-[15px] font-medium text-[#F1F5F4] truncate">
                          {gpu.name}
                        </div>
                      </div>
                    </div>
                    <div className="text-right shrink-0 tabular-nums">
                      <div className="text-[14.5px] text-[#F1F5F4]">
                        {formatVram(gpu)}
                        {gpu.is_discrete ? " VRAM" : " shared"}
                      </div>
                      <div className="text-[13px] text-[#8C999C]">
                        {gpu.vendor}
                        {gpu.driver_version ? ` · ${gpu.driver_version}` : ""}
                      </div>
                    </div>
                  </div>
                ))
              )}

              <div className="slate-row-interactive px-4 min-h-[72px] py-3 flex items-center justify-between gap-4">
                <div className="flex items-start gap-3 min-w-0">
                  {primaryAdapterIsWifi ? (
                    <Wifi
                      className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                      strokeWidth={1.5}
                    />
                  ) : hardware.network.adapter_type === "Ethernet" ? (
                    <Cable
                      className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                      strokeWidth={1.5}
                    />
                  ) : (
                    <Network
                      className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                      strokeWidth={1.5}
                    />
                  )}
                  <div className="min-w-0">
                    <div className="text-[13px] text-[#8C999C]">
                      Active network
                      {hardware.network.name &&
                      hardware.network.name !== hardware.network.adapter_type
                        ? ` · ${hardware.network.adapter_type}`
                        : ""}
                    </div>
                    <div className="text-[15px] font-medium text-[#F1F5F4] truncate">
                      {hardware.network.description || hardware.network.name}
                    </div>
                  </div>
                </div>
                <div className="text-right shrink-0 tabular-nums">
                  <div className="text-[14.5px] text-[#F1F5F4]">
                    {hardware.network.link_speed}
                  </div>
                  <div className="text-[13px] text-[#8C999C]">
                    {hardware.network.dns_servers.length > 0
                      ? `DNS ${hardware.network.dns_servers.join(", ")}`
                      : "DNS Auto"}
                  </div>
                </div>
              </div>
            </div>
          </section>
        </div>
      </div>

      {/* Docked Bottom Action Bar */}
      <footer className="h-[58px] shrink-0 px-8 border-t border-white/[0.06] bg-[rgba(12,16,17,0.45)] flex items-center justify-between gap-4">
        <div className="min-w-0 flex items-center gap-3 text-[13.5px] tabular-nums">
          <span className="text-[#F1F5F4] truncate">
            <span className="text-[#8C999C]">Target: </span>
            {targetParts.join(" · ")}
          </span>
          {(isUnElevated || dryRun) && (
            <span className="text-[#8C999C] hidden sm:inline shrink-0">
              {isUnElevated ? "Standard · Dry-Run" : "Dry-Run"}
            </span>
          )}
        </div>

        <button
          type="button"
          onClick={onContinue}
          className="h-9 px-4 rounded-[4px] bg-[#7FA68F] hover:bg-[#90B6A0] text-[#0E1412] text-[13.5px] font-semibold flex items-center gap-2 transition-colors duration-140 cursor-pointer shrink-0"
        >
          <span>Continue to Usage &amp; Services</span>
          <ArrowRight className="w-4 h-4 shrink-0" strokeWidth={1.75} />
        </button>
      </footer>
    </div>
  );
}
