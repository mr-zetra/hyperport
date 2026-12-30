<div align="center">

<p align="center">
  <img src="assets/logo-nobg.png" alt="Hyperport Reborn Emblem" width="168" height="168" />
</p>

# HYPERPORT REBORN — v0.6.31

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

## What's New in v0.6.31 — Hyperport Reborn (`v0.6.3 → v0.6.31`)

- **Quiet Known Descriptor-as-Data Compute Skips (`pipeline.rs`)**: Demoted the 5 known optional GFX10 compute shaders (`a descriptor read only as data is not supported` after measured-descriptor retry) from `WARN` to `DEBUG`, eliminating false `runtime-error` Discord alerts across RTX 3060, RTX 5090, RX 7600, and Arc B580 while keeping real translation failures at `WARN`.
- **DMCA Hygiene Scrub (`shaders/disabled/foliage_mesh_common.hlsli`)**: Removed the remaining commercial title reference from shader comments (verified across all 1,317 tracked files; zero leaked webhooks or `portwatch` strings).
- **Standalone `hyperport-server` Git Commit**: Initialized clean version control in `hyperport-server` excluding build outputs and secrets.

### Highlights Included from v0.6.3 (`v0.6.2 → v0.6.3`)

- **Residency Recovery Backoff & XeSS Pre-Switch Relief (`poolheap`, `xess`)**: Added before/after `shared_used` measurement with **`15s → 30s → 60s → 120s`** exponential backoff to eliminate repeated queue-draining `Evict`/`MakeResident` stalls when 8 GB VRAM is physically saturated, and trimmed spare caches ahead of `XeSS` context allocation.
- **Faster Low-RAM DXCache Trimming & Honest Spill Telemetry (`drivercache`, `cardmem`)**: Lowered low-RAM DXCache retrim cooldown (`12s → 8s`) and ensured `vram-observed.json` records active WDDM spill pressure (`>= 512 MiB` shared + `>= 85%` budget) instead of `maxPressureLevel: 0`.
- **Clean Shader-Prepare Telemetry Isolation (`launcher/src/main.ts`)**: Prevented `shader-prepare` Discord reports from carrying stale `Avg FPS` / `1% Low` metrics or prior play-session `launcher.log` error lines.

### Highlights Included from v0.6.2 (`v0.6.1 → v0.6.2`)

- **Official Reborn Branding & Portal Redesign**: Unified launcher UI, executable icons (`logo-bg.png` → `icon.ico`), website portal (`logo-nobg.png` + `logo-banner.jpg`), and repository docs around the crisp true-alpha **`logo-nobg.png`** emblem with zero mixed legacy logos.
- **Studio Procedural WebAudio & Presets (`launcher/src/audio.ts`)**: Upgraded to 17 distinct filtered WebAudio SFX voices (`hover`, `tab`, `toggleOn`/`Off`, `slider`, `save`, `copy`, `launch`, `ready`, `cancel`, `error`, `modalOpen`/`Close`, `update`, etc.), dual independent SFX/Music volume, and selectable **Emerald / Obsidian / Pulse** ambient presets.
- **MFG-Unlocker v1.8.2 & Streamline Log Hygiene (`scripts`, `runtimes.rs`, `streamline.rs`, 12 locales)**: Unified all pins onto **`dashdogy/MFG-Unlocker v1.8.2`** (SHA-256 verified) and added atomic cooldown deduplication for repetitive Streamline `0xbad00001` / `manageVRAM` burst storms.
- **Actionable Discord-Reported Diagnostics (`launcher/src/main.ts`)**: Added clear recovery guidance for Windows App Control (`os error 4551`) and GPUs lacking D3D12 Enhanced Barriers (`0x887A0004`, e.g. Polaris RX 570 / older Intel iGPUs).
- **Load-Balanced Cloudflare Workers + D1 Backend**: Switched to single-roundtrip `DB.batch()` queries, 10s edge stats caching, 10-minute throttled session cleanup, automatic HTTP `429 Retry-After` webhook retries, and a private scheduled real-member Discord monitor (strictly secret-configured).

### Highlights Included from v0.6.1 (`v0.6.0 → v0.6.1`)

- **Fixed Native TAAU Switch 5 FPS Lockup (`dlssfg`, `dlss`)**: Stopped DLSS Frame Generation from holding Streamline VRAM (`no_inputs`) across `XeSS/DLSS/FSR → Game Default (TAAU)` transitions by checking `!dlss::on()` in `dlssfg::wanted()`, tightening `retain_when_off()` bounds, and calling `dlssfg::on_upscaler_switching()` + `cardmem::trim::trim_now_for_switch()` before native render target allocation.
- **Active WDDM Shared-VRAM Recovery Across 4–16+ GB GPUs (`poolheap`, `host`, `residency_priority`, `cardmem`)**: Wired drained-queue `repromote_live_all()` (`Evict` + `MakeResident`) behind `Host::settle()`, reduced repromotion cooldown (`60s → 15s`), extended `WddmSpillGuard` to `>= 3 GiB` GPUs (covering 4–6 GB cards too), and lowered spill guard thresholds (`512 MiB` shared & `85%` budget).
- **Accelerated DXCache / Low-RAM Relief (`drivercache`, `ramtrim`)**: Cut physical RAM pressure retrim cooldown from `25s` to `12s` and added `16 MiB` slices with `8 ms` step budgets under `< 2 GiB` free RAM (`acute_pressure`).
- **Launcher Telemetry & UI Polish (`launcher`, `hyperport-server`, `larp-hle`)**: Fixed Tauri v2 `fps_1low` (`onePercentLow`) parameter binding (`null` bug), switched `fpsAvg` from tail-only to true session mean with 1-decimal rounding, added low-FPS detection on session exit, and fixed the stale F10 `"System page"` → `"Runtimes page"` hint.

### Highlights Included from v0.6.0 — Hyperport Reborn

- **New Visual Identity & Audio Workstation**: Integrated the new Hyperport Reborn emblem and crest across the Launcher UI, Windows taskbar icons, GitHub/GTAHub branding, and static portal, paired with **procedural Web Audio UI SFX** (ON by default) and toggleable **Ambient Synth Music** (OFF by default) with a live volume slider.
- **100% Hardware Fidelity & External Driver Profile**: Defaulted first-run profiles to full **Series X** quality with native mip LOD clarity (`HYPERPORT_ADAPTIVE_MIP_DROP` opt-in only), ranked discrete NVIDIA/AMD/Intel GPUs fairly by VRAM (`Why::DiscreteHighPerformance`), and isolated NVIDIA driver profile updates into `apps/hyperport-runtime/src/nvprofile.rs`.
- **Non-DXR Multi-GPU, Sparse & FG Stability**: Gated DXR ray-tracing shader replacements behind DXR Tier 1.1 hardware checks (`0x80070057` fix on GTX 10/16 & RX 5000), staggered sparse memory unmapping (`idle_unmap_cap`), validated Streamline `HUDLessColor` dimensions at 4K, and added automatic 8 GB 4K secondary LOD protection when manual bias is unset.
- **F3 Screenshots, Alt-Tab & Capture Stability**: Added `WM_KEYDOWN` `F3` overlay capture alongside game-input polling, extended PNG readback timeout to 5 s, added `WM_ACTIVATEAPP` topmost release for Snipping Tool / OBS / Alt-Tab, and yielded on `DXGI_STATUS_OCCLUDED`.
- **Unlimited Console & Expanded Mods Workstation**: Eliminated early-line truncation with a zero-drop streaming Console (500-row smooth DOM window + `Top (#1)` / `Earlier` / `Newer` / `Latest`), `.zip` mod archive extraction, automatic proxy `dxgi.dll` rename to `MenyooDX12.dll`, `.hyperport-mod-order.json` load-order controls, duplicate/ASI-host conflict detection, and drag-and-drop installs.
- **$0 Serverless Cloud Telemetry**: Replaced retired hosting with Cloudflare Workers + D1 SQLite and automatic multipart Discord `.zip` diagnostics for `shader-prepare`, `session`, `low-perf`, `low-spec`, `runtime-error`, and `crash` events.

<img src="assets/emerald-divider.svg" alt="" width="100%" />

## Supported Hardware & Features

| Component | Support in Hyperport Reborn v0.6.31 |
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
