use std::net::IpAddr;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::net::UdpSocket;

use crate::elevation::check_elevation;
use crate::process::{ps_escape, run_hidden_output_timeout, run_powershell_timeout};
use crate::safety::{capture_dns_state, capture_nic_property_state, capture_snapshot, delete_snapshot};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveAdapterDetail {
    pub name: String,
    pub description: String,
    pub adapter_type: String,
    pub link_speed: String,
    pub dhcp: bool,
    pub ipv4_dns: Vec<String>,
    pub ipv6_dns: Vec<String>,
    pub is_default_route: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsBenchmarkRow {
    pub id: String,
    pub label: String,
    pub primary: String,
    pub secondary: Option<String>,
    pub is_current: bool,
    pub avg_ms: Option<f64>,
    pub min_ms: Option<f64>,
    pub successes: u32,
    pub probes: u32,
    pub is_fastest: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NicPropertyInfo {
    pub keyword: String,
    pub display_name: String,
    pub current_value: String,
    pub valid_display_values: Vec<String>,
    pub valid_registry_values: Vec<String>,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsApplyResult {
    pub dry_run: bool,
    pub snapshot_id: Option<String>,
    pub message: String,
}

/// Safe whitelist of recognized NIC advanced property keywords (zero snake-oil TCP hacks).
pub const SAFE_NIC_KEYWORDS: &[(&str, &str)] = &[
    ("*EEE", "Energy-Efficient Ethernet reduces idle link power. Disabling may slightly raise laptop power draw."),
    ("EEE", "Energy-Efficient Ethernet reduces idle link power. Disabling may slightly raise laptop power draw."),
    ("*EnergyEfficientEthernet", "Energy-Efficient Ethernet reduces idle link power. Disabling may slightly raise laptop power draw."),
    ("GreenEthernet", "Vendor power-saving mode for idle Ethernet ports. Disabling can stabilize wired wake latency."),
    ("*InterruptModeration", "Batches network interrupts to save CPU. Disabling can lower latency slightly at higher CPU usage."),
    ("*FlowControl", "Pauses packet sends during congestion. Keep enabled unless troubleshooting micro-stutters."),
    ("*WakeOnMagicPacket", "Allows remote wake-from-sleep packets. Disable if the PC wakes unexpectedly."),
    ("WakeOnMagicPacket", "Allows remote wake-from-sleep packets. Disable if the PC wakes unexpectedly."),
    ("PowerSavingMode", "Adapter idle sleep state. Disabling improves responsiveness on Wi-Fi but uses more battery."),
    ("EnablePME", "Allows adapter power-management events to wake the system."),
    ("*PMARPOffload", "Offloads ARP replies while asleep. Disable only if troubleshooting sleep disconnects."),
];

pub fn is_safe_nic_keyword(keyword: &str) -> bool {
    SAFE_NIC_KEYWORDS
        .iter()
        .any(|(allowed, _)| allowed.eq_ignore_ascii_case(keyword))
}

pub fn list_active_adapters() -> Result<Vec<ActiveAdapterDetail>, String> {
    let script = r#"$ErrorActionPreference = 'SilentlyContinue'
$route = Get-NetRoute -DestinationPrefix '0.0.0.0/0' | Sort-Object RouteMetric, InterfaceMetric | Select-Object -First 1
if (-not $route) {
    $route = Get-NetRoute -DestinationPrefix '::/0' | Sort-Object RouteMetric, InterfaceMetric | Select-Object -First 1
}
$defaultIdx = if ($route) { [int]$route.InterfaceIndex } else { -1 }

$adapters = @(Get-NetAdapter -Physical | Where-Object { $_.Status -eq 'Up' })
if ($defaultIdx -ge 0 -and -not ($adapters | Where-Object { [int]$_.ifIndex -eq $defaultIdx })) {
    $defaultAdapter = Get-NetAdapter -InterfaceIndex $defaultIdx
    if ($defaultAdapter -and $defaultAdapter.Status -eq 'Up') {
        $adapters = @($defaultAdapter) + $adapters
    }
}
if ($adapters.Count -eq 0) {
    '[]'
    return
}

$list = @()
foreach ($adapter in $adapters) {
    $dns4 = @(Get-DnsClientServerAddress -InterfaceIndex $adapter.ifIndex -AddressFamily IPv4 | Select-Object -ExpandProperty ServerAddresses | Where-Object { $_ })
    $dns6 = @(Get-DnsClientServerAddress -InterfaceIndex $adapter.ifIndex -AddressFamily IPv6 | Select-Object -ExpandProperty ServerAddresses | Where-Object { $_ })
    $regPath = "HKLM:\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\$($adapter.InterfaceGuid)"
    $ns = (Get-ItemProperty -Path $regPath -Name NameServer -ErrorAction SilentlyContinue).NameServer
    $isDhcp = [string]::IsNullOrWhiteSpace($ns)
    $aType = 'Other'
    if ($adapter.PhysicalMediaType -match '802\.11|Wireless|Wi-Fi' -or $adapter.Name -match 'Wi-Fi|Wireless|WLAN' -or $adapter.InterfaceDescription -match 'Wi-Fi|Wireless|802\.11') {
        $aType = 'Wi-Fi'
    } elseif ($adapter.PhysicalMediaType -match '802\.3|Ethernet' -or $adapter.Name -match 'Ethernet' -or $adapter.InterfaceDescription -match 'Ethernet|Gigabit|LAN') {
        $aType = 'Ethernet'
    }
    $list += [ordered]@{
        name = [string]$adapter.Name
        description = [string]$adapter.InterfaceDescription
        adapter_type = $aType
        link_speed = if ($adapter.LinkSpeed) { [string]$adapter.LinkSpeed } else { 'N/A' }
        dhcp = $isDhcp
        ipv4_dns = @($dns4)
        ipv6_dns = @($dns6)
        is_default_route = ([int]$adapter.ifIndex -eq $defaultIdx)
    }
}
$list | ConvertTo-Json -Compress -Depth 4"#;

    let raw = run_powershell_timeout(script, Duration::from_secs(30))?;
    parse_adapters_json(&raw)
}

fn parse_adapters_json(raw: &str) -> Result<Vec<ActiveAdapterDetail>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "null" {
        return Ok(vec![]);
    }
    let val: serde_json::Value =
        serde_json::from_str(trimmed).map_err(|e| format!("Failed to parse adapters JSON: {e}"))?;
    let arr = match val {
        serde_json::Value::Array(a) => a,
        obj @ serde_json::Value::Object(_) => vec![obj],
        _ => vec![],
    };
    let mut out: Vec<ActiveAdapterDetail> = arr
        .into_iter()
        .filter_map(|v| serde_json::from_value(v).ok())
        .collect();
    out.sort_by_key(|a| std::cmp::Reverse(a.is_default_route));
    Ok(out)
}

pub fn get_active_adapter_detail() -> Result<ActiveAdapterDetail, String> {
    list_active_adapters()?
        .into_iter()
        .next()
        .ok_or_else(|| "No active network adapter found.".to_string())
}

/// Builds a minimal RFC 1035 DNS A-record query packet for "example.com" (zero external binaries).
fn build_dns_query(tx_id: u16) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(32);
    pkt.extend_from_slice(&tx_id.to_be_bytes());
    pkt.extend_from_slice(&[0x01, 0x00]); // standard recursive query
    pkt.extend_from_slice(&[0x00, 0x01]); // QDCOUNT = 1
    pkt.extend_from_slice(&[0x00, 0x00, 0x00, 0x00, 0x00, 0x00]); // AN/NS/AR = 0
    // "example.com"
    pkt.push(7);
    pkt.extend_from_slice(b"example");
    pkt.push(3);
    pkt.extend_from_slice(b"com");
    pkt.push(0);
    pkt.extend_from_slice(&[0x00, 0x01]); // QTYPE = A
    pkt.extend_from_slice(&[0x00, 0x01]); // QCLASS = IN
    pkt
}

async fn probe_dns_server(ip: &str, probes: u32) -> (Option<f64>, Option<f64>, u32) {
    let Ok(parsed_ip) = ip.trim().parse::<IpAddr>() else {
        return (None, None, 0);
    };
    let (bind_addr, target_addr) = match parsed_ip {
        IpAddr::V4(v4) => ("0.0.0.0:0", format!("{v4}:53")),
        IpAddr::V6(v6) => ("[::]:0", format!("[{v6}]:53")),
    };
    let mut times = Vec::new();
    let timeout = Duration::from_millis(1500);

    for i in 0..probes {
        let Ok(sock) = UdpSocket::bind(bind_addr).await else {
            continue;
        };
        if sock.connect(&target_addr).await.is_err() {
            continue;
        }
        let tx = 0x5600u16.wrapping_add(i as u16);
        let query = build_dns_query(tx);
        let start = Instant::now();
        if sock.send(&query).await.is_err() {
            continue;
        }
        let mut buf = [0u8; 512];
        match tokio::time::timeout(timeout, sock.recv(&mut buf)).await {
            Ok(Ok(len)) if len >= 12 && buf[0] == (tx >> 8) as u8 && buf[1] == (tx & 0xFF) as u8 => {
                times.push(start.elapsed().as_secs_f64() * 1000.0);
            }
            _ => {}
        }
    }

    if times.is_empty() {
        return (None, None, 0);
    }
    let successes = times.len() as u32;
    let avg = (times.iter().sum::<f64>() / successes as f64 * 10.0).round() / 10.0;
    let min = (times.iter().copied().fold(f64::INFINITY, f64::min) * 10.0).round() / 10.0;
    (Some(avg), Some(min), successes)
}

fn select_current_dns_pair(current_dns: &[String]) -> (Option<String>, Option<String>) {
    let mut v4 = Vec::new();
    let mut v6_global = Vec::new();
    for raw in current_dns {
        let s = raw.trim();
        let Ok(ip) = s.parse::<IpAddr>() else {
            continue;
        };
        match ip {
            IpAddr::V4(addr) if !addr.is_unspecified() => v4.push(s.to_string()),
            IpAddr::V6(addr)
                if !addr.is_unspecified()
                    && !addr.is_loopback()
                    && !addr.is_unicast_link_local() =>
            {
                v6_global.push(s.to_string());
            }
            _ => {}
        }
    }
    if !v4.is_empty() {
        (v4.first().cloned(), v4.get(1).cloned())
    } else {
        (v6_global.first().cloned(), v6_global.get(1).cloned())
    }
}

pub async fn benchmark_dns(current_dns: Vec<String>) -> Result<Vec<DnsBenchmarkRow>, String> {
    // Prefer valid IPv4 DNS; fall back to global IPv6 DNS for IPv6-only adapters.
    let (cur_primary, cur_secondary) = select_current_dns_pair(&current_dns);
    let presets: Vec<(&str, &str, &str, &str)> = vec![
        ("cloudflare", "Cloudflare", "1.1.1.1", "1.0.0.1"),
        ("google", "Google", "8.8.8.8", "8.8.4.4"),
        ("quad9", "Quad9", "9.9.9.9", "149.112.112.112"),
        ("adguard", "AdGuard", "94.140.14.14", "94.140.15.15"),
        ("opendns", "OpenDNS", "208.67.222.222", "208.67.220.220"),
    ];

    let cur_matches_preset = cur_primary
        .as_deref()
        .map(|ip| presets.iter().any(|(_, _, p, _)| *p == ip))
        .unwrap_or(false);

    let mut targets: Vec<(&str, &str, String, Option<String>, bool)> = Vec::new();
    if let Some(ip) = cur_primary.as_ref().filter(|_| !cur_matches_preset) {
        targets.push((
            "current",
            "Current DNS (ISP)",
            ip.clone(),
            cur_secondary,
            true,
        ));
    }

    for (id, label, primary, secondary) in presets {
        let is_cur = cur_primary.as_deref() == Some(primary);
        targets.push((
            id,
            label,
            primary.to_string(),
            Some(secondary.to_string()),
            is_cur,
        ));
    }

    let probes = 3u32;
    let mut handles = Vec::with_capacity(targets.len());
    for (id, label, primary, secondary, is_current) in targets {
        let p_clone = primary.clone();
        handles.push(tokio::spawn(async move {
            let (avg_ms, min_ms, successes) = probe_dns_server(&p_clone, probes).await;
            DnsBenchmarkRow {
                id: id.to_string(),
                label: label.to_string(),
                primary,
                secondary,
                is_current,
                avg_ms,
                min_ms,
                successes,
                probes,
                is_fastest: false,
            }
        }));
    }

    let mut rows = Vec::with_capacity(handles.len());
    for h in handles {
        if let Ok(r) = h.await {
            rows.push(r);
        }
    }

    // Highlight fastest responder cleanly
    if let Some((best_idx, _)) = rows
        .iter()
        .enumerate()
        .filter_map(|(idx, r)| r.avg_ms.map(|ms| (idx, ms)))
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
    {
        rows[best_idx].is_fastest = true;
    }

    Ok(rows)
}

pub fn apply_dns_servers(
    interface_alias: &str,
    servers: Vec<String>,
    reset_dhcp: bool,
    requested_dry_run: bool,
) -> Result<DnsApplyResult, String> {
    if !reset_dhcp {
        if servers.is_empty() {
            return Err("No DNS server addresses provided.".to_string());
        }
        for s in &servers {
            if s.trim().parse::<IpAddr>().is_err() {
                return Err(format!("Invalid DNS IP address: '{s}'"));
            }
        }
    }

    let elevated = check_elevation().is_elevated;
    if requested_dry_run || !elevated {
        let plan = if reset_dhcp {
            format!("[DRY-RUN] Would reset DNS on '{interface_alias}' to DHCP (automatic).")
        } else {
            format!(
                "[DRY-RUN] Would capture snapshot and set DNS on '{interface_alias}' to {}.",
                servers.join(", ")
            )
        };
        return Ok(DnsApplyResult {
            dry_run: true,
            snapshot_id: None,
            message: if !elevated && !requested_dry_run {
                format!("{plan} (Standard privilege — live apply blocked.)")
            } else {
                plan
            },
        });
    }

    // Capture exact previous DNS state into a Milestone 2 JSON snapshot before changing
    let prev_item = capture_dns_state(interface_alias)?;
    let snap = capture_snapshot(
        format!("Pre-DNS Change ({interface_alias})"),
        false,
        false,
        None,
        vec![prev_item],
    )?;

    let alias_esc = ps_escape(interface_alias);
    let script = if reset_dhcp {
        format!("Set-DnsClientServerAddress -InterfaceAlias '{alias_esc}' -ResetServerAddresses")
    } else {
        let list = servers
            .iter()
            .map(|s| format!("'{}'", ps_escape(s.trim())))
            .collect::<Vec<_>>()
            .join(",");
        format!("Set-DnsClientServerAddress -InterfaceAlias '{alias_esc}' -ServerAddresses @({list})")
    };
    if let Err(err) = run_powershell_timeout(&script, Duration::from_secs(30)) {
        let _ = delete_snapshot(&snap.id);
        return Err(err);
    }

    Ok(DnsApplyResult {
        dry_run: false,
        snapshot_id: Some(snap.id),
        message: if reset_dhcp {
            format!("Reset DNS on '{interface_alias}' to DHCP. Previous DNS saved to Safety snapshot.")
        } else {
            format!(
                "Set DNS on '{interface_alias}' to {}. Previous DNS saved to Safety snapshot.",
                servers.join(", ")
            )
        },
    })
}

pub fn list_nic_properties(interface_alias: &str) -> Result<Vec<NicPropertyInfo>, String> {
    let alias_esc = ps_escape(interface_alias);
    let script = format!(
        r#"$ErrorActionPreference = 'SilentlyContinue'
$props = @(Get-NetAdapterAdvancedProperty -Name '{alias_esc}' | ForEach-Object {{
    [ordered]@{{
        keyword = [string]$_.RegistryKeyword
        display_name = [string]$_.DisplayName
        current_value = [string]$_.DisplayValue
        valid_display_values = @($_.ValidDisplayValues | ForEach-Object {{ [string]$_ }})
        valid_registry_values = @($_.ValidRegistryValues | ForEach-Object {{ [string]$_ }})
    }}
}})
$props | ConvertTo-Json -Depth 4 -Compress"#
    );

    let raw = run_powershell_timeout(&script, Duration::from_secs(30))?;
    parse_nic_properties_json(&raw)
}

fn parse_nic_properties_json(raw: &str) -> Result<Vec<NicPropertyInfo>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "null" {
        return Ok(vec![]);
    }

    let val: serde_json::Value = serde_json::from_str(trimmed)
        .map_err(|e| format!("Failed to parse NIC properties: {e}"))?;
    let arr = match val {
        serde_json::Value::Array(a) => a,
        obj @ serde_json::Value::Object(_) => vec![obj],
        _ => vec![],
    };

    let mut out = Vec::new();
    for item in arr {
        let kw = item["keyword"].as_str().unwrap_or("").to_string();
        if let Some((_, note)) = SAFE_NIC_KEYWORDS
            .iter()
            .find(|(allowed, _)| allowed.eq_ignore_ascii_case(&kw))
        {
            let valid_disp = item["valid_display_values"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            let valid_reg = item["valid_registry_values"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();

            out.push(NicPropertyInfo {
                keyword: kw,
                display_name: item["display_name"].as_str().unwrap_or("").to_string(),
                current_value: item["current_value"].as_str().unwrap_or("").to_string(),
                valid_display_values: valid_disp,
                valid_registry_values: valid_reg,
                note: note.to_string(),
            });
        }
    }

    Ok(out)
}

pub fn set_nic_property(
    interface_alias: &str,
    keyword: &str,
    display_value: &str,
    requested_dry_run: bool,
) -> Result<DnsApplyResult, String> {
    if !is_safe_nic_keyword(keyword) {
        return Err(format!("Property '{keyword}' is not in the safe NIC allowlist."));
    }

    let elevated = check_elevation().is_elevated;
    if requested_dry_run || !elevated {
        return Ok(DnsApplyResult {
            dry_run: true,
            snapshot_id: None,
            message: format!(
                "[DRY-RUN] Would capture snapshot and set '{keyword}' on '{interface_alias}' to '{display_value}'."
            ),
        });
    }

    let prev = capture_nic_property_state(interface_alias, keyword)?;
    let snap = capture_snapshot(
        format!("Pre-NIC Change ({keyword})"),
        false,
        false,
        None,
        vec![prev],
    )?;

    let alias_esc = ps_escape(interface_alias);
    let kw_esc = ps_escape(keyword);
    let val_esc = ps_escape(display_value);
    let script = format!(
        "Set-NetAdapterAdvancedProperty -Name '{alias_esc}' -RegistryKeyword '{kw_esc}' -DisplayValue '{val_esc}'"
    );
    if let Err(err) = run_powershell_timeout(&script, Duration::from_secs(30)) {
        let _ = delete_snapshot(&snap.id);
        return Err(err);
    }

    Ok(DnsApplyResult {
        dry_run: false,
        snapshot_id: Some(snap.id),
        message: format!(
            "Updated '{keyword}' on '{interface_alias}' to '{display_value}'. Previous value saved to Safety snapshot."
        ),
    })
}

pub fn format_flush_dns_error(combined_output: &str, dnscache_disabled: bool) -> String {
    let lower = combined_output.to_lowercase();
    if dnscache_disabled
        || lower.contains("service has not been started")
        || lower.contains("cannot be started")
        || lower.contains("function failed during execution")
        || lower.contains("could not flush")
    {
        return "DNS Client service is stopped — no local resolver cache to flush.".to_string();
    }
    let clean = combined_output.trim();
    if !clean.is_empty() {
        clean.to_string()
    } else {
        "Unable to flush the DNS resolver cache.".to_string()
    }
}

pub fn flush_dns_cache(requested_dry_run: bool) -> Result<DnsApplyResult, String> {
    let elevated = check_elevation().is_elevated;
    if requested_dry_run || !elevated {
        return Ok(DnsApplyResult {
            dry_run: true,
            snapshot_id: None,
            message: "[DRY-RUN] Would flush the Windows DNS resolver cache (ipconfig /flushdns)"
                .to_string(),
        });
    }

    let output = run_hidden_output_timeout("ipconfig.exe", &["/flushdns"], Duration::from_secs(15))
        .map_err(|e| format!("Failed to run ipconfig.exe: {e}"))?;

    let combined = match (output.stdout.is_empty(), output.stderr.is_empty()) {
        (false, false) => format!("{} ({})", output.stdout, output.stderr),
        (false, true) => output.stdout,
        (true, false) => output.stderr,
        (true, true) => String::new(),
    };

    if !output.success {
        let dnscache_disabled = crate::safety::capture_service_state("Dnscache")
            .ok()
            .map(|item| match item {
                crate::safety::SnapshotItem::Service {
                    original_start_type, ..
                } => original_start_type.eq_ignore_ascii_case("Disabled"),
                _ => false,
            })
            .unwrap_or(false);
        return Err(format_flush_dns_error(&combined, dnscache_disabled));
    }

    Ok(DnsApplyResult {
        dry_run: false,
        snapshot_id: None,
        message: if combined.is_empty() {
            "Successfully flushed the DNS Resolver Cache.".to_string()
        } else {
            combined
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flush_dns_error_formats_plain_english() {
        assert!(format_flush_dns_error("Could not flush the DNS Resolver Cache: Function failed during execution.", false)
            .contains("DNS Client service is stopped"));
        assert!(format_flush_dns_error("", true).contains("DNS Client service is stopped"));
        assert_eq!(
            format_flush_dns_error("Access denied by policy.", false),
            "Access denied by policy."
        );
    }

    #[test]
    fn disconnected_and_vpn_adapters_parse_cleanly() {
        assert!(parse_adapters_json("[]").unwrap().is_empty());
        assert!(parse_adapters_json("").unwrap().is_empty());
        assert!(parse_adapters_json("null").unwrap().is_empty());

        let vpn_json = r#"[
            {"name":"Wi-Fi","description":"Intel Wi-Fi 6","adapter_type":"Wi-Fi","link_speed":"600 Mbps","dhcp":true,"ipv4_dns":["192.168.1.1"],"ipv6_dns":[],"is_default_route":false},
            {"name":"wg0","description":"WireGuard Tunnel","adapter_type":"Other","link_speed":"100 Gbps","dhcp":false,"ipv4_dns":[],"ipv6_dns":["2606:4700:4700::1111"],"is_default_route":true}
        ]"#;
        let list = parse_adapters_json(vpn_json).unwrap();
        assert_eq!(list.len(), 2);
        // Default route (VPN) must be sorted first
        assert_eq!(list[0].name, "wg0");
        assert!(list[0].is_default_route);
        assert_eq!(list[0].ipv6_dns, vec!["2606:4700:4700::1111"]);
    }

    #[test]
    fn select_current_dns_handles_ipv6_only_and_malformed_entries() {
        assert_eq!(
            select_current_dns_pair(&["fe80::1".into(), "8.8.8.8".into()]),
            (Some("8.8.8.8".into()), None)
        );
        assert_eq!(
            select_current_dns_pair(&["fe80::1".into(), "2606:4700:4700::1111".into(), "2606:4700:4700::1001".into()]),
            (
                Some("2606:4700:4700::1111".into()),
                Some("2606:4700:4700::1001".into())
            )
        );
        assert_eq!(
            select_current_dns_pair(&["not-an-ip".into(), "".into(), "fe80::1".into()]),
            (None, None)
        );
    }

    #[tokio::test]
    async fn unreachable_or_invalid_dns_server_returns_none_cleanly() {
        let (avg, min, ok) = probe_dns_server("invalid-host;bad", 2).await;
        assert_eq!((avg, min, ok), (None, None, 0));
    }

    #[test]
    fn apply_dns_rejects_malformed_ip_even_in_dry_run() {
        assert!(apply_dns_servers("Wi-Fi", vec!["1.1.1.1; whoami".into()], false, true).is_err());
        assert!(apply_dns_servers("Wi-Fi", vec![], false, true).is_err());
        let ok = apply_dns_servers("Wi-Fi", vec!["1.1.1.1".into()], false, true).unwrap();
        assert!(ok.dry_run);
    }

    #[test]
    fn nic_properties_handles_empty_and_null() {
        assert!(parse_nic_properties_json("").unwrap().is_empty());
        assert!(parse_nic_properties_json("null").unwrap().is_empty());
    }

    #[tokio::test]
    #[ignore = "requires live host hardware/network"]
    async fn live_dns_benchmark_reads_cleanly() {
        let rows = benchmark_dns(vec!["fe80::1".to_string(), "8.8.8.8".to_string()])
            .await
            .expect("dns benchmark should succeed");
        assert!(rows.len() >= 5);
        let google = rows.iter().find(|r| r.id == "google").expect("google preset missing");
        assert!(google.is_current, "Google (8.8.8.8) must be marked is_current even after IPv6 entry");
        println!("DNS_BENCHMARK_ROWS={:#?}", rows);
    }
}
