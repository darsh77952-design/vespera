# AGENTS.md — Vespera

Hardware-aware Windows 10/11 optimizer built with **Tauri v2**, **Rust**, and **React 19 + TypeScript + Tailwind v4**.

## Key Directories
- `src/` — React/TS frontend (`App.tsx`, `components/`, `lib/`, `types/`, `index.css`).
- `src-tauri/src/` — Rust backend commands & safety engine:
  - `lib.rs` / `main.rs` — Tauri app entry & IPC command registration.
  - `hardware.rs` / `catalog.rs` / `profiles.rs` — Hardware detection, tweak catalog, profiles.
  - `apply.rs` / `safety.rs` / `elevation.rs` — Backup-first apply/revert, guardrails, UAC elevation.
  - `drivers.rs` / `maintenance.rs` / `network.rs` / `process.rs` — System modules.
- `src-tauri/data/` — Bundled tweak metadata and assets.
- `src-tauri/capabilities/` — Tauri v2 capability/permission definitions.
- `docs/` — Project documentation and notes.

## Verify Commands
```powershell
npm run build
cd src-tauri; cargo test --lib
```
For full desktop packaging: `npm run tauri build` (only when explicitly requested).
Live docs lookup (no MCP): `ctx7 library <pkg>` then `ctx7 docs <id> "<query>"`

## Hard Safety Guardrails
- Never apply destructive system changes, registry edits, or service removals without backup/revert paths in `safety.rs` / `apply.rs`.
- Never bypass Windows UAC elevation checks or weaken Tauri capabilities in `src-tauri/capabilities/`.
- Never commit build artifacts (`dist/`, `src-tauri/target/`), signing keys, or `.env` files.
- Keep all repo files free of personal absolute paths or secrets.
- Do not modify user system state during tests or automated verification.
