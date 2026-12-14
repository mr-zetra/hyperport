# Hyperport Architecture

**Hyperport** separates compatibility runtime execution from desktop management into two independent Windows x64 executables:

## 1. Compatibility Runtime (`Hyperport.exe`)

Built from `apps/hyperport-runtime` over the 13 workspace crates (`crates/larp-*`):

- **PE Loading & Xbox Compatibility (`larp-pe`, `larp-loader`, `larp-hle`, `larp-game`):**
  - Read-only PE32+ inspection (`inspect`), import census (`census`), and BLAKE3 title verification (`validate-game`).
  - Universal Intel & AMD x64 execution with JIT `insertq` compatibility thunks, structured parachute exception guards, `joinwake` thread synchronization, and Safe Mode crash recovery (`safe_mode.rs`).
  - GameInput controller routing (`Auto` / `Native` / `SDL3`), customizable MNK mapping (`mnk.rs` isolating `bindings.ini` outside the game folder), asynchronous Windows 11 `IoRing` / Windows 10 `Overlapped` DirectStorage I/O, and 2048-point `AVX2+FMA` spatial audio reverb with output fallback.
- **DirectX 12 Graphics, Shaders & Capture (`larp-gpu`, `larp-shader`, `larp-pipeline`, `shaders/replace/`):**
  - Multi-vendor DXGI adapter selection (`adapter.rs`) across NVIDIA (GTX/RTX), AMD Radeon (RDNA 1–4), and Intel Arc/Xe with TDR diagnostics (`tdr.rs`).
  - DirectX 12 + Resizable BAR translation (`host.rs`, `submitahead.rs`), DXIL replacement shaders compiled via DXC, background stale shader cache pruning (`cacheprune.rs`), and live `F9` performance/memory telemetry (`overlay/perf.rs`).
  - Live `F10` ↔ `settings.ini` ↔ Launcher bidirectional synchronization for **DLSS, FSR 3.1.6, XeSS 2.0.2, TAAU**, **2× FG / 3×–6× MFG**, **Anti-Lag cadence pacing**, **Streamline OTA**, and **`F3` lossless full-resolution SDR/HDR10 PNG screenshots** (`capture.rs`).
- **Ultrawide, Storage & Telemetry (`larp-core`, `larp-formats`, `larp-ultrawide`, `ziplogs.rs`):**
  - Integrated **`VI-Ultrawide` (`v0.1.11`)** HUD and safezone scaling matched to backbuffer VRAM sizing.
  - Strict `%APPDATA%\Zetra\Launcher\` storage isolation (`policy.rs`), runtime hardware profiling (`hardware.rs`), and redacted ZIP diagnostic exports (`zip-logs`).

## 2. Desktop Launcher (`HyperportLauncher.exe`)

Built independently under `launcher/` using **Tauri v2**, a Rust backend (`launcher/src-tauri`), and a TypeScript/Vite frontend (`launcher/src`):

- **Royal Green & Black (`zetra-green`) UI:** Dashboard & launch controls, PC Setup & hardware checks, Graphics / Upscaling / Frame Generation / Keybinds (`settings.ini` two-way sync), Runtimes manager (`SHA-256` verified via `get-runtimes.ps1`), Mod Repository installer (GitHub & GitLab), Console (1,500-line rolling UI buffer + full disk logs), Discord Rich Presence, 12-language localization, and two-column Release Notes timeline.
- **Admin Elevation & Cache Tools:** Release builds request elevation via embedded application manifest (`build.rs`) and expose safe **Clear Shader Cache** and **Clear All Caches** actions.
- **Updater:** Checks GitHub Releases (`mr-zetra/hyperport`) across `Stable` and `Test Builds (RC 1–5)` channels, verifying `SHA256SUMS.txt` before updating in place while preserving user saves, bindings, mods, and compatible caches.
