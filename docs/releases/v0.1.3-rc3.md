# HYPERPORT `v0.1.3-rc3` (Test Pre-Release RC3)

**Testing & Integration by Zetra (`mr-zetra`)**

> **Test Channel Notice:** `v0.1.3-rc3` is a Pre-Release build for `Test Builds (RC 1–5)` validation. `v0.1.2` remains the current **Latest Stable** release. Existing saves, configurations, shader caches, and compiled pipelines are preserved automatically when updating; first launch after updating automatically prepares shaders cleanly.

---

## Launcher (`HyperportLauncher.exe` v0.1.3-rc.3)
- **Graphics API & Resizable BAR Visibility:**
  - Promoted **Graphics API** (`DirectX 12 (Primary)` / `Vulkan (Experimental)`) and **Resizable BAR (`GPUUploadHeapSupported`)** controls directly into **Settings → Graphics** so they are easy to toggle alongside display and resolution options.
  - Added a live **API · ReBAR** status chip to the **Play** footer bar (clicking jumps straight to **Settings → Graphics**).
  - Passes active Graphics API, `vkd3d-proton` path, Virtual Memory allocation, and Resizable BAR flags into **Prepare Shaders** as well as **Play**.
- **Downloadable `vkd3d-proton 3.2` Runtime Package:**
  - Added **`vkd3d-proton 3.2 (Vulkan API)`** (`HansKristian-Work/vkd3d-proton`) to **Runtimes** with automatic `.tar.zst` extraction, SHA-256 verification, upstream **Check Runtime Updates** support, and one-click install callouts in **Play** / **Settings → Graphics** when **Vulkan (Experimental)** is chosen without `d3d12.dll` present.
- **Clean Console Sessions:**
  - Clears the live **Console** buffer when starting a fresh **Play** or **Prepare Shaders** run (while preserving persistent append history in `launcher.log`) and stamps active **API** and **ReBAR** mode into each session header.

## Client Runtime (`Hyperport.exe` v0.1.3-rc.3)
- **Genuine Experimental Vulkan 1.4 Execution (`vkd3d-proton`):**
  - Switched MSVC linkage of `d3d12.dll` to `/DELAYLOAD:d3d12.dll` (`delayimp.lib`) so selecting **Vulkan (Experimental)** preloads `vkd3d-proton/d3d12core.dll` and `vkd3d-proton/d3d12.dll` before device creation (`DirectX 12 Primary` remains untouched as the default).
  - Configures `VKD3D_SHADER_CACHE_PATH` (`cache/vkd3d`), `VKD3D_CONFIG=dxr11` + `pipeline_library_app_cache`, and isolated per-host pipeline blob directories on Windows when running via `vkd3d-proton`.
  - Safely skips incompatible Streamline DX12 proxy hooks and raw NVAPI Reflex COM pointer calls when running via Windows `vkd3d-proton`.
- **Resizable BAR & Stutter Optimization:**
  - Refined `LARP_HEAP_DIRECT` (`heapfeed::direct`) tracking granularity from 64 KiB stripes to **4 KiB page-sized stripes** (16× finer conflict tracking) to minimize false in-flight collisions and copy-queue fallbacks.
- **F9 Performance Overlay & Telemetry:**
  - Added a compact **`API | ReBAR`** status row inside the expanded F9 performance overlay and startup console report showing the exact active graphics backend (`DX12` vs `VK`) and Resizable BAR state.

## Fixes & Optimizations
- Resolves Vulkan mode previously bridging through Microsoft DirectX 12 when `Vulkan (Experimental)` was selected.
- Resolves `vkd3d-proton` compatibility hazards with DX12-only Streamline/NVAPI device hooks during Experimental Vulkan testing.
- Surfaces live ReBAR state clearly across the launcher UI, runtime logs, and in-game F9 overlay, and reduces copy-queue fallback contention on ReBAR-capable NVIDIA RTX GPUs.

## Contributors & Acknowledgments
- **Zetra (`mr-zetra`)** — Architecture, integration, verification, and release maintenance
- **Special Thanks:** `skuza-oss/vodka`, `larpcity/larp`, `Androtim/MiniXS`, `HansKristian-Work/vkd3d-proton`
