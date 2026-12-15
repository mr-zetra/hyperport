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

| Component | Support in Hyperport v0.1.6 |
| --- | --- |
| **CPUs** | **Intel** & **AMD** x64 (`SSE4.2`, `AVX`, `AVX2`, `FMA`, `BMI1`, `BMI2`, Hybrid P/E, `insertq` thunks, parachute exception guards) |
| **GPUs** | **NVIDIA** (GTX & RTX), **AMD Radeon** (RDNA 1–4), & **Intel Arc / Xe** via DXGI discrete adapter selection |
| **Graphics API** | **DirectX 12** + Agility SDK `1.620.2` + **Resizable BAR** (`GPUUploadHeapSupported`) + `LARP_SUBMIT_AHEAD` queue threading |
| **Upscalers & Neural Rendering** | **NVIDIA DLSS 310.9.16**, **DLSS 5 Neural Rendering** (scale `100%`/`75%`/`50%`), **AMD FidelityFX 2.4.0**, **Intel XeSS 3.0.2**, & **Game Default (TAAU)** |
| **Frame Generation** | **2× Frame Generation** & **3×–6× Multi-Frame Generation** (`DLSS-G` / `FSR 2×` / `XeSS-FG 2×–4×`) + **NVIDIA Reflex / Anti-Lag** pacing |
| **Storage I/O** | **Windows 11 `IoRing`** & **Windows 10 `Overlapped`** async DirectStorage streaming across **NVMe, SATA SSD, and HDD** |
| **Captures, FOV & Display** | **Fullscreen / Borderless / Windowed**, **First-Person FOV (`70°–120°`)**, **`VI-Ultrawide v0.1.11`**, **`F9` Overlay Scaling (`75%–200%`)**, & **`F3` Lossless Screenshots** |
| **Launcher UX** | **Royal Green & Black** UI, `F11` fullscreen, Auto-Admin elevation, 12 languages, Discord RPC, Mods manager & GitHub Updater |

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

- [Changelog & Release Archive](CHANGELOG.md) ([`v0.1.6` Notes](docs/releases/v0.1.6.md))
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
