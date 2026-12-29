import { ShieldCheck } from "lucide-react";
import type { Snapshot, VerificationState } from "../types/safety";

interface PostRebootBannerProps {
  state: VerificationState;
  pendingSnapshot?: Snapshot | null;
  busy: boolean;
  onConfirmOk: () => void;
  onRevert: () => void;
  onRemindLater: () => void;
  onOpenSystemRestore: () => void;
}

export function PostRebootBanner({
  state,
  pendingSnapshot,
  busy,
  onConfirmOk,
  onRevert,
  onRemindLater,
  onOpenSystemRestore,
}: PostRebootBannerProps) {
  if (!state.pending || !state.reboot_detected) return null;

  const isSimulated = state.pending.simulated;
  const snapshotMissing = pendingSnapshot === null;
  const isZeroItemSnapshot =
    pendingSnapshot !== undefined &&
    pendingSnapshot !== null &&
    (pendingSnapshot.tweak_count === 0 || pendingSnapshot.items.length === 0);
  const hideJsonRevert = snapshotMissing || isZeroItemSnapshot;
  const isDriverUpdate =
    pendingSnapshot !== undefined &&
    pendingSnapshot !== null &&
    pendingSnapshot.label.toLowerCase().includes("driver");

  const headline = isDriverUpdate
    ? "You installed driver updates before your last reboot. Is everything working smoothly?"
    : isZeroItemSnapshot
    ? "You made system changes before your last reboot. Is everything working smoothly?"
    : "You applied optimizations before your last reboot. Is everything working smoothly?";

  return (
    <div className="shrink-0 mx-8 mt-4 px-4 py-3 rounded-[6px] border border-[rgba(127,166,143,0.40)] bg-[rgba(127,166,143,0.10)] flex flex-wrap items-center justify-between gap-4">
      <div className="flex items-start gap-3 min-w-0 flex-1">
        <ShieldCheck
          className="w-[18px] h-[18px] text-[#7FA68F] shrink-0 mt-0.5"
          strokeWidth={1.5}
        />
        <div className="min-w-0">
          <div className="text-[14.5px] font-medium text-[#F1F5F4]">
            {headline}
          </div>
          <div className="text-[13px] text-[#B0BCBE] mt-0.5 tabular-nums break-words">
            Snapshot {state.pending.snapshot_id}
            {state.pending.sequence_number !== null
              ? ` · Restore point #${state.pending.sequence_number}`
              : ""}
            {isSimulated ? " · Simulated check (no real restore point touched)" : ""}
          </div>
          {hideJsonRevert && (
            <div className="text-[13px] text-[#B0BCBE] mt-1">
              {snapshotMissing
                ? "The JSON snapshot file was not found. To roll back, use Windows System Restore (rstrui.exe)."
                : "This snapshot contains 0 tweak items (restore point only). To roll back, use Windows System Restore (rstrui.exe)."}
            </div>
          )}
        </div>
      </div>

      <div className="flex flex-wrap items-center gap-2 shrink-0">
        <button
          type="button"
          disabled={busy}
          onClick={onConfirmOk}
          className="h-8 px-3.5 rounded-[4px] bg-[#7FA68F] hover:bg-[#90B6A0] text-[#0E1412] text-[13px] font-semibold transition-colors duration-140 cursor-pointer disabled:opacity-50"
        >
          Yes, everything works
        </button>
        {!hideJsonRevert && (
          <button
            type="button"
            disabled={busy}
            onClick={onRevert}
            className="h-8 px-3 rounded-[4px] border border-white/[0.14] bg-white/[0.06] hover:bg-white/[0.10] text-[#F1F5F4] text-[13px] font-medium transition-colors duration-140 cursor-pointer disabled:opacity-50"
          >
            No, revert changes
          </button>
        )}
        <button
          type="button"
          disabled={busy}
          onClick={onOpenSystemRestore}
          className={`h-8 px-3 rounded-[4px] text-[13px] font-medium transition-colors duration-140 cursor-pointer disabled:opacity-50 ${
            hideJsonRevert
              ? "border border-white/[0.14] bg-white/[0.06] hover:bg-white/[0.10] text-[#F1F5F4]"
              : "border border-white/[0.10] bg-transparent hover:bg-white/[0.06] text-[#B0BCBE] hover:text-[#F1F5F4]"
          }`}
        >
          {hideJsonRevert ? "Open System Restore" : "System Restore"}
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={onRemindLater}
          className="h-8 px-2.5 rounded-[4px] text-[#B0BCBE] hover:text-[#F1F5F4] hover:bg-white/[0.05] text-[13px] transition-colors duration-140 cursor-pointer disabled:opacity-50"
        >
          Remind me later
        </button>
      </div>
    </div>
  );
}
