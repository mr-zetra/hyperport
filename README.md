<div align="center">

<p align="center">
  <img src="assets/logo-nobg.png" alt="Hyperport Reborn Emblem" width="168" height="168" />
</p>

# HYPERPORT REBORN — v0.6.6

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

### What's New in v0.6.6 — Hyperport Reborn

- **RDNA3 / RX 7600 Queue-Depth Pressure Cap (`vendor.rs`, `submitahead.rs`)**: Caps queued `submitahead` flights at `4` when tight `<= 9 GiB` AMD GPUs reach `Tier::Warm` (`>= 80%` VRAM) so slow mesh/compute batches cannot pile up into TDR hangs.
- **REA-Verified Binary Hardening (`.cargo/config.toml`, `Cargo.toml`)**: Enabled Windows Control Flow Guard (`/GUARD:CF`) and stripped public CodeView PDB paths (`debug = false`, `strip = "symbols"`) from both release executables (diagnostics profile retains full symbols).
- **1-Click `os error 4551` Exclusion Recovery (`launcher/src/main.ts`)**: Added a **Copy Exclusion Command** button directly on Windows App Control notices to copy the exact `Add-MpPreference -ExclusionPath` PowerShell command.

### Highlights Included from Recent Updates

- **Early 8 GB AMD / RX 7600 VRAM Relief (`cardmem/trim.rs`)**: Evacuates cold mips at `Tier::Warm` (`>= 80%`) on `<= 9 GiB` AMD GPUs ahead of WDDM spillover to keep cards below `103%` saturation.
- **Negative Compute PSO Cache (`pipeline/host.rs`)**: Caches permanently refused `0x80070057` (`E_INVALIDARG`) compute PSOs (up to 4,096 entries) so GTX 1660 Ti / Turing GPUs skip driver retries in `< 1 µs`.
- **DLSS-G `0xbad00001` Circuit Breaker (`streamline.rs`, `dlssfg.rs`)**: Trips after 5 evaluate failures within 15s, cleanly disabling DLSS-G and freeing VRAM instead of looping indefinitely.
- **Clean Session Telemetry & RAM-Scaled DXCache (`process.rs`, `vram.rs`, `cardmem/observed.rs`, `drivercache.rs`)**: Rotates `crashes.log` per play launch, preserves `sessionPeakUsedMb` / `sessionMaxPressureLevel` across upscaler switches, and scales DXCache RAM margins (`1 / 2 / 3 GiB`) by system RAM.
- **Auto-Ducked Ambient Music & Cloud Crash Grouping (`audio.ts`, `worker.js`)**: Smoothly ducks Launcher music during gameplay and adds `Top Crash Signatures (24h)` clustering to the Cloudflare Worker private monitor.

### Included Hyperport Reborn Core Features

- **Core Runtime, Memory & VRAM Recovery**: Lazy virtual-memory commit pressure handling (`Normal → Tight → Critical`), full-pool WDDM shared-VRAM recovery (`repromote_live_all()` with `15s → 30s → 60s → 120s` exponential backoff), `3 GiB+` spill protection covering 4–16+ GB GPUs, `16 MiB / 8 ms` low-RAM `ramtrim` slices, faster `8s` `drivercache` pressure retrims, and XeSS pre-switch cache trimming.
- **Native Switching, Upscalers & Frame Generation (`2×–6×` MFG)**: Eliminated the native `TAAU` switch lockup when leaving `DLSS`/`FSR`/`XeSS`, freed idle FG buffers during transitions, unified **`MFG-Unlocker v1.8.2`** (SHA-256 verified), skipped redundant `slDLSSGSetOptions(Off)` calls on already-off states, rate-limited Streamline `0xbad00001` / `manageVRAM` bursts, validated `HUDLessColor` dimensions, and refined `PresentQueue` + smooth frame pacing & VRR (`vrr_mode`).
- **100% Hardware Fidelity & Multi-Vendor GPU/CPU Support**: Full Series X visual fidelity with native mip LOD clarity, fair VRAM-based GPU ranking, DXR Tier 1.1 gating for GTX 10/16 & RX 5000 (`0x80070057` fix), multi-vendor tuning across NVIDIA (GTX 900–RTX 50), AMD Radeon (Polaris/Vega/RDNA 1–4 + `FSR 4`), and Intel (Arc/Iris Xe/UHD), plus Hybrid P/E CPU scheduling, `vehlock` + `vehfree`, WDDM batching, and submit-ahead.
- **Quiet Diagnostics, Stability & Clean Telemetry**: Fixed the `inline_v2` legacy pipeline fingerprint test, demoted known optional GFX10 `a descriptor read only as data` compute skips to `DEBUG`, coalesced streaming `title memory by address` uncopied-page fault warnings (1st at `WARN`, repeats summarized at `DEBUG`), eliminated stale `shader-prepare` telemetry carry-over, and fixed Tauri `fps1Low` (`onePercentLow`) and true session-mean `fpsAvg` reporting.
- **Official Reborn UI, Studio WebAudio & Branding**: Redesigned Launcher and web portal in **Royal Emerald & Obsidian** clay/glass styling using unified true-alpha **`logo-nobg.png`** & **`logo-bg.png`** assets, upgraded procedural WebAudio with **17 distinct SFX voices**, dual independent SFX/Music volume controls, and **Emerald / Obsidian / Pulse** ambient presets, plus actionable `os error 4551` & `0x887A0004` diagnostics.
- **Zero-Drop Console, F3 Screenshots & Expanded Mods Manager**: Eliminated early log truncation with a smooth 500-row streaming Console (`Top (#1)` / `Earlier` / `Newer` / `Latest`), added `WM_KEYDOWN` `F3` overlay screenshots with 5 s readback timeout, fixed Alt-Tab / `DXGI_STATUS_OCCLUDED` behavior, and added `.zip` mod extraction, automatic proxy `dxgi.dll` → `MenyooDX12.dll` handling, `.hyperport-mod-order.json` load ordering, conflict detection, and drag-and-drop installs.
- **Cloudflare Workers + D1 Backend & Mirror Reliability**: Global HTTPS Cloudflare Workers + D1 SQLite relay featuring `DB.batch()` queries, 10s edge stats caching, 5-minute D1-backed release caching with GitHub HTML `HEAD` rate-limit fallback (eliminating false `GitHub: DOWN` monitor status), HTTP `429 Retry-After` retries, automatic multipart Discord ZIP diagnostics, and clean source/DMCA hygiene.

img src="assets/emerald-divider.svg" alt="" width="100%" />

## Supported Hardware & Features

| Component | Support in Hyperport Reborn v0.6.6 |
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
