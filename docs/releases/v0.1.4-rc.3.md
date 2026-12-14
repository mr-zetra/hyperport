# Hyperport v0.1.4-rc.3 (Test Release Candidate)

> **Test Pre-Release (`v0.1.4-rc.3`)** — Eliminates cinematic mode letterbox black-bar flickering (`dlssfg.rs` + `xefg.rs`), removes the `12.88s` mid-gameplay / `2.99s` world-entry PSO worker starvation stall (`pipeline/make.rs`), and builds directly on the `v0.1.4-rc.2` VRAM residency improvements (`6.2 GB` active VRAM, `0` crashes in `rc.2` verification).

## Client Runtime

- **GPU Letterbox Motion-Vector Sanitizer (`crates/larp-gpu/src/dlssfg.rs`)**: Added a zero-stall 2-stage D3D12 compute pass (`LETTERBOX_DETECT_HLSL` + `LETTERBOX_MASK_HLSL`) that inspects each presented frame for symmetric top/bottom cinematic black letterbox bars and zeroes underlying motion vectors strictly inside the black bars before **DLSS-G / MFG** or **FSR-FG** optical flow executes, stopping horizontal edge tearing and smearing across black bars.
- **Single-Plane `BUFFER_HUDLESS` Gating (`crates/larp-gpu/src/dlssfg.rs`)**: Fixed `streamline_frame()` to tag `BUFFER_HUDLESS` only when separate UI planes (`!over.is_empty()`) exist. On single-plane (`Series X`) output where HUD overlays and cinematic black bars are already composited into `shown.texture`, omitting the redundant identical `HUDLessColor` buffer eliminates zero-difference optical-flow border warping and saves a full-resolution GPU copy per frame.
- **Cinematic Camera-Cut History Reset (`crates/larp-gpu/src/dlssfg.rs`, `xefg.rs`)**: Added `camera_cut()` detection across position teleports (`> 12 m`), forward-axis snaps (`> 45°`), and FOV discontinuities (`> 0.14 rad`) for DLSS-G, FSR-FG, and XeSS-FG so rapid cinematic shot switches cleanly reset temporal history without cross-cut black frames.
- **World-Entry & Gameplay PSO Un-Throttling (`crates/larp-gpu/src/pipeline/make.rs`)**: Fixed `headroom_is_low()` so healthy 16 GB Windows 11 systems with standby-cached physical RAM (`~1.5 GiB` free) and abundant virtual commit (`28+ GiB` available) no longer throttle background bulk PSO workers down to 2 threads during startup—preventing uncompiled shader debt from stalling world entry (`2.99s`) or cinematic transitions (`12.88s` in `rc.2`).
- **Clean Build Hygiene (`crates/larp-gpu/src/heaps.rs`)**: Marked test-only `spare_idle()` helper `#[cfg(test)]` to eliminate compiler warnings.

## Launcher & Diagnostics

- **1-Click `Send Report` & Network Submission**: Bundles sanitized hardware capabilities, runtime versions, extracted errors/warnings, logs, and crash summaries into a local ZIP and clipboard Markdown template opening `mr-zetra/hyperport` Issues.
- **Full Hardware & Storage Support**: Continues supporting GeForce RTX 20/30/40/50 GPUs, Intel Core CPUs (with P-core boost and affinity pinning), 16 GB+ RAM systems with `1024 MB Compact` / `2048 MB Balanced` / `Auto` 3-Memory presets, DirectStorage tiers (`NVMe` / `SATA SSD` / `HDD`), Borderless/Fullscreen/Windowed `Hyperport.exe` launch modes, and Pure DirectX 12 + ReBAR.

## Contributors

- **Zetra** (`mr-zetra`) — Integration, Architecture, Builds & Testing
- Special Thanks: `skuza-oss/vodka`, `larpcity/larp`, `Androtim/MiniXS`
