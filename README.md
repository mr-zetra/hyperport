<div align="center">

<p align="center">
  <img src="assets/logo-nobg.png" alt="Hyperport Reborn Emblem" width="168" height="168" />
</p>

# HYPERPORT REBORN — v0.7.5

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

### What's New in v0.7.5 — Hyperport Reborn (New Year Special 2027)

- **Tight Replacement Switch Isolation Fix (`poolheap.rs`)**: Gated `isolate_tiled_conflicts()` during tight live pool replacements (`>= 82%` VRAM budget or `>= 256 MiB` excess `shared_spill()`), stopping `isolated=144` (`1,822 MB`) extra-heap allocations that spiked Streamline to `7,485 / 6,901 MB` (`5.1–5.4 FPS` dip on `dlss → fsr` / `xess → TAAU`).
- **Complete `shared_spill()` Migration (`poolheap.rs`, `cardmem/trim.rs`, `dlss/nr.rs`)**: Eliminated the last 6 raw `shared_used()` pressure gates (`poolheap.rs` ×4, `trim.rs` ×1, `nr.rs` ×1) so Windows 11 WDDM 3.2 `NonLocal` baseline (`1.1–1.3 GiB`) stops triggering false throttling and NR pauses.
- **10 GB DXCache Zero-New-View Rescan Fix (`drivercache.rs`)**: Raised max retrim cooldown to `15 min`, jumped straight to `10–15 min` on slow empty passes for `>= 8 GiB` mapped caches, tracked empty-view streaks, and stamped `look` passes `>= 4 GiB` so `look 5` no longer triggers a `2,024 ms` rescan 31 s later.
- **FSR 3.1.6 `HUDLess` Color Integration (`fsrfg.rs`, `dlssfg.rs`)**: Passed clean pre-overlay `pictures.kept` (`STATE_COMPUTE_READ`) into `ffxConfigureDescFrameGeneration.hudless` whenever `planes_over > 0` (`LARP_FSR_FG_HUDLESS=0` opts out), logging `hudless=true/false` on first frame.
- **Honest `commit_pressure` Trigger & Debounce + Full `v0.1.0` → `v0.7.5` History (`commit_pressure.rs`, `settings.rs`, `launcher/src/main.ts`)**: Classified `physical RAM low` vs `commit headroom low` accurately with `ram_free_mib`/`ram_total_mib`, added 2-sample physical-RAM debounce (`< 512 MiB` emergency stays immediate), removed duplicate unreachable arms at `settings.rs:576–577`, and preserved **44 unique release entries (`v0.1.0` → `v0.7.5`)** inside What's New.

<img src="assets/emerald-divider.svg" alt="" width="100%" />

### Earlier Highlight — v0.7.4

- **Baseline-Relative Shared Memory Spill (`cardmem.rs`, 7 Subsystems)**: Fixed Windows 11 WDDM 3.2 `NonLocal` baseline (`1.1–1.3 GiB`) falsely triggering spill throttling across `cardmem.rs`, `placeline.rs`, `trim.rs`, `mips.rs`, `poolheap.rs`, `host.rs`, and `dlssfg.rs` by tracking excess `cardmem::shared_spill()`.
- **Neural Rendering Unblocked + Auto-Scale (`dlss/nr.rs`)**: Removed the permanent `shared_used >= 512 MiB` hard block, added automatic `100% → 75% → 50%` resolution scaling on `≤ 10 GiB` GPUs, and displayed exact VRAM headroom/auto-scale reasons inside F10.
- **Proactive Compact Switch Layout (`poolheap.rs`)**: Selected compact tiled layout *before* `try_layout()` during tight live pool replacements (fixing the `3.5–7.0 FPS` lock on `dlss → xess` / `xess → TAAU` switches caused by `1,822 MB` isolated + `757 MB` tiled double-allocations).
- **FSR 2× Driving Anti-Ghosting & Streamline Thread-Safety (`dlssfg.rs`, `fsrfg.rs`, `streamline.rs`)**: Tightened `fg_artifact_guards` resets (`65 ms` balanced / `48 ms` strict) and proportional `65%`/`50%` MV spike clamping, enforced present-thread affinity on `slDLSSGGetState`, deduplicated `slDLSSGSetOptions()` per Reflex frame, and calmed `14×` DLSS-G re-arm churn (`180` presents / `30 s` cooldown).
- **Observable Experimental UI, Polaris Check & Full `v0.1.0` → `v0.7.4` History**: Wired live F10 status + `INFO` logs for `rt_safe_opaque` and `fg_artifact_guards`, added pre-DX12-Ultimate **Enhanced Barriers** pre-flight guidance (`0x887A0004`), preserved **43 unique release entries (`v0.1.0` → `v0.7.4`)** inside the Launcher What's New timeline, and deployed **Cloudflare Worker `v0.7.4`** (`4-min` coalescing + exact crash-signature bucketing).

<img src="assets/emerald-divider.svg" alt="" width="100%" />

## Supported Hardware & Features

| Component | Support in Hyperport Reborn v0.7.5 |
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
