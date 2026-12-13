# Hyperport v0.1.4-rc.1.5 (Hotfix Test Release Candidate)

> **Hotfix Pre-Release (`v0.1.4-rc.1.5`)** — Fixes the `LARP_FRAME_GENERATION=off` environment lock that disabled Frame Generation (`2x`) and Multi Frame Generation (`3x`–`6x`) after prior crash-marker recovery, ensuring steady Upscaling + FG/MFG works cleanly in both Launcher and F10.

## Launcher

- Clears inherited `HYPERPORT_SAFE_MODE`, `LARP_SAFE_MODE`, `HYPERPORT_SAFE_STRICT`, and `LARP_SAFE_STRICT` environment variables before spawning normal Play runs so `Frame generation` and `Frame generator` always respect saved settings and stay live-editable in F10.
- Keeps all `v0.1.4-rc.1` **Hyperport by Zetra** UI updates: redesigned Command Dock, **What's New** workstation (Latest Stable + Test RC side-by-side), **Support & Community** dock, and Storage-Tier diagnostics.

## Client Runtime

- **FG / MFG Hotfix (`apps/hyperport-runtime/src/safe_mode.rs`)**: Non-strict Safe Mode & automatic `safe-mode.marker` crash recovery no longer force `LARP_FRAME_GENERATION=off` or `LARP_MFG_UNLOCKER=0`. Those overrides are reserved strictly for explicit `--safe-strict` troubleshooting runs.
- **Clean-Exit Marker Guarantee (`apps/hyperport-runtime/src/run.rs`)**: Exports `LARP_CACHE_DIR` from `cfg.cache_dir` at startup when unset so clean game exits (`lifecycle::clear_clean_exit_marker`) always remove `safe-mode.marker` reliably.
- Preserves all `v0.1.4-rc.1` world-entry PSO priority fixes, `NVMe`/`SATA SSD`/`HDD` DirectStorage scaling, and `LARP_MIP_BIAS=auto-soft` texture sharpness.

## Fixes & Optimizations

- Resolves in-game F10 showing `Frame generation: off (environment)` / `Fixed by LARP_FRAME_GENERATION=off in the environment` while `2x` FG or `3x`–`6x` MFG is configured.
- Keeps existing saves, bindings, mods, and shader/pipeline caches intact across updates.

## Contributors

- **Zetra** (`mr-zetra`) — Integration, Architecture, Builds & Testing
- Special Thanks: `skuza-oss/vodka`, `larpcity/larp`, `Androtim/MiniXS`
