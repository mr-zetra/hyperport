# HYPERPORT `v0.1.3-rc.final` (Final Test Release Candidate)

**Testing & Integration by Zetra (`mr-zetra`)**

> **Test Channel Notice:** `v0.1.3-rc.final` is the final `Test Builds (RC)` candidate prior to the `v0.1.3` stable release (`v0.1.2` remains current Latest Stable). Existing saves, configurations, shader caches, and compiled pipelines are preserved automatically across updates; first launch after updating prepares shaders cleanly.

---

## Launcher (`HyperportLauncher.exe` v0.1.3-rc.final)
- **Focused DirectX 12 + Resizable BAR Experience:**
  - Completely removed Vulkan API selection, `vkd3d-proton`, and LunarG Vulkan runtime checks to focus 100% on native **DirectX 12 + Resizable BAR (`GPUUploadHeapSupported`)**.
  - Promoted **Resizable BAR (GPU Upload Heap)** directly to **Settings → Graphics** and added a live **`DX12 · ReBAR On/Off`** status chip on **Play**.
  - Added **Queue Submit-Ahead (`LARP_SUBMIT_AHEAD`)** toggle under **Settings → Advanced → Engine & Performance Tuning** and auto-enabled Submit-Ahead + Resizable BAR (on supported GPUs) in the **Apply 30 FPS Setup** quick preset.
- **Clean Console Sessions & Telemetry:**
  - Clears the live Console buffer on every new **Play** / **Prepare Shaders** launch (while preserving persistent append logs in `launcher.log`) and stamps active `DirectX 12 | ReBAR` mode in the session header.

## Client Runtime (`Hyperport.exe` v0.1.3-rc.final)
- **DirectX 12 Pipeline & 4 KiB ReBAR Optimization:**
  - Direct D3D12 linking against Agility SDK `1.620.2` (`D3D12Core.dll`) with **4 KiB page-striped** `LARP_HEAP_DIRECT` tracking (raising in-place direct VRAM writes to ~68–73% during dense gameplay draws and 85–91% on buffer objects).
  - Live `DX12 | ReBAR On/Off` status row inside the expanded F9 performance overlay and startup console report.
- **v0.1.3 Consolidated Fixes:**
  - Windowed, Borderless Fullscreen, and Exclusive Fullscreen modes in `Hyperport.exe` (launcher strictly windowed), clean-exit `safe-mode.marker` cleanup, `2×–6×` MFG support alongside FSR/XeSS, 3 GiB PSO compiler commit headroom guard, TDR 10s safety checks, NVMe DirectStorage tuning, and Discord Rich Presence (`gta6logo`).

## Contributors & Acknowledgments
- **Zetra (`mr-zetra`)** — Architecture, integration, verification, and release maintenance
- **Special Thanks:** `skuza-oss/vodka`, `larpcity/larp`, `Androtim/MiniXS`
