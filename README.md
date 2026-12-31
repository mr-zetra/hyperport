<div align="center">

<p align="center">
  <img src="assets/logo-nobg.png" alt="Hyperport Reborn Emblem" width="168" height="168" />
</p>

# HYPERPORT REBORN — v0.6.8

**Universal Windows x64 DirectX 12 Compatibility Runtime, Desktop Command Workstation & $0 Serverless Cloud Telemetry**

[![GitHub Repository](https://img.shields.io/badge/GitHub-mr--zetra%2Fhyperport-059669?style=for-the-badge&logo=github)](https://github.com/mr-zetra/hyperport)
[![GTAHub Mirror](https://img.shields.io/badge/GTAHub-zetra__x%2Fhyperport-10b981?style=for-the-badge&logo=git)](https://git.gtahub.st/zetra_x/hyperport)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-062019?style=for-the-badge&logo=windows)](docs/BUILD_AND_TEST.md)
[![DirectX 12](https://img.shields.io/badge/API-DirectX%2012%20%2B%20ReBAR-065f46?style=for-the-badge)](docs/ARCHITECTURE.md)
[![Cloud Backend](https://img.shields.io/badge/Backend-Cloudflare%20Workers%20%2B%20D1-0b291f?style=for-the-badge&logo=cloudflare)](https://github.com/mr-zetra/hyperport)
[![License](https://img.shields.io/badge/License-GPL--3.0--or--later-16a34a?style=for-the-badge)](LICENSE)

*Created, Engineered & Maintained by [**Zetra (`mr-zetra`)**](https://github.com/mr-zetra)*

[GitHub Repo](https://github.com/mr-zetra/hyperport) · [GTAHub Mirror](https://git.gtahub.st/zetra_x/hyperport) · [Live Portal](https://hyperport-server.zetrax472.workers.dev) · [Changelog](CHANGELOG.md) · [Architecture](docs/ARCHITECTURE.md) · [Build Guide](docs/BUILD_AND_TEST.md) · [Report a Bug](.github/ISSUE_TEMPLATE/bug_report.yml)

</div>

<img src="assets/emerald-divider.svg" alt="" width="100%" />

## Overview

**Hyperport Reborn** pairs a high-efficiency Windows x64 DirectX 12 compatibility runtime (**`Hyperport.exe`**) with a redesigned **Royal Emerald & Obsidian Clay/Glassmorphism** Tauri v2 workstation (**`HyperportLauncher.exe`**) and a **$0 Cloudflare Workers + D1 SQLite** cloud telemetry relay.

Your original game installation remains **100% read-only** while translated DXIL shaders, pipeline caches, saves, bindings, load-ordered mods, presets, custom audio packs, and full session diagnostics run cleanly outside the game folder.

<div align="center">
  <img src="assets/arch-pipeline.svg" alt="Hyperport Reborn 3-Tier & Cloud Relay Architecture" width="100%" />
</div>

<img src="assets/emerald-divider.svg" alt="" width="100%" />

### What's New in v0.6.8 — Hyperport Reborn (New Year Special 2027)

- **Widened DLSS-G `0xbad00001` Circuit Breaker (`streamline.rs`)**: Expanded the 5-failure trip window from **`15 s` → `30 s`** after analyzing RTX 3060 / `621.47` report `1279bfa3`, which emitted clustered `0xbad00001` evaluate failures every **`16.5 s`** (`167` errors total).
- **Clean `shader-prepare` Telemetry Bundles (`launcher/src-tauri/src/server_sync.rs`)**: Stopped attaching stale prior-play `vram-observed.json` snapshots to `shader-prepare` reports (preventing carry-over like `91,800` old samples in `b019d373`).
- **Cloudflare Worker D1 Quota & `500` Error-Shield (`hyperport-server`)**: Fixed the `580` HTTP `500` uncaught-exception spike (`02:00–05:30 AM IST` → `0%` at `00:00 UTC` D1 quota reset) via shared PoP Edge Cache (`caches.default`: 5 min releases / 60 s stats), release-fingerprint change detection skipping redundant `main_releases` D1 upserts, `4 s` upstream fetch timeouts, `3 min` admin-embed throttling, `60 min` session pruning, and full D1/top-level `try/catch` graceful fallback (Discord ZIP delivery preserved during D1 errors).
- **Consolidated v0.6.8 Core Fixes & Features**:

- **FSR Frame Generation Driving & Ghosting Fix (`fsrfg.rs`, `dlssfg.rs`, `dlss.rs`)**: Normalized `cameraNear < cameraFar` clip planes passed to AMD FidelityFX `ffxDispatchDescFrameGenerationPrepareV2` (fixing the swapped `[far, near]` bug under `DEPTH_INVERTED` that caused checkerboard/ghosting artifacts while driving across builds), clamped & sanitized `frame_ms` (`1.0..=150.0` ms), guarded non-finite `vectors_scale` / `jitter` / `fov`, and reset optical-flow history after `> 100–120 ms` hitches and live `DLSS ↔ FSR ↔ XeSS ↔ TAAU` upscaler switches via `upscaler_epoch()`. Added `LARP_FSR_FG_SWAP_PLANES=1` diagnostic toggle.
- **8 GB / 16 GB 5-FPS Spill-Collapse Protection (`poolheap.rs`, `drivercache.rs`)**: Triggered pre-allocation `trim_now_for_switch()` before `replacing = true` `AliasPool` rebuilds whenever VRAM exceeds `85%` of budget or WDDM shared memory exceeds `256 MiB`, and scaled DXCache low-RAM re-trim thresholds to `20%` of physical RAM (`2..=6 GiB`) so 16 GB PCs reclaim mapped shader views before free RAM drops below `500 MB`.
- **Intel Arc B580 Copy-Queue Hardening (`host.rs`)**: Retries `copy_list()` once and reports exact `GetDeviceRemovedReason` status if allocation fails under heavy submissions.
- **Release-Only `/DEBUG:NONE` Hardening (`tools/build.ps1`)**: Strips CodeView `native.pdb_path` strings from public release builds while preserving `/GUARD:CF`, `+crt-static`, and full `debug = 2` symbols in `[profile.diagnostics]`.
- **All Consolidated Hyperport Reborn Features (v0.6.8)**: Early `Tier::Warm` (`>= 80%`) cold-mip evacuation & `submitahead` queue cap (`4`) on tight `<= 9 GiB` AMD GPUs; bounded 4,096-entry negative compute PSO cache (`0x80070057`); DLSS-G `0xbad00001` 5-failure / 15s circuit breaker; `os error 4551` 1-click PowerShell exclusion copy; per-launch `crashes.log` rotation & preserved `sessionPeakUsedMb`/`sessionMaxPressureLevel`; lazy commit pressure tiers (`Normal → Tight → Critical`); drained-queue `repromote_live_all()` with `15s → 30s → 60s → 120s` backoff; `3 GiB+` spill protection (4–16+ GB GPUs); `16 MiB / 8 ms` low-RAM `ramtrim`; `8s` DXCache retrims & RAM-scaled margins (`1/2/3 GiB`); native `TAAU` switch fix & unified **`MFG-Unlocker v1.8.2`**; `2×–6×` MFG (`DLSS-G`/`FSR`/`XeSS-FG`) & VRR (`vrr_mode`); DXR Tier 1.1 gating & multi-vendor NVIDIA/AMD/Intel parity (`FSR 4`, Arc atomic64); Hybrid P/E CPU scheduling, `vehlock` + `vehfree`, WDDM batching, and submit-ahead; quieted GFX10 descriptor-as-data skips; Royal Emerald & Obsidian Launcher/Portal UI (`logo-nobg.png` & `logo-bg.png`); 17 procedural WebAudio SFX voices + auto-ducked ambient music (`Emerald`/`Obsidian`/`Pulse`); zero-drop 500-row streaming Console; `F3` overlay screenshots; `.zip` / `MenyooDX12.dll` / load-ordered Mods Manager; and $0 Cloudflare Workers + D1 SQLite relay with crash-signature clustering & GitHub `HEAD` rate-limit fallback.

<img src="assets/emerald-divider.svg" alt="" width="100%" />

## Supported Hardware & Features

| Component | Support in Hyperport Reborn v0.6.8 |
| --- | --- |
| **CPUs** | **Intel** & **AMD** x64 (`SSE4.2`, `AVX`, `AVX2`, `FMA`, `BMI1`, `BMI2`, Hybrid P/E topology scheduling, `vehlock` + `vehfree`, WDDM batching & submit-ahead) |
| **GPUs** | **NVIDIA** (GTX 900/10/16 & RTX 20/30/40/50 + NVAPI CVV), **AMD Radeon** (Polaris, Vega & RDNA 1–4 + `FSR 4` model select), & **Intel Arc / Iris Xe / UHD** (`Arc` atomic64 + DXR Tier 1.1 gating) |
| **Graphics API & Memory** | **DirectX 12** + Agility SDK `1.620.2` + **Resizable BAR** + **4–16+ GB VRAM & WDDM Spill Recovery** (16/32 MiB pools, `ownedslab` slot reuse, staggered sparse unmap, DXCache/ramtrim) |
| **Upscalers & Neural Rendering** | **NVIDIA DLSS 310.9.16**, **Neural Rendering** (RTX 20–50), **Ray Reconstruction**, **AMD FidelityFX**, **Intel XeSS (`ID3D12PipelineLibrary` pre-warm + live `xefg` rebuild)**, & **Native TAAU** |
| **Frame Generation & VRR** | **`2×–6×` MFG** (`DLSS-G` / `FSR` / `XeSS-FG`), **`PresentQueue` + Smooth Frame Pacing**, **NVIDIA Reflex 2.0 & Frame Warp**, **G-SYNC / FreeSync / Adaptive Sync (`vrr_mode`)** |
| **Storage & Audio** | **Windows 11 `IoRing`** & **Windows 10 `Overlapped`** DirectStorage with **AVX2 `fast_bcpack` + persistent cache**, **64-bit XMA SIMD mixer**, plus Launcher **WebAudio SFX & Ambient Music** |
| **Captures, Mods & HUD** | **Fullscreen / Borderless / Windowed**, **`VI-Ultrawide`**, **`F9` Emerald Glass HUD (`75%–200%`)**, **`F3` PNG w/ Overlay**, & **`.zip` / `.asi` / `.dll` / `.vise` / Script / Audio / Preset Manager** |

<img src="assets/emerald-divider.svg" alt="" width="100%" />

## Quick Start

1. Download **`Hyperport-win64.zip`** from the repository's **Releases** page once published (verify optionally against `SHA256SUMS.txt`).
2. Extract into its own dedicated folder **outside** your game installation directory.
3. Launch **`HyperportLauncher.exe`** (automatically requests Administrator privileges for driver profiles and runtime setup).
4. Complete First-Run Setup:
   - Point **Game Folder** to your read-only game directory.
   - Install verified **Runtimes** in the **Runtimes** tab (SHA-256 verified via `get-runtimes.ps1`).
   - Run **Prepare Shaders** (`Full` recommended on initial setup).
5. Click **Play**. Saves, bindings, mods, and shader caches carry forward across updates cleanly.

---

## Default Hotkeys

| Key | Action | Customizable |
| --- | --- | --- |
| **`F3`** | Capture full-resolution lossless PNG screenshot with overlay (SDR & HDR10) | Yes (**Settings → Controls**) |
| **`F9`** | Toggle live Performance & Memory Overlay | Built-in |
| **`F10`** | Open in-game Graphics / Upscaler / FG settings menu (live sync with Launcher) | Built-in |
| **`F11`** | Toggle Launcher fullscreen mode | Built-in |

<img src="assets/emerald-divider.svg" alt="" width="100%" />

## Support Zetra (UPI)

If Hyperport Reborn helps your setup run smoother, you can support development directly via **UPI**:

- **UPI ID:** `mushi@junio` (`upi://pay?pa=mushi@junio&pn=Zetra&cu=INR`) — also available as a scannable QR inside **Launcher → Support Zetra**.

---

## Build From Source

**Prerequisites (Windows 10/11 x64):**
- Visual Studio 2022 Build Tools (`Desktop development with C++` + MSVC x64)
- Windows 10/11 SDK (with `dxc.exe`)
- Rust toolchain pinned in [`rust-toolchain.toml`](rust-toolchain.toml) (`1.98.1`, `x86_64-pc-windows-msvc`)
- Node.js 22+ & npm

```powershell
# Run full workspace build, tests, and stage into dist\Hyperport\
cmd /c 'call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && powershell -NoProfile -ExecutionPolicy Bypass -File tools\build.ps1'

# Package release ZIP + SHA256SUMS into dist\release\
powershell -NoProfile -ExecutionPolicy Bypass -File tools\package-release.ps1
```

---

## Repository Structure

```text
hyperport/
├── apps/hyperport-runtime/   # Hyperport.exe compatibility runtime, nvprofile, mods loader & CLI tools
├── assets/                   # Official Reborn logos & animated Emerald/Obsidian repository SVGs
├── crates/                   # Core PE, loader, HLE, DirectX 12 GPU, shader, audio & ultrawide crates
├── launcher/                 # Tauri v2 desktop launcher (Vite/TS + WebAudio + Rust backend)
├── shaders/                  # HLSL replacement shaders & DXC compile sources
├── scripts/                  # SHA-256 verified optional runtime downloader (get-runtimes.ps1)
├── tools/                    # Local release build & packaging scripts
├── third-party/              # Vendored C/C++ libraries (libdeflate, opus) & notices
└── docs/                     # Architecture, build reports, safety policies & release notes
```

---

## Documentation

- [Changelog & Release Archive](CHANGELOG.md)
- [Architecture Overview](docs/ARCHITECTURE.md)
- [Build & Test Report](docs/BUILD_AND_TEST.md)
- [Read-Only Game Protection Policy](docs/READ_ONLY_GAME_PROTECTION.md)
- [Known Limitations & Compatibility Notes](docs/KNOWN_LIMITATIONS.md)
- [Performance Methodology](docs/PERFORMANCE_RESULTS.md)
- [Contributing Guide](CONTRIBUTING.md) · [Security Policy](SECURITY.md)

---

## License & Attribution

Hyperport is free and open-source software licensed under the **GNU General Public License v3.0 or later ([`GPL-3.0-or-later`](LICENSE))**.  
See [`NOTICE`](NOTICE) and [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) for required copyright notices and third-party component licenses.
