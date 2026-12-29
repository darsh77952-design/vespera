use std::collections::{HashMap, HashSet};
use std::time::Duration;

use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::elevation::check_elevation;
use crate::process::{ps_escape, run_powershell_timeout};
use crate::safety::{
    capture_snapshot, create_restore_point, get_last_boot_time, save_pending_verification,
    PendingVerification,
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PendingDriverUpdate {
    pub update_id: String,
    pub title: String,
    pub driver_model: String,
    pub driver_manufacturer: String,
    pub driver_class: String,
    pub driver_ver_date: String,
    pub max_download_size_bytes: u64,
    pub is_downloaded: bool,
    pub reboot_required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverInventoryItem {
    pub category: String,
    pub device_name: String,
    pub provider: String,
    pub version: String,
    pub driver_date: String,
    pub age_label: String,
    pub active: bool,
    /// "update_available" | "aging" | "up_to_date"
    pub status: String,
    pub available_update: Option<PendingDriverUpdate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfficialPortalLink {
    pub label: String,
    pub note: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverScanResult {
    pub manufacturer: String,
    pub model: String,
    pub drivers: Vec<DriverInventoryItem>,
    pub official_links: Vec<OfficialPortalLink>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverUpdateCheckResult {
    pub drivers: Vec<DriverInventoryItem>,
    pub pending_updates: Vec<PendingDriverUpdate>,
    pub unmatched_updates: Vec<PendingDriverUpdate>,
    pub update_available_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverInstallEntry {
    /// "DRY-RUN" | "OK" | "SKIP" | "ERROR"
    pub status: String,
    pub update_id: String,
    pub title: String,
    pub detail: String,
    pub hresult: Option<String>,
    pub reboot_required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverInstallReport {
    pub dry_run: bool,
    pub forced_dry_run_reason: Option<String>,
    pub restore_point_seq: Option<u32>,
    pub reboot_required: bool,
    pub entries: Vec<DriverInstallEntry>,
}

fn is_valid_update_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '{' | '}'))
}

fn infer_oem_portal(manufacturer: &str) -> Option<OfficialPortalLink> {
    let lower = manufacturer.to_lowercase();
    let triple = if lower.contains("lenovo") {
        Some((
            "Lenovo Support",
            "Official BIOS, chipset, and laptop utilities",
            "https://pcsupport.lenovo.com/",
        ))
    } else if lower.contains("asus") {
        Some((
            "ASUS Support",
            "Official BIOS, chipset, and laptop utilities",
            "https://www.asus.com/support/",
        ))
    } else if lower.contains("dell") || lower.contains("alienware") {
        Some((
            "Dell Support",
            "Official BIOS, chipset, and driver packages",
            "https://www.dell.com/support/",
        ))
    } else if lower.contains("hp") || lower.contains("hewlett") {
        Some((
            "HP Support",
            "Official BIOS, chipset, and driver packages",
            "https://support.hp.com/",
        ))
    } else if lower.contains("acer") {
        Some((
            "Acer Support",
            "Official BIOS, chipset, and laptop drivers",
            "https://www.acer.com/support",
        ))
    } else if lower.contains("msi") || lower.contains("micro-star") {
        Some((
            "MSI Support",
            "Official BIOS, chipset, and utility downloads",
            "https://www.msi.com/support",
        ))
    } else if lower.contains("gigabyte") {
        Some((
            "Gigabyte Support",
            "Official BIOS, chipset, and utility downloads",
            "https://www.gigabyte.com/Support",
        ))
    } else {
        None
    };

    triple.map(|(label, note, url)| OfficialPortalLink {
        label: label.to_string(),
        note: note.to_string(),
        url: url.to_string(),
    })
}

fn format_age_label(iso_date: &str, provider: &str) -> String {
    // Intel intentionally dates chipset INF stubs to 1968-07-18 (founding date)
    // and Microsoft dates inbox OS drivers to 2006-06-21 so WU ranks them cleanly.
    if iso_date.starts_with("1968-") {
        return "Chipset INF".to_string();
    }
    if iso_date == "2006-06-21" && provider.to_lowercase().contains("microsoft") {
        return "Windows inbox".to_string();
    }
    let Ok(parsed) = NaiveDate::parse_from_str(iso_date, "%Y-%m-%d") else {
        return "Unknown age".to_string();
    };
    let today = Utc::now().date_naive();
    let days = (today - parsed).num_days().max(0);
    if days < 45 {
        format!("{days} days old")
    } else if days < 540 {
        format!("{} months old", (days / 30).max(1))
    } else {
        let years = (days as f64 / 365.25 * 10.0).round() / 10.0;
        format!("{years:.1} years old")
    }
}

fn is_stub_driver(age_label: &str, iso_date: &str, provider: &str) -> bool {
    age_label == "Chipset INF"
        || age_label == "Windows inbox"
        || iso_date.starts_with("1968-")
        || (iso_date == "2006-06-21" && provider.to_lowercase().contains("microsoft"))
}

fn is_aging_driver(item: &DriverInventoryItem, today: NaiveDate) -> bool {
    if item.category != "Graphics" && item.category != "Network" {
        return false;
    }
    if is_stub_driver(&item.age_label, &item.driver_date, &item.provider) {
        return false;
    }
    let Ok(parsed) = NaiveDate::parse_from_str(&item.driver_date, "%Y-%m-%d") else {
        return false;
    };
    (today - parsed).num_days() >= 365
}

fn normalize_device_text(raw: &str) -> String {
    let lower = raw
        .to_lowercase()
        .replace("(r)", " ")
        .replace("(tm)", " ")
        .replace("®", " ")
        .replace("™", " ");
    let cleaned: String = lower
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
        .collect();
    cleaned
        .split_whitespace()
        .filter(|tok| {
            !matches!(
                *tok,
                "corporation"
                    | "corp"
                    | "inc"
                    | "ltd"
                    | "co"
                    | "semiconductor"
                    | "technologies"
                    | "advanced"
                    | "micro"
                    | "devices"
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn wua_class_to_category(wua_class: &str) -> Option<&'static str> {
    let lower = wua_class.to_lowercase();
    if lower.contains("display") || lower.contains("video") || lower.contains("graphics") {
        Some("Graphics")
    } else if lower.contains("net") || lower.contains("wireless") || lower.contains("wifi") || lower.contains("wlan") {
        Some("Network")
    } else if lower.contains("media") || lower.contains("sound") || lower.contains("audio") {
        Some("Audio")
    } else if lower.contains("scsi") || lower.contains("hdc") || lower.contains("storage") || lower.contains("nvme") {
        Some("Storage")
    } else if lower.contains("system") || lower.contains("chipset") {
        Some("Chipset")
    } else {
        None
    }
}

fn meaningful_tokens(normalized: &str) -> HashSet<String> {
    normalized
        .split_whitespace()
        .filter(|tok| {
            tok.len() >= 2
                && !matches!(
                    *tok,
                    "controller"
                        | "adapter"
                        | "device"
                        | "family"
                        | "series"
                        | "host"
                        | "root"
                        | "port"
                        | "driver"
                        | "drivers"
                        | "windows"
                        | "update"
                        | "microsoft"
                        | "system"
                        | "software"
                        | "component"
                        | "pcie"
                        | "pci"
                        | "the"
                        | "and"
                        | "for"
                        | "with"
                        | "intel"
                        | "nvidia"
                        | "amd"
                        | "realtek"
                        | "express"
                )
        })
        .map(|s| s.to_string())
        .collect()
}

fn match_score(local: &DriverInventoryItem, pending: &PendingDriverUpdate) -> u32 {
    let dev_norm = normalize_device_text(&local.device_name);
    let model_norm = normalize_device_text(&pending.driver_model);
    let title_norm = normalize_device_text(&pending.title);
    let prov_norm = normalize_device_text(&local.provider);
    let mfg_norm = normalize_device_text(&pending.driver_manufacturer);

    if dev_norm.is_empty() {
        return 0;
    }

    let class_cat = wua_class_to_category(&pending.driver_class);
    let class_compatible = class_cat.is_none() || class_cat == Some(local.category.as_str());

    // 1. Exact normalized DriverModel == DeviceName
    if !model_norm.is_empty() && model_norm == dev_norm {
        return if class_compatible { 100 } else { 85 };
    }

    // 2. Strong substring containment on DriverModel or Title
    if !model_norm.is_empty()
        && model_norm.len() >= 6
        && dev_norm.len() >= 6
        && (dev_norm.contains(&model_norm) || model_norm.contains(&dev_norm))
    {
        return if class_compatible { 88 } else { 72 };
    }
    if dev_norm.len() >= 8 && title_norm.contains(&dev_norm) && class_compatible {
        return 82;
    }

    // 3. Compatible class + vendor match + >=2 distinctive model tokens shared
    if !class_compatible {
        return 0;
    }
    let canonical_vendor = |s: &str| -> Option<&'static str> {
        let l = s.to_lowercase();
        if l.contains("advanced micro devices") || l.split(|c: char| !c.is_ascii_alphanumeric()).any(|t| t == "amd") || l.contains("radeon") || l.contains("ati ") {
            Some("amd")
        } else if l.contains("nvidia") || l.contains("geforce") {
            Some("nvidia")
        } else if l.contains("intel") {
            Some("intel")
        } else if l.contains("realtek") {
            Some("realtek")
        } else {
            None
        }
    };

    let prov_vendor = canonical_vendor(&local.provider).or_else(|| canonical_vendor(&local.device_name));
    let mfg_vendor = canonical_vendor(&pending.driver_manufacturer).or_else(|| canonical_vendor(&pending.title));

    let vendor_match = if let (Some(pv), Some(mv)) = (prov_vendor, mfg_vendor) {
        pv == mv
    } else {
        (!prov_norm.is_empty()
            && !mfg_norm.is_empty()
            && (prov_norm.contains(&mfg_norm)
                || mfg_norm.contains(&prov_norm)
                || prov_norm.split_whitespace().next() == mfg_norm.split_whitespace().next()))
            || (!prov_norm.is_empty()
                && title_norm.contains(prov_norm.split_whitespace().next().unwrap_or("")))
    };

    if !vendor_match {
        return 0;
    }

    let dev_tokens = meaningful_tokens(&dev_norm);
    let target_tokens = meaningful_tokens(&format!("{model_norm} {title_norm}"));
    let shared = dev_tokens.intersection(&target_tokens).count();
    if shared >= 2 {
        60 + (shared.min(4) as u32) * 5
    } else if shared == 1
        && (local.category == "Graphics" || local.category == "Network")
        && dev_tokens
            .intersection(&target_tokens)
            .any(|t| t.chars().any(|c| c.is_ascii_digit()) && t.len() >= 4)
    {
        // E.g. unique GPU/NIC model code like "4050", "8852be", "ax211"
        65
    } else {
        0
    }
}

fn category_rank(cat: &str) -> u8 {
    match cat {
        "Graphics" => 0,
        "Network" => 1,
        "Audio" => 2,
        "Storage" => 3,
        _ => 4,
    }
}

fn status_rank(status: &str) -> u8 {
    match status {
        "update_available" => 0,
        "aging" => 1,
        _ => 2,
    }
}

pub fn sort_drivers(drivers: &mut [DriverInventoryItem]) {
    drivers.sort_by(|a, b| {
        status_rank(&a.status)
            .cmp(&status_rank(&b.status))
            .then_with(|| category_rank(&a.category).cmp(&category_rank(&b.category)))
            .then_with(|| a.device_name.cmp(&b.device_name))
    });
}

/// Pure, testable cross-matching between local drivers and pending WUA driver updates.
/// Returns unmatched pending updates so nothing from Microsoft's catalog is hidden.
pub fn cross_match_drivers_at(
    drivers: &mut [DriverInventoryItem],
    pending: &[PendingDriverUpdate],
    today: NaiveDate,
) -> Vec<PendingDriverUpdate> {
    // Reset previous matching state cleanly
    for d in drivers.iter_mut() {
        d.available_update = None;
        d.status = "up_to_date".to_string();
    }

    // Score all candidate pairs and greedily assign highest-scoring unique matches
    let mut candidates: Vec<(u32, usize, usize)> = Vec::new();
    for (di, drv) in drivers.iter().enumerate() {
        for (ui, upd) in pending.iter().enumerate() {
            let score = match_score(drv, upd);
            if score >= 60 {
                candidates.push((score, di, ui));
            }
        }
    }
    candidates.sort_by_key(|a| std::cmp::Reverse(a.0));

    let mut matched_drivers = HashSet::new();
    let mut matched_updates = HashSet::new();

    for (_, di, ui) in candidates {
        if matched_drivers.contains(&di) || matched_updates.contains(&ui) {
            continue;
        }
        matched_drivers.insert(di);
        matched_updates.insert(ui);
        drivers[di].available_update = Some(pending[ui].clone());
        drivers[di].status = "update_available".to_string();
    }

    for drv in drivers.iter_mut() {
        if drv.status != "update_available" && is_aging_driver(drv, today) {
            drv.status = "aging".to_string();
        }
    }

    sort_drivers(drivers);

    pending
        .iter()
        .enumerate()
        .filter(|(idx, _)| !matched_updates.contains(idx))
        .map(|(_, u)| u.clone())
        .collect()
}

pub fn scan_drivers() -> Result<DriverScanResult, String> {
    let script = r#"$ErrorActionPreference = 'SilentlyContinue'
$cs = Get-CimInstance Win32_ComputerSystem
$manufacturer = if ($cs -and $cs.Manufacturer) { [string]$cs.Manufacturer } else { 'Unknown' }
$model = if ($cs -and $cs.Model) { [string]$cs.Model } else { '' }
$inv = [System.Globalization.CultureInfo]::InvariantCulture

$items = @()
$seen = @{}
$virtualPattern = 'Indirect Display|Parsec|Virtual|Meta|Citrix|WAN Miniport|Loopback|Kernel Debug|Teredo|Bluetooth Device \(Personal Area\)'

# Curated core classes: Display, Net, MEDIA, SCSIAdapter/NVMe, key System chipset controllers
$signed = Get-CimInstance Win32_PnPSignedDriver | Where-Object {
    $_.DeviceName -and ($_.DeviceName -notmatch $virtualPattern) -and (
        $_.DeviceClass -eq 'DISPLAY' -or
        ($_.DeviceClass -eq 'NET' -and $_.Manufacturer -notmatch 'Microsoft') -or
        ($_.DeviceClass -eq 'MEDIA' -and $_.Manufacturer -notmatch '^Microsoft$') -or
        ($_.DeviceClass -eq 'SCSIADAPTER' -and $_.Manufacturer -notmatch '^Microsoft$') -or
        ($_.DeviceClass -eq 'SYSTEM' -and $_.DeviceName -match 'Chipset|Management Engine|SMBus|LPC|eSPI|PCI Express Root|Host Bridge|Serial IO')
    )
}

foreach ($d in $signed) {
    $key = "$($d.DeviceClass)|$($d.DeviceName)".ToLower()
    if ($seen.ContainsKey($key)) { continue }
    $seen[$key] = $true
    $dt = ''
    if ($d.DriverDate) {
        try { $dt = ([datetime]$d.DriverDate).ToString('yyyy-MM-dd', $inv) } catch { $dt = '' }
    }
    $cat = switch ($d.DeviceClass) {
        'DISPLAY' { 'Graphics' }
        'NET' { 'Network' }
        'MEDIA' { 'Audio' }
        'SCSIADAPTER' { 'Storage' }
        default { 'Chipset' }
    }
    $items += [ordered]@{
        category = $cat
        device_name = [string]$d.DeviceName
        provider = [string]$d.DriverProviderName
        version = [string]$d.DriverVersion
        driver_date = $dt
        active = $true
    }
}

# Include inactive / Eco-mode GPUs from Display registry class
$displayClassPath = 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}'
Get-ChildItem -Path $displayClassPath -ErrorAction SilentlyContinue | Where-Object { $_.PSChildName -match '^\d{4}$' } | ForEach-Object {
    $p = Get-ItemProperty -Path $_.PSPath -ErrorAction SilentlyContinue
    if ($p -and $p.DriverDesc -and ($p.DriverDesc -notmatch 'Microsoft Basic|Virtual|Parsec|Indirect')) {
        $key = "display|$($p.DriverDesc)".ToLower()
        if (-not $seen.ContainsKey($key)) {
            $seen[$key] = $true
            $dt = ''
            if ($p.DriverDate) {
                $rawDate = [string]$p.DriverDate
                $parsed = [datetime]::MinValue
                $formats = [string[]]@('M-d-yyyy','MM-dd-yyyy','M/d/yyyy','MM/dd/yyyy','yyyy-MM-dd')
                if ([datetime]::TryParseExact($rawDate, $formats, $inv, [System.Globalization.DateTimeStyles]::None, [ref]$parsed)) {
                    $dt = $parsed.ToString('yyyy-MM-dd', $inv)
                } else {
                    try { $dt = ([datetime]::Parse($rawDate, $inv)).ToString('yyyy-MM-dd', $inv) } catch { $dt = $rawDate }
                }
            }
            $items += [ordered]@{
                category = 'Graphics'
                device_name = [string]$p.DriverDesc
                provider = [string]$p.ProviderName
                version = [string]$p.DriverVersion
                driver_date = $dt
                active = $false
            }
        }
    }
}

[ordered]@{
    manufacturer = $manufacturer
    model = $model
    drivers = @($items)
} | ConvertTo-Json -Depth 5 -Compress"#;

    let raw = run_powershell_timeout(script, Duration::from_secs(60))?;
    parse_driver_scan_json(&raw, Utc::now().date_naive())
}

fn contains_word(haystack: &str, needle: &str) -> bool {
    haystack
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|tok| tok == needle)
}

fn parse_driver_scan_json(raw: &str, today: NaiveDate) -> Result<DriverScanResult, String> {
    let v: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("Failed to parse driver scan JSON: {e}"))?;

    let manufacturer = v["manufacturer"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Unknown")
        .to_string();
    let model = v["model"].as_str().unwrap_or("").trim().to_string();

    let raw_drivers: Vec<&serde_json::Value> = match &v["drivers"] {
        serde_json::Value::Array(arr) => arr.iter().collect(),
        obj @ serde_json::Value::Object(_) => vec![obj],
        _ => vec![],
    };

    let mut drivers: Vec<DriverInventoryItem> = raw_drivers
        .into_iter()
        .map(|d| {
            let driver_date = d["driver_date"].as_str().unwrap_or("").to_string();
            let provider = d["provider"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Unknown")
                .to_string();
            let age_label = format_age_label(&driver_date, &provider);
            let mut item = DriverInventoryItem {
                category: d["category"].as_str().unwrap_or("System").to_string(),
                device_name: d["device_name"].as_str().unwrap_or("").to_string(),
                provider,
                version: d["version"].as_str().unwrap_or("").to_string(),
                driver_date,
                age_label,
                active: d["active"].as_bool().unwrap_or(true),
                status: "up_to_date".to_string(),
                available_update: None,
            };
            if is_aging_driver(&item, today) {
                item.status = "aging".to_string();
            }
            item
        })
        .collect();

    sort_drivers(&mut drivers);
    drivers.truncate(16);

    let mut official_links = Vec::new();
    let combined = drivers
        .iter()
        .map(|d| format!("{} {}", d.device_name, d.provider))
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();

    if combined.contains("nvidia") || combined.contains("geforce") {
        official_links.push(OfficialPortalLink {
            label: "NVIDIA Drivers".to_string(),
            note: "Official GeForce Game Ready & Studio drivers".to_string(),
            url: "https://www.nvidia.com/en-us/drivers/".to_string(),
        });
    }
    if combined.contains("intel") {
        official_links.push(OfficialPortalLink {
            label: "Intel Driver & Support Assistant".to_string(),
            note: "Official Intel UHD/Arc graphics, Wi-Fi, and chipset updates".to_string(),
            url: "https://www.intel.com/content/www/us/en/support/detect.html".to_string(),
        });
    }
    if contains_word(&combined, "amd") || combined.contains("radeon") {
        official_links.push(OfficialPortalLink {
            label: "AMD Drivers".to_string(),
            note: "Official Adrenalin graphics and chipset downloads".to_string(),
            url: "https://www.amd.com/en/support".to_string(),
        });
    }
    if let Some(oem) = infer_oem_portal(&manufacturer) {
        official_links.push(oem);
    }

    Ok(DriverScanResult {
        manufacturer,
        model,
        drivers,
        official_links,
    })
}

/// Strictly read-only Windows Update Agent COM query for pending driver updates.
/// Does not mutate registered update services, so it runs safely in standard and elevated modes.
pub fn check_pending_driver_updates() -> Result<Vec<PendingDriverUpdate>, String> {
    let script = r#"$ErrorActionPreference = 'Stop'
$inv = [System.Globalization.CultureInfo]::InvariantCulture
$session = New-Object -ComObject Microsoft.Update.Session
$searcher = $session.CreateUpdateSearcher()
$res = $searcher.Search("IsInstalled=0 and Type='Driver'")
$list = @()
foreach ($u in $res.Updates) {
    $dt = ''
    if ($u.DriverVerDate) {
        try { $dt = ([datetime]$u.DriverVerDate).ToString('yyyy-MM-dd', $inv) } catch { $dt = '' }
    }
    $sizeBytes = 0L
    if ($u.MaxDownloadSize) {
        try { $sizeBytes = [int64][double]$u.MaxDownloadSize } catch { $sizeBytes = 0L }
    }
    $rebootReq = $false
    try {
        if ($u.InstallationBehavior -and [int]$u.InstallationBehavior.RebootBehavior -eq 1) {
            $rebootReq = $true
        }
    } catch {}
    $list += [ordered]@{
        update_id = if ($u.Identity) { [string]$u.Identity.UpdateID } else { '' }
        title = [string]$u.Title
        driver_model = [string]$u.DriverModel
        driver_manufacturer = [string]$u.DriverManufacturer
        driver_class = [string]$u.DriverClass
        driver_ver_date = $dt
        max_download_size_bytes = $sizeBytes
        is_downloaded = [bool]$u.IsDownloaded
        reboot_required = $rebootReq
    }
}
$list | ConvertTo-Json -Depth 4 -Compress"#;

    let raw = run_powershell_timeout(script, Duration::from_secs(90))?;
    parse_pending_updates_json(&raw)
}

fn parse_pending_updates_json(raw: &str) -> Result<Vec<PendingDriverUpdate>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "null" {
        return Ok(vec![]);
    }
    let val: serde_json::Value = serde_json::from_str(trimmed)
        .map_err(|e| format!("Failed to parse WU driver output: {e}"))?;
    let arr = match val {
        serde_json::Value::Array(a) => a,
        obj @ serde_json::Value::Object(_) => vec![obj],
        _ => vec![],
    };

    Ok(arr
        .into_iter()
        .map(|u| PendingDriverUpdate {
            update_id: u["update_id"].as_str().unwrap_or("").to_string(),
            title: u["title"].as_str().unwrap_or("Driver update").to_string(),
            driver_model: u["driver_model"].as_str().unwrap_or("").to_string(),
            driver_manufacturer: u["driver_manufacturer"].as_str().unwrap_or("").to_string(),
            driver_class: u["driver_class"].as_str().unwrap_or("Driver").to_string(),
            driver_ver_date: u["driver_ver_date"].as_str().unwrap_or("").to_string(),
            max_download_size_bytes: u["max_download_size_bytes"].as_u64().unwrap_or(0),
            is_downloaded: u["is_downloaded"].as_bool().unwrap_or(false),
            reboot_required: u["reboot_required"].as_bool().unwrap_or(false),
        })
        .collect())
}

pub fn check_and_match_drivers(
    mut drivers: Vec<DriverInventoryItem>,
) -> Result<DriverUpdateCheckResult, String> {
    let pending_updates = check_pending_driver_updates()?;
    let today = Utc::now().date_naive();
    let unmatched_updates = cross_match_drivers_at(&mut drivers, &pending_updates, today);
    let update_available_count = drivers
        .iter()
        .filter(|d| d.status == "update_available")
        .count();

    Ok(DriverUpdateCheckResult {
        drivers,
        pending_updates,
        unmatched_updates,
        update_available_count,
    })
}

fn format_mb(bytes: u64) -> String {
    if bytes == 0 {
        return "size unknown".to_string();
    }
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb < 0.1 {
        "<0.1 MB".to_string()
    } else {
        format!("{mb:.1} MB")
    }
}

fn build_dry_run_report(
    update_ids: &[String],
    pending_lookup: Option<&[PendingDriverUpdate]>,
    forced_reason: Option<String>,
) -> DriverInstallReport {
    let map: HashMap<&str, &PendingDriverUpdate> = pending_lookup
        .unwrap_or(&[])
        .iter()
        .map(|u| (u.update_id.as_str(), u))
        .collect();

    let mut reboot_required = false;
    let entries = update_ids
        .iter()
        .map(|id| {
            if let Some(upd) = map.get(id.as_str()) {
                if upd.reboot_required {
                    reboot_required = true;
                }
                let size_text = format_mb(upd.max_download_size_bytes);
                let action_text = if upd.is_downloaded {
                    "Already downloaded — would install via Windows Update"
                } else {
                    "Would download and install via Windows Update"
                };
                DriverInstallEntry {
                    status: "DRY-RUN".to_string(),
                    update_id: id.clone(),
                    title: upd.title.clone(),
                    detail: format!(
                        "{action_text} ({size_text}{}). Would create a System Restore point first.",
                        if upd.driver_ver_date.is_empty() {
                            String::new()
                        } else {
                            format!(", dated {}", upd.driver_ver_date)
                        }
                    ),
                    hresult: None,
                    reboot_required: upd.reboot_required,
                }
            } else {
                DriverInstallEntry {
                    status: "DRY-RUN".to_string(),
                    update_id: id.clone(),
                    title: id.clone(),
                    detail: "Would locate, download, and install this driver package via Windows Update after creating a System Restore point.".to_string(),
                    hresult: None,
                    reboot_required: false,
                }
            }
        })
        .collect();

    DriverInstallReport {
        dry_run: true,
        forced_dry_run_reason: forced_reason,
        restore_point_seq: None,
        reboot_required,
        entries,
    }
}

fn wua_result_code_label(code: i64) -> &'static str {
    match code {
        0 => "NotStarted",
        1 => "InProgress",
        2 => "Succeeded",
        3 => "SucceededWithErrors",
        4 => "Failed",
        5 => "Aborted",
        _ => "Unknown",
    }
}

/// Safely downloads and installs selected official Windows Update driver packages.
/// - Non-elevated or dry_run=true strictly returns a zero-mutation Dry-Run plan.
/// - Elevated live mode creates a System Restore point BEFORE touching any driver.
pub fn install_driver_updates(
    update_ids: Vec<String>,
    requested_dry_run: bool,
) -> Result<DriverInstallReport, String> {
    if update_ids.is_empty() {
        return Ok(DriverInstallReport {
            dry_run: requested_dry_run || !check_elevation().is_elevated,
            forced_dry_run_reason: None,
            restore_point_seq: None,
            reboot_required: false,
            entries: vec![],
        });
    }

    for id in &update_ids {
        if !is_valid_update_id(id) {
            return Err(format!("Invalid Windows Update ID: '{id}'"));
        }
    }

    let elevated = check_elevation().is_elevated;
    if requested_dry_run || !elevated {
        let forced_reason = if !requested_dry_run && !elevated {
            Some(
                "Not running as Administrator — forced Dry-Run preview. Zero drivers downloaded or installed."
                    .to_string(),
            )
        } else {
            None
        };
        let pending = check_pending_driver_updates().ok();
        return Ok(build_dry_run_report(
            &update_ids,
            pending.as_deref(),
            forced_reason,
        ));
    }

    // Elevated live mode: create a System Restore point BEFORE touching drivers
    let restore_point_seq = create_restore_point("Vespera Pre-Driver Update")
        .map_err(|e| format!("Aborted before driver install — could not create System Restore point: {e}"))?;

    let id_array_ps = update_ids
        .iter()
        .map(|id| format!("'{}'", ps_escape(id)))
        .collect::<Vec<_>>()
        .join(",");

    let script = format!(
        r#"$ErrorActionPreference = 'Stop'
$wanted = @({id_array_ps})
$session = New-Object -ComObject Microsoft.Update.Session
$searcher = $session.CreateUpdateSearcher()
$res = $searcher.Search("IsInstalled=0 and Type='Driver'")

$dlColl = New-Object -ComObject Microsoft.Update.UpdateColl
$foundIds = @{{}}
foreach ($u in $res.Updates) {{
    $uid = [string]$u.Identity.UpdateID
    if ($wanted -contains $uid) {{
        [void]$dlColl.Add($u)
        $foundIds[$uid] = $true
    }}
}}

$out = @()
foreach ($req in $wanted) {{
    if (-not $foundIds.ContainsKey($req)) {{
        $out += [ordered]@{{
            status = 'SKIP'
            update_id = $req
            title = $req
            result_code = 0
            hresult = ''
            reboot_required = $false
            detail = 'Update is no longer pending on Windows Update.'
        }}
    }}
}}

if ($dlColl.Count -gt 0) {{
    $toDownload = New-Object -ComObject Microsoft.Update.UpdateColl
    $installColl = New-Object -ComObject Microsoft.Update.UpdateColl
    $dlMeta = @{{}}

    for ($i = 0; $i -lt $dlColl.Count; $i++) {{
        $u = $dlColl.Item($i)
        if ($u.IsDownloaded) {{
            [void]$installColl.Add($u)
        }} else {{
            [void]$toDownload.Add($u)
        }}
    }}

    if ($toDownload.Count -gt 0) {{
        $downloader = $session.CreateUpdateDownloader()
        $downloader.Updates = $toDownload
        $dlRes = $downloader.Download()
        for ($i = 0; $i -lt $toDownload.Count; $i++) {{
            $u = $toDownload.Item($i)
            $r = $dlRes.GetUpdateResult($i)
            $uid = [string]$u.Identity.UpdateID
            $hr = ('0x{{0:X8}}' -f ($r.HResult -band 0xFFFFFFFFL))
            if ($r.ResultCode -eq 2 -or $r.ResultCode -eq 3 -or $u.IsDownloaded) {{
                [void]$installColl.Add($u)
                $dlMeta[$uid] = $r
            }} else {{
                $out += [ordered]@{{
                    status = 'ERROR'
                    update_id = $uid
                    title = [string]$u.Title
                    result_code = [int]$r.ResultCode
                    hresult = $hr
                    reboot_required = $false
                    detail = "Download failed (ResultCode $($r.ResultCode), HResult $hr)."
                }}
            }}
        }}
    }}

    if ($installColl.Count -gt 0) {{
        $installer = $session.CreateUpdateInstaller()
        $installer.Updates = $installColl
        $instRes = $installer.Install()
        for ($i = 0; $i -lt $installColl.Count; $i++) {{
            $u = $installColl.Item($i)
            $r = $instRes.GetUpdateResult($i)
            $uid = [string]$u.Identity.UpdateID
            $hr = ('0x{{0:X8}}' -f ($r.HResult -band 0xFFFFFFFFL))
            $rc = [int]$r.ResultCode
            $status = if ($rc -eq 2 -or $rc -eq 3) {{ 'OK' }} else {{ 'ERROR' }}
            $out += [ordered]@{{
                status = $status
                update_id = $uid
                title = [string]$u.Title
                result_code = $rc
                hresult = $hr
                reboot_required = [bool]$r.RebootRequired
                detail = ''
            }}
        }}
    }}
}}

$out | ConvertTo-Json -Depth 5 -Compress"#
    );

    let raw = run_powershell_timeout(&script, Duration::from_secs(600))?;
    let val: serde_json::Value = if raw.is_empty() || raw == "null" {
        serde_json::Value::Array(vec![])
    } else {
        serde_json::from_str(&raw)
            .map_err(|e| format!("Failed to parse WUA install output: {e}"))?
    };

    let arr = match val {
        serde_json::Value::Array(a) => a,
        obj @ serde_json::Value::Object(_) => vec![obj],
        _ => vec![],
    };

    let mut reboot_required = false;
    let mut entries = Vec::with_capacity(arr.len());
    for item in arr {
        let status = item["status"].as_str().unwrap_or("ERROR").to_string();
        let rc = item["result_code"].as_i64().unwrap_or(0);
        let hr = item["hresult"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());
        let rb = item["reboot_required"].as_bool().unwrap_or(false);
        if rb {
            reboot_required = true;
        }
        let raw_detail = item["detail"].as_str().unwrap_or("").to_string();
        let detail = if !raw_detail.is_empty() {
            raw_detail
        } else {
            let label = wua_result_code_label(rc);
            let hr_part = hr
                .as_deref()
                .map(|h| format!(", HResult {h}"))
                .unwrap_or_default();
            if rb {
                format!("{label}{hr_part}. Restart required to finish activating driver.")
            } else {
                format!("{label}{hr_part}.")
            }
        };

        entries.push(DriverInstallEntry {
            status,
            update_id: item["update_id"].as_str().unwrap_or("").to_string(),
            title: item["title"].as_str().unwrap_or("Driver update").to_string(),
            detail,
            hresult: hr,
            reboot_required: rb,
        });
    }

    if reboot_required {
        let snap = capture_snapshot(
            format!("Pre-Driver Update ({} package(s))", update_ids.len()),
            false,
            false,
            Some(restore_point_seq),
            vec![],
        )?;
        if let Ok(boot_time) = get_last_boot_time() {
            let pending = PendingVerification {
                sequence_number: Some(restore_point_seq),
                snapshot_id: snap.id,
                created_at: Utc::now().to_rfc3339(),
                created_boot_time: boot_time,
                simulated: false,
            };
            let _ = save_pending_verification(&pending);
        }
    }

    Ok(DriverInstallReport {
        dry_run: false,
        forced_dry_run_reason: None,
        restore_point_seq: Some(restore_point_seq),
        reboot_required,
        entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_driver(
        category: &str,
        device_name: &str,
        provider: &str,
        driver_date: &str,
    ) -> DriverInventoryItem {
        let age_label = format_age_label(driver_date, provider);
        DriverInventoryItem {
            category: category.to_string(),
            device_name: device_name.to_string(),
            provider: provider.to_string(),
            version: "1.0.0.0".to_string(),
            driver_date: driver_date.to_string(),
            age_label,
            active: true,
            status: "up_to_date".to_string(),
            available_update: None,
        }
    }

    #[test]
    fn placeholder_driver_dates_are_labeled_humanely() {
        assert_eq!(format_age_label("1968-07-18", "INTEL"), "Chipset INF");
        assert_eq!(format_age_label("2006-06-21", "Microsoft"), "Windows inbox");
    }

    #[test]
    fn wua_matching_assigns_matched_and_returns_unmatched() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        let mut drivers = vec![
            sample_driver("Graphics", "Intel(R) UHD Graphics", "Intel Corporation", "2026-08-01"),
            sample_driver("Graphics", "NVIDIA GeForce RTX 4050 Laptop GPU", "NVIDIA", "2026-07-01"),
            sample_driver("Network", "Realtek RTL8852BE WiFi 6 802.11ax PCIe Adapter", "Realtek Semiconductor Corp.", "2025-10-01"),
            sample_driver("Chipset", "Intel(R) SMBus - 7A23", "INTEL", "1968-07-18"),
        ];

        let pending = vec![
            PendingDriverUpdate {
                update_id: "11111111-1111-1111-1111-111111111111".to_string(),
                title: "NVIDIA - Display - 32.0.16.1200".to_string(),
                driver_model: "NVIDIA GeForce RTX 4050 Laptop GPU".to_string(),
                driver_manufacturer: "NVIDIA".to_string(),
                driver_class: "Display".to_string(),
                driver_ver_date: "2026-11-15".to_string(),
                max_download_size_bytes: 524_288_000,
                is_downloaded: false,
                reboot_required: true,
            },
            PendingDriverUpdate {
                update_id: "22222222-2222-2222-2222-222222222222".to_string(),
                title: "Realtek Semiconductor Corp. - Net - 6001.15.125.0".to_string(),
                driver_model: "Realtek RTL8852BE WiFi 6 802.11ax PCIe Adapter".to_string(),
                driver_manufacturer: "Realtek".to_string(),
                driver_class: "Net".to_string(),
                driver_ver_date: "2026-10-01".to_string(),
                max_download_size_bytes: 8_388_608,
                is_downloaded: true,
                reboot_required: false,
            },
            PendingDriverUpdate {
                update_id: "33333333-3333-3333-3333-333333333333".to_string(),
                title: "ELAN - Firmware - 1.2.3.4".to_string(),
                driver_model: "System Firmware".to_string(),
                driver_manufacturer: "Lenovo".to_string(),
                driver_class: "Firmware".to_string(),
                driver_ver_date: "2026-11-01".to_string(),
                max_download_size_bytes: 4_194_304,
                is_downloaded: false,
                reboot_required: true,
            },
        ];

        let unmatched = cross_match_drivers_at(&mut drivers, &pending, today);

        // Two matched updates sorted to the top
        assert_eq!(drivers[0].status, "update_available");
        assert!(drivers[0].device_name.contains("RTX 4050"));
        assert_eq!(
            drivers[0].available_update.as_ref().unwrap().update_id,
            "11111111-1111-1111-1111-111111111111"
        );

        assert_eq!(drivers[1].status, "update_available");
        assert!(drivers[1].device_name.contains("RTL8852BE"));
        assert_eq!(
            drivers[1].available_update.as_ref().unwrap().update_id,
            "22222222-2222-2222-2222-222222222222"
        );

        // Unmatched firmware update preserved cleanly
        assert_eq!(unmatched.len(), 1);
        assert_eq!(unmatched[0].update_id, "33333333-3333-3333-3333-333333333333");
    }

    #[test]
    fn aging_excludes_windows_inbox_and_chipset_inf_stubs() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        let mut drivers = vec![
            sample_driver("Graphics", "Old GPU", "NVIDIA", "2024-01-01"),
            sample_driver("Network", "Inbox NIC", "Microsoft", "2006-06-21"),
            sample_driver("Network", "Chipset Stub", "INTEL", "1968-07-18"),
            sample_driver("Graphics", "Recent GPU", "Intel Corporation", "2026-06-01"),
            sample_driver("Audio", "Old Audio", "Realtek", "2020-01-01"),
        ];

        let _ = cross_match_drivers_at(&mut drivers, &[], today);

        let status_of = |name: &str| {
            drivers
                .iter()
                .find(|d| d.device_name == name)
                .unwrap()
                .status
                .as_str()
        };
        assert_eq!(status_of("Old GPU"), "aging");
        assert_eq!(status_of("Inbox NIC"), "up_to_date");
        assert_eq!(status_of("Chipset Stub"), "up_to_date");
        assert_eq!(status_of("Recent GPU"), "up_to_date");
        // Audio is not flagged aging (spec specifies Graphics or Network only)
        assert_eq!(status_of("Old Audio"), "up_to_date");
    }

    #[test]
    fn dry_run_guard_returns_preview_without_touching_system() {
        let pending = vec![PendingDriverUpdate {
            update_id: "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee".to_string(),
            title: "Intel - Display - 32.0.101.8000".to_string(),
            driver_model: "Intel(R) UHD Graphics".to_string(),
            driver_manufacturer: "Intel".to_string(),
            driver_class: "Display".to_string(),
            driver_ver_date: "2026-12-01".to_string(),
            max_download_size_bytes: 120 * 1024 * 1024,
            is_downloaded: false,
            reboot_required: true,
        }];
        let report = build_dry_run_report(
            &["aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee".to_string()],
            Some(&pending),
            Some("Test dry-run".to_string()),
        );
        assert!(report.dry_run);
        assert!(report.restore_point_seq.is_none());
        assert!(report.reboot_required);
        assert_eq!(report.entries.len(), 1);
        assert_eq!(report.entries[0].status, "DRY-RUN");
        assert!(report.entries[0].detail.contains("120.0 MB"));
        assert!(report.entries[0].detail.contains("System Restore point"));

        // Direct install call with dry_run=true must also never mutate or create restore points
        let safe = install_driver_updates(
            vec!["aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee".to_string()],
            true,
        )
        .expect("dry-run install must succeed");
        assert!(safe.dry_run);
        assert!(safe.restore_point_seq.is_none());
        assert_eq!(safe.entries[0].status, "DRY-RUN");

        // Invalid update ID must be rejected
        assert!(install_driver_updates(vec!["bad'; rm -rf".to_string()], true).is_err());
    }

    #[test]
    fn amd_advanced_micro_devices_manufacturer_matches_correctly() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        let mut drivers = vec![sample_driver(
            "Graphics",
            "AMD Radeon RX 7800 XT",
            "Advanced Micro Devices, Inc.",
            "2025-10-01",
        )];
        let pending = vec![PendingDriverUpdate {
            update_id: "44444444-4444-4444-4444-444444444444".to_string(),
            title: "Advanced Micro Devices, Inc. - Display - 32.0.12000.1".to_string(),
            driver_model: "AMD Radeon RX 7800 XT".to_string(),
            driver_manufacturer: "Advanced Micro Devices, Inc.".to_string(),
            driver_class: "Display".to_string(),
            driver_ver_date: "2026-11-01".to_string(),
            max_download_size_bytes: 400_000_000,
            is_downloaded: false,
            reboot_required: true,
        }];
        let unmatched = cross_match_drivers_at(&mut drivers, &pending, today);
        assert!(unmatched.is_empty());
        assert_eq!(drivers[0].status, "update_available");

        // Also ensure word-boundary AMD link detection does not false-match "RAMDisk"
        assert!(!contains_word("softperfect ramdisk", "amd"));
        assert!(contains_word("amd radeon rx 7800 xt", "amd"));
    }

    #[test]
    fn pending_updates_and_driver_scan_handle_empty_and_missing_fields() {
        assert!(parse_pending_updates_json("").unwrap().is_empty());
        assert!(parse_pending_updates_json("null").unwrap().is_empty());

        let today = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        let scan = parse_driver_scan_json(
            r#"{"manufacturer":"","model":null,"drivers":{"category":"Graphics","device_name":"SoftPerfect RAMDisk","provider":"","version":"1.0","driver_date":"","active":true}}"#,
            today,
        )
        .unwrap();
        assert_eq!(scan.manufacturer, "Unknown");
        assert_eq!(scan.drivers.len(), 1);
        assert_eq!(scan.drivers[0].provider, "Unknown");
        assert!(scan.official_links.is_empty());
    }

    #[test]
    #[ignore = "requires live host hardware/network"]
    fn live_driver_scan_parses_cleanly() {
        let res = scan_drivers().expect("driver scan should succeed");
        assert!(!res.drivers.is_empty(), "expected core drivers");
        println!(
            "DRIVER_SCAN_SUMMARY: manufacturer={}, model={}, count={}, links={:?}",
            res.manufacturer,
            res.model,
            res.drivers.len(),
            res.official_links
                .iter()
                .map(|l| &l.label)
                .collect::<Vec<_>>()
        );
        for d in &res.drivers {
            println!(
                "  [{}] [{}] {} | {} | {} ({})",
                d.category, d.status, d.device_name, d.provider, d.version, d.age_label
            );
        }
    }
}
