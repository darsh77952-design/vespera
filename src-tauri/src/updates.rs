use serde::{Deserialize, Serialize};

const GITHUB_API_HOST: &str = "api.github.com";
const GITHUB_RELEASES_PATH: &str = "/repos/darsh77952-design/vespera/releases/latest";
const DEFAULT_RELEASE_URL: &str =
    "https://github.com/darsh77952-design/vespera/releases/latest";
const MAX_RESPONSE_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
    pub published_at: Option<String>,
}

/// Parses a strict `X.Y.Z` or `vX.Y.Z` SemVer string.
/// Pre-release and malformed tags return `None`.
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);

    let mut parts = stripped.split('.');
    let major = parse_numeric_component(parts.next()?)?;
    let minor = parse_numeric_component(parts.next()?)?;
    let patch = parse_numeric_component(parts.next()?)?;
    if parts.next().is_some() {
        return None;
    }

    Some((major, minor, patch))
}

fn parse_numeric_component(part: &str) -> Option<u64> {
    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    part.parse::<u64>().ok()
}

/// Returns `true` only when both versions are valid strict `X.Y.Z` SemVer
/// strings and `latest` is strictly greater than `current`.
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

/// Allows only HTTPS URLs hosted on `github.com` under
/// `/darsh77952-design/vespera/releases/`. Anything else falls back to the
/// repository's canonical `/releases/latest` URL.
pub fn sanitize_release_url(candidate: Option<&str>) -> String {
    let Some(raw) = candidate.map(str::trim).filter(|s| !s.is_empty()) else {
        return DEFAULT_RELEASE_URL.to_string();
    };

    if raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return DEFAULT_RELEASE_URL.to_string();
    }

    let Some(rest) = raw
        .strip_prefix("https://")
        .or_else(|| raw.strip_prefix("HTTPS://"))
    else {
        return DEFAULT_RELEASE_URL.to_string();
    };

    let Some(slash_idx) = rest.find('/') else {
        return DEFAULT_RELEASE_URL.to_string();
    };
    let host = &rest[..slash_idx];
    let path = &rest[slash_idx..];

    if !host.eq_ignore_ascii_case("github.com") {
        return DEFAULT_RELEASE_URL.to_string();
    }

    if !path.starts_with("/darsh77952-design/vespera/releases/") || path.contains("..") {
        return DEFAULT_RELEASE_URL.to_string();
    }

    raw.to_string()
}

#[cfg(target_os = "windows")]
mod winhttp {
    use std::ffi::c_void;
    use std::ptr;

    use super::{GITHUB_API_HOST, GITHUB_RELEASES_PATH, MAX_RESPONSE_BYTES};

    type HInternet = *mut c_void;

    const WINHTTP_ACCESS_TYPE_DEFAULT_PROXY: u32 = 0;
    const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
    const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
    const WINHTTP_ADDREQ_FLAG_ADD: u32 = 0x2000_0000;
    const WINHTTP_ADDREQ_FLAG_REPLACE: u32 = 0x8000_0000;
    const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
    const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;
    const INTERNET_DEFAULT_HTTPS_PORT: u16 = 443;

    #[link(name = "winhttp")]
    extern "system" {
        fn WinHttpOpen(
            pwsz_agent_w: *const u16,
            dw_access_type: u32,
            pwsz_proxy_w: *const u16,
            pwsz_proxy_bypass_w: *const u16,
            dw_flags: u32,
        ) -> HInternet;
        fn WinHttpSetTimeouts(
            h_internet: HInternet,
            n_resolve_timeout: i32,
            n_connect_timeout: i32,
            n_send_timeout: i32,
            n_receive_timeout: i32,
        ) -> i32;
        fn WinHttpConnect(
            h_session: HInternet,
            pswz_server_name: *const u16,
            n_server_port: u16,
            dw_reserved: u32,
        ) -> HInternet;
        fn WinHttpOpenRequest(
            h_connect: HInternet,
            pwsz_verb: *const u16,
            pwsz_object_name: *const u16,
            pwsz_version: *const u16,
            pwsz_referrer: *const u16,
            ppwsz_accept_types: *const *const u16,
            dw_flags: u32,
        ) -> HInternet;
        fn WinHttpAddRequestHeaders(
            h_request: HInternet,
            lpsz_headers: *const u16,
            dw_headers_length: u32,
            dw_modifiers: u32,
        ) -> i32;
        fn WinHttpSendRequest(
            h_request: HInternet,
            lpsz_headers: *const u16,
            dw_headers_length: u32,
            lp_optional: *const c_void,
            dw_optional_length: u32,
            dw_total_length: u32,
            dw_context: usize,
        ) -> i32;
        fn WinHttpReceiveResponse(h_request: HInternet, lp_reserved: *mut c_void) -> i32;
        fn WinHttpQueryHeaders(
            h_request: HInternet,
            dw_info_level: u32,
            pwsz_name: *const u16,
            lp_buffer: *mut c_void,
            lpdw_buffer_length: *mut u32,
            lpdw_index: *mut u32,
        ) -> i32;
        fn WinHttpReadData(
            h_request: HInternet,
            lp_buffer: *mut c_void,
            dw_number_of_bytes_to_read: u32,
            lpdw_number_of_bytes_read: *mut u32,
        ) -> i32;
        fn WinHttpCloseHandle(h_internet: HInternet) -> i32;
    }

    struct WinHttpHandle(HInternet);

    impl WinHttpHandle {
        fn new(raw: HInternet) -> Option<Self> {
            if raw.is_null() {
                None
            } else {
                Some(Self(raw))
            }
        }

        fn as_raw(&self) -> HInternet {
            self.0
        }
    }

    impl Drop for WinHttpHandle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn fetch_latest_release_json(user_agent: &str) -> Result<String, String> {
        let ua_w = to_wide(user_agent);
        let host_w = to_wide(GITHUB_API_HOST);
        let method_w = to_wide("GET");
        let path_w = to_wide(GITHUB_RELEASES_PATH);
        let headers_w = to_wide(
            "Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n",
        );

        unsafe {
            let session = WinHttpHandle::new(WinHttpOpen(
                ua_w.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                ptr::null(),
                ptr::null(),
                0,
            ))
            .or_else(|| {
                WinHttpHandle::new(WinHttpOpen(
                    ua_w.as_ptr(),
                    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                    ptr::null(),
                    ptr::null(),
                    0,
                ))
            })
            .ok_or_else(|| "Unable to initialize WinHTTP session.".to_string())?;

            // 5s resolve/connect/send, 10s receive
            let _ = WinHttpSetTimeouts(session.as_raw(), 5_000, 5_000, 5_000, 10_000);

            let connect = WinHttpHandle::new(WinHttpConnect(
                session.as_raw(),
                host_w.as_ptr(),
                INTERNET_DEFAULT_HTTPS_PORT,
                0,
            ))
            .ok_or_else(|| "Could not connect to GitHub API.".to_string())?;

            let request = WinHttpHandle::new(WinHttpOpenRequest(
                connect.as_raw(),
                method_w.as_ptr(),
                path_w.as_ptr(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                WINHTTP_FLAG_SECURE,
            ))
            .ok_or_else(|| "Failed to create HTTPS request.".to_string())?;

            let headers_len = (headers_w.len().saturating_sub(1)) as u32;
            let added = WinHttpAddRequestHeaders(
                request.as_raw(),
                headers_w.as_ptr(),
                headers_len,
                WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
            );
            if added == 0 {
                return Err("Failed to set GitHub API request headers.".to_string());
            }

            let sent = WinHttpSendRequest(
                request.as_raw(),
                ptr::null(),
                0,
                ptr::null(),
                0,
                0,
                0,
            );
            if sent == 0 {
                return Err(
                    "Unable to reach GitHub releases. Check your internet connection and try again."
                        .to_string(),
                );
            }

            let received = WinHttpReceiveResponse(request.as_raw(), ptr::null_mut());
            if received == 0 {
                return Err(
                    "Timed out waiting for a response from GitHub releases.".to_string(),
                );
            }

            let mut status_code: u32 = 0;
            let mut status_size: u32 = std::mem::size_of::<u32>() as u32;
            let mut index: u32 = 0;
            let queried = WinHttpQueryHeaders(
                request.as_raw(),
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                ptr::null(),
                (&mut status_code as *mut u32).cast::<c_void>(),
                &mut status_size,
                &mut index,
            );
            if queried == 0 {
                return Err("Failed to read HTTP status from GitHub.".to_string());
            }

            if status_code == 403 || status_code == 429 {
                return Err(
                    "GitHub API rate limit reached (HTTP 403/429). Try again in a few minutes."
                        .to_string(),
                );
            }
            if status_code != 200 {
                return Err(format!(
                    "GitHub releases returned HTTP {status_code}."
                ));
            }

            let mut body = Vec::new();
            let mut chunk = [0u8; 8192];
            loop {
                let mut bytes_read: u32 = 0;
                let ok = WinHttpReadData(
                    request.as_raw(),
                    chunk.as_mut_ptr().cast::<c_void>(),
                    chunk.len() as u32,
                    &mut bytes_read,
                );
                if ok == 0 {
                    return Err("Failed reading update response from GitHub.".to_string());
                }
                if bytes_read == 0 {
                    break;
                }
                let n = bytes_read as usize;
                if body.len().saturating_add(n) > MAX_RESPONSE_BYTES {
                    return Err("Update response exceeded the 256 KB safety limit.".to_string());
                }
                body.extend_from_slice(&chunk[..n]);
            }

            String::from_utf8(body)
                .map_err(|_| "GitHub release response was not valid UTF-8.".to_string())
        }
    }
}

pub fn check_for_updates() -> Result<UpdateCheckResult, String> {
    let current_version = env!("CARGO_PKG_VERSION").to_string();
    let user_agent = format!("Vespera/{current_version}");

    #[cfg(target_os = "windows")]
    let raw_json = winhttp::fetch_latest_release_json(&user_agent)?;

    #[cfg(not(target_os = "windows"))]
    let raw_json: String = {
        let _ = user_agent;
        return Err("Update checks are only supported on Windows.".to_string());
    };

    parse_release_response(&current_version, &raw_json)
}

fn parse_release_response(current_version: &str, raw_json: &str) -> Result<UpdateCheckResult, String> {
    let value: serde_json::Value = serde_json::from_str(raw_json)
        .map_err(|e| format!("Failed to parse GitHub release metadata: {e}"))?;

    let latest_raw = value
        .get("tag_name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "GitHub release response did not include a tag_name.".to_string())?;

    let latest_version = latest_raw
        .strip_prefix('v')
        .or_else(|| latest_raw.strip_prefix('V'))
        .unwrap_or(latest_raw)
        .to_string();

    let html_url = value.get("html_url").and_then(|v| v.as_str());
    let release_url = sanitize_release_url(html_url);
    let published_at = value
        .get("published_at")
        .and_then(|v| v.as_str())
        .map(str::to_string);

    let update_available = is_newer_version(current_version, latest_raw);

    Ok(UpdateCheckResult {
        current_version: current_version.to_string(),
        latest_version,
        update_available,
        release_url,
        published_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_semver_handles_valid_and_invalid_tags() {
        assert_eq!(parse_semver("0.1.2"), Some((0, 1, 2)));
        assert_eq!(parse_semver("v0.1.3"), Some((0, 1, 3)));
        assert_eq!(parse_semver(" V1.12.4 "), Some((1, 12, 4)));
        assert_eq!(parse_semver("0.1.3-alpha.1"), None);
        assert_eq!(parse_semver("0.1.3+build.5"), None);
        assert_eq!(parse_semver("0.1"), None);
        assert_eq!(parse_semver("0.1.2.3"), None);
        assert_eq!(parse_semver("not-a-version"), None);
        assert_eq!(parse_semver(""), None);
    }

    #[test]
    fn is_newer_version_compares_correctly() {
        assert!(is_newer_version("0.1.2", "v0.1.3"));
        assert!(is_newer_version("v0.1.2", "0.2.0"));
        assert!(is_newer_version("0.1.2", "1.0.0"));
        assert!(!is_newer_version("0.1.2", "v0.1.2"));
        assert!(!is_newer_version("0.1.2", "0.1.2"));
        assert!(!is_newer_version("0.1.3", "v0.1.2"));
        assert!(!is_newer_version("0.1.2", "v0.2.0-rc.1"));
        assert!(!is_newer_version("0.1.2", "invalid"));
    }

    #[test]
    fn sanitize_release_url_enforces_official_repo_https() {
        let valid = "https://github.com/darsh77952-design/vespera/releases/tag/v0.1.3";
        assert_eq!(sanitize_release_url(Some(valid)), valid);

        assert_eq!(
            sanitize_release_url(Some(
                "http://github.com/darsh77952-design/vespera/releases/tag/v0.1.3"
            )),
            DEFAULT_RELEASE_URL
        );
        assert_eq!(
            sanitize_release_url(Some(
                "https://evil.example/darsh77952-design/vespera/releases/tag/v0.1.3"
            )),
            DEFAULT_RELEASE_URL
        );
        assert_eq!(
            sanitize_release_url(Some(
                "https://github.com.evil.example/darsh77952-design/vespera/releases/tag/v0.1.3"
            )),
            DEFAULT_RELEASE_URL
        );
        assert_eq!(
            sanitize_release_url(Some(
                "https://github.com/other-user/vespera/releases/tag/v0.1.3"
            )),
            DEFAULT_RELEASE_URL
        );
        assert_eq!(
            sanitize_release_url(Some(
                "https://github.com/darsh77952-design/vespera/releases/../evil"
            )),
            DEFAULT_RELEASE_URL
        );
        assert_eq!(sanitize_release_url(None), DEFAULT_RELEASE_URL);
    }
}
