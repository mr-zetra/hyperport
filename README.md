<div align="center">

<img src="launcher/src-tauri/icons/128x128.png" alt="Hyperport Logo" width="88" height="88" />

# HYPERPORT

**Universal Windows x64 Compatibility Runtime & Desktop Launcher**

[![Latest Release](https://img.shields.io/github/v/release/mr-zetra/hyperport?label=Latest%20Release&color=10b981&style=for-the-badge)](https://github.com/mr-zetra/hyperport/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/mr-zetra/hyperport/total?color=059669&style=for-the-badge)](https://github.com/mr-zetra/hyperport/releases)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20x64-0f172a?style=for-the-badge&logo=windows)](https://github.com/mr-zetra/hyperport/releases)
[![API](https://img.shields.io/badge/Graphics-DirectX%2012%20%2B%20ReBAR-065f46?style=for-the-badge)](docs/ARCHITECTURE.md)
[![License](https://img.shields.io/badge/License-GPL--3.0--or--later-16a34a?style=for-the-badge)](LICENSE)

*Built and maintained by [**Zetra (`mr-zetra`)**](https://github.com/mr-zetra)*

[Download Latest Release](https://github.com/mr-zetra/hyperport/releases/latest) · [Changelog](CHANGELOG.md) · [Architecture](docs/ARCHITECTURE.md) · [Build Guide](docs/BUILD_AND_TEST.md) · [Report a Bug](.github/ISSUE_TEMPLATE/bug_report.yml)

</div>

---

## Overview

**Hyperport** is a dual-binary Windows x64 compatibility runtime (**`Hyperport.exe`**) and Tauri v2 desktop workstation launcher (**`HyperportLauncher.exe`**) built on Rust and DirectX 12. It keeps your original game installation **100% read-only** while isolating caches, shader translations, pipelines, saves, bindings, mods, and logs outside the game directory.

---

## Supported Hardware & Features

| Component | Support in Hyperport v0.6.0 Reborn |
| --- | --- |
| **CPUs** | **Intel** & **AMD** x64 (`SSE4.2`, `AVX`, `AVX2`, `FMA`, `BMI1`, `BMI2`, Hybrid P/Ring-E topology scheduling, `LARP_WDDM_BATCH` submit-ahead, `LARP_PHASE_QUEUE_WAIT`, `LARP_THROTTLE_D3D_BG`) |
| **GPUs** | **NVIDIA** (GTX 900/10/16 & RTX 20/30/40/50 + `LARP_CVV` + PCI Preset K), **AMD Radeon** (Polaris, Vega & RDNA 1–4 + `LARP_FSR4_MODEL`), & **Intel Arc / Iris Xe / UHD** (`LARP_ARC_ATOMIC64`) |
| **Graphics API & Memory** | **DirectX 12** + Agility SDK `1.620.2` + **Resizable BAR** + **4–16+ GB VRAM & WDDM Spill Recovery** (`repromote_live_all`, 16/32 MiB D3D12MA blocks, `LARP_COPY_SLAB_REUSE`, 0.5 s sparse unmap, wait-free BLAS compaction, DXCache/DStorage trim) |
| **Upscalers & Neural Rendering** | **NVIDIA DLSS 310.9.16**, **DLSS 5 Neural Rendering Ultra** (RTX 20–50), **Ray Reconstruction & RT Ultra**, **AMD FidelityFX 2.4.0**, **Intel XeSS 3.0.2**, & **30–60+ FPS Native TAAU** |
| **Frame Generation & VRR** | **90–120+ FPS (`2×–6×` MFG)** (`DLSS-G` / `FSR` / `XeSS-FG`), **`PresentQueue` + Smooth Frame Pacing**, **NVIDIA Reflex 2.0 & Frame Warp**, **G-SYNC / FreeSync / Adaptive Sync (`vrr_mode`)**, & **`120 FPS` cap** |
| **Storage & Audio** | **Windows 11 `IoRing`** & **Windows 10 `Overlapped`** DirectStorage with **GhostFilter + NVTEX1 bypass + AVX2 `fast_bcpack` + persistent 8 GiB plain-ZLIB cache** & **64-bit XMA SIMD mixer** |
| **Captures, FOV & Display** | **Fullscreen / Borderless / Windowed**, **Auto + Ultrawide**, **First-Person FOV (`70°–120°`)**, **`VI-Ultrawide v0.1.11`**, **Swapped Mouse (`SM_SWAPBUTTON`)**, **`F9` Zetra Glass HUD (`75%–200%`)**, & **`F3` PNG** |
| **Launcher & Server** | **New Emerald `H` Logo & Forest Green / Obsidian Clay/Glassmorphism UI**, `/DEPENDENTLOADFLAG:0x800` DLL hardening, Auto-Admin elevation, Main Server telemetry/bug portal, **Clear Cache**, 12 locales & Auto-Updater |

---

## Quick Start

1. Download **`Hyperport-win64.zip`** from the [**Latest Release**](https://github.com/mr-zetra/hyperport/releases/latest) (verify optionally against `SHA256SUMS.txt`).
2. Extract into its own dedicated folder **outside** your game installation folder.
3. Launch **`HyperportLauncher.exe`** (automatically requests Administrator privileges for driver profiles and runtime setup).
4. Complete First-Run Setup:
   - Point **Game Directory** to your read-only game folder.
   - Install verified **Runtimes** in the **Runtimes** tab (uses `get-runtimes.ps1` with SHA-256 verification).
   - Run **Prepare Shaders** before first launch (`Full` recommended on initial setup).
5. Click **Play**. Compatible saves, bindings, and shader caches carry forward across updates.

---

## Default In-App Hotkeys

| Key | Action | Customizable |
| --- | --- | --- |
| **`F3`** | Save full-resolution lossless PNG screenshot (SDR & HDR10) | Yes (**Settings → Keybinds**) |
| **`F9`** | Toggle live Performance & Memory Overlay | Built-in |
| **`F10`** | Open in-game Graphics / Upscaler / FG settings menu (syncs live with Launcher) | Built-in |
| **`F11`** | Toggle Launcher fullscreen mode | Built-in |
---

## Support Zetra (UPI)

If Hyperport helped you run or test the title smoothly, you can support ongoing development directly via **UPI**:

- **UPI ID:** `mushi@junio` (`upi://pay?pa=mushi@junio&pn=Zetra&cu=INR`)

<p align="center">
  <img src="docs/upi_qr.jpeg" alt="UPI QR — mushi@junio" width="220" />
</p>

---

github.com/mr-zetra/hyperport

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
├── apps/hyperport-runtime/   # Hyperport.exe compatibility runtime & CLI tools
├── crates/                   # Core PE, loader, HLE, DirectX 12 GPU, shader, audio & ultrawide crates
├── launcher/                 # Tauri v2 desktop launcher (Vite/TS UI + Rust backend)
├── shaders/                  # HLSL replacement shaders & DXC compile sources
├── scripts/                  # SHA-256 verified optional runtime downloader (get-runtimes.ps1)
├── tools/                    # Local release build & packaging scripts
├── third-party/              # Vendored C/C++ libraries (libdeflate, opus) & notices
└── docs/                     # Architecture, build reports, safety policies & release notes
```

---

## Documentation

- [Changelog & Release Archive](CHANGELOG.md) ([`v0.3.3` Notes](docs/releases/v0.3.3.md) · [`v0.3.2` Notes](docs/releases/v0.3.2.md) · [`v0.3.1` Notes](docs/releases/v0.3.1.md) · [`v0.3.0` Notes](docs/releases/v0.3.0.md) · [`v0.2.8` Notes](docs/releases/v0.2.8.md) · [`v0.2.7` Notes](docs/releases/v0.2.7.md) · [`v0.2.6` Notes](docs/releases/v0.2.6.md) · [`v0.2.5` Notes](docs/releases/v0.2.5.md) · [`v0.2.0` Notes](docs/releases/v0.2.0.md))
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
