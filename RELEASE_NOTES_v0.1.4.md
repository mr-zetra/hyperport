# Hyperport v0.1.4 (Stable)

> **Stable Release (`v0.1.4`)** — Consolidates every improvement, bugfix, pipeline optimization, and launcher feature tested across **`v0.1.4-rc.1` -> `v0.1.4-rc.1.5` -> `v0.1.4-rc.2` -> `v0.1.4-rc.3` -> `v0.1.4-rc.4` -> `v0.1.4-rc.5`**, plus **v0.1.4 Final** additions (GitLab **WorldSmithTrainerVI** trust & release integration and unified **What's New** hub).
>
> All existing saves, key bindings, mods, and compatible shader/pipeline caches stay preserved across updates. First launch after updating automatically prepares shaders before entering the game.

---

## Launcher (`v0.1.4` + `rc.1`–`rc.5`)

- **Trusted GitLab Mod Integration (`v0.1.4` Final, `mods_repo.rs`)**: Switched **WorldSmith Trainer VI** to `gitlab.com/WorldSmithVI/WorldSmithTrainerVI` with GitLab Releases API v4 parsing and strict `https://gitlab.com/` download verification.
- **Unified What's New Hub (`v0.1.4` Final, `main.ts`)**: Consolidated **What's New** into a single clean release hub carrying full notes from `rc.1` through `v0.1.4` alongside channel switching (`Stable` / `Test Builds (RC 1–5)`) and 1-click **Check GitHub** / **Update & Restart**.
- **Mod Repositories (Downloads & Updates) (`rc.5`, `mods_repo.rs`)**: Added 1-click install, update, toggle, **Remove** (`uninstall_mod`), **Open Mods Folder**, and live per-mod progress bars inside `%APPDATA%\Zetra\Launcher\mods\` for:
  - **WorldSmith Trainer VI** (`worldsmith.dll` via GitLab Releases)
  - **SumoNoir Achievements** (`Achievements.dll`)
  - **Menyoo DX12** (`MenyooDX12.dll` + `menyooStuff/` clean mode, keeping `dxgi.dll` untouched and preserving `menyooConfig.ini`)
  - **Kerosene** (`ViceHook.dll`, `Kerosene.asi`, `Kerosene/`, preserving `.ini` configs and skipping system proxies)
  - **GTA 6 Custom Radio Station** (`plugins/gta6-custom-radio.asi` + `plugins/gta6-custom-radio/`, preserving `radio.ini`, `youtube.txt`, and `music/`)
- **Updater & Runtime Reliability Fixes (`rc.5`)**: Fixed `installLatestRuntime()` checking updates while `runtimeBusy` was locked, removed dead Vulkan UI remnants, added `release-assets.githubusercontent.com` trust, and synced `HyperportLauncher` User-Agent headers.
- **1-Click Console `Send Report` (`rc.2`)**: Generates a sanitized `hyperport-logs-*.zip`, copies Markdown hardware/version/error diagnostics to clipboard, and opens GitHub Issues (`mr-zetra/hyperport`).
- **3-Memory & Heap Allocation Presets (`rc.2`)**: **1024 MB Compact** (`keptMipsMb: 128`, High VM) and **2048 MB Balanced** (`keptMipsMb: 256`, Balanced VM) alongside **Auto**.
- **New "Hyperport by Zetra" Command-Station UI (`rc.1`)**: Streamlined `232px` sidebar dock, live Play-page hardware & DX12 telemetry strip, Palette Studio theme support in strictly windowed launcher mode (`fullscreen: false`), **Support & Community Dock** (`Support Zetra`, `GitHub`, `YouTube`, `Discord`, `Fluxer`), silent startup, and **Storage & DirectStorage Tier** hardware checks (`NVMe SSD` / `SATA SSD` / `HDD` + RAM/VRAM/VM priorities).

---

## Client Runtime & Graphics Engine (`v0.1.4` + `rc.1`–`rc.5`)

- **Live Gameplay Verification**: Verified on RTX 5060 + Intel Core i5 (`1920x1080` / `1280x720` DLSS Quality + `3x` DLSS-G MFG): `0` crashes, `0` `0x887A0005` errors, `0` PSO waits, `6.0–6.1 / 6.7 GB` active VRAM, and locked `30.0 (90) fps` pacing (`median 33.3 ms`, `99th 34.2 ms`).
- **`rc.4` Null UAV Descriptor Hotfix (`crates/larp-gpu/src/dlssfg.rs`)**: Eliminated `0x887A0001` -> `0x887A0005` GPU device-removed crashes on the first active Frame Generation frame by splitting dual-UAV bindings into separate single-`u0` compute shaders (`LETTERBOX_MASK2_HLSL` / `LETTERBOX_MASK4_HLSL`) and validating `src.GetDesc().Format` + resource flags (`LARP_LETTERBOX_MV=0` fallback toggle available).
- **`rc.3` Cinematic Black-Bar & Camera-Cut Stabilizer (`dlssfg.rs`, `xefg.rs`)**: Added GPU compute `LETTERBOX_DETECT_HLSL` / `LETTERBOX_MASK_HLSL` motion-vector sanitizer for symmetric black bars, single-plane `BUFFER_HUDLESS` gating on `Series X` frames, and `camera_cut()` temporal history resets on teleports (`> 12 m`), fast camera snaps (`> 45°`), and FOV jumps (`> 0.14 rad`).
- **`rc.2` DXGI Spill Guard & Proactive VRAM Reclaim (`cardmem.rs`, `heaps.rs`, `mips.rs`)**: Added `Figures::residency_target()` (`448–640 MiB` headroom on `< 10 GiB` GPUs), `trim_idle_card_spare()` `1.5s` pressure reclaim (`64 MiB` / `4 MiB` pools), and early kept-mip `Store::trim()` + sparse compaction to curb PCIe shared-RAM spill and eviction hitches.
- **`rc.1.5` Frame Generation & MFG Safe-Mode Preservation (`safe_mode.rs`, `run.rs`)**: Stopped normal crash recovery and launcher spawns from forcing `LARP_FRAME_GENERATION=off` / `LARP_MFG_UNLOCKER=0` (keeping `2×` FG and `3×–6×` MFG live in both Launcher and F10, reserved off only for `--safe-strict`), plus guaranteed `LARP_CACHE_DIR` export for clean-exit marker removal.
- **`rc.1` + `rc.3` PSO Priority, DirectStorage & Sharpness (`pipeline/make.rs`, `dstorage.rs`)**: Switched `pipeline/make.rs` wakeup to `notify_all()` on draw-blocking `REQUESTED` PSOs, scaled worker concurrency on hybrid Intel P/E-core CPUs, lifted `EcoQoS` throttling on D3D12 + `nvgpucomp64.dll` threads during PSO waits, fixed `headroom_is_low()` standby-RAM un-throttling (`rc.3`), added `StorageTier` (`Nvme`/`Ssd`/`Hdd`) DirectStorage worker scaling, and enabled `LARP_MIP_BIAS=auto-soft` automatically when upscaling is active.

---

## Fixes & Optimizations

- Supports GeForce RTX 20/30/40/50 GPUs (`DLSS Preset M`, `FSR 3.1.6`, `XeSS 2.0.2`, `DLSS-G / MFG 2×–6×`), Intel Core i5+ CPUs, 16 GB+ RAM (`RAM + VRAM` primary, `Virtual Memory` secondary), Pure **DirectX 12 + ReBAR**, and Fullscreen / Borderless / Windowed game modes.
- Applies NVIDIA shader-heap driver profile (`0x001abc0f`), sequential background save commits, Discord Rich Presence, and full 12-language launcher localization (`ar`, `de`, `es`, `fr`, `it`, `ko`, `pl`, `pt-BR`, `ru`, `tr`, `zh-CN`, `zh-TW`).

---

## Contributors

- **Zetra** (`mr-zetra`) — Lead Builder, Integration, Architecture & Verification
- **Special Thanks**: `skuza-oss/vodka`, `larpcity/larp`, `Androtim/MiniXS`
- **Community Mods**: `WorldSmith`, `Sumo1433`, `joeplenty`, `ACDevkit`, `kunaiss`
