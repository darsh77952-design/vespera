import { useMemo, useState } from "react";
import {
  ArrowRight,
  Check,
  ChevronDown,
  ChevronRight,
  Lock,
  RefreshCw,
  Search,
} from "lucide-react";
import type { EvaluatedTweak } from "../types/catalog";

interface TweaksViewProps {
  tweaks: EvaluatedTweak[];
  loading: boolean;
  error: string | null;
  selectedIds: string[];
  onToggleTweak: (id: string) => void;
  onReload: () => void;
  onGoToReview: () => void;
}

function riskTextColor(risk: string): string {
  if (risk === "Advanced") return "text-[#E06C65]";
  if (risk === "Moderate") return "text-[#D99B52]";
  return "text-[#7FA68F]";
}

export function TweaksView({
  tweaks,
  loading,
  error,
  selectedIds,
  onToggleTweak,
  onReload,
  onGoToReview,
}: TweaksViewProps) {
  const [query, setQuery] = useState("");
  const [categoryFilter, setCategoryFilter] = useState<string>("All");
  const [riskFilter, setRiskFilter] = useState<string>("All");
  const [showLocked, setShowLocked] = useState<boolean>(true);
  const [expandedId, setExpandedId] = useState<string | null>(null);

  const selectedSet = useMemo(() => new Set(selectedIds), [selectedIds]);

  const categories = useMemo(() => {
    const set = new Set<string>();
    for (const t of tweaks) set.add(t.category);
    return ["All", ...Array.from(set)];
  }, [tweaks]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return tweaks.filter((t) => {
      if (!showLocked && (t.status === "protected" || t.status === "incompatible")) {
        return false;
      }
      if (categoryFilter !== "All" && t.category !== categoryFilter) {
        return false;
      }
      if (riskFilter !== "All" && t.risk !== riskFilter) {
        return false;
      }
      if (
        q &&
        !t.name.toLowerCase().includes(q) &&
        !t.description.toLowerCase().includes(q) &&
        !t.technical_summary.toLowerCase().includes(q) &&
        !t.category.toLowerCase().includes(q)
      ) {
        return false;
      }
      return true;
    });
  }, [tweaks, query, categoryFilter, riskFilter, showLocked]);

  return (
    <div className="h-full flex flex-col min-h-0">
      {/* Header */}
      <div className="shrink-0 px-8 pt-6 pb-4 border-b border-white/[0.06] space-y-4">
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div>
            <div className="text-[13px] text-[#8C999C] mb-1">
              Full catalog · Synced with Setup Step 3
            </div>
            <h1 className="text-[22px] leading-7 font-semibold text-[#F1F5F4] tracking-[-0.01em]">
              Tweaks
            </h1>
            <p className="text-[13.5px] text-[#B0BCBE] mt-1">
              Browse, search, and toggle individual reversible tweaks with live current-to-planned values.
            </p>
          </div>

          <button
            type="button"
            onClick={onReload}
            disabled={loading}
            className="h-8 px-3 rounded-[4px] text-[13.5px] font-medium text-[#B0BCBE] hover:text-[#F1F5F4] hover:bg-white/[0.06] flex items-center gap-1.5 transition-colors duration-140 cursor-pointer disabled:opacity-50"
          >
            <RefreshCw
              className={`w-4 h-4 shrink-0 ${loading ? "animate-spin" : ""}`}
              strokeWidth={1.5}
            />
            <span>Refresh states</span>
          </button>
        </div>

        {/* Search & Filters */}
        <div className="flex flex-wrap items-center gap-3">
          <div className="relative flex-1 min-w-[240px] max-w-[420px]">
            <Search
              className="w-4 h-4 text-[#8C999C] absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none"
              strokeWidth={1.5}
            />
            <input
              type="text"
              placeholder="Search tweaks, services, or registry paths"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              className="w-full h-9 pl-9 pr-3 rounded-[4px] border border-white/[0.10] bg-black/25 text-[13.5px] text-[#F1F5F4] placeholder:text-[#8C999C]"
            />
          </div>

          <select
            aria-label="Filter by category"
            value={categoryFilter}
            onChange={(e) => setCategoryFilter(e.target.value)}
            className="h-9 px-3 rounded-[4px] border border-white/[0.10] bg-[#1A2122] text-[13.5px] text-[#F1F5F4] cursor-pointer max-w-[220px]"
          >
            {categories.map((cat) => (
              <option key={cat} value={cat}>
                {cat === "All" ? "All categories" : cat}
              </option>
            ))}
          </select>

          <select
            aria-label="Filter by risk"
            value={riskFilter}
            onChange={(e) => setRiskFilter(e.target.value)}
            className="h-9 px-3 rounded-[4px] border border-white/[0.10] bg-[#1A2122] text-[13.5px] text-[#F1F5F4] cursor-pointer"
          >
            <option value="All">All risk levels</option>
            <option value="Safe">Safe</option>
            <option value="Moderate">Moderate</option>
            <option value="Advanced">Advanced</option>
          </select>

          <label className="flex items-center gap-2 text-[13.5px] text-[#B0BCBE] cursor-pointer select-none xl:ml-auto">
            <input
              type="checkbox"
              checked={showLocked}
              onChange={(e) => setShowLocked(e.target.checked)}
              className="accent-[#7FA68F] w-4 h-4 cursor-pointer"
            />
            <span>Show protected &amp; incompatible</span>
          </label>
        </div>
      </div>

      {/* Catalog List */}
      <div className="flex-1 min-h-0 overflow-y-auto px-8 py-6">
        {error && (
          <div className="mb-4 slate-row px-4 py-3 text-[13.5px] text-[#E06C65]">
            {error}
          </div>
        )}

        {loading && tweaks.length === 0 ? (
          <div className="slate-row px-4 py-6 flex items-center gap-3 text-[14px] text-[#B0BCBE]">
            <RefreshCw className="w-4 h-4 animate-spin text-[#7FA68F]" strokeWidth={1.5} />
            <span>Scanning catalog against live system values…</span>
          </div>
        ) : filtered.length === 0 ? (
          <div className="slate-row px-4 py-6 text-[14px] text-[#B0BCBE]">
            No tweaks match your current search or filters.
          </div>
        ) : (
          <div className="space-y-2">
            {filtered.map((tweak) => {
              const locked =
                tweak.status === "protected" || tweak.status === "incompatible";
              const checked = selectedSet.has(tweak.id);
              const isExpanded = expandedId === tweak.id;
              const osLabel =
                tweak.os_support === "win11"
                  ? "Win 11"
                  : tweak.os_support === "win10"
                  ? "Win 10"
                  : "Win 10/11";

              return (
                <div
                  key={tweak.id}
                  className={`slate-row overflow-hidden ${
                    locked ? "opacity-70" : ""
                  }`}
                >
                  <div className="px-4 py-3.5 flex items-start justify-between gap-4">
                    <div className="flex items-start gap-3 min-w-0 flex-1">
                      <button
                        type="button"
                        disabled={locked}
                        aria-pressed={checked}
                        aria-label={`Toggle ${tweak.name}`}
                        onClick={() => onToggleTweak(tweak.id)}
                        className={`mt-0.5 w-5 h-5 rounded-[4px] border shrink-0 flex items-center justify-center transition-colors duration-140 ${
                          locked
                            ? "border-white/[0.10] bg-black/20 cursor-not-allowed"
                            : checked
                            ? "border-[#7FA68F] bg-[#7FA68F] text-[#0E1412] cursor-pointer"
                            : "border-white/[0.20] bg-black/25 hover:border-white/[0.35] cursor-pointer"
                        }`}
                      >
                        {locked ? (
                          <Lock className="w-3 h-3 text-[#8C999C]" strokeWidth={1.75} />
                        ) : checked ? (
                          <Check className="w-3.5 h-3.5" strokeWidth={2.5} />
                        ) : null}
                      </button>

                      <div className="min-w-0 flex-1">
                        <div className="flex flex-wrap items-baseline gap-x-3 gap-y-0.5">
                          <span className="text-[15px] font-medium text-[#F1F5F4]">
                            {tweak.name}
                          </span>
                          <span className="text-[13px] text-[#8C999C]">
                            {tweak.category}
                          </span>
                          <span
                            className={`text-[13px] font-medium ${riskTextColor(
                              tweak.risk
                            )}`}
                          >
                            {tweak.risk}
                          </span>
                          <span className="text-[13px] text-[#8C999C]">
                            {osLabel}
                          </span>
                          {tweak.already_applied ? (
                            <span className="text-[13px] text-[#7FA68F]">
                              Applied
                            </span>
                          ) : (
                            <span className="text-[13px] text-[#8C999C]">
                              Default / Pending
                            </span>
                          )}
                          {locked && (
                            <span className="text-[13px] text-[#8C999C]">
                              {tweak.status === "protected"
                                ? "Protected"
                                : "Incompatible"}
                            </span>
                          )}
                        </div>
                        <p className="text-[13.5px] leading-relaxed text-[#B0BCBE] mt-0.5">
                          {tweak.description}
                        </p>
                        {tweak.reason.trim().length > 0 && (
                          <div className="text-[13px] italic text-[#8C999C] mt-1">
                            {tweak.reason}
                          </div>
                        )}
                      </div>
                    </div>

                    <button
                      type="button"
                      onClick={() => setExpandedId(isExpanded ? null : tweak.id)}
                      className="h-8 px-2.5 rounded-[4px] text-[13px] text-[#B0BCBE] hover:text-[#F1F5F4] hover:bg-white/[0.06] flex items-center gap-1 shrink-0 cursor-pointer transition-colors duration-140"
                    >
                      <span>Inspect</span>
                      {isExpanded ? (
                        <ChevronDown className="w-4 h-4" strokeWidth={1.5} />
                      ) : (
                        <ChevronRight className="w-4 h-4" strokeWidth={1.5} />
                      )}
                    </button>
                  </div>

                  {isExpanded && (
                    <div className="px-4 py-3 border-t border-white/[0.06] bg-black/25 space-y-2.5 font-mono-code text-[13.5px] leading-[1.55]">
                      <div className="text-[#8C999C]">
                        {tweak.technical_summary}
                      </div>
                      {tweak.action_diffs.map((diff, idx) => (
                        <div
                          key={`${tweak.id}-tweak-diff-${idx}`}
                          className="pt-2 border-t border-white/[0.05] first:border-t-0 first:pt-0"
                        >
                          <div className="text-[#F1F5F4] break-all">
                            {diff.target}
                          </div>
                          <div className="text-[#B0BCBE] mt-0.5">
                            Current: {diff.current_value} {" -> "} Planned:{" "}
                            {diff.planned_value}
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>

      {/* Bottom Bar */}
      <footer className="h-[58px] shrink-0 px-8 border-t border-white/[0.06] bg-[rgba(12,16,17,0.45)] flex items-center justify-between gap-4">
        <span className="text-[13.5px] text-[#B0BCBE] tabular-nums">
          Showing {filtered.length} of {tweaks.length} tweaks ·{" "}
          <span className="text-[#F1F5F4] font-medium">
            {selectedIds.length} selected
          </span>
        </span>

        <button
          type="button"
          onClick={onGoToReview}
          className="h-9 px-4 rounded-[4px] bg-[#7FA68F] hover:bg-[#90B6A0] text-[#0E1412] text-[13.5px] font-semibold flex items-center gap-2 transition-colors duration-140 cursor-pointer shrink-0"
        >
          <span>Review &amp; apply</span>
          <ArrowRight className="w-4 h-4 shrink-0" strokeWidth={1.75} />
        </button>
      </footer>
    </div>
  );
}
