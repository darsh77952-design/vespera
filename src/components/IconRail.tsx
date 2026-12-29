import {
  Download,
  Gauge,
  Info,
  Network,
  Settings,
  ShieldCheck,
  SlidersHorizontal,
  Wrench,
} from "lucide-react";
import type { NavSection } from "../types/hardware";

interface IconRailProps {
  activeSection: NavSection;
  onSelect: (section: NavSection) => void;
}

interface RailItem {
  id: NavSection;
  label: string;
  icon: typeof Gauge;
  matches: NavSection[];
}

const TOP_ITEMS: RailItem[] = [
  {
    id: "hardware",
    label: "Setup",
    icon: Gauge,
    matches: ["hardware", "questionnaire", "review", "apply"],
  },
  {
    id: "expert",
    label: "Tweaks",
    icon: SlidersHorizontal,
    matches: ["expert"],
  },
  {
    id: "network",
    label: "Network",
    icon: Network,
    matches: ["network"],
  },
  {
    id: "drivers",
    label: "Drivers",
    icon: Download,
    matches: ["drivers"],
  },
  {
    id: "maintenance",
    label: "Cleanup",
    icon: Wrench,
    matches: ["maintenance"],
  },
  {
    id: "rollback",
    label: "Safety",
    icon: ShieldCheck,
    matches: ["rollback"],
  },
];

const BOTTOM_ITEMS: RailItem[] = [
  {
    id: "settings",
    label: "Settings",
    icon: Settings,
    matches: ["settings"],
  },
  {
    id: "about",
    label: "About",
    icon: Info,
    matches: ["about"],
  },
];

export function IconRail({ activeSection, onSelect }: IconRailProps) {
  const renderTile = (item: RailItem) => {
    const Icon = item.icon;
    const isActive = item.matches.includes(activeSection);
    return (
      <button
        key={item.id}
        type="button"
        onClick={() => onSelect(item.id)}
        aria-current={isActive ? "page" : undefined}
        className={`relative w-full h-14 flex flex-col items-center justify-center gap-1 transition-colors duration-140 cursor-pointer rounded-[4px] ${
          isActive
            ? "bg-[rgba(127,166,143,0.12)] text-[#F1F5F4]"
            : "text-[#A0ACAE] hover:bg-white/[0.06] hover:text-[#F1F5F4]"
        }`}
      >
        {isActive && (
          <span
            aria-hidden="true"
            className="absolute left-0 top-2.5 bottom-2.5 w-[3px] rounded-r-[2px] bg-[#7FA68F]"
          />
        )}
        <Icon
          className={`w-[18px] h-[18px] shrink-0 ${
            isActive ? "text-[#F1F5F4]" : "text-[#A0ACAE]"
          }`}
          strokeWidth={1.5}
        />
        <span className="text-[11.5px] leading-none font-medium tracking-[0.01em]">
          {item.label}
        </span>
      </button>
    );
  };

  return (
    <nav
      aria-label="Primary navigation"
      className="w-[72px] shrink-0 h-full bg-[rgba(12,16,17,0.62)] border-r border-white/[0.06] flex flex-col justify-between py-2 px-1"
    >
      <div className="space-y-1">{TOP_ITEMS.map(renderTile)}</div>
      <div className="space-y-1 pt-2 border-t border-white/[0.06]">
        {BOTTOM_ITEMS.map(renderTile)}
      </div>
    </nav>
  );
}
