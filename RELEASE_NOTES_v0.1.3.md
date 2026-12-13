# HYPERPORT `v0.1.3` (Stable Release)

**Testing & Integration by Zetra (`mr-zetra`)**

> **Update & Cache Preservation:** Existing saves, controller/keyboard bindings, configurations, shader translations (`shaders`), DirectStorage caches, and compiled pipelines are preserved across updates. First launch after updating automatically prepares updated shaders before launching the game.

---

## Launcher (`HyperportLauncher.exe` v0.1.3)
- **Focused DirectX 12 + Resizable BAR Experience:**
  - Standardized on native **DirectX 12 + Resizable BAR (`GPUUploadHeapSupported`)**, removing experimental Vulkan/`vkd3d-proton` complexity and promotion checks.
  - Promoted **Resizable BAR (GPU Upload Heap)** to **Settings → Graphics** and added the live **`DX12 · ReBAR On/Off`** status chip on **Play**.
  - Enabled **Queue Submit-Ahead (`LARP_SUBMIT_AHEAD=1`)** by default (configurable under **Settings → Advanced → Engine & Performance Tuning**) alongside **Apply 30 FPS Setup** auto-configuration for ReBAR + DLSS Quality + FG (`2×–6×`).
- **Clean Session Logging & Diagnostics:**
  - Added per-launch log rotation (`launcher.log` -> `launcher.prev.log`) and scoped **Extract Errors** to the active session so resolved errors from older builds never pollute new error reports, while keeping full session logs in **Download Logs**.
  - Strictly windowed launcher (`HyperportLauncher.exe`) with runtime download/update checks (`D3D12 Agility SDK`, `DLSS`, `FSR`, `XeSS`, `Streamline`, `VC++ x64`), `VISE` plugin & native mod manager, older stable rollback support (`Game & Paths → Previous versions`), Discord Rich Presence (`gta6logo`), and 12-language localization.

## Client Runtime (`Hyperport.exe` v0.1.3)
- **DirectX 12 Pipeline, Compiler & Stutter Fixes:**
  - Direct D3D12 linking against Agility SDK `1.620.2` (`D3D12Core.dll`) with **4 KiB page-striped** `LARP_HEAP_DIRECT` tracking (~75–100% in-place direct VRAM writes in gameplay).
  - Fixed 16 GB PC pipeline compiler headroom throttling thresholds (`2 GiB commit` / `1.5 GiB physical RAM`, yielding immediately to urgent `REQUESTED` draw PSOs) to prevent multi-second `thin_wait_ms` / `pso_wait_ms` stalls on scene transitions.
  - Enabled **`LARP_SUBMIT_AHEAD=1`** by default to offload `ExecuteCommandLists` submission prep (`~8–11 ms/frame` in dense 7k–9k draw scenes) onto `larp-submit-ahead`.
- **Graphics, Display & Stability Consolidated (`rc1`–`rc.final`):**
  - Full **Windowed**, **Borderless Fullscreen**, and **Exclusive Fullscreen** support in `Hyperport.exe`.
  - Clean exit cleanup for `safe-mode.marker` so normal stops preserve full DXGI VRAM budgets and compiled PSO caches.
  - NVIDIA RTX 20/30/40/50 + Intel i5+ optimizations: clean `"Hyperport"` NVAPI driver profile (`0x001ABC0F`), Streamline `v2.14.16` duplicate-OTA log cleanup, `2×–6×` MFG alongside FSR/XeSS/Reflex, 3440×1440 / 5440×1440 ultrawide fixes, GPU TDR 10s safety checks, NVMe DirectStorage async queues, and F9 expanded performance overlay (`DX12 | ReBAR On/Off`).

## Contributors & Acknowledgments
- **Zetra (`mr-zetra`)** — Architecture, source integration, testing, and release maintenance
- **Special Thanks:** `skuza-oss/vodka`, `larpcity/larp`, `Androtim/MiniXS`
