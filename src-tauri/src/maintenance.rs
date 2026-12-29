use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::elevation::check_elevation;
use crate::process::{run_hidden, run_powershell};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheTarget {
    pub id: String,
    pub label: String,
    pub description: String,
    pub path_hint: String,
    pub size_bytes: u64,
    pub size_mb: f64,
    pub requires_admin: bool,
    pub accessible: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheCleanReport {
    pub dry_run: bool,
    pub reclaimed_mb: f64,
    pub entries: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthToolResult {
    pub tool: String,
    pub ok: bool,
    pub output: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WingetUpgradeRow {
    pub name: String,
    pub id: String,
    pub installed_version: String,
    pub available_version: String,
}

fn dir_size_safe(path: &Path, depth: u8) -> (u64, bool) {
    if depth > 8 || !path.exists() {
        return (0, path.exists());
    }
    let Ok(meta) = fs::symlink_metadata(path) else {
        return (0, false);
    };
    if meta.file_type().is_symlink() {
        return (0, true);
    }
    if meta.is_file() {
        return (meta.len(), true);
    }
    let Ok(entries) = fs::read_dir(path) else {
        return (0, false);
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let (s, _) = dir_size_safe(&entry.path(), depth + 1);
        total = total.saturating_add(s);
    }
    (total, true)
}

fn get_cache_paths(id: &str) -> Vec<PathBuf> {
    match id {
        "user_temp" => std::env::var_os("TEMP")
            .map(|p| vec![PathBuf::from(p)])
            .unwrap_or_default(),
        "windows_temp" => vec![PathBuf::from(r"C:\Windows\Temp")],
        "wu_download" => vec![PathBuf::from(r"C:\Windows\SoftwareDistribution\Download")],
        "shader_cache" => {
            let mut paths = Vec::new();
            if let Some(local) = std::env::var_os("LOCALAPPDATA") {
                let base = PathBuf::from(local);
                paths.push(base.join("D3DSCache"));
                paths.push(base.join("NVIDIA").join("DXCache"));
                paths.push(base.join("AMD").join("DxCache"));
            }
            paths
        }
        _ => vec![],
    }
}

pub fn scan_caches() -> Vec<CacheTarget> {
    let specs = [
        (
            "user_temp",
            "User temporary files",
            "Leftover installer and app temp files in your user profile.",
            "%TEMP%",
            false,
        ),
        (
            "windows_temp",
            "Windows temporary files",
            "System-wide temporary files created by Windows services and installers.",
            r"C:\Windows\Temp",
            true,
        ),
        (
            "wu_download",
            "Windows Update download cache",
            "Already-installed update packages cached for delivery. Safe to clear when idle.",
            r"C:\Windows\SoftwareDistribution\Download",
            true,
        ),
        (
            "shader_cache",
            "DirectX & GPU shader caches",
            "Compiled shaders rebuilt automatically on next game launch. Useful after GPU driver updates.",
            "%LOCALAPPDATA%\\D3DSCache / DXCache",
            false,
        ),
    ];

    specs
        .into_iter()
        .map(|(id, label, desc, hint, requires_admin)| {
            let paths = get_cache_paths(id);
            let mut total = 0u64;
            let mut any_ok = false;
            for p in paths {
                let (sz, ok) = dir_size_safe(&p, 0);
                total = total.saturating_add(sz);
                if ok {
                    any_ok = true;
                }
            }
            CacheTarget {
                id: id.to_string(),
                label: label.to_string(),
                description: desc.to_string(),
                path_hint: hint.to_string(),
                size_bytes: total,
                size_mb: ((total as f64 / (1024.0 * 1024.0)) * 10.0).round() / 10.0,
                requires_admin,
                accessible: any_ok,
            }
        })
        .collect()
}

fn delete_dir_contents(dir: &Path) -> u64 {
    let mut freed = 0u64;
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if let Ok(meta) = fs::symlink_metadata(&p) {
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_file() {
                let len = meta.len();
                if fs::remove_file(&p).is_ok() {
                    freed = freed.saturating_add(len);
                }
            } else if meta.is_dir() {
                let (sz, _) = dir_size_safe(&p, 0);
                if fs::remove_dir_all(&p).is_ok() {
                    freed = freed.saturating_add(sz);
                }
            }
        }
    }
    freed
}

pub fn clean_caches(target_ids: Vec<String>, requested_dry_run: bool) -> CacheCleanReport {
    let elevated = check_elevation().is_elevated;
    let targets = scan_caches();
    let mut entries = Vec::new();
    let mut reclaimed = 0u64;

    for id in target_ids {
        let Some(info) = targets.iter().find(|t| t.id == id) else {
            continue;
        };
        let force_dry = requested_dry_run || (info.requires_admin && !elevated);
        if force_dry {
            entries.push(format!(
                "[DRY-RUN] Would clean {} ({:.1} MB){}",
                info.label,
                info.size_mb,
                if info.requires_admin && !elevated {
                    " — requires Administrator"
                } else {
                    ""
                }
            ));
            reclaimed = reclaimed.saturating_add(info.size_bytes);
        } else {
            let mut freed = 0u64;
            for p in get_cache_paths(&id) {
                freed = freed.saturating_add(delete_dir_contents(&p));
            }
            reclaimed = reclaimed.saturating_add(freed);
            entries.push(format!(
                "[OK] Cleaned {} — freed {:.1} MB (in-use files skipped safely)",
                info.label,
                freed as f64 / (1024.0 * 1024.0)
            ));
        }
    }

    CacheCleanReport {
        dry_run: requested_dry_run,
        reclaimed_mb: ((reclaimed as f64 / (1024.0 * 1024.0)) * 10.0).round() / 10.0,
        entries,
    }
}

pub fn run_health_tool(tool: &str, os_drive_is_ssd: bool) -> Result<HealthToolResult, String> {
    let elevated = check_elevation().is_elevated;
    if !elevated {
        return Ok(HealthToolResult {
            tool: tool.to_string(),
            ok: false,
            output: "Administrator privileges are required to run Windows system repair and drive trim tools. Re-launch the release build as Administrator.".to_string(),
        });
    }

    match tool {
        "dism_check" => match run_hidden("DISM.exe", &["/Online", "/Cleanup-Image", "/CheckHealth"]) {
            Ok(out) => Ok(HealthToolResult { tool: tool.into(), ok: true, output: out }),
            Err(e) => Ok(HealthToolResult { tool: tool.into(), ok: false, output: e }),
        },
        "dism_restore" => match run_hidden("DISM.exe", &["/Online", "/Cleanup-Image", "/RestoreHealth"]) {
            Ok(out) => Ok(HealthToolResult { tool: tool.into(), ok: true, output: out }),
            Err(e) => Ok(HealthToolResult { tool: tool.into(), ok: false, output: e }),
        },
        "sfc_scan" => match run_hidden("sfc.exe", &["/scannow"]) {
            Ok(out) => Ok(HealthToolResult { tool: tool.into(), ok: true, output: out }),
            Err(e) => Ok(HealthToolResult { tool: tool.into(), ok: false, output: e }),
        },
        "ssd_trim" => {
            if !os_drive_is_ssd {
                return Err("SSD ReTrim is blocked because C:\\ was not detected as an SSD/NVMe drive.".to_string());
            }
            match run_powershell("Optimize-Volume -DriveLetter C -ReTrim -Verbose *>&1 | Out-String") {
                Ok(out) => Ok(HealthToolResult { tool: tool.into(), ok: true, output: out }),
                Err(e) => Ok(HealthToolResult { tool: tool.into(), ok: false, output: e }),
            }
        }
        other => Err(format!("Unknown health tool: {other}")),
    }
}

fn sanitize_version_token(raw: &str) -> String {
    let trimmed = raw.trim();
    // Strip stray non-version alphabetic prefixes (e.g. AnyDesk's "ad 9.7.6" DisplayVersion)
    if let Some(idx) = trimmed.find(|c: char| c.is_ascii_digit()) {
        let prefix = trimmed[..idx].trim();
        if !prefix.is_empty() && prefix.chars().all(|c| c.is_ascii_alphabetic() || c == '-') {
            return trimmed[idx..].trim().to_string();
        }
    }
    trimmed.to_string()
}

fn is_valid_package_id(id: &str) -> bool {
    !id.is_empty()
        && !id.contains(' ')
        && id.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
}

/// Parses `winget upgrade` fixed-width table output cleanly using character column offsets
/// from the header row immediately above the `---` separator (handles Unicode names like `®`,
/// spilled IDs, and stray DisplayVersion prefixes such as AnyDesk's `"ad 9.7.6"`).
fn parse_winget_table(output: &str) -> Vec<WingetUpgradeRow> {
    let lines: Vec<&str> = output.lines().collect();
    let Some(sep_idx) = lines.iter().position(|l| {
        let t = l.trim();
        t.len() > 20 && t.chars().all(|c| c == '-')
    }) else {
        return vec![];
    };
    if sep_idx == 0 {
        return vec![];
    }

    // Find the clean column header right above the dashed separator line
    let header_raw = lines[sep_idx - 1];
    // Skip any leading spinner junk before "Name"
    let header = header_raw
        .find("Name")
        .map(|i| &header_raw[i..])
        .unwrap_or(header_raw);

    let char_col = |needle: &str| -> Option<usize> {
        let byte_idx = header.find(needle)?;
        Some(header[..byte_idx].chars().count())
    };

    let (Some(id_col), Some(ver_col), Some(avail_col)) =
        (char_col("Id"), char_col("Version"), char_col("Available"))
    else {
        return vec![];
    };
    let src_col = char_col("Source").unwrap_or(usize::MAX);

    let mut rows = Vec::new();
    for line in &lines[sep_idx + 1..] {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.contains("upgrades available")
            || trimmed.contains("upgrade available")
            || trimmed.contains("package(s) have version numbers")
        {
            continue;
        }
        let chars: Vec<char> = line.chars().collect();
        if chars.len() < avail_col {
            continue;
        }

        // Guard against long IDs spilling across the Version column boundary
        let mut actual_ver_col = ver_col.min(chars.len());
        if actual_ver_col > id_col
            && actual_ver_col < chars.len()
            && !chars[actual_ver_col - 1].is_whitespace()
            && !chars[actual_ver_col].is_whitespace()
        {
            while actual_ver_col < chars.len() && !chars[actual_ver_col].is_whitespace() {
                actual_ver_col += 1;
            }
            while actual_ver_col < chars.len() && chars[actual_ver_col].is_whitespace() {
                actual_ver_col += 1;
            }
        }

        let slice = |start: usize, end: usize| -> String {
            let s = start.min(chars.len());
            let e = end.min(chars.len());
            if s >= e {
                return String::new();
            }
            chars[s..e].iter().collect::<String>().trim().to_string()
        };

        let name = slice(0, id_col);
        let id = slice(id_col, actual_ver_col);
        let installed_raw = slice(actual_ver_col, avail_col);
        let available_raw = slice(avail_col, src_col);

        let installed_version = sanitize_version_token(&installed_raw);
        let available_version = sanitize_version_token(&available_raw);

        if is_valid_package_id(&id) && !available_version.is_empty() {
            rows.push(WingetUpgradeRow {
                name,
                id,
                installed_version,
                available_version,
            });
        }
    }
    rows
}

pub fn scan_winget_upgrades() -> Result<Vec<WingetUpgradeRow>, String> {
    let out = run_hidden(
        "winget.exe",
        &["upgrade", "--accept-source-agreements", "--disable-interactivity"],
    )?;
    Ok(parse_winget_table(&out))
}

pub fn run_winget_upgrade(package_id: Option<String>) -> Result<String, String> {
    match package_id {
        Some(id) => run_hidden(
            "winget.exe",
            &[
                "upgrade",
                "--id",
                &id,
                "--exact",
                "--accept-source-agreements",
                "--accept-package-agreements",
            ],
        ),
        None => run_hidden(
            "winget.exe",
            &[
                "upgrade",
                "--all",
                "--accept-source-agreements",
                "--accept-package-agreements",
            ],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winget_parser_handles_anydesk_prefix_spilled_id_and_unicode_name() {
        let sample = "\
Failed in attempting to update the source: winget
Name                            Id                              Version       Available     Source
--------------------------------------------------------------------------------------------------
AnyDesk                         AnyDesk.AnyDesk                 ad 9.7.6      9.8.4         winget
HWiNFO® 64                      REALiX.HWiNFO                   8.54          8.60          winget
Microsoft Edge WebView2 Runtime Microsoft.EdgeWebView2Runtime   149.0.4022.52 158.0.4370.33 winget
LongApp                         Vendor.VeryLongPackageIdentifier.App 1.2.0    2.0.0         winget
3 upgrades available.";

        let rows = parse_winget_table(sample);
        assert_eq!(rows.len(), 4);

        assert_eq!(rows[0].name, "AnyDesk");
        assert_eq!(rows[0].id, "AnyDesk.AnyDesk");
        assert_eq!(rows[0].installed_version, "9.7.6");
        assert_eq!(rows[0].available_version, "9.8.4");

        assert_eq!(rows[1].name, "HWiNFO® 64");
        assert_eq!(rows[1].id, "REALiX.HWiNFO");
        assert_eq!(rows[1].installed_version, "8.54");
        assert_eq!(rows[1].available_version, "8.60");

        assert_eq!(rows[2].id, "Microsoft.EdgeWebView2Runtime");
        assert_eq!(rows[2].installed_version, "149.0.4022.52");
        assert_eq!(rows[2].available_version, "158.0.4370.33");

        assert_eq!(rows[3].id, "Vendor.VeryLongPackageIdentifier.App");
        assert_eq!(rows[3].installed_version, "1.2.0");
        assert_eq!(rows[3].available_version, "2.0.0");
    }
}
