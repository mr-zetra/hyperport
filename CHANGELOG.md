# Changelog

All notable changes to **Hyperport** are documented below. Full per-version notes are archived under [`docs/releases/`](docs/releases/).

---

## [v0.1.5](docs/releases/v0.1.5.md) — Universal PC Update (Stable)

- **Universal CPU & GPU Support**: Added Intel & AMD CPU compatibility thunks (`insertq`), parachute exception guards, and discrete multi-vendor adapter selection across **NVIDIA (GTX & RTX)**, **AMD Radeon (RDNA 1–4)**, and **Intel Arc/Xe** GPUs.
- **Bidirectional `F10` ↔ Launcher Sync**: Fixed live switching across **DLSS, FSR, XeSS, TAAU**, **2× Frame Gen / 3×–6× Multi-Frame Generation**, and `F9` performance overlay accuracy.
- **Multitasking, Alt-Tab & Capture Stability**: Opted render and submit-ahead threads out of Windows `EcoQoS` power throttling (`AboveNormal` + MMCSS), added triple-buffered presentation, fixed DXGI `ResizeBuffers` focus hangs, and preserved FG motion history across brief focus changes.
- **Built-in `F3` Lossless Screenshots**: Added customizable full-resolution PNG capture supporting 8-bit SDR, 10-bit HDR10 PQ, and 16-bit scRGB outputs.
- **DirectStorage, Shaders, Ultrawide & Audio**: Integrated Windows 11 `IoRing` + Windows 10 `Overlapped` async I/O, Ultra GI / water / fog shader fixes, **Streamline OTA + 6× DLSS-G MFG**, **Anti-Lag cadence pacing**, **VI-Ultrawide `v0.1.11`**, **2048-pt AVX2 FFT reverb**, and spatial audio fallback.
- **Ray Tracing & Crash Fixes**: Resolved deferred RT acceleration structure `0x887A0005` / `0x887A0006` TDR crashes and gated unstable legacy weather overrides.
- **Launcher Redesign**: Royal Green & Black (`zetra-green`) theme, auto-elevated launch manifest, `F11` fullscreen toggle, 1,500-line rolling console flood protection, **Clear Shader Cache / Clear All Caches**, and two-column **What's New** timeline.

---

## [v0.1.4](docs/releases/v0.1.4.md) — Stability, Mods & Memory Tiers

Includes [`rc.1`](docs/releases/v0.1.4-rc.1.md) · [`rc.1.5`](docs/releases/v0.1.4-rc.1.5.md) · [`rc.2`](docs/releases/v0.1.4-rc.2.md) · [`rc.3`](docs/releases/v0.1.4-rc.3.md) · [`rc.4`](docs/releases/v0.1.4-rc.4.md) · [`rc.5`](docs/releases/v0.1.4-rc.5.md)

- One-click GitHub & GitLab (`WorldSmithTrainerVI`) mod downloads, SHA-256 verification, toggle, and clean uninstall.
- Fixed D3D12 null UAV `0x887A0005` letterbox crashes, `camera_cut()` temporal resets, and `EcoQoS` compiler throttling.
- Added `1024 MB Compact` & `2048 MB Balanced` memory presets, storage-tier detection, and 1-click console error reporting.

---

## [v0.1.3](docs/releases/v0.1.3.md) — DirectX 12 + ReBAR Standardization

Includes [`rc1`](docs/releases/v0.1.3-rc1.md) · [`rc2`](docs/releases/v0.1.3-rc2.md) · [`rc3`](docs/releases/v0.1.3-rc3.md) · [`rc.final`](docs/releases/v0.1.3-rc.final.md)

- Standardized on DirectX 12 + Resizable BAR (`GPUUploadHeapSupported`) and `LARP_SUBMIT_AHEAD=1`.
- Added Fullscreen / Borderless / Windowed display modes, Runtime Updater, older release rollback, Discord Rich Presence, and 12-language localization.

---

## [v0.1.2](docs/releases/v0.1.2.md) — Upscalers, Frame Generation & Controls

- Integrated DLSS, FSR, XeSS, 2×–6× FG/MFG, `F9` Telemetry Overlay, sequential save commits, import conflict protection, and PlayStation controller (`Auto`/`Native`/`SDL3`) routing.

---

## [v0.1.1](docs/releases/v0.1.1.md) — Initial Unified Release

- Unified `Hyperport.exe` runtime and `HyperportLauncher.exe` with strict read-only game isolation and DXIL shader translation.
