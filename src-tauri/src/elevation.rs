use serde::{Deserialize, Serialize};

use crate::process::run_hidden;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElevationStatus {
    pub is_elevated: bool,
    pub is_debug_build: bool,
}

/// Detects whether the current process runs with High/System integrity (Administrator).
/// Uses `whoami /groups` with CREATE_NO_WINDOW so zero console windows flash.
pub fn check_elevation() -> ElevationStatus {
    let is_elevated = run_hidden("whoami.exe", &["/groups"])
        .map(|out| {
            // S-1-16-12288 = High Mandatory Level (Elevated Admin)
            // S-1-16-16384 = System Mandatory Level
            out.contains("S-1-16-12288") || out.contains("S-1-16-16384")
        })
        .unwrap_or(false);

    ElevationStatus {
        is_elevated,
        is_debug_build: cfg!(debug_assertions),
    }
}
