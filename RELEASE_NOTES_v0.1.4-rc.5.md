# Hyperport v0.1.4-rc.5 (Test Release Candidate)

> **Test Pre-Release (`v0.1.4-rc.5`)** — Adds 1-click **Mod Repository Downloads & Updates** for all five community GTA VI mods/plugins inside `%APPDATA%\Zetra\Launcher\mods\`, fixes several launcher UI/updater bugs (`installLatestRuntime` refresh race, dead Vulkan row, User-Agent version alignment), and carries forward the verified `v0.1.4-rc.4` frame-pacing and VRAM optimizations (`0` crashes, `0` PSO stalls, `6.0 GB` active VRAM).

## Launcher & Mod Repository Manager

- **Mod Repositories (Downloads & Updates) (`launcher/src-tauri/src/mods_repo.rs`)**:
  - **WorldSmith Trainer VI** (`git.gtahub.st/WorldSmith/WorldSmithTrainerVI`) -> installs/updates `worldsmith.dll` natively
  - **SumoNoir Achievements** (`github.com/Sumo1433/SumoNoir-Achievements`) -> installs/updates `Achievements.dll` natively
  - **Menyoo DX12** (`github.com/joeplenty/menyoo-dx12`) -> extracts in clean `mods\` mode as `MenyooDX12.dll` + `menyooStuff/` (leaves Windows `dxgi.dll` untouched and preserves `menyooConfig.ini`)
  - **Kerosene** (`github.com/ACDevkit/Kerosene`) -> extracts `ViceHook.dll`, `Kerosene.asi`, and `Kerosene/` cleanly without overwriting runtime DLLs, preserving `.ini` configs
  - **GTA 6 Custom Radio Station** (`github.com/kunaiss/GTA-6-Custom-Radio-Station`) -> extracts `plugins/gta6-custom-radio.asi` + `plugins/gta6-custom-radio/` while preserving user `radio.ini`, `youtube.txt`, and `music/`
- **Launcher Bug Fixes & Polishing**:
  - Fixed `installLatestRuntime()` calling `checkRuntimeUpdates()` before `runtimeBusy` reset to `false`, which previously left the old `"Update"` button visible after upgrading a runtime.
  - Added **Remove** (`uninstall_mod`), **Open Mods Folder**, smooth in-place `mod-progress` progress bars, and `release-assets.githubusercontent.com` trust support.
  - Updated `runtimes.rs` HTTP User-Agent to track the live package version and removed dead Vulkan card UI code from Runtimes.

## Client Runtime & Frame Pacing

- Verified `v0.1.4-rc.4` runtime improvements in testing: `0` GPU removal crashes, `0` `pso_wait_ms > 0` stalls, `6.0 / 6.6 GB` active VRAM, `1% low` improved to `18 fps`, and steady `30.0 fps` (`90` MFG / `median 33.3 ms`, `99th 33.8 ms`).
- Preserves `LetterboxPass` single-`u0` motion-vector sanitizer, `camera_cut()` resets, single-plane `BUFFER_HUDLESS` gating, `pipeline/make.rs` PSO un-throttling, `cardmem::residency_target()`, `heaps::trim_idle_card_spare()`, `mips::Store::trim()`, DirectStorage scaling, and Pure DirectX 12 + ReBAR.

## Contributors

- **Zetra** (`mr-zetra`) — Integration, Architecture, Builds & Testing
- Special Thanks: `skuza-oss/vodka`, `larpcity/larp`, `Androtim/MiniXS`, `WorldSmith`, `joeplenty/menyoo-dx12`, `ACDevkit/Kerosene`, `Sumo1433/SumoNoir-Achievements`, `kunaiss/GTA-6-Custom-Radio-Station`
