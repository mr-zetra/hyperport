# Hyperport v0.1.4-rc.1 (Test Release Candidate)

> **Test Pre-Release (`v0.1.4-rc.1`)** — Introduces the new **Hyperport by Zetra** command-station launcher UI, dual-track **What's New** panel (Latest Stable + Test RC changelogs side by side), community & support action dock, and major world-entry PSO stutter + DirectStorage + texture-crispness fixes.
>
> All existing saves, key bindings, mods, and compatible shader/pipeline caches stay preserved across updates. First launch after updating automatically prepares shaders before entering the game.

## Launcher

- **New "Hyperport by Zetra" Command-Station UI**: Redesigned shell with `Hyperport` header + `by Zetra` sub-heading, streamlined `232px` sidebar navigation dock, live Play-page hardware & DirectX 12 telemetry strip, and full Palette Studio theme/contrast compatibility in strictly windowed mode (`fullscreen: false`, `maximizable: false`).
- **Silent Startup & Dedicated What's New Panel**: Removed automatic startup What's New popups; added a dedicated **What's New** tab & header shortcut displaying **both** the Latest Stable release and Latest Test RC release versions with structured developer changelogs and one-click per-channel update/reinstall buttons.
- **Support & Community Dock**: Added **Support Zetra**, **GitHub**, **YouTube**, **Discord**, and **Fluxer** button panels cleanly without raw URL text on buttons.
- **Universal Storage-Tier Hardware Check**: Updated `PC Setup` storage diagnostics (`Storage & DirectStorage Tier`) to detect and report **NVMe SSD**, **SATA/AHCI SSD**, and **HDD** hardware profiles cleanly alongside RAM + VRAM primary / Virtual Memory secondary priorities.
- **Preserved Diagnostics & Utilities**: Kept full `Extract Errors`, `Download Logs`, `Export ZIP`, crash-recovery checks, save import protections, and all runtime/game settings intact.

## Client Runtime

- **PSO Compilation Priority Inversion & World-Entry Stutter Fix** (`larp-gpu`):
  - Switched `pipeline/make.rs` wakeup signaling to `notify_all()` on active draw-blocking `REQUESTED` pipelines (`notify_one()` on speculative `QUEUED`).
  - Expanded in-world `REQUESTED` PSO worker concurrency cap (`(logical / 2).clamp(2, 4)`) on hybrid Intel P/E-core CPUs.
  - Dynamically promotes worker + NVIDIA `nvgpucomp64.dll` / D3D12 compiler threads out of `EcoQoS` whenever draws wait on PSOs (`HAS_REQUESTED` / `IN_WAIT > 0`), preventing multi-second `thin_wait_ms` / `pso_wait_ms` stalls when entering the world.
- **Universal DirectStorage Scaling** (`larp-hle`):
  - Added `StorageTier` (`Nvme`, `Ssd`, `Hdd`) and `LARP_DSTORAGE_STORAGE` support to `dstorage.rs`, tuning streaming worker concurrency safely for NVMe (`4+`), SATA SSD, and HDD (`<= 2` workers) without thrashing 16 GB PCs.
- **Upscaling Texture Sharpness**: Configured `LARP_MIP_BIAS=auto-soft` automatically when `mip_bias` is `Auto` and DLSS / FSR / XeSS upscaling is active.

## Fixes & Optimizations

- Eliminates E-core throttling stalls during world entry while keeping full DirectX 12 Primary + Resizable BAR (`ReBAR`) support across Intel Core i5+ CPUs, NVIDIA GeForce RTX 20/30/40/50 GPUs, and Windows 11 systems with 16 GB RAM.
- Synced 20 new UI & telemetry localization keys across all 12 launcher language catalogs (`ar`, `de`, `es`, `fr`, `it`, `ko`, `pl`, `pt-BR`, `ru`, `tr`, `zh-CN`, `zh-TW`).

## Contributors

- **Zetra** (`mr-zetra`) — Integration, Architecture, Builds & Testing
- Special Thanks: `skuza-oss/vodka`, `larpcity/larp`, `Androtim/MiniXS`
