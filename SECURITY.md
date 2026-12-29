# Security & Trust Model

Vespera modifies Windows settings only when you explicitly run it as Administrator and confirm your selection. This document outlines what Vespera refuses to touch, how releases are built and attested, and how to verify a download before running it.

## Safety Model

* **Hardcoded Guardrails:** Vespera enforces blocklists in Rust (`src-tauri/src/catalog.rs`) that reject actions targeting Windows Defender (`WinDefend`, `WdNisSvc`, `Sense`, `WdFilter`, `WdBoot`, `WdNisDrv`, `MDCoreSvc`), Security Center (`wscsvc`, `SecurityHealthService`), Windows Update servicing (`wuauserv`, `UsoSvc`, `BITS`, `TrustedInstaller`), Windows Audio (`Audiosrv`, `AudioEndpointBuilder`), core networking/Wi-Fi (`Dhcp`, `Dnscache`, `NlaSvc`, `WlanSvc`, `BFE`, `mpssvc`, `netprofm`, `nsi`), and core RPC/session services. Both apply and revert paths enforce these checks.
* **No-Regression Diffs:** Before modifying a value, Vespera inspects the live host state. It will not downgrade a `Disabled` service to `Manual`, raise numeric lower-is-better values (`MenuShowDelay`, `SystemResponsiveness`), lower `SvcHostSplitThresholdInKB` below detected RAM, or overwrite unrelated user bits in `StickyKeys\Flags`.
* **No Unofficial Mirrors or `wmic`:** Driver detection uses Windows Update Agent COM (`Microsoft.Update.Session`) and links strictly to official vendor portals (`NVIDIA`, `Intel`, `AMD`, and OEM support). Zero `wmic` calls are executed.
* **Dual Rollback Safety Net:**
  * Pre-change **atomic JSON snapshots** are written to `%APPDATA%\Vespera\snapshots\` **before** the first mutation (temp file + `sync_all` + rename). Actions whose pre-state capture fails are refused.
  * Elevated live runs create a Windows System Restore point first (temporarily bypassing the 24-hour cooldown inside `try / finally`). Post-reboot confirmation removes **only** Vespera's recorded restore point via Win32 `SRRemoveRestorePoint`.
* **Dry-Run by Default in Dev:** Un-elevated runs lock Dry-Run ON so zero OS changes can occur during browsing or development.

## Verifying Downloads

Every tagged release (`v*`) is compiled directly on Microsoft-hosted GitHub Actions `windows-latest` runners, tested with Clippy (`-D warnings`) and unit tests, checked for embedded manifest flags and static VC++ runtime linking, and signed with a **GitHub Build Provenance Attestation**.

### 1. Verify Build Provenance (Recommended)

Requires the [GitHub CLI (`gh`)](https://cli.github.com/):

```powershell
gh attestation verify .\vespera.exe -R darsh77952-design/vespera
```

A passing result confirms the exact binary was built from this repository's `.github/workflows/release.yml` workflow without tampering.

### 2. Verify SHA-256 Checksum

```powershell
Get-FileHash .\vespera.exe -Algorithm SHA256
```

Compare the output against the hash in the GitHub Release notes or the attached `SHA256SUMS.txt`.

## Why SmartScreen Appears

`vespera.exe` is an **unsigned** open-source binary (no paid EV code-signing certificate) and embeds `<requestedExecutionLevel level="requireAdministrator" uiAccess="false" />`. Microsoft Defender SmartScreen commonly warns *"Windows protected your PC"* on unsigned admin utilities with low download reputation. Always verify the provenance attestation and SHA-256 hash above—or build directly from source—before choosing **More info → Run anyway**.

## Reporting a Vulnerability

If you discover a safety bypass, privilege/escaping issue, destructive revert bug, or supply-chain concern, please report it privately via **GitHub Security Advisories**:

<https://github.com/darsh77952-design/vespera/security/advisories/new>

Please include the affected Vespera version, Windows build, reproduction steps, and (if safe to share) sanitized output from `%APPDATA%\Vespera\logs\`.
