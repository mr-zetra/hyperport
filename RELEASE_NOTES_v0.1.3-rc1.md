# Hyperport v0.1.3-rc1 (Test Release Candidate 1)

Test pre-release (`rc1`) built for community testing while preserving existing saves, bindings, pipeline caches, and compiled shader stores across updates. First launch after updating prepares any newly updated shader translations cleanly before starting the runtime. Third-party downloadable runtimes (D3D12 Agility SDK, NVIDIA Streamline, DLSS, FSR, XeSS, SDL3) are fetched on demand from the **Runtimes** tab or `get-runtimes.ps1` and are not bundled inside `Hyperport-win64.zip`.

## Launcher
- Hyperport Launcher stays locked in windowed mode while **Hyperport.exe** supports **Windowed**, **Borderless Fullscreen**, and **Exclusive Fullscreen** display modes.
- Added ordered background worker commits for saves with verified write commit logging, full container inspection before save import, newest-save source ranking, and migration protection for older saves.
- Unified **Mods** management covering native `.dll` mods plus detected **VISE** plugins and scripts.
- Added **Game & Paths -> Previous versions** rollback for eligible earlier stable GitHub releases, plus more specific startup error repair actions.
- Added **Full**, **Balanced**, and **Fast** shader preparation modes while keeping preparation results visible after completion.
- Expanded default M&K presets while keeping existing user `bindings.ini` entries highest priority: minigame sustained trigger pressure (`U` for LT / `O` for RT, `7/8` and `9/0` adjustments, `Alt` support outside trigger pairs including vehicle RPM), aircraft (`W/S` throttle, `Shift/Ctrl` pitch, `G` landing gear), motorcycle (`X` controller X / `Space` handbrake), and horn (`N`).
- Added **DualSense Controller** mode selector (**Auto**, **Native**, **SDL**) under **Controls** with on-demand SDL3 runtime guidance.
- Added direct `3440x1440` ultrawide display preset selection with automatic ultrawide patches, and Reflection Quality selection in `F10` applied cleanly on restart without live renderer resets.

## Client Runtime
- Fixed grainy vertical columns and square block artifacts in local ray-traced shadow shaders (`4e816e1ef600ddcf`, `07c93bfb77fecebb`) by bridging both 32-lane waves inside `[WaveSize(32)] [numthreads(64, 1, 1)]` groups via `groupshared` cross-wave reductions.
- Fixed striped **Ultra GI** reflections (`2dc364df5d3278b8`, `940c2635dc1312f4`) with frame-alternating checkerboard dispatch parity, safe negative-probe guards before atlas lookups, and dynamic probe-atlas row stride.
- Extended indirect lighting dispatch coverage (`SPLIT = 5`) from 1440p up to native **4K** (`3840x2160`) and ultrawide **5440x1440**, alongside updated Series X wide-resolution buffer sizing.
- Reworked Blackwell memory-heavy RT shadow trace compute shaders (`ffd9788ba9fec033`, `fb515ca95d694c18`, `1250dc0656b3c091`) by folding 36 duplicated `siteN_commits` bodies into a shared helper with native `f32tof16`/`f16tof32` intrinsics.
- Cleared stale pre-cut Ray Reconstruction `VIEW` and hit-distance state on camera resets and adjusted Super Resolution prewarm headroom checks so 8 GB RTX cards prepare SR fallback cleanly when VRAM headroom permits.
- Fast-pathed non-buffer slot frees via the descriptor mirror in `descriptor::host` to avoid unnecessary heap mutex contention, and improved audio fallback, controller routing, archive recovery, and crash reporting.

## Fixes
- Eliminates local ray-traced shadow column/block corruption and striped Ultra GI reflections.
- Fixes indirect lighting dropout past 2560x1440 on native 4K and 5440x1440 displays.
- Lowers shader compiler memory usage on NVIDIA RTX 50-series (Blackwell) cards and reduces per-frame CPU overhead in command recording and descriptor tracking.
- Prevents stale Ray Reconstruction inputs on camera cuts and protects older saves during import/migration.

## Contributors
- Zetra (`mr-zetra`)
- Special Thanks: `skuza-oss/vodka`, `larpcity/larp`, `Androtim/MiniXS`
