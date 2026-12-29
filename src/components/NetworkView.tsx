import { useCallback, useEffect, useRef, useState } from "react";
import {
  Cable,
  Gauge,
  Network,
  RefreshCw,
  RotateCcw,
  Wifi,
} from "lucide-react";
import {
  applyDnsServers,
  benchmarkDns,
  flushDnsCache,
  listActiveAdapters,
  listNicProperties,
  setNicProperty,
} from "../lib/tauri";
import type { ElevationStatus } from "../types/hardware";
import type {
  ActiveAdapterDetail,
  DnsBenchmarkRow,
  NicPropertyInfo,
} from "../types/system";
import type { AppNotice } from "./SafetyView";

interface NetworkViewProps {
  elevation: ElevationStatus | null;
  dryRun: boolean;
  onNotify: (notice: AppNotice | null) => void;
}

export function NetworkView({ elevation, dryRun, onNotify }: NetworkViewProps) {
  const [adapters, setAdapters] = useState<ActiveAdapterDetail[]>([]);
  const [selectedAlias, setSelectedAlias] = useState<string>("");
  const [dnsRows, setDnsRows] = useState<DnsBenchmarkRow[]>([]);
  const [nicProps, setNicProps] = useState<NicPropertyInfo[]>([]);
  const [dnsPreviewLog, setDnsPreviewLog] = useState<string[] | null>(null);
  const [loading, setLoading] = useState(true);
  const [benchmarking, setBenchmarking] = useState(false);
  const [busy, setBusy] = useState(false);

  const mountedRef = useRef(true);
  const selectedAliasRef = useRef("");
  const loadSeqRef = useRef(0);
  const nicSeqRef = useRef(0);
  const benchSeqRef = useRef(0);
  const busyInFlightRef = useRef(false);
  const benchInFlightRef = useRef(false);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  useEffect(() => {
    selectedAliasRef.current = selectedAlias;
  }, [selectedAlias]);

  const effectiveDryRun =
    dryRun || (elevation !== null && !elevation.is_elevated);

  const adapter =
    adapters.find((a) => a.name === selectedAlias) ?? adapters[0] ?? null;

  const loadNicProps = useCallback(async (alias: string) => {
    const seq = ++nicSeqRef.current;
    try {
      const props = await listNicProperties(alias);
      if (!mountedRef.current || seq !== nicSeqRef.current) return;
      if (selectedAliasRef.current && selectedAliasRef.current !== alias) return;
      setNicProps(props);
    } catch {
      if (!mountedRef.current || seq !== nicSeqRef.current) return;
      setNicProps([]);
    }
  }, []);

  const loadAdapters = useCallback(async () => {
    const seq = ++loadSeqRef.current;
    setLoading(true);
    try {
      const list = await listActiveAdapters();
      if (!mountedRef.current || seq !== loadSeqRef.current) return;
      setAdapters(list);
      const chosen =
        list.find((a) => a.name === selectedAliasRef.current)?.name ??
        list[0]?.name ??
        "";
      selectedAliasRef.current = chosen;
      setSelectedAlias(chosen);
      if (chosen) {
        await loadNicProps(chosen);
      } else {
        setNicProps([]);
      }
    } catch (err) {
      if (!mountedRef.current || seq !== loadSeqRef.current) return;
      onNotify({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      if (mountedRef.current && seq === loadSeqRef.current) {
        setLoading(false);
      }
    }
  }, [onNotify, loadNicProps]);

  useEffect(() => {
    void loadAdapters();
  }, [loadAdapters]);

  const handleAdapterChange = (alias: string) => {
    selectedAliasRef.current = alias;
    setSelectedAlias(alias);
    setDnsRows([]);
    setDnsPreviewLog(null);
    setNicProps([]);
    benchSeqRef.current += 1;
    setBenchmarking(false);
    benchInFlightRef.current = false;
    void loadNicProps(alias);
  };

  const handleBenchmark = async () => {
    if (benchInFlightRef.current) return;
    benchInFlightRef.current = true;
    const seq = ++benchSeqRef.current;
    const targetAlias = adapter?.name ?? "";
    setBenchmarking(true);
    setDnsPreviewLog(null);
    try {
      const rows = await benchmarkDns(adapter?.ipv4_dns ?? []);
      if (
        !mountedRef.current ||
        seq !== benchSeqRef.current ||
        (targetAlias && selectedAliasRef.current !== targetAlias)
      ) {
        return;
      }
      setDnsRows(rows);
      const fastest = rows.find((r) => r.is_fastest);
      if (fastest && fastest.avg_ms !== null) {
        onNotify({
          tone: "info",
          text: `DNS benchmark complete — fastest responder: ${fastest.label} (${fastest.avg_ms.toFixed(1)} ms avg).`,
        });
      }
    } catch (err) {
      if (!mountedRef.current || seq !== benchSeqRef.current) return;
      onNotify({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      if (seq === benchSeqRef.current) {
        benchInFlightRef.current = false;
        if (mountedRef.current) setBenchmarking(false);
      }
    }
  };

  const handleApplyDns = async (row: DnsBenchmarkRow) => {
    if (!adapter || busyInFlightRef.current) return;
    busyInFlightRef.current = true;
    setBusy(true);
    try {
      const servers = row.secondary
        ? [row.primary, row.secondary]
        : [row.primary];
      const res = await applyDnsServers(
        adapter.name,
        servers,
        false,
        effectiveDryRun
      );
      if (!mountedRef.current) return;
      if (res.dry_run) {
        setDnsPreviewLog((prev) => [
          res.message,
          ...(prev ?? []).slice(0, 4),
        ]);
      } else {
        onNotify({ tone: "info", text: res.message });
        await loadAdapters();
      }
    } catch (err) {
      if (!mountedRef.current) return;
      onNotify({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      busyInFlightRef.current = false;
      if (mountedRef.current) setBusy(false);
    }
  };

  const handleResetDhcp = async () => {
    if (!adapter || busyInFlightRef.current) return;
    busyInFlightRef.current = true;
    setBusy(true);
    try {
      const res = await applyDnsServers(adapter.name, [], true, effectiveDryRun);
      if (!mountedRef.current) return;
      if (res.dry_run) {
        setDnsPreviewLog((prev) => [
          res.message,
          ...(prev ?? []).slice(0, 4),
        ]);
      } else {
        onNotify({ tone: "info", text: res.message });
        await loadAdapters();
      }
    } catch (err) {
      if (!mountedRef.current) return;
      onNotify({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      busyInFlightRef.current = false;
      if (mountedRef.current) setBusy(false);
    }
  };

  const handleFlushDns = async () => {
    if (busyInFlightRef.current) return;
    busyInFlightRef.current = true;
    setBusy(true);
    try {
      const res = await flushDnsCache(effectiveDryRun);
      if (!mountedRef.current) return;
      if (res.dry_run) {
        setDnsPreviewLog((prev) => [res.message, ...(prev ?? []).slice(0, 4)]);
      } else {
        onNotify({
          tone: "info",
          text: res.message || "DNS resolver cache flushed cleanly.",
        });
      }
    } catch (err) {
      if (!mountedRef.current) return;
      onNotify({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      busyInFlightRef.current = false;
      if (mountedRef.current) setBusy(false);
    }
  };

  const handleNicChange = async (prop: NicPropertyInfo, newVal: string) => {
    if (!adapter || newVal === prop.current_value || busyInFlightRef.current) {
      return;
    }
    busyInFlightRef.current = true;
    setBusy(true);
    try {
      const res = await setNicProperty(
        adapter.name,
        prop.keyword,
        newVal,
        effectiveDryRun
      );
      if (!mountedRef.current) return;
      if (res.dry_run) {
        setDnsPreviewLog((prev) => [
          res.message,
          ...(prev ?? []).slice(0, 4),
        ]);
      } else {
        onNotify({ tone: "info", text: res.message });
        await loadNicProps(adapter.name);
      }
    } catch (err) {
      if (!mountedRef.current) return;
      onNotify({
        tone: "error",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      busyInFlightRef.current = false;
      if (mountedRef.current) setBusy(false);
    }
  };

  return (
    <div className="h-full flex flex-col min-h-0">
      <div className="relative z-10 shrink-0 px-8 pt-6 pb-5 border-b border-white/[0.06] bg-[rgba(14,19,20,0.88)] flex flex-wrap items-start justify-between gap-4">
        <div>
          <div className="text-[13px] text-[#8C999C] mb-1">
            DNS latency &amp; adapter properties
          </div>
          <h1 className="text-[22px] leading-7 font-semibold text-[#F1F5F4] tracking-[-0.01em]">
            Network &amp; DNS
          </h1>
          <p className="text-[13.5px] text-[#B0BCBE] mt-1">
            Live UDP DNS query benchmark and safe, snapshot-backed adapter settings.
          </p>
        </div>

        <div className="flex items-center gap-2 shrink-0">
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleFlushDns()}
            className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium cursor-pointer disabled:opacity-50"
          >
            Flush DNS cache
          </button>
          <button
            type="button"
            disabled={loading}
            onClick={() => void loadAdapters()}
            className="h-8 px-3 rounded-[4px] text-[13.5px] font-medium text-[#B0BCBE] hover:text-[#F1F5F4] hover:bg-white/[0.06] flex items-center gap-1.5 cursor-pointer disabled:opacity-50"
          >
            <RefreshCw
              className={`w-4 h-4 ${loading ? "animate-spin" : ""}`}
              strokeWidth={1.5}
            />
            <span>Refresh</span>
          </button>
        </div>
      </div>

      <div className="relative z-0 isolate flex-1 min-h-0 overflow-y-auto px-8 pt-4 pb-6">
        <div className="grid grid-cols-1 xl:grid-cols-2 gap-6 items-start">
          {/* LEFT: DNS Benchmark + Inline Preview Block */}
          <div className="min-w-0">
            <section>
              <div className="flex flex-wrap items-center justify-between gap-2 mb-3">
                <h2 className="text-[17px] leading-6 font-semibold text-[#F1F5F4]">
                  DNS latency benchmark
                </h2>

                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    disabled={busy || !adapter}
                    onClick={() => void handleResetDhcp()}
                    className="h-8 px-3 rounded-[4px] border border-white/[0.10] bg-white/[0.05] hover:bg-white/[0.09] text-[#F1F5F4] text-[13px] font-medium flex items-center gap-1.5 cursor-pointer disabled:opacity-50"
                  >
                    <RotateCcw className="w-3.5 h-3.5 text-[#B0BCBE]" strokeWidth={1.5} />
                    <span>Reset to DHCP</span>
                  </button>
                  <button
                    type="button"
                    disabled={benchmarking}
                    onClick={() => void handleBenchmark()}
                    className="h-8 px-3.5 rounded-[4px] bg-[#7FA68F] hover:bg-[#90B6A0] text-[#0E1412] text-[13px] font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-50"
                  >
                    <Gauge className="w-3.5 h-3.5" strokeWidth={1.75} />
                    <span>
                      {benchmarking ? "Benchmarking…" : "Run benchmark"}
                    </span>
                  </button>
                </div>
              </div>

              {dnsRows.length === 0 ? (
                <div className="slate-row px-4 py-6 text-[13.5px] leading-relaxed text-[#B0BCBE]">
                  Run the benchmark to send 3 read-only UDP DNS queries to Cloudflare, Google, Quad9, AdGuard, OpenDNS, and your current DNS server.
                </div>
              ) : (
                <div className="space-y-2">
                  {dnsRows.map((row) => {
                    const activeIpv4Primary = adapter?.ipv4_dns
                      .map((s) => s.trim())
                      .find((s) => s.includes("."));
                    const isCurrent =
                      row.is_current || activeIpv4Primary === row.primary;

                    return (
                      <div
                        key={row.id}
                        className={`px-4 py-3 rounded-[6px] border flex items-center justify-between gap-4 ${
                          row.is_fastest
                            ? "bg-[rgba(127,166,143,0.10)] border-[rgba(127,166,143,0.40)]"
                            : "bg-white/[0.045] border-white/[0.075]"
                        }`}
                      >
                        <div className="min-w-0">
                          <div className="flex flex-wrap items-baseline gap-x-2.5 gap-y-0.5">
                            <span className="text-[15px] font-medium text-[#F1F5F4]">
                              {row.label}
                            </span>
                            {row.is_fastest && (
                              <span className="text-[13px] text-[#7FA68F] font-medium">
                                Fastest
                              </span>
                            )}
                            {isCurrent && (
                              <span className="text-[13px] text-[#B0BCBE] font-medium">
                                Current
                              </span>
                            )}
                          </div>
                          <div className="text-[13px] text-[#B0BCBE] tabular-nums mt-0.5">
                            {row.primary}
                            {row.secondary ? `, ${row.secondary}` : ""}
                            {` · ${row.successes}/${row.probes} probes`}
                          </div>
                        </div>

                        <div className="flex items-center gap-3 shrink-0">
                          <div className="text-right tabular-nums">
                            <div className="text-[14.5px] font-medium text-[#F1F5F4]">
                              {row.avg_ms !== null
                                ? `${row.avg_ms.toFixed(1)} ms`
                                : "Timeout"}
                            </div>
                            {row.min_ms !== null && (
                              <div className="text-[12.5px] text-[#8C999C]">
                                min {row.min_ms.toFixed(1)} ms
                              </div>
                            )}
                          </div>

                          {!isCurrent && (
                            <button
                              type="button"
                              disabled={busy || !adapter}
                              onClick={() => void handleApplyDns(row)}
                              className="h-8 px-3 rounded-[4px] border border-white/[0.12] bg-white/[0.06] hover:bg-white/[0.10] text-[#F1F5F4] text-[13px] font-medium cursor-pointer disabled:opacity-50"
                            >
                              {effectiveDryRun ? "Preview" : "Apply"}
                            </button>
                          )}
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}

              {/* Inline Dry-Run preview box matching Cleanup's inline pattern */}
              {dnsPreviewLog && dnsPreviewLog.length > 0 && (
                <div className="mt-3 slate-row px-4 py-3 space-y-2">
                  <div className="flex items-center justify-between">
                    <span className="text-[13px] font-medium text-[#8C999C]">
                      Dry-Run preview log
                    </span>
                    <button
                      type="button"
                      onClick={() => setDnsPreviewLog(null)}
                      className="text-[12.5px] text-[#8C999C] hover:text-[#F1F5F4] cursor-pointer"
                    >
                      Clear
                    </button>
                  </div>
                  <div className="font-mono-code text-[13.5px] leading-[1.55] text-[#B0BCBE] space-y-1">
                    {dnsPreviewLog.map((line, i) => (
                      <div key={i}>{line}</div>
                    ))}
                  </div>
                </div>
              )}
            </section>
          </div>

          {/* RIGHT: Active Adapter (multi-adapter dropdown) + Safe NIC Advanced Properties */}
          <div className="min-w-0">
            <section>
              <div className="flex items-baseline justify-between mb-3">
                <h2 className="text-[17px] leading-6 font-semibold text-[#F1F5F4]">
                  Active adapter
                </h2>
                <span className="text-[13px] text-[#8C999C]">
                  {adapters.length > 1
                    ? `${adapters.length} connected`
                    : adapter?.adapter_type ?? "Scanning"}
                </span>
              </div>

              {loading && !adapter ? (
                <div className="slate-row px-4 py-5 text-[14px] text-[#B0BCBE] flex items-center gap-2.5">
                  <RefreshCw className="w-4 h-4 animate-spin text-[#7FA68F]" strokeWidth={1.5} />
                  <span>Loading adapter details…</span>
                </div>
              ) : adapter ? (
                <div className="space-y-2">
                  <div className="slate-row px-4 py-3.5 space-y-3">
                    <div className="flex items-start justify-between gap-4">
                      <div className="flex items-start gap-3 min-w-0">
                        {adapter.adapter_type === "Wi-Fi" ? (
                          <Wifi className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5" strokeWidth={1.5} />
                        ) : adapter.adapter_type === "Ethernet" ? (
                          <Cable className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5" strokeWidth={1.5} />
                        ) : (
                          <Network className="w-[18px] h-[18px] text-[#B0BCBE] shrink-0 mt-0.5" strokeWidth={1.5} />
                        )}
                        <div className="min-w-0">
                          <div className="text-[15px] font-medium text-[#F1F5F4] truncate">
                            {adapter.description}
                          </div>
                          <div className="text-[13px] text-[#8C999C] mt-0.5">
                            Interface: {adapter.name} ·{" "}
                            {adapter.dhcp ? "DHCP (Automatic)" : "Static DNS"}
                          </div>
                        </div>
                      </div>
                      <span className="text-[14px] text-[#F1F5F4] tabular-nums shrink-0">
                        {adapter.link_speed}
                      </span>
                    </div>

                    {adapters.length > 1 && (
                      <div className="pt-2.5 border-t border-white/[0.06] flex items-center justify-between gap-3">
                        <label
                          htmlFor="adapter-select"
                          className="text-[13px] text-[#B0BCBE]"
                        >
                          Target adapter
                        </label>
                        <select
                          id="adapter-select"
                          value={adapter.name}
                          onChange={(e) => handleAdapterChange(e.target.value)}
                          className="h-8 px-2.5 rounded-[4px] border border-white/[0.12] bg-[#1A2122] text-[13px] text-[#F1F5F4] cursor-pointer max-w-[280px]"
                        >
                          {adapters.map((a) => (
                            <option key={a.name} value={a.name}>
                              {a.name} ({a.adapter_type})
                              {a.is_default_route ? " — Default" : ""}
                            </option>
                          ))}
                        </select>
                      </div>
                    )}
                  </div>

                  <div className="slate-row px-4 py-3.5">
                    <div className="text-[13px] text-[#8C999C]">
                      IPv4 DNS servers
                    </div>
                    <div className="text-[14.5px] text-[#F1F5F4] tabular-nums mt-0.5">
                      {adapter.ipv4_dns.length > 0
                        ? adapter.ipv4_dns.join(", ")
                        : "None / Auto"}
                    </div>
                    {adapter.ipv6_dns.length > 0 && (
                      <div className="text-[13px] text-[#B0BCBE] mt-2">
                        IPv6: {adapter.ipv6_dns.join(", ")}
                      </div>
                    )}
                  </div>
                </div>
              ) : null}
            </section>

            <section className="mt-7">
              <div className="flex items-baseline justify-between mb-3">
                <h2 className="text-[17px] leading-6 font-semibold text-[#F1F5F4]">
                  Safe adapter properties
                </h2>
                <span className="text-[13px] text-[#8C999C]">
                  {nicProps.length} supported
                </span>
              </div>

              {nicProps.length === 0 ? (
                <div className="slate-row px-4 py-5 text-[13.5px] text-[#B0BCBE]">
                  No whitelisted advanced power/latency properties were exposed by this adapter driver.
                </div>
              ) : (
                <div className="space-y-2">
                  {nicProps.map((prop) => (
                    <div
                      key={prop.keyword}
                      className="slate-row px-4 py-3.5 flex flex-wrap items-center justify-between gap-4"
                    >
                      <div className="min-w-0 flex-1">
                        <div className="text-[14.5px] font-medium text-[#F1F5F4]">
                          {prop.display_name}
                        </div>
                        <div className="text-[13px] text-[#B0BCBE] mt-0.5">
                          {prop.note}
                        </div>
                      </div>

                      {prop.valid_display_values.length > 0 ? (
                        <select
                          aria-label={prop.display_name}
                          disabled={busy}
                          value={prop.current_value}
                          onChange={(e) =>
                            void handleNicChange(prop, e.target.value)
                          }
                          className="h-8 px-2.5 rounded-[4px] border border-white/[0.12] bg-[#1A2122] text-[13px] text-[#F1F5F4] cursor-pointer shrink-0 max-w-[220px]"
                        >
                          {prop.valid_display_values.map((val) => (
                            <option key={val} value={val}>
                              {val}
                            </option>
                          ))}
                        </select>
                      ) : (
                        <span className="text-[13px] text-[#8C999C] shrink-0">
                          {prop.current_value || "Default"}
                        </span>
                      )}
                    </div>
                  ))}
                </div>
              )}
            </section>
          </div>
        </div>
      </div>
    </div>
  );
}
