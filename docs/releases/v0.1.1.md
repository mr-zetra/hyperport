# HYPERPORT v0.1.1 (Stable Release) — Powered by Zetra

## Launcher
- Unified top-deck windowed UI (`HyperportLauncher.exe`) with independent release versioning (`v0.1.1`) and client runtime versioning (`Hyperport.exe version --json`)
- Simultaneous **Latest Stable** and **Latest Test (RC 1–5)** release tracking from `mr-zetra/hyperport`, plus automatic **Tester Build** badge when local builds are ahead
- Built-in **What's New** panel (available both offline and via GitHub Release metadata)
- 1-click **3-Memory & Heap Allocation** controls (**Auto**, **2048 MB Balanced**, **1024 MB Compact**) plus **Virtual Memory Allocation** (`Auto`, `Balanced`, `High`)
- Added **Native 60 FPS Smooth** preset while keeping full support for DLSS, FSR, XeSS, Frame Generation (2x), and Multi Frame Generation (3x–4x / MFG)
- Automatic first-launch `prepare-shaders` before Play after any runtime update while preserving saves, settings, mods, and shader caches
- Added Visual C++ Redistributable x64 (`v14`), Vulkan Runtime (`vulkan-1.dll`), and pagefile commit checks to **PC Setup**

## Client Runtime
- Compact **32 MiB** `D3D12MA` texture heap slab sizing on 6–8 GB VRAM cards to reduce stranded `heaps' free space` and prevent shared system RAM spills
- Coordinated 3-memory tuning across **VRAM** (texture heap & mip retention), **RAM** (`mimalloc` purge delay), and **Virtual Memory** (`HYPERPORT_VIRTUAL_MEMORY` arena keep-pages)
- Live **`VM` commit counter** (`used / total GB`) in the F9 in-game performance overlay
- Tuned native frame pacing (`2.0 ms` spin-wait tail) for steadier 30/40/60 FPS caps without timer wake-up spikes

## Fixes & Optimizations
- Eliminated unnecessary 128 MiB slab over-allocation on 8 GB GPUs (`DXGI` budget stability)
- Fixed `query_client_version` JSON parsing (`version` field) and included `runtime-version.txt` + commit headroom telemetry inside `zip-logs` diagnostic bundles
- Added `tools/package-release.ps1` generating reproducible `Hyperport-win64.zip` + `SHA256SUMS.txt`

## Contributors
- **Zetra** ([mr-zetra](https://github.com/mr-zetra/hyperport)) — Build, integration, testing, and release packaging
- Special Thanks: **VODKA** (`skuza-oss/vodka`), **Larp** (`larpcity/larp`), **MiniXS** (`Androtim/MiniXS`), **PortWatch**
