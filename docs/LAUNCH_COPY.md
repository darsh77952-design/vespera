# Vespera Launch Copy

Concise, honest, zero-hype drafts for announcing **Vespera v0.1.2**.

---

## r/opensource

**Title:** Vespera — Open-source, hardware-aware Windows 10/11 optimizer with dual rollback and CI-attested builds (Tauri v2 + Rust)

I built **Vespera**, a portable MIT-licensed Windows 10/11 system utility inspired by WinUtil. It focuses on transparent, reversible tuning without touching Windows Defender, Security Center, Windows Update servicing, or core networking.

**What it does differently:**
- **Hardware-aware setup:** Auto-detects Windows 10/11 build, Laptop vs Desktop, CPU, RAM tier, SSD/HDD media, active NICs, and active/Eco-mode GPUs (via PCI vendor IDs rather than brittle string matching).
- **43 reversible tweaks + no-regression diffs:** Inspects live state before applying. Won't downgrade a `Disabled` service to `Manual`, raise lower-is-better values (`MenuShowDelay`, `SystemResponsiveness`), shrink `SvcHostSplitThresholdInKB` below detected RAM, or clobber unrelated `StickyKeys\Flags` bits.
- **Dual rollback safety net:** Atomic pre-change JSON snapshots written before any mutation + Windows System Restore creation with single-point `SRRemoveRestorePoint` cleanup after reboot confirmation.
- **Built-in utilities:** Async UDP DNS benchmark, safe allowlisted NIC properties, Windows Update Agent driver check/install, cache scanner (`%TEMP%`, Windows Temp, WU download, shader caches), `winget upgrade`, `DISM`, `sfc`, and SSD-only `ReTrim`.
- **Verifiable builds:** Built on GitHub Actions `windows-latest` with `actions/attest-build-provenance`, `SHA256SUMS.txt`, and static VC++ runtime linking (no redistributable needed).

Repo: https://github.com/darsh77952-design/vespera
Latest release: https://github.com/darsh77952-design/vespera/releases/latest

Note: `vespera.exe` is unsigned and requests admin elevation, so SmartScreen will warn on first launch. Verify with `gh attestation verify .\vespera.exe -R darsh77952-design/vespera` or `Get-FileHash`, or build from source. Feedback and PRs welcome.

---

## r/tauri

**Title:** Built Vespera — a portable Windows 10/11 optimizer with Tauri v2, Rust, Mica chrome, and build provenance attestations

I just shipped **v0.1.2** of **Vespera**, a portable Windows 10/11 utility built with Tauri v2 (Rust + React + TypeScript + Tailwind v4).

**Implementation highlights:**
- Single portable `.exe` (~10 MB) built with `static_vc_runtime(true)`, LTO, stripped symbols, and a release-only `requireAdministrator` + Common-Controls v6 manifest (`build.rs` switches between `try_build` for release and un-elevated `build()` for `tauri dev`).
- Windows 11 Mica translucency (`windowEffects: { effects: ["mica"] }`) with a custom frameless titlebar and solid opaque fallback on Windows 10 / non-Tauri browser previews.
- Hybrid Rust + hidden PowerShell boundary (`CREATE_NO_WINDOW`, concurrent pipe draining, process-tree kill timeouts, zero `wmic`): Rust handles registry (`winreg`), UDP DNS pings, catalog evaluation, atomic JSON snapshots, and guardrails; PowerShell handles CIM, WUA COM, `Get-NetAdapterAdvancedProperty`, and `SRRemoveRestorePoint` P/Invoke.
- GitHub Actions builds and attests every `v*` release with `actions/attest-build-provenance@v4`, plus an opt-in `HKCU` apply/snapshot/revert integration test running on `windows-latest`.

Repo: https://github.com/darsh77952-design/vespera

Happy to answer questions about Tauri v2 Windows packaging, static CRT linking, or the Rust/PowerShell boundary.

---

## Show HN

**Title:** Show HN: Vespera – Hardware-aware Windows 10/11 optimizer with dual rollback (Rust/Tauri)

I built Vespera, a portable MIT-licensed Windows 10/11 system utility written in Rust and Tauri v2.

Most Windows "optimizers" ship opaque `.bat` scripts that disable Defender, nuke services indiscriminately, or force one-size-fits-all tweaks onto both desktops and gaming laptops. Vespera takes a narrower approach:

1. **Hardware & usage gating:** Detects OS build, laptop/desktop chassis, RAM tier, SSD/HDD, and active or Eco-mode dGPUs, then filters 43 reversible tweaks based on a short questionnaire (printer, Xbox/Game Pass, Bluetooth, Phone Link, laptop battery priority).
2. **No-regression diff engine:** Reads live host values first and shows exact `Current -> Planned` diffs before applying. Skips `Disabled` services instead of downgrading to `Manual`, preserves custom `StickyKeys` flags using a bitmask, and calculates `SvcHostSplitThresholdInKB` from actual RAM.
3. **Dual rollback:** Writes an atomic pre-change JSON snapshot before mutating anything (refusing actions whose pre-state capture fails) and creates a System Restore point whose sequence number is tracked for targeted single-point deletion (`SRRemoveRestorePoint`) after you confirm the PC works post-reboot.
4. **Hard guardrails & verifiable CI builds:** Blocklists Defender, Security Center, Windows Update servicing, Audio, and core networking in both apply and revert paths. Releases are compiled on GitHub Actions `windows-latest` with `actions/attest-build-provenance` and `SHA256SUMS.txt`.

Source & releases: https://github.com/darsh77952-design/vespera

Unsigned admin binary, so SmartScreen triggers — verify with `gh attestation verify .\vespera.exe -R darsh77952-design/vespera` or build from source.

---

## X / Twitter Post

Built **Vespera** — an open-source, portable Windows 10/11 optimizer in Rust + Tauri v2.

- 43 reversible tweaks filtered by your actual hardware (incl. Eco-mode dGPUs)
- Exact `Current -> Planned` diffs & no-regression checks
- Atomic JSON snapshots + single-point System Restore cleanup
- Zero Defender/Update tampering, zero `wmic`
- CI-built & attested with `gh attestation verify`

MIT licensed: https://github.com/darsh77952-design/vespera

---

## 25-Second Launch Video Beat Sheet

| Time | Visual | On-Screen Text / Voiceover |
| --- | --- | --- |
| `0:00–0:03` | Hard cut to Vespera `Setup` screen (`1440×900`, Slate Charcoal Mica) | **"Windows tuning shouldn't mean blind batch scripts."** |
| `0:03–0:08` | Quick highlight of Detected hardware (`Win 11`, `Laptop`, `16 GB`, `RTX 4060`, `NVMe SSD`) | **"Auto-detects your hardware — incl. Eco-mode GPUs."** |
| `0:08–0:14` | Switch to `Review & presets`, expand `Details` showing `Current: 3 -> Planned: 1` | **"43 reversible tweaks. Exact diffs before you apply."** |
| `0:14–0:19` | Switch to `Safety` tab, expand snapshot showing original `REG_DWORD = 3` + `DiagTrack` | **"Atomic JSON snapshots + single-point System Restore."** |
| `0:19–0:22` | Flash terminal running `gh attestation verify vespera.exe` passing green | **"Built & attested on GitHub Actions. Zero Defender tampering."** |
| `0:22–0:25` | Clean Vespera `V` mark + repo URL on `#121718` | **"Vespera · MIT · github.com/darsh77952-design/vespera"** |
