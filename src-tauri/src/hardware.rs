use serde::{Deserialize, Serialize};
use serde_json::Value;
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

use crate::process::run_powershell;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OsInfo {
    /// "10" or "11"
    pub version: String,
    pub edition_name: String,
    pub display_version: String,
    pub build_number: u32,
    pub ubr: u32,
    pub last_boot_time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpuInfo {
    pub name: String,
    pub physical_cores: u32,
    pub logical_threads: u32,
    pub max_clock_mhz: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RamInfo {
    pub total_gb: f64,
    pub rounded_gb: u32,
    /// "<=8GB" | "16GB" | ">=32GB"
    pub tier: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuInfo {
    pub name: String,
    /// "NVIDIA" | "AMD" | "Intel" | "Unknown"
    pub vendor: String,
    pub vram_mb: u64,
    pub vram_gb: f64,
    /// true = dedicated GPU, false = integrated GPU
    pub is_discrete: bool,
    /// false when a laptop dGPU is powered off in Hybrid / Eco mode
    pub active: bool,
    pub driver_version: String,
    pub pnp_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageInfo {
    pub system_drive: String,
    pub model: String,
    /// "NVMe SSD" | "SATA SSD" | "SSD" | "HDD" | "Unknown"
    pub media_type: String,
    pub bus_type: String,
    pub size_gb: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkAdapterInfo {
    pub name: String,
    pub description: String,
    pub interface_guid: String,
    pub interface_index: u32,
    /// "Ethernet" | "Wi-Fi" | "Other"
    pub adapter_type: String,
    pub link_speed: String,
    pub dns_servers: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareProfile {
    pub os: OsInfo,
    /// "Laptop" | "Desktop"
    pub form_factor: String,
    pub has_battery: bool,
    pub chassis_types: Vec<u32>,
    pub cpu: CpuInfo,
    pub ram: RamInfo,
    pub gpus: Vec<GpuInfo>,
    /// Optional user-supplied TGP in Watts (e.g. gaming laptops)
    pub gpu_tgp_watts: Option<u32>,
    pub storage: StorageInfo,
    pub network: NetworkAdapterInfo,
    pub detected_at: String,
}

fn read_os_from_registry() -> (String, String, u32, u32) {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let key = hklm.open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");

    let mut product_name = "Windows".to_string();
    let mut display_version = String::new();
    let mut build_number: u32 = 0;
    let mut ubr: u32 = 0;

    if let Ok(cv) = key {
        product_name = cv
            .get_value::<String, _>("ProductName")
            .unwrap_or_else(|_| "Windows".to_string());
        display_version = cv
            .get_value::<String, _>("DisplayVersion")
            .or_else(|_| cv.get_value::<String, _>("ReleaseId"))
            .unwrap_or_default();
        build_number = cv
            .get_value::<String, _>("CurrentBuildNumber")
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        ubr = cv.get_value::<u32, _>("UBR").unwrap_or(0);
    }

    // Microsoft keeps ProductName as "Windows 10 ..." in the registry on Win11.
    if build_number >= 22000 && product_name.starts_with("Windows 10") {
        product_name = product_name.replacen("Windows 10", "Windows 11", 1);
    }

    (product_name, display_version, build_number, ubr)
}

fn infer_ram_tier(rounded_gb: u32) -> String {
    if rounded_gb <= 10 {
        "<=8GB".to_string()
    } else if rounded_gb <= 24 {
        "16GB".to_string()
    } else {
        ">=32GB".to_string()
    }
}

/// Detects GPU vendor using PCI Vendor ID first (exact), then safe name/provider matching.
/// Never matches bare "ati" substring so "Intel Corporation" is never mislabeled as AMD.
fn detect_gpu_vendor(name: &str, compat: &str, pnp_id: &str) -> String {
    let pnp = pnp_id.to_lowercase();
    if pnp.contains("ven_8086") {
        return "Intel".to_string();
    }
    if pnp.contains("ven_10de") {
        return "NVIDIA".to_string();
    }
    if pnp.contains("ven_1002") {
        return "AMD".to_string();
    }

    let combined = format!("{name} {compat}").to_lowercase();
    if combined.contains("nvidia")
        || combined.contains("geforce")
        || combined.contains("quadro")
        || combined.contains("rtx")
        || combined.contains("gtx")
        || combined.contains("tesla")
    {
        "NVIDIA".to_string()
    } else if combined.contains("intel")
        || combined.contains("uhd graphics")
        || combined.contains("iris")
    {
        "Intel".to_string()
    } else if combined.contains("amd")
        || combined.contains("radeon")
        || combined.contains("ati technologies")
        || combined.contains("ati radeon")
        || combined.contains("advanced micro devices")
    {
        "AMD".to_string()
    } else {
        "Unknown".to_string()
    }
}

fn infer_is_discrete(name: &str, vendor: &str, vram_mb: u64) -> bool {
    let lower = name.to_lowercase();
    // Known integrated naming patterns
    if lower.contains("uhd graphics")
        || lower.contains("hd graphics")
        || lower.contains("iris")
        || lower.contains("vega 8")
        || lower.contains("vega 7")
        || lower.contains("vega 6")
        || lower.contains("vega 3")
        || lower.contains("radeon(tm) graphics")
        || lower.contains("radeon 780m")
        || lower.contains("radeon 680m")
        || lower.contains("radeon 760m")
        || lower.contains("radeon 660m")
        || lower.contains("radeon 610m")
        || lower.contains("radeon 890m")
        || lower.contains("radeon 880m")
        || lower.contains("intel(r) graphics")
        || lower.contains("microsoft basic")
    {
        return false;
    }

    if vendor == "NVIDIA" {
        return true;
    }

    if lower.contains("intel arc") && !lower.contains("arc graphics") {
        return true;
    }

    if vendor == "AMD" && (lower.contains("rx ") || lower.contains("pro w") || vram_mb >= 3500) {
        return true;
    }

    vram_mb >= 3500
}

fn is_virtual_display_adapter(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains("indirect display")
        || lower.contains("parsec")
        || lower.contains("virtual")
        || lower.contains("meta")
        || lower.contains("citrix")
        || lower.contains("iddsample")
        || lower.contains("idd ")
        || lower.contains("microsoft basic display")
        || lower.contains("microsoft remote display")
        || lower.contains("rdp")
        || lower.contains("spacedesk")
        || lower.contains("teamviewer")
}

pub fn detect_hardware() -> Result<HardwareProfile, String> {
    let (edition_name, display_version, build_number, ubr) = read_os_from_registry();
    let os_version = if build_number >= 22000 { "11" } else { "10" }.to_string();

    // Single structured PowerShell CIM/PnP query — no wmic, no console window.
    let ps_script = r#"
$ErrorActionPreference = 'SilentlyContinue'

$os = Get-CimInstance Win32_OperatingSystem
$cs = Get-CimInstance Win32_ComputerSystem
$cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
$batteries = @(Get-CimInstance Win32_Battery)
$enclosure = Get-CimInstance Win32_SystemEnclosure | Select-Object -First 1
$chassisTypes = @()
if ($enclosure -and $enclosure.ChassisTypes) {
    $chassisTypes = @($enclosure.ChassisTypes | ForEach-Object { [int]$_ })
}

$virtualPattern = 'Indirect Display|Parsec|Virtual|Meta|Citrix|IddSample|\bIDD\b|Microsoft Basic Display|Microsoft Remote Display|Spacedesk|TeamViewer'

function Get-VenDevKey([string]$id) {
    if (-not $id) { return '' }
    if ($id -match '(?i)(VEN_[0-9A-F]{4}&DEV_[0-9A-F]{4})') {
        return $Matches[1].ToUpper()
    }
    return ''
}

# Read Display Adapter registry class for accurate >4GB VRAM & inactive dGPU metadata
$regList = @()
$displayClassPath = 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}'
Get-ChildItem -Path $displayClassPath -ErrorAction SilentlyContinue | Where-Object { $_.PSChildName -match '^\d{4}$' } | ForEach-Object {
    $props = Get-ItemProperty -Path $_.PSPath -ErrorAction SilentlyContinue
    if ($props -and $props.DriverDesc -and ($props.DriverDesc -notmatch $virtualPattern)) {
        $mem = $props.'HardwareInformation.qwMemorySize'
        if (-not $mem) { $mem = $props.'HardwareInformation.MemorySize' }
        $memBytes = 0L
        if ($mem -is [byte[]]) {
            if ($mem.Length -ge 8) { $memBytes = [BitConverter]::ToInt64($mem, 0) }
            elseif ($mem.Length -ge 4) { $memBytes = [uint64][BitConverter]::ToUInt32($mem, 0) }
        } elseif ($mem) {
            $memBytes = [int64]$mem
        }
        $regList += [ordered]@{
            name = [string]$props.DriverDesc
            compat = [string]$props.ProviderName
            driver_version = [string]$props.DriverVersion
            pnp_id = [string]$props.MatchingDeviceId
            ven_dev = (Get-VenDevKey ([string]$props.MatchingDeviceId))
            vram_bytes = [int64]$memBytes
        }
    }
}

$gpus = @()
$seenKeys = @{}

# 1. Active GPUs from Win32_VideoController
Get-CimInstance Win32_VideoController | Where-Object { $_.Name -and ($_.Name -notmatch $virtualPattern) } | ForEach-Object {
    $wmiName = [string]$_.Name
    $pnpId = [string]$_.PNPDeviceID
    $venDev = Get-VenDevKey $pnpId
    $vramBytes = 0L
    $regMatch = $null
    if ($venDev) {
        $regMatch = $regList | Where-Object { $_.ven_dev -eq $venDev } | Select-Object -First 1
    }
    if (-not $regMatch) {
        $regMatch = $regList | Where-Object { $_.name -eq $wmiName } | Select-Object -First 1
    }
    if ($regMatch -and $regMatch.vram_bytes -gt 0) {
        $vramBytes = $regMatch.vram_bytes
    } elseif ($_.AdapterRAM) {
        $vramBytes = [uint64]$_.AdapterRAM
    }

    $compat = [string]$_.AdapterCompatibility
    if (-not $compat -and $regMatch) { $compat = $regMatch.compat }

    $gpus += [ordered]@{
        name = [string]$_.Name
        compat = $compat
        vram_bytes = [int64]$vramBytes
        driver_version = [string]$_.DriverVersion
        pnp_id = $pnpId
        active = $true
    }
    if ($venDev) { $seenKeys[$venDev] = $true }
    $seenKeys[([string]$_.Name).ToLower().Trim()] = $true
}

# 2. Inactive / Eco-mode GPUs from Get-PnpDevice -Class Display (without -PresentOnly)
Get-PnpDevice -Class Display -ErrorAction SilentlyContinue | Where-Object {
    $_.FriendlyName -and ($_.FriendlyName -notmatch $virtualPattern)
} | ForEach-Object {
    $pnpId = [string]$_.InstanceId
    $venDev = Get-VenDevKey $pnpId
    $nameKey = ([string]$_.FriendlyName).ToLower().Trim()
    if (($venDev -and $seenKeys.ContainsKey($venDev)) -or $seenKeys.ContainsKey($nameKey)) {
        return
    }
    $regMatch = $null
    if ($venDev) {
        $regMatch = $regList | Where-Object { $_.ven_dev -eq $venDev } | Select-Object -First 1
    }
    if (-not $regMatch) {
        $regMatch = $regList | Where-Object { ($_.name).ToLower().Trim() -eq $nameKey } | Select-Object -First 1
    }
    $compat = if ($regMatch) { $regMatch.compat } else { '' }
    $driverVer = if ($regMatch) { $regMatch.driver_version } else { '' }
    $vramBytes = if ($regMatch) { [int64]$regMatch.vram_bytes } else { 0L }
    $isActive = ($_.Status -eq 'OK')

    $gpus += [ordered]@{
        name = [string]$_.FriendlyName
        compat = $compat
        vram_bytes = [int64]$vramBytes
        driver_version = $driverVer
        pnp_id = $pnpId
        active = $isActive
    }
    if ($venDev) { $seenKeys[$venDev] = $true }
    $seenKeys[$nameKey] = $true
}

# 3. Fallback: registry Display class entries not reported by WMI/PnP
foreach ($reg in $regList) {
    $nameKey = ($reg.name).ToLower().Trim()
    if (($reg.ven_dev -and $seenKeys.ContainsKey($reg.ven_dev)) -or $seenKeys.ContainsKey($nameKey)) {
        continue
    }
    $gpus += [ordered]@{
        name = $reg.name
        compat = $reg.compat
        vram_bytes = [int64]$reg.vram_bytes
        driver_version = $reg.driver_version
        pnp_id = $reg.pnp_id
        active = $false
    }
    if ($reg.ven_dev) { $seenKeys[$reg.ven_dev] = $true }
    $seenKeys[$nameKey] = $true
}

# System drive C: physical disk detection
$storageModel = 'Unknown'
$mediaType = 'Unknown'
$busType = 'Unknown'
$sizeBytes = 0L
$part = Get-Partition -DriveLetter C -ErrorAction SilentlyContinue
if ($part) {
    $pd = Get-PhysicalDisk -ErrorAction SilentlyContinue | Where-Object { [int]$_.DeviceId -eq [int]$part.DiskNumber } | Select-Object -First 1
    if ($pd) {
        $storageModel = [string]$pd.FriendlyName
        $mediaType = [string]$pd.MediaType
        $busType = [string]$pd.BusType
        $sizeBytes = [int64]$pd.Size
    }
}
if ($storageModel -eq 'Unknown') {
    $dd = Get-CimInstance Win32_DiskDrive | Select-Object -First 1
    if ($dd) {
        $storageModel = [string]$dd.Model
        $sizeBytes = [int64]$dd.Size
        if ($dd.MediaType -match 'SSD') { $mediaType = 'SSD' }
    }
}

# Active network adapter (prefer one with default IPv4 route)
$netInfo = [ordered]@{
    name = 'None'
    description = 'No active adapter'
    interface_guid = ''
    interface_index = 0
    adapter_type = 'Other'
    link_speed = 'N/A'
    dns_servers = @()
}
$route = Get-NetRoute -DestinationPrefix '0.0.0.0/0' -ErrorAction SilentlyContinue | Sort-Object RouteMetric, InterfaceMetric | Select-Object -First 1
$adapter = $null
if ($route) {
    $adapter = Get-NetAdapter -InterfaceIndex $route.InterfaceIndex -ErrorAction SilentlyContinue
}
if (-not $adapter) {
    $adapter = Get-NetAdapter -Physical -ErrorAction SilentlyContinue | Where-Object { $_.Status -eq 'Up' } | Select-Object -First 1
}
if ($adapter) {
    $dns = @(Get-DnsClientServerAddress -InterfaceIndex $adapter.ifIndex -AddressFamily IPv4 -ErrorAction SilentlyContinue | Select-Object -ExpandProperty ServerAddresses)
    $aType = 'Other'
    if ($adapter.PhysicalMediaType -match '802\.11|Wireless|Wi-Fi' -or $adapter.Name -match 'Wi-Fi|Wireless|WLAN' -or $adapter.InterfaceDescription -match 'Wi-Fi|Wireless|802\.11') {
        $aType = 'Wi-Fi'
    } elseif ($adapter.PhysicalMediaType -match '802\.3|Ethernet' -or $adapter.Name -match 'Ethernet' -or $adapter.InterfaceDescription -match 'Ethernet|Gigabit|LAN') {
        $aType = 'Ethernet'
    }
    $netInfo = [ordered]@{
        name = [string]$adapter.Name
        description = [string]$adapter.InterfaceDescription
        interface_guid = [string]$adapter.InterfaceGuid
        interface_index = [int]$adapter.ifIndex
        adapter_type = $aType
        link_speed = [string]$adapter.LinkSpeed
        dns_servers = $dns
    }
}

$bootTime = ''
if ($os -and $os.LastBootUpTime) {
    $bootTime = $os.LastBootUpTime.ToUniversalTime().ToString('o')
}

$result = [ordered]@{
    last_boot_time = $bootTime
    has_battery = ($batteries.Count -gt 0)
    chassis_types = $chassisTypes
    cpu = [ordered]@{
        name = [string]$cpu.Name
        physical_cores = [int]$cpu.NumberOfCores
        logical_threads = [int]$cpu.NumberOfLogicalProcessors
        max_clock_mhz = [int]$cpu.MaxClockSpeed
    }
    total_ram_bytes = [int64]$cs.TotalPhysicalMemory
    gpus = $gpus
    storage = [ordered]@{
        model = $storageModel
        media_type = $mediaType
        bus_type = $busType
        size_bytes = $sizeBytes
    }
    network = $netInfo
}

$result | ConvertTo-Json -Depth 6 -Compress
"#;

    let raw = run_powershell(ps_script)?;
    let v: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("Failed to parse hardware detection JSON: {e}"))?;

    let has_battery = v["has_battery"].as_bool().unwrap_or(false);
    let chassis_types: Vec<u32> = v["chassis_types"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_u64().map(|n| n as u32))
                .collect()
        })
        .unwrap_or_default();

    // Portable chassis types per SMBIOS specification
    const PORTABLE_CHASSIS: &[u32] = &[8, 9, 10, 11, 12, 14, 18, 21, 30, 31, 32];
    let chassis_is_portable = chassis_types.iter().any(|c| PORTABLE_CHASSIS.contains(c));
    let form_factor = if has_battery || chassis_is_portable {
        "Laptop"
    } else {
        "Desktop"
    }
    .to_string();

    let cpu = CpuInfo {
        name: v["cpu"]["name"]
            .as_str()
            .unwrap_or("Unknown CPU")
            .trim()
            .to_string(),
        physical_cores: v["cpu"]["physical_cores"].as_u64().unwrap_or(0) as u32,
        logical_threads: v["cpu"]["logical_threads"].as_u64().unwrap_or(0) as u32,
        max_clock_mhz: v["cpu"]["max_clock_mhz"].as_u64().unwrap_or(0) as u32,
    };

    let total_ram_bytes = v["total_ram_bytes"].as_f64().unwrap_or(0.0);
    let total_gb = (total_ram_bytes / (1024.0 * 1024.0 * 1024.0) * 10.0).round() / 10.0;
    let rounded_gb = total_gb.round() as u32;
    let ram = RamInfo {
        total_gb,
        rounded_gb,
        tier: infer_ram_tier(rounded_gb),
    };

    let mut gpus: Vec<GpuInfo> = v["gpus"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|g| {
                    let name = g["name"].as_str().unwrap_or("").trim().to_string();
                    if name.is_empty() || is_virtual_display_adapter(&name) {
                        return None;
                    }
                    let compat = g["compat"].as_str().unwrap_or("");
                    let pnp_id = g["pnp_id"].as_str().unwrap_or("").to_string();
                    let vendor = detect_gpu_vendor(&name, compat, &pnp_id);
                    let vram_bytes = g["vram_bytes"].as_u64().unwrap_or(0);
                    let vram_mb = vram_bytes / (1024 * 1024);
                    let vram_gb = ((vram_mb as f64) / 1024.0 * 10.0).round() / 10.0;
                    let is_discrete = infer_is_discrete(&name, &vendor, vram_mb);
                    let active = g["active"].as_bool().unwrap_or(true);
                    let driver_version = g["driver_version"].as_str().unwrap_or("").to_string();
                    Some(GpuInfo {
                        name,
                        vendor,
                        vram_mb,
                        vram_gb,
                        is_discrete,
                        active,
                        driver_version,
                        pnp_id,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    // Sort dedicated GPUs first, then active GPUs first for clarity
    gpus.sort_by(|a, b| {
        b.is_discrete
            .cmp(&a.is_discrete)
            .then_with(|| b.active.cmp(&a.active))
    });

    let raw_media = v["storage"]["media_type"].as_str().unwrap_or("Unknown");
    let raw_bus = v["storage"]["bus_type"].as_str().unwrap_or("Unknown");
    let media_type = match (raw_media.to_lowercase().as_str(), raw_bus.to_lowercase().as_str()) {
        ("ssd", "nvme") => "NVMe SSD",
        ("ssd", "sata") => "SATA SSD",
        ("ssd", _) => "SSD",
        ("hdd", _) => "HDD",
        (_, "nvme") => "NVMe SSD",
        _ => "Unknown",
    }
    .to_string();
    let size_bytes = v["storage"]["size_bytes"].as_f64().unwrap_or(0.0);
    let size_gb = (size_bytes / (1000.0 * 1000.0 * 1000.0) * 10.0).round() / 10.0;

    let storage = StorageInfo {
        system_drive: "C:\\".to_string(),
        model: v["storage"]["model"]
            .as_str()
            .unwrap_or("Unknown")
            .trim()
            .to_string(),
        media_type,
        bus_type: raw_bus.to_string(),
        size_gb,
    };

    let dns_servers: Vec<String> = v["network"]["dns_servers"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();

    let network = NetworkAdapterInfo {
        name: v["network"]["name"].as_str().unwrap_or("None").to_string(),
        description: v["network"]["description"]
            .as_str()
            .unwrap_or("")
            .to_string(),
        interface_guid: v["network"]["interface_guid"]
            .as_str()
            .unwrap_or("")
            .to_string(),
        interface_index: v["network"]["interface_index"].as_u64().unwrap_or(0) as u32,
        adapter_type: v["network"]["adapter_type"]
            .as_str()
            .unwrap_or("Other")
            .to_string(),
        link_speed: v["network"]["link_speed"]
            .as_str()
            .unwrap_or("N/A")
            .to_string(),
        dns_servers,
    };

    let last_boot_time = v["last_boot_time"].as_str().unwrap_or("").to_string();

    Ok(HardwareProfile {
        os: OsInfo {
            version: os_version,
            edition_name,
            display_version,
            build_number,
            ubr,
            last_boot_time,
        },
        form_factor,
        has_battery,
        chassis_types,
        cpu,
        ram,
        gpus,
        gpu_tgp_watts: None,
        storage,
        network,
        detected_at: chrono::Utc::now().to_rfc3339(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vendor_detection_does_not_mislabel_intel_as_amd() {
        assert_eq!(
            detect_gpu_vendor("Intel(R) UHD Graphics", "Intel Corporation", ""),
            "Intel"
        );
        assert_eq!(
            detect_gpu_vendor(
                "Intel(R) UHD Graphics",
                "Intel Corporation",
                r"PCI\VEN_8086&DEV_A78B&SUBSYS_3D0617AA"
            ),
            "Intel"
        );
        assert_eq!(
            detect_gpu_vendor(
                "NVIDIA GeForce RTX 4050 Laptop GPU",
                "NVIDIA",
                r"PCI\VEN_10DE&DEV_28E1&SUBSYS_3D0617AA"
            ),
            "NVIDIA"
        );
        assert_eq!(
            detect_gpu_vendor(
                "AMD Radeon RX 7600",
                "Advanced Micro Devices, Inc.",
                r"PCI\VEN_1002&DEV_7480"
            ),
            "AMD"
        );
        assert_eq!(
            detect_gpu_vendor("Generic Display", "Some Vendor", ""),
            "Unknown"
        );
    }

    #[test]
    fn live_hardware_detect_vendors_match_pci_ids() {
        let profile = detect_hardware().expect("hardware detection should succeed");
        assert!(!profile.gpus.is_empty(), "expected at least one GPU");
        for gpu in &profile.gpus {
            let pnp = gpu.pnp_id.to_lowercase();
            if pnp.contains("ven_8086") {
                assert_eq!(gpu.vendor, "Intel");
            } else if pnp.contains("ven_10de") {
                assert_eq!(gpu.vendor, "NVIDIA");
                assert!(gpu.is_discrete);
            } else if pnp.contains("ven_1002") {
                assert_eq!(gpu.vendor, "AMD");
            }
        }
    }
}
