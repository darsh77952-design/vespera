use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[cfg(target_os = "windows")]
use std::os::windows::fs::MetadataExt;

use serde::{Deserialize, Serialize};

use crate::elevation::check_elevation;
use crate::process::{run_hidden_timeout, run_powershell_timeout};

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

fn is_reparse_point_or_symlink(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(target_os = "windows")]
    {
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

fn dir_size_safe(path: &Path, depth: u8) -> (u64, bool) {
    if depth > 8 {
        return (0, true);
    }
    let Ok(meta) = fs::symlink_metadata(path) else {
        return (0, false);
    };
    if is_reparse_point_or_symlink(&meta) {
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

fn get_cache_paths_with(
    id: &str,
    temp: Option<&Path>,
    local_appdata: Option<&Path>,
    windows_dir: &Path,
) -> Vec<PathBuf> {
    match id {
        "user_temp" => temp.map(|p| vec![p.to_path_buf()]).unwrap_or_default(),
        "windows_temp" => vec![windows_dir.join("Temp")],
        "wu_download" => vec![windows_dir.join("SoftwareDistribution").join("Download")],
        "shader_cache" => {
            let mut paths = Vec::new();
            if let Some(base) = local_appdata {
                paths.push(base.join("D3DSCache"));
                paths.push(base.join("NVIDIA").join("DXCache"));
                paths.push(base.join("AMD").join("DxCache"));
            }
            paths
        }
        _ => vec![],
    }
}

fn get_cache_paths(id: &str) -> Vec<PathBuf> {
    let temp = std::env::var_os("TEMP").map(PathBuf::from);
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let win_dir = std::env::var_os("SystemRoot")
        .or_else(|| std::env::var_os("WINDIR"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    get_cache_paths_with(id, temp.as_deref(), local.as_deref(), &win_dir)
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

fn delete_dir_contents(dir: &Path) -> (u64, u64) {
    delete_dir_contents_depth(dir, 0)
}

fn delete_dir_contents_depth(dir: &Path, depth: u8) -> (u64, u64) {
    if depth > 8 {
        return (0, 0);
    }
    let mut freed = 0u64;
    let mut skipped = 0u64;
    let Ok(entries) = fs::read_dir(dir) else {
        return (0, 1);
    };
    for entry_res in entries {
        let Ok(entry) = entry_res else {
            skipped = skipped.saturating_add(1);
            continue;
        };
        let p = entry.path();
        let Ok(meta) = fs::symlink_metadata(&p) else {
            skipped = skipped.saturating_add(1);
            continue;
        };
        if is_reparse_point_or_symlink(&meta) {
            skipped = skipped.saturating_add(1);
            continue;
        }
        if meta.is_file() {
            let len = meta.len();
            if fs::remove_file(&p).is_ok() {
                freed = freed.saturating_add(len);
            } else {
                skipped = skipped.saturating_add(1);
            }
        } else if meta.is_dir() {
            let (sub_freed, sub_skipped) = delete_dir_contents_depth(&p, depth + 1);
            freed = freed.saturating_add(sub_freed);
            skipped = skipped.saturating_add(sub_skipped);
            if sub_skipped == 0 {
                let _ = fs::remove_dir(&p);
            }
        }
    }
    (freed, skipped)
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
            let mut skipped = 0u64;
            for p in get_cache_paths(&id) {
                let (f, s) = delete_dir_contents(&p);
                freed = freed.saturating_add(f);
                skipped = skipped.saturating_add(s);
            }
            reclaimed = reclaimed.saturating_add(freed);
            if skipped > 0 {
                entries.push(format!(
                    "[OK] Cleaned {} — freed {:.1} MB ({skipped} in-use/protected item(s) skipped safely)",
                    info.label,
                    freed as f64 / (1024.0 * 1024.0)
                ));
            } else {
                entries.push(format!(
                    "[OK] Cleaned {} — freed {:.1} MB",
                    info.label,
                    freed as f64 / (1024.0 * 1024.0)
                ));
            }
        }
    }

    CacheCleanReport {
        dry_run: requested_dry_run,
        reclaimed_mb: ((reclaimed as f64 / (1024.0 * 1024.0)) * 10.0).round() / 10.0,
        entries,
    }
}

pub fn run_health_tool(
    tool: &str,
    os_drive_is_ssd: bool,
    dry_run: bool,
) -> Result<HealthToolResult, String> {
    let preview_cmd = match tool {
        "dism_check" => "DISM.exe /Online /Cleanup-Image /CheckHealth",
        "dism_restore" => "DISM.exe /Online /Cleanup-Image /RestoreHealth",
        "sfc_scan" => "sfc.exe /scannow",
        "ssd_trim" => {
            if !os_drive_is_ssd {
                return Err("SSD ReTrim is blocked because the OS drive was not detected as an SSD/NVMe drive.".to_string());
            }
            "Optimize-Volume -DriveLetter $env:SystemDrive -ReTrim -Verbose"
        }
        other => return Err(format!("Unknown health tool: {other}")),
    };

    let elevated = check_elevation().is_elevated;
    if dry_run || !elevated {
        let suffix = if !elevated && !dry_run {
            " (Standard privilege — Administrator required for live execution.)"
        } else {
            ""
        };
        return Ok(HealthToolResult {
            tool: tool.to_string(),
            ok: true,
            output: format!("[DRY-RUN] Would run: {preview_cmd}{suffix}"),
        });
    }

    match tool {
        "dism_check" => match run_hidden_timeout(
            "DISM.exe",
            &["/Online", "/Cleanup-Image", "/CheckHealth"],
            Duration::from_secs(120),
        ) {
            Ok(out) => Ok(HealthToolResult { tool: tool.into(), ok: true, output: out }),
            Err(e) => Ok(HealthToolResult { tool: tool.into(), ok: false, output: e }),
        },
        "dism_restore" => match run_hidden_timeout(
            "DISM.exe",
            &["/Online", "/Cleanup-Image", "/RestoreHealth"],
            Duration::from_secs(900),
        ) {
            Ok(out) => Ok(HealthToolResult { tool: tool.into(), ok: true, output: out }),
            Err(e) => Ok(HealthToolResult { tool: tool.into(), ok: false, output: e }),
        },
        "sfc_scan" => match run_hidden_timeout("sfc.exe", &["/scannow"], Duration::from_secs(900)) {
            Ok(out) => Ok(HealthToolResult { tool: tool.into(), ok: true, output: out }),
            Err(e) => Ok(HealthToolResult { tool: tool.into(), ok: false, output: e }),
        },
        "ssd_trim" => match run_powershell_timeout(
            "$dl = if ($env:SystemDrive) { ($env:SystemDrive -replace ':', '').Trim() } else { 'C' }; if (-not $dl) { $dl = 'C' }; Optimize-Volume -DriveLetter $dl -ReTrim -Verbose *>&1 | Out-String",
            Duration::from_secs(180),
        ) {
            Ok(out) => Ok(HealthToolResult { tool: tool.into(), ok: true, output: out }),
            Err(e) => Ok(HealthToolResult { tool: tool.into(), ok: false, output: e }),
        },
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
        && id.len() <= 128
        && !id.starts_with('-')
        && !id.contains(' ')
        && id.chars().any(|c| c.is_ascii_alphanumeric())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
}

fn find_header_col(header: &str, aliases: &[&str]) -> Option<usize> {
    let header_lower = header.to_lowercase();
    for alias in aliases {
        let needle = alias.to_lowercase();
        let mut search_from = 0;
        while let Some(rel_idx) = header_lower[search_from..].find(&needle) {
            let byte_idx = search_from + rel_idx;
            let end_idx = byte_idx + needle.len();
            let left_ok = byte_idx == 0
                || header_lower[..byte_idx]
                    .chars()
                    .last()
                    .map(|c| c.is_whitespace())
                    .unwrap_or(true);
            let right_ok = end_idx == header_lower.len()
                || header_lower[end_idx..]
                    .chars()
                    .next()
                    .map(|c| c.is_whitespace())
                    .unwrap_or(true);
            if left_ok && right_ok {
                return Some(header[..byte_idx].chars().count());
            }
            search_from = byte_idx + header_lower[byte_idx..].chars().next().map_or(1, char::len_utf8);
        }
    }
    None
}

fn strip_spinner_prefix(line: &str) -> &str {
    line.rsplit('\r')
        .find(|seg| !seg.trim().is_empty())
        .unwrap_or(line)
}

fn looks_like_version(v: &str) -> bool {
    let t = v.trim();
    !t.is_empty() && t.chars().any(|c| c.is_ascii_digit())
}

/// Fallback token-based parser for localized/CJK winget tables where full-width characters
/// skew fixed-column character offsets. Anchors from the right (`[Source?] Available Version Id`).
fn parse_winget_row_fallback(line: &str) -> Option<WingetUpgradeRow> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.len() < 4 {
        return None;
    }
    let last_lower = tokens.last()?.to_lowercase();
    let end = if matches!(last_lower.as_str(), "winget" | "msstore") {
        tokens.len() - 1
    } else {
        tokens.len()
    };
    if end < 4 {
        return None;
    }
    let avail_raw = tokens[end - 1];
    let ver_raw = tokens[end - 2];
    let id_tok = tokens[end - 3];
    if !is_valid_package_id(id_tok) || !looks_like_version(avail_raw) {
        return None;
    }
    let name_end = end - 3;
    let name = tokens[..name_end].join(" ");
    if name.is_empty() {
        return None;
    }
    Some(WingetUpgradeRow {
        name,
        id: id_tok.to_string(),
        installed_version: sanitize_version_token(ver_raw),
        available_version: sanitize_version_token(avail_raw),
    })
}

/// Parses `winget upgrade` fixed-width table output cleanly using character column offsets
/// from the header row immediately above the `---` separator (handles Unicode names like `®`,
/// localized headers across major Windows languages, spinner `\r` prefixes, spilled IDs, and
/// stray DisplayVersion prefixes such as AnyDesk's `"ad 9.7.6"`).
fn parse_winget_table(output: &str) -> Vec<WingetUpgradeRow> {
    const ID_HEADERS: &[&str] = &["Id", "ID", "Identyfikator", "ИД"];
    const VER_HEADERS: &[&str] = &["Version", "Versión", "Versão", "Versione", "Wersja", "Versie", "Версия", "バージョン", "版本", "버전"];
    const AVAIL_HEADERS: &[&str] = &["Available", "Verfügbar", "Disponible", "Disponível", "Disponibile", "Dostępne", "Beschikbaar", "Доступно", "利用可能", "可用", "사용 가능"];
    const SRC_HEADERS: &[&str] = &["Source", "Quelle", "Origen", "Origem", "Origine", "Źródło", "Bron", "Источник", "ソース", "源", "원본"];

    let lines: Vec<&str> = output.lines().map(strip_spinner_prefix).collect();
    let Some(sep_idx) = lines.iter().position(|l| {
        let t = l.trim();
        t.len() > 20 && t.chars().all(|c| c == '-')
    }) else {
        return vec![];
    };
    if sep_idx == 0 {
        return vec![];
    }

    let header = lines[sep_idx - 1];
    let col_offsets = (
        find_header_col(header, ID_HEADERS),
        find_header_col(header, VER_HEADERS),
        find_header_col(header, AVAIL_HEADERS),
    );
    let src_col = find_header_col(header, SRC_HEADERS).unwrap_or(usize::MAX);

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

        if let (Some(id_col), Some(ver_col), Some(avail_col)) = col_offsets {
            let chars: Vec<char> = line.chars().collect();
            if chars.len() >= avail_col {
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

                if is_valid_package_id(&id) && looks_like_version(&available_version) {
                    rows.push(WingetUpgradeRow {
                        name,
                        id,
                        installed_version,
                        available_version,
                    });
                    continue;
                }
            }
        }

        // Fallback for localized headers not listed above or CJK full-width column skew
        if let Some(row) = parse_winget_row_fallback(line) {
            rows.push(row);
        }
    }
    rows
}

pub fn scan_winget_upgrades() -> Result<Vec<WingetUpgradeRow>, String> {
    let out = run_hidden_timeout(
        "winget.exe",
        &["upgrade", "--accept-source-agreements", "--disable-interactivity"],
        Duration::from_secs(60),
    )?;
    Ok(parse_winget_table(&out))
}

pub fn run_winget_upgrade(package_id: Option<String>, dry_run: bool) -> Result<String, String> {
    if let Some(ref id) = package_id {
        if !is_valid_package_id(id) {
            return Err(format!("Invalid winget package ID: '{id}'"));
        }
    }

    let elevated = check_elevation().is_elevated;
    if dry_run || !elevated {
        let cmd = match &package_id {
            Some(id) => format!("winget upgrade --id {id} --exact"),
            None => "winget upgrade --all".to_string(),
        };
        let suffix = if !elevated && !dry_run {
            " (Standard privilege — Administrator required for live execution.)"
        } else {
            ""
        };
        return Ok(format!("[DRY-RUN] Would run: {cmd}{suffix}"));
    }

    match package_id {
        Some(id) => run_hidden_timeout(
            "winget.exe",
            &[
                "upgrade",
                "--id",
                &id,
                "--exact",
                "--accept-source-agreements",
                "--accept-package-agreements",
                "--disable-interactivity",
            ],
            Duration::from_secs(300),
        ),
        None => run_hidden_timeout(
            "winget.exe",
            &[
                "upgrade",
                "--all",
                "--accept-source-agreements",
                "--accept-package-agreements",
                "--disable-interactivity",
            ],
            Duration::from_secs(300),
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

    #[test]
    fn winget_parser_handles_localized_german_japanese_and_malformed_output() {
        let german = "  - \r  \\ \rName                        ID                           Version   Verfügbar   Quelle\n-----------------------------------------------------------------------------------------------\n7-Zip 24.09                 7zip.7zip                    24.09     25.00       winget\n1 Aktualisierungen verfügbar.";
        let de_rows = parse_winget_table(german);
        assert_eq!(de_rows.len(), 1);
        assert_eq!(de_rows[0].id, "7zip.7zip");
        assert_eq!(de_rows[0].installed_version, "24.09");
        assert_eq!(de_rows[0].available_version, "25.00");

        let japanese = "名前                  ID                バージョン   利用可能   ソース\n------------------------------------------------------------------------\nメモ帳ツール          Example.NoteTool  1.0.0        1.2.0      winget\n1 件のアップグレードが利用可能です。";
        let ja_rows = parse_winget_table(japanese);
        assert_eq!(ja_rows.len(), 1);
        assert_eq!(ja_rows[0].id, "Example.NoteTool");
        assert_eq!(ja_rows[0].installed_version, "1.0.0");
        assert_eq!(ja_rows[0].available_version, "1.2.0");

        assert!(parse_winget_table("").is_empty());
        assert!(parse_winget_table("No installed package found matching input criteria.").is_empty());
        assert!(parse_winget_table("Name Id Version Available\n-----------------------------------\nBroken row without id").is_empty());
    }

    #[test]
    fn winget_rejects_flag_injection_package_id() {
        assert!(!is_valid_package_id("--force"));
        assert!(!is_valid_package_id("bad id"));
        assert!(run_winget_upgrade(Some("--silent".into()), true).is_err());
    }

    #[test]
    fn maintenance_enforces_dry_run_without_spawning() {
        let dism = run_health_tool("dism_check", true, true).expect("dism dry-run ok");
        assert!(dism.ok);
        assert!(dism.output.starts_with("[DRY-RUN]"));
        assert!(dism.output.contains("DISM.exe"));

        let sfc = run_health_tool("sfc_scan", true, true).expect("sfc dry-run ok");
        assert!(sfc.ok);
        assert!(sfc.output.starts_with("[DRY-RUN]"));

        let trim = run_health_tool("ssd_trim", true, true).expect("trim dry-run ok");
        assert!(trim.ok);
        assert!(trim.output.starts_with("[DRY-RUN]"));
        assert!(run_health_tool("ssd_trim", false, true).is_err());
        assert!(run_health_tool("unknown_tool", true, true).is_err());

        let single = run_winget_upgrade(Some("7zip.7zip".into()), true).expect("winget dry-run ok");
        assert!(single.starts_with("[DRY-RUN]"));
        assert!(single.contains("--id 7zip.7zip --exact"));

        let all = run_winget_upgrade(None, true).expect("winget --all dry-run ok");
        assert!(all.starts_with("[DRY-RUN]"));
        assert!(all.contains("--all"));
    }

    #[test]
    fn cache_paths_handle_special_characters_and_custom_system_root() {
        let temp = PathBuf::from(r"C:\Users\O'Brien $Test `Café`\AppData\Local\Temp");
        let local = PathBuf::from(r"C:\Users\O'Brien $Test `Café`\AppData\Local");
        let win = PathBuf::from(r"D:\Windows");

        assert_eq!(
            get_cache_paths_with("user_temp", Some(&temp), Some(&local), &win),
            vec![temp.clone()]
        );
        assert_eq!(
            get_cache_paths_with("windows_temp", Some(&temp), Some(&local), &win),
            vec![PathBuf::from(r"D:\Windows\Temp")]
        );
        assert_eq!(
            get_cache_paths_with("shader_cache", Some(&temp), Some(&local), &win).len(),
            3
        );
        assert_eq!(
            get_cache_paths_with("wu_download", Some(&temp), Some(&local), &win),
            vec![PathBuf::from(r"D:\Windows\SoftwareDistribution\Download")]
        );
    }

    #[test]
    fn dir_scan_and_delete_skip_missing_and_special_char_paths_safely() {
        let base = std::env::temp_dir().join(format!(
            "vespera_test_O'Brien_$100_Café_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let nested = base.join("sub dir");
        fs::create_dir_all(&nested).unwrap();
        fs::write(base.join("a.tmp"), vec![1u8; 1024]).unwrap();
        fs::write(nested.join("b.tmp"), vec![2u8; 2048]).unwrap();

        let (sz, ok) = dir_size_safe(&base, 0);
        assert!(ok);
        assert_eq!(sz, 3072);

        let (freed, skipped) = delete_dir_contents(&base);
        assert_eq!(freed, 3072);
        assert_eq!(skipped, 0);
        let _ = fs::remove_dir_all(&base);

        let missing = base.join("does_not_exist");
        let (msz, mok) = dir_size_safe(&missing, 0);
        assert_eq!((msz, mok), (0, false));
        let (mfreed, mskipped) = delete_dir_contents(&missing);
        assert_eq!((mfreed, mskipped), (0, 1));
    }
}
