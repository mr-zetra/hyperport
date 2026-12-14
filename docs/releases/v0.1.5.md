# Hyperport v0.1.5 — Universal PC Update (Stable)

> **Universal Single-Build Release (`v0.1.5`)** — Built and verified by **Zetra (`mr-zetra`)** for **Intel & AMD CPUs**, **NVIDIA (GTX & RTX) / AMD Radeon / Intel Arc GPUs**, **NVMe / SATA SSD / HDD**, and **Windows 10 & Windows 11**.
>
> Your game saves, controller/keyboard bindings, mods, and compatible shader/pipeline caches remain preserved when updating from earlier versions.

---

## Highlights

- **Universal Hardware Compatibility**: Full support for **Intel & AMD CPUs** and **NVIDIA, AMD Radeon (RDNA 1–4), and Intel Arc/Xe** graphics cards on DirectX 12 + Resizable BAR.
- **Fixed Live Upscaling & Frame Generation (`2x`–`6x` MFG)**: Seamless two-way synchronization between the **Launcher**, the **in-game `F10` menu**, and `settings.ini` for **DLSS, FSR, XeSS, TAAU**, and **2×–6× Frame Generation**.
- **Smooth Multitasking, Alt-Tab, Screen-Sharing & Livestreaming**: Eliminated window-focus freezes, `EcoQoS` power-throttling drops, and screen-capture stutters during gameplay.
- **Lossless Full-Resolution `F3` Screenshots**: Press **`F3`** in-game (customizable under **Settings → Keybinds**) to save uncompressed full-res PNG captures with **SDR & HDR10** tone mapping.
- **Ray Tracing Stability & Frame Pacing**: Fixed deferred RT command-list **`0x887A0005` / `0x887A0006`** driver crashes, added **Anti-Lag + even frame-start pacing**, and expanded **Streamline OTA + 6× DLSS-G MFG**.
- **Royal Green Launcher Redesign**: Automatic **Run as Administrator**, window maximize + **`F11` fullscreen**, **1-click Clear Cache tools**, and **1,500-line console flood protection**.

---

## Launcher & Usability

- **Royal Green & Royal Black Theme**: Refreshed **Hyperport Launcher** visuals with bundled **GTA VI** branding, responsive maximized layouts, and **`F11` fullscreen toggle**.
- **Always Run as Administrator**: Launcher executable requests elevation automatically so driver profiles, DirectStorage paths, and runtime setup never hit permission errors.
- **Smart Console Protection & Cache Recovery**: Caps live on-screen console rows (`1,500` rolling lines) to eliminate `8,000+`-line WebView2 lag and crashes while saving 100% of logs to disk, plus dedicated **Clear Shader Cache** and **Clear All Caches** actions.
- **Two-Column What's New Timeline**: Browse release notes across `v0.1.5`–`v0.1.1` with category filters (`All`, `New`, `Improved`, `Changed`, `Fixed`), channel switching (`Stable` / `Test Builds`), and live GitHub update checks.
- **First-Run Download Shortcut & Exclusive Credits**: Added **Download Game** setup guidance, official **DLSS / FSR / XeSS** documentation links, live GitHub stats in **Zetra (`mr-zetra`) Credits**, and a dedicated **Open-Source Licenses** view.

---

## Graphics, Upscalers, Frame Generation & Performance

- **Live Upscaler & `F10` Menu Sync**: Switching between **DLSS, FSR, XeSS, and Game Default (TAAU)** or toggling **2× FG / 3×–6× MFG** in the Launcher or in-game **`F10` menu** now applies live and updates the **`F9` Performance Overlay** (`base FPS` + `(total shown FPS)` and copy rate) accurately.
- **Universal Multi-Vendor GPU Tuning**: Automatic discrete GPU selection alongside **AMD RDNA 1–4** shader strict-FP safety rules, **Intel Arc** shader lowering, **Ultra GI** lighting improvements, water/fog compute shader fixes, and sharper point-sampled rendering.
- **Streamline OTA & Anti-Lag Cadence**: Enabled automatic NVIDIA Streamline plugin updates, expanded **6× DLSS-G Multi-Frame Generation**, smoothed frame-start cadence, and background pruning of stale shader caches.
- **Multitasking & Recording Resilience**: Opted render and submit-ahead threads out of Windows `EcoQoS` efficiency throttling (`AboveNormal` priority + MMCSS), switched non-Streamline paths to triple-buffered presentation, prevented DXGI `ResizeBuffers` Alt-Tab hangs, and kept Frame Gen history intact across short focus switches.
- **Built-in `F3` Lossless Screenshots**: Asynchronous pooled staging and PNG capture supporting 8-bit SDR, 10-bit HDR10 PQ, and 16-bit scRGB outputs, plus an **Open Screenshots Folder** shortcut.

---

## CPU, Storage, Audio & Ultrawide

- **Universal CPU Execution**: Added AMD compatibility instruction thunks, structured exception safety guards, and responsive thread scheduling for both Intel and AMD processors.
- **High-Speed DirectStorage Streaming**: Native **Windows 11 `IoRing`** and **Windows 10 `Overlapped`** async file readers tuned for **NVMe, SATA SSD, and HDD** with automatic resource backoff retries.
- **Audio & Ultrawide Polish**: **2048-point `AVX2+FMA` FFT reverb**, automatic NaN/Inf noise glitch filtering, spatial audio fallback, and **VI-Ultrawide (`v0.1.11`)** HUD/safezone scaling aligned with `larp-game` backbuffer VRAM budgets.

---

## Stability & Fixes

- **Fixed Ray Tracing Driver Crashes (`0x887A0005` / `0x887A0006`)**: Resolved deferred command-list acceleration structure lifetime races with generation-tracked handles and safe in-place updates.
- **Weather-Pass Hang Guard**: Disabled unstable experimental weather overrides by default (migrating legacy configs cleanly) to prevent weather-pass GPU timeouts.
- **Pre-Launch Config Save Ordering & Polling Throttling**: Ensures updated launcher settings always commit before game startup and pauses unnecessary background UI polling while playing.

---

## Contributors

- **Zetra (`mr-zetra`)** — Creator, Integration, Architecture, Build & Verification
