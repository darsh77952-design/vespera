import {
  ArrowLeft,
  ArrowRight,
  BatteryCharging,
  Bluetooth,
  Briefcase,
  ChevronRight,
  Cloud,
  Cpu,
  Gamepad2,
  Home,
  Printer,
  ShoppingBag,
  Smartphone,
  Terminal,
} from "lucide-react";
import type { NavSection } from "../types/hardware";
import type { QuestionnaireAnswers } from "../types/catalog";

interface UsageViewProps {
  answers: QuestionnaireAnswers;
  onChange: (next: QuestionnaireAnswers) => void;
  formFactor: "Laptop" | "Desktop";
  onStepSelect: (step: NavSection) => void;
  onBack: () => void;
  onContinue: () => void;
}

const WIZARD_STEPS: { id: NavSection; label: string }[] = [
  { id: "hardware", label: "1. Hardware profile" },
  { id: "questionnaire", label: "2. Usage & services" },
  { id: "review", label: "3. Review & presets" },
  { id: "apply", label: "4. Apply & log" },
];

const PRIMARY_USES: {
  id: QuestionnaireAnswers["primary_use"];
  label: string;
  desc: string;
  icon: typeof Gamepad2;
}[] = [
  {
    id: "Gaming",
    label: "Gaming",
    desc: "Prioritizes responsive frame pacing, Game Mode, and low background activity.",
    icon: Gamepad2,
  },
  {
    id: "Work / Study",
    label: "Work / Study",
    desc: "Focuses on quiet, reliable defaults with privacy cleanup and zero risky changes.",
    icon: Briefcase,
  },
  {
    id: "Everyday",
    label: "Everyday",
    desc: "Balanced cleanup removing ads, suggestions, and unused legacy services.",
    icon: Home,
  },
  {
    id: "Heavy multitasking / Dev",
    label: "Heavy multitasking / Dev",
    desc: "Keeps developer workflows and caching intact while removing bloat and telemetry.",
    icon: Terminal,
  },
];

interface FeatureRow {
  key: keyof Omit<QuestionnaireAnswers, "primary_use">;
  label: string;
  desc: string;
  icon: typeof Printer;
  laptopOnly?: boolean;
}

const FEATURE_ROWS: FeatureRow[] = [
  {
    key: "uses_printer",
    label: "Printer or Print to PDF",
    desc: "Saying Yes protects the Print Spooler service so printing and PDF export keep working.",
    icon: Printer,
  },
  {
    key: "uses_xbox",
    label: "Xbox / Game Pass",
    desc: "Saying Yes protects Xbox Live authentication, cloud save sync, and Game Pass networking.",
    icon: Gamepad2,
  },
  {
    key: "uses_bluetooth",
    label: "Bluetooth devices",
    desc: "Saying Yes keeps the Bluetooth support service enabled for wireless audio, mice, and controllers.",
    icon: Bluetooth,
  },
  {
    key: "uses_store_apps",
    label: "Microsoft Store apps",
    desc: "Saying Yes preserves Store app servicing and updates.",
    icon: ShoppingBag,
  },
  {
    key: "uses_onedrive",
    label: "OneDrive cloud sync",
    desc: "Saying Yes ensures recommendations never interfere with OneDrive syncing.",
    icon: Cloud,
  },
  {
    key: "uses_phone_link",
    label: "Phone Link",
    desc: "Saying Yes keeps cross-device notifications and mobile sync services active.",
    icon: Smartphone,
  },
  {
    key: "uses_virtualization",
    label: "Hyper-V / WSL2 / Virtualization",
    desc: "For running Linux (WSL2), Docker, virtual machines, or Android emulators (like BlueStacks) inside Windows. Leave No if you don't use or recognize these.",
    icon: Cpu,
  },
  {
    key: "battery_life_priority",
    label: "Battery life priority",
    desc: "Saying Yes locks out power-hungry plans and hardware power-saving overrides to protect laptop battery life.",
    icon: BatteryCharging,
    laptopOnly: true,
  },
];

export function UsageView({
  answers,
  onChange,
  formFactor,
  onStepSelect,
  onBack,
  onContinue,
}: UsageViewProps) {
  const visibleFeatures = FEATURE_ROWS.filter(
    (f) => !f.laptopOnly || formFactor === "Laptop"
  );

  const protectedCount = visibleFeatures.filter((f) => answers[f.key]).length;

  return (
    <div className="h-full flex flex-col min-h-0">
      {/* Header */}
      <div className="shrink-0 px-8 pt-6 pb-5 border-b border-white/[0.06] space-y-2">
        <nav
          aria-label="Setup steps"
          className="flex flex-wrap items-center gap-1.5 text-[13px]"
        >
          {WIZARD_STEPS.map((step, idx) => {
            const isCurrent = step.id === "questionnaire";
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
          Usage &amp; services
        </h1>
        <p className="text-[13.5px] text-[#B0BCBE]">
          Tell Vespera what you rely on so important Windows features stay protected.
        </p>
      </div>

      {/* Two-Column Questionnaire */}
      <div className="flex-1 min-h-0 overflow-y-auto px-8 py-6">
        <div className="grid grid-cols-1 xl:grid-cols-2 gap-6 items-start">
          {/* Left: Primary use */}
          <section aria-labelledby="primary-use-heading" className="min-w-0">
            <div className="flex items-baseline justify-between mb-3">
              <h2
                id="primary-use-heading"
                className="text-[17px] leading-6 font-semibold text-[#F1F5F4]"
              >
                Primary use
              </h2>
              <span className="text-[13px] text-[#8C999C]">
                Guides default preset
              </span>
            </div>

            <div className="space-y-2">
              {PRIMARY_USES.map((item) => {
                const Icon = item.icon;
                const active = answers.primary_use === item.id;
                return (
                  <button
                    key={item.id}
                    type="button"
                    aria-pressed={active}
                    onClick={() => onChange({ ...answers, primary_use: item.id })}
                    className={`w-full text-left px-4 min-h-[76px] py-3 rounded-[6px] border transition-colors duration-140 flex items-start gap-3 cursor-pointer ${
                      active
                        ? "bg-[rgba(127,166,143,0.12)] border-[rgba(127,166,143,0.42)]"
                        : "bg-white/[0.045] hover:bg-white/[0.07] border-white/[0.075]"
                    }`}
                  >
                    <Icon
                      className={`w-[18px] h-[18px] shrink-0 mt-0.5 ${
                        active ? "text-[#7FA68F]" : "text-[#B0BCBE]"
                      }`}
                      strokeWidth={1.5}
                    />
                    <div className="min-w-0 flex-1">
                      <div className="text-[15px] font-medium text-[#F1F5F4]">
                        {item.label}
                      </div>
                      <p className="text-[13.5px] leading-relaxed text-[#B0BCBE] mt-0.5">
                        {item.desc}
                      </p>
                    </div>
                  </button>
                );
              })}
            </div>
          </section>

          {/* Right: Features & Peripherals */}
          <section aria-labelledby="features-heading" className="min-w-0">
            <div className="flex items-baseline justify-between mb-3">
              <h2
                id="features-heading"
                className="text-[17px] leading-6 font-semibold text-[#F1F5F4]"
              >
                Features &amp; peripherals
              </h2>
              <span className="text-[13px] text-[#8C999C] tabular-nums">
                {protectedCount} protected
              </span>
            </div>

            <div className="space-y-2">
              {visibleFeatures.map((row) => {
                const Icon = row.icon;
                const val = answers[row.key];
                return (
                  <div
                    key={row.key}
                    className="slate-row-interactive px-4 min-h-[72px] py-3 flex items-center justify-between gap-4"
                  >
                    <div className="flex items-start gap-3 min-w-0 flex-1">
                      <Icon
                        className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5"
                        strokeWidth={1.5}
                      />
                      <div className="min-w-0">
                        <div className="text-[15px] font-medium text-[#F1F5F4]">
                          {row.label}
                        </div>
                        <p className="text-[13px] leading-relaxed text-[#B0BCBE] mt-0.5">
                          {row.desc}
                        </p>
                      </div>
                    </div>

                    <div
                      role="group"
                      aria-label={row.label}
                      className="p-0.5 rounded-[4px] border border-white/[0.08] bg-black/25 flex items-center gap-0.5 shrink-0"
                    >
                      {([true, false] as const).map((choice) => {
                        const selected = val === choice;
                        return (
                          <button
                            key={choice ? "yes" : "no"}
                            type="button"
                            aria-pressed={selected}
                            onClick={() =>
                              onChange({ ...answers, [row.key]: choice })
                            }
                            className={`h-8 px-3 rounded-[3px] text-[13px] font-medium transition-colors duration-140 cursor-pointer ${
                              selected
                                ? "bg-[rgba(127,166,143,0.14)] border border-[rgba(127,166,143,0.42)] text-[#F1F5F4]"
                                : "border border-transparent text-[#B0BCBE] hover:text-[#F1F5F4]"
                            }`}
                          >
                            {choice ? "Yes" : "No"}
                          </button>
                        );
                      })}
                    </div>
                  </div>
                );
              })}
            </div>
          </section>
        </div>
      </div>

      {/* Docked Bottom Bar */}
      <footer className="h-[58px] shrink-0 px-8 border-t border-white/[0.06] bg-[rgba(12,16,17,0.45)] flex items-center justify-between gap-4">
        <button
          type="button"
          onClick={onBack}
          className="h-9 px-3.5 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13.5px] font-medium flex items-center gap-2 transition-colors duration-140 cursor-pointer"
        >
          <ArrowLeft className="w-4 h-4 shrink-0" strokeWidth={1.5} />
          <span>Back</span>
        </button>

        <button
          type="button"
          onClick={onContinue}
          className="h-9 px-4 rounded-[4px] bg-[#7FA68F] hover:bg-[#90B6A0] text-[#0E1412] text-[13.5px] font-semibold flex items-center gap-2 transition-colors duration-140 cursor-pointer shrink-0"
        >
          <span>Review tweaks</span>
          <ArrowRight className="w-4 h-4 shrink-0" strokeWidth={1.75} />
        </button>
      </footer>
    </div>
  );
}
