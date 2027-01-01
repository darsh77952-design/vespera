# Vespera

[![CI](https://github.com/darsh77952-design/vespera/actions/workflows/ci.yml/badge.svg)](https://github.com/darsh77952-design/vespera/actions/workflows/ci.yml)
[![Latest Release](https://img.shields.io/github/v/release/darsh77952-design/vespera?color=7FA68F)](https://github.com/darsh77952-design/vespera/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-4f5d60)](LICENSE)

A native, portable Windows 10/11 system utility built with **Tauri v2**, **Rust**, **React**, and **TypeScript**. Inspired by WinUtil and styled after native Windows 11 system utilities with automatic hardware detection, transparent Dry-Run inspection, and dual-layer rollback safety.

Vespera contains **no snake-oil tweaks**, **no unofficial driver mirrors**, and **never disables** Windows Defender, Security Center, Windows Update servicing, Windows Audio, or core networking.

## Download (Windows 10 / 11)

**Option 1 — WinGet (recommended):**

```powershell
winget install darsh77952-design.Vespera
```

**Option 2 — Portable `.exe` (no installer):**

[![Download vespera.exe (Latest)](https://img.shields.io/badge/Download-vespera.exe_%28Latest%29-7FA68F?style=for-the-badge)](https://github.com/darsh77952-design/vespera/releases/latest/download/vespera.exe)

**[Download vespera.exe (Latest Portable Release)](https://github.com/darsh77952-design/vespera/releases/latest/download/vespera.exe)**

1. Click the download button above to save `vespera.exe` (~10 MB, portable, no installer).
2. Double-click `vespera.exe` and approve the Windows Administrator prompt.
3. If Windows SmartScreen says *"Windows protected your PC"*, click **More info → Run anyway** (normal for unsigned open-source apps — verify build provenance or SHA-256 below).

[All Releases & Changelog](https://github.com/darsh77952-design/vespera/releases/latest) · [Verify Download](#verification--security) · [SECURITY.md](SECURITY.md)

## Why Vespera?

* **No-regression diffs:** Reads live values first and skips tweaks that are already tuned or stricter (e.g., never reverts a `Disabled` service to `Manual`, never raises `MenuShowDelay` / `SystemResponsiveness`, never shrinks `SvcHostSplitThresholdInKB` below detected RAM, and clears only bit `4` on `StickyKeys\Flags`).
* **Dual rollback safety net:** Writes atomic pre-change JSON snapshots **before** the first mutation (refusing uncaptured actions) and creates a System Restore point whose exact sequence number is removed via Win32 `SRRemoveRestorePoint` after post-reboot confirmation.
* **Hard safety guardrails:** Blocklists Windows Defender, Security Center, Windows Update servicing, Windows Audio, and core networking in both apply and revert paths.
* **Zero `wmic`:** Uses native Win32/registry APIs (`winreg`), async UDP DNS sockets, and hidden PowerShell (`CREATE_NO_WINDOW`) with command timeouts and process-tree cleanup.
* **CI-attested portable binary:** Single ~10 MB executable with static VC++ runtime linking, built on GitHub Actions `windows-latest` with `actions/attest-build-provenance` and `SHA256SUMS.txt`.

## Screenshots

*Captured in un-elevated Dry-Run preview mode using sample hardware data.*

| Setup (`Hardware profile`) | Review & presets (`Details` expanded) |
| --- | --- |
| ![Vespera Setup — Hardware profile](docs/screenshots/setup.png) | ![Vespera Review & presets](docs/screenshots/review.png) |

![Vespera Safety — Rollback & snapshots](docs/screenshots/safety.png)

## Features

* **Hardware-Aware 4-Step Setup Wizard (`Setup`):**
  * Auto-detects OS build (Windows 10/11), form factor (Laptop/Desktop via battery and SMBIOS chassis), CPU, RAM tier, `C:\` SSD/HDD media, active network adapter, and both active and Eco-mode/inactive GPUs (with accurate PCI vendor ID detection).
  * Plain-English questionnaire tracks features you rely on (actively gating Printer, Xbox / Game Pass, Bluetooth, Phone Link, and laptop battery life priority across 7 tweaks; Microsoft Store, OneDrive, and Hyper-V / WSL2 / Virtualization are saved in profiles and left untouched by the current catalog).
  * **43 reversible tweaks** across Privacy & Telemetry, Services & Background, UI & Responsiveness, Gaming & Graphics, Memory & Storage (including dynamic `SvcHostSplitThresholdInKB` computed from actual RAM), and Power & Latency.
  * **No-regression diff engine:** Skips `Manual` service tweaks if already `Disabled`, skips numeric lower-is-better tweaks (`MenuShowDelay`, `SystemResponsiveness`) when already faster, skips `SvcHostSplitThresholdInKB` when already `>= RAM_KB`, and clears only bit `4` (`SKF_HOTKEYACTIVE`) on `StickyKeys\Flags` without overwriting custom flags.
  * **Export Dry-Run Plan:** Save the planned changes as `.txt` or `.json` from Review before applying.
* **Direct `Tweaks` Catalog View:** Searchable, category- and risk-filtered tweak list synced directly with Step 3.
* **Dual Rollback Safety Net (`Safety`):**
  * Pre-change **JSON snapshots** in `%APPDATA%\Vespera\snapshots\` capturing exact registry existence/types/values, service startup types, DNS servers, NIC advanced properties, and `powercfg` settings for 1-click revert.
  * **Windows System Restore** creation (bypasses the 24-hour cooldown temporarily inside `try / finally`) with post-reboot verification that deletes **only** Vespera's recorded restore point via Win32 `SRRemoveRestorePoint`.
  * **Sanitized Diagnostic Copy:** Copies a support summary from Safety or About that redacts usernames, computer name, and user paths, and omits NIC GUIDs and serials.
* **Network & DNS (`Network`):** Async UDP DNS latency benchmark (Cloudflare, Google, Quad9, AdGuard, OpenDNS, and current ISP DNS), multi-adapter selector, snapshot-backed DNS apply / DHCP reset, safe allowlisted NIC advanced properties, and Dry-Run-aware DNS flush.
* **Hybrid Driver Checker (`Drivers`):** Curated core driver inventory (including Eco-mode dGPUs), automatic read-only Windows Update Agent COM outdated check with device cross-matching, safe restore-point-backed in-app installs via Windows Update (post-reboot rollback uses System Restore / `rstrui.exe` rather than JSON revert), and official vendor download portals (`NVIDIA`, `Intel`, `AMD`, and inferred OEM support).
* **Cleanup & Maintenance (`Cleanup`):** Reclaimable cache scanner (`%TEMP%`, `C:\Windows\Temp`, Windows Update download cache, DirectX/GPU shader caches), `winget upgrade` scanner/runner, `DISM` CheckHealth/RestoreHealth, `sfc /scannow`, and SSD-only `ReTrim`.
* **Portable Profiles (`Settings`):** Schema-v1 `.json` export/import that strips machine-specific hardware IDs and NIC GUIDs and re-evaluates imported tweaks against the destination PC.
* **Click-Only Update Check (`About`):** Manual button that checks GitHub Releases over native WinHTTP with zero background network calls.

## Verification & Security

All snapshots, verification state, and logs are stored locally under `%APPDATA%\Vespera\`.

* **WebView2 Requirement:** Requires the Microsoft Edge **WebView2 Runtime** (built into Windows 11 and modern Windows 10 installations).
* **SmartScreen Note:** Because `vespera.exe` is unsigned and requests administrator elevation (`requireAdministrator`), Microsoft Defender SmartScreen may display *"Windows protected your PC"* on first launch. Verify the attestation or checksum below, then choose **More info → Run anyway**.
* **Verify Build Provenance Attestation (GitHub CLI, recommended):**

```powershell
gh attestation verify .\vespera.exe -R darsh77952-design/vespera
```

* **Verify SHA-256 Checksum (PowerShell):**

```powershell
Get-FileHash .\vespera.exe -Algorithm SHA256
```

Compare the output against the SHA-256 hash listed in the corresponding GitHub Release notes or the attached `SHA256SUMS.txt`. See [SECURITY.md](SECURITY.md) for Vespera's safety and threat model.

## Build from Source

Prerequisites: [Node.js](https://nodejs.org/), [Rust](https://rustup.rs/) (`x86_64-pc-windows-msvc`), and MSVC Build Tools.

```powershell
# Install frontend dependencies
npm install

# Run in local un-elevated dev mode (Dry-Run locked on for safety)
npm run tauri dev

# Run TypeScript/Vite build and Rust tests
npm run build
cd src-tauri
cargo test --lib
cd ..

# Build standalone portable release executable (embeds requireAdministrator + static VC runtime)
npm run tauri build -- --no-bundle
```

The compiled executable is written to `src-tauri\target\release\vespera.exe`.

## License

Released under the [MIT License](LICENSE).
