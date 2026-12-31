<div align="center">

<p align="center">
  <img src="assets/logo-nobg.png" alt="Hyperport Reborn Emblem" width="168" height="168" />
</p>

# HYPERPORT REBORN — v0.7.2

**Universal Windows x64 DirectX 12 Compatibility Runtime, Desktop Command Workstation & $0 Serverless Cloud Telemetry**

[![GitHub Repository](https://img.shields.io/badge/GitHub-mr--zetra%2Fhyperport-059669?style=for-the-badge&logo=github)](https://github.com/mr-zetra/hyperport)
[![GTAHub Mirror](https://img.shields.io/badge/GTAHub-zetra__x%2Fhyperport-10b981?style=for-the-badge&logo=git)](https://git.gtahub.st/zetra_x/hyperport)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-062019?style=for-the-badge&logo=windows)](docs/BUILD_AND_TEST.md)
[![DirectX 12](https://img.shields.io/badge/API-DirectX%2012%20%2B%20ReBAR-065f46?style=for-the-badge)](docs/ARCHITECTURE.md)
[![Cloud Backend](https://img.shields.io/badge/Backend-Cloudflare%20Workers%20%2B%20D1-0b291f?style=for-the-badge&logo=cloudflare)](https://github.com/mr-zetra/hyperport)
[![License](https://img.shields.io/badge/License-GPL--3.0--or--later-16a34a?style=for-the-badge)](LICENSE)

*Created, Engineered & Maintained by [**Zetra (`mr-zetra`)**](https://github.com/mr-zetra)*

[GitHub Repo](https://github.com/mr-zetra/hyperport) · [GTAHub Mirror](https://git.gtahub.st/zetra_x/hyperport) · [Live Portal](https://hyperport-server.zetrax472.workers.dev) · [Platforms](docs/PLATFORM_SUPPORT.md) · [Changelog](CHANGELOG.md) · [Architecture](docs/ARCHITECTURE.md) · [Build Guide](docs/BUILD_AND_TEST.md) · [Report a Bug](.github/ISSUE_TEMPLATE/bug_report.yml)

</div>

<img src="assets/emerald-divider.svg" alt="" width="100%" />

## Overview

**Hyperport Reborn** pairs a high-efficiency Windows x64 DirectX 12 compatibility runtime (**`Hyperport.exe`**) with a redesigned **Royal Emerald & Obsidian Clay/Glassmorphism** Tauri v2 workstation (**`HyperportLauncher.exe`**) and a **$0 Cloudflare Workers + D1 SQLite** cloud telemetry relay.

Your original game installation remains **100% read-only** while translated DXIL shaders, pipeline caches, saves, bindings, load-ordered mods, presets, custom audio packs, and full session diagnostics run cleanly outside the game folder.

<div align="center">
  <img src="assets/arch-pipeline.svg" alt="Hyperport Reborn 3-Tier & Cloud Relay Architecture" width="100%" />
</div>

<img src="assets/emerald-divider.svg" alt="" width="100%" />

### What's New in v0.7.2 — Hyperport Reborn (New Year Special 2027)

- **Universal Anti-Ghosting & FSR-FG Driving Fix (`dlssfg.rs`, `xefg.rs`, `fg_artifact_guards`)**: Full-frame `NaN`/`Inf`/`> 4096` velocity-spike MV sanitization inside the existing GPU compute pass (zero extra barriers), DLSS-G & XeSS-FG finite/epoch/hitch parity, and 3-part-synced Experimental **`fg_artifact_guards`** (`balanced` default / `off` / `strict` + 12 locales).
- **Grand Experimental Platform Matrix (`docs/PLATFORM_SUPPORT.md`)**: Tier-1 **Windows `x64`** hardened builds, **EXPERIMENTAL** **Linux (Proton/Wine/VKD3D-Proton)** launcher (`scripts/launch-linux-experimental.sh`), **EXPERIMENTAL** **Windows `ARM64` (WoA/Prism)** guidance, and honest `x86` 32-bit `4 GiB` VA explanation.
- **Full Historical What's New Timeline Preserved**: Keeps **every release entry from `v0.4.8` through `v0.7.2`** browsable inside the Launcher alongside the consolidated `v0.7.2` overview.
- **All `v0.7.1` Memory, Safety & `15×` Leaner Cloudflare D1 Upgrades**: Early `Tier::Warm` cold-mip trimming across **all `<= 9 GiB` GPUs**, `1.5 GiB` RAM hysteresis, Anti-Lag 2 `GetModuleHandleExW` ownership guard, `fp8_wmma_allowed` spoof guard, opt-in **`rt_safe_opaque`**, per-session `launcher.log` rotation, stale `vram-observed.json` cleanup, accurate `Avg FPS` Frame Time, diff-gated `saveConfig()`, single canonical logo cleanup, and migration `0003` + `120 s` upsert coalescing + `90 s` heartbeats + per-instance crash dedup.

<img src="assets/emerald-divider.svg" alt="" width="100%" />

## Supported Hardware & Features

| Component | Support in Hyperport Reborn v0.7.2 |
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
