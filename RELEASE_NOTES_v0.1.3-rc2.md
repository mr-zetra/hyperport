# HYPERPORT `v0.1.3-rc2` (Test Pre-Release RC2)

**Testing & Integration by Zetra (`mr-zetra`)**

> **Test Channel Notice:** `v0.1.3-rc2` is a Pre-Release build for `Test Builds (RC 1–5)` validation. `v0.1.2` remains the current **Latest Stable** release. Existing saves, configurations, shader caches, and compiled pipelines are preserved automatically when updating; first launch after updating automatically refreshes shaders cleanly.

---

## Launcher (`HyperportLauncher.exe` v0.1.3-rc.2)
- **Window & Preset Overhaul:**
  - Removed the `Native 60 FPS` preset; quick presets now target a **Stable 30 FPS baseline** with **DLSS**, **FSR**, or **XeSS** Quality upscaling and **2× Frame Generation / 3×–6× Multi Frame Generation** (`MFG`).
  - **Hyperport Launcher** remains strictly windowed while `Hyperport.exe` runs freely in **Windowed**, **Borderless Fullscreen**, or **Exclusive Fullscreen**.
- **Runtime Auto-Updater & Vulkan API:**
  - Added **Check Runtime Updates** in **Runtimes** to query upstream GitHub Releases / NuGet / LunarG metadata across all runtimes (Direct3D 12 Agility SDK, SDL3, DLSS, DLSS-RR, DLSS INT8, AMD FidelityFX FSR, Intel XeSS, NVIDIA Streamline, MFG-Unlocker, and Vulkan Runtime) and update packages in-place.
  - Added **Graphics API** selector (**DirectX 12 Primary** default / **Vulkan Experimental**).
- **Hardware, Memory & Crash Diagnostics:**
  - Added live **Resizable BAR (`GPUUploadHeapSupported`)** detection in PC Setup and an opt-in **Resizable BAR Test** toggle (`LARP_HEAP_DIRECT` / `LARP_OBJECT_DIRECT`).
  - Added **GPU TDR Timeout Safety** check (`TdrLevel` / `TdrDelay` 10s fix) in PC Setup to prevent driver resets and unexpected PC reboots on heavy frames.
  - Added **DirectStorage NVMe SSD** detection and NVMe queue toggle (`dstorageNvme`), prioritizing **RAM & VRAM as primary** and **Virtual Memory as secondary overflow**.
- **Discord Rich Presence:**
  - Added built-in Windows Discord IPC Rich Presence displaying **Playing Grand Theft Auto VI**, **Using Hyperport Launcher**, `gta6logo` art asset, and a **Hyperport GitHub** button (`https://github.com/mr-zetra/hyperport`), with reconnect and optional App ID override in **Settings → Game & Paths**.

## Client Runtime (`Hyperport.exe` v0.1.3-rc.2)
- **Window Branding & Display Mode Reliability:**
  - Embedded Hyperport's application icon directly into `Hyperport.exe` resources and attached `WM_SETICON` (`ICON_BIG` / `ICON_SMALL`) to the game window.
  - Rebranded window title from `Americas | larp ...` to `Zetra PC Launcher | Hyperport ...`.
  - Fixed clean window exits (`lifecycle.rs::end`) to clear `safe-mode.marker` before termination so closing the game normally never falsely triggers Safe Mode on the next launch (keeping Borderless/Fullscreen and Frame Generation unlocked).
  - Improved DXGI Exclusive Fullscreen / Borderless transitions (disabling incompatible `ALLOW_TEARING` at startup when Exclusive Fullscreen is chosen, and falling back immediately to Borderless Fullscreen if Exclusive Fullscreen is unavailable).
- **Multi Frame Generation (2×–6×) & Stability:**
  - Expanded DLSS / MFG-Unlocker generation ceiling to **6×** (`MOST_GENERATED = 5`, supporting `2×`, `3×`, `4×`, `5×`, and `6×`) with automatic driver/card step-down protection.
  - Raised shader pipeline compiler commit headroom guard to **3 GiB** (`RESUME_BYTES = 4 GiB`) to protect 16 GB RAM PCs against pagefile stalls and TDR resets.
  - Added `vulkan-1.dll` (`vkEnumerateInstanceVersion`) runtime probing and `LARP_DSTORAGE_NVME` DirectStorage worker scaling.

## Release Packaging
- Slim release (`Hyperport-win64.zip`) excludes downloadable third-party DLL runtimes (`D3D12/`, `dlss/`, `fsr/`, `xess/`, `streamline/`, `mfg/`, `SDL3.dll`). Use **Runtimes → Install All Missing** or `get-runtimes.ps1` inside the launcher directory.

## Contributors & Acknowledgments
- **Zetra (`mr-zetra`)** — Architecture, integration, verification, and release maintenance
- **Special Thanks:** `skuza-oss/vodka`, `larpcity/larp`, `Androtim/MiniXS`
