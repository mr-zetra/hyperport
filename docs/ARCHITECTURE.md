# Hyperport Architecture

**HYPERPORT (Powered by Zetra)** separates game compatibility execution from desktop management into two independent Windows x64 executables:

## 1. Compatibility Runtime (`Hyperport.exe`)

Built from `apps/hyperport-runtime` over the 13 unified workspace crates (`crates/larp-*`):

- **Executable & Xbox Compatibility (`larp-pe`, `larp-loader`, `larp-hle`, `larp-game`):**
  - Read-only PE32+ inspection (`inspect`), import census (`census`), read-only game validation (`validate-game`), Xbox HLE interfaces, GameInput controller + mouse/keyboard translation (`mnk.rs` defaulting writable `bindings.ini` outside the game folder), and Safe Mode / crash-marker recovery (`safe_mode.rs`) + null child vtable guard (`crashguard.rs`).
- **Graphics & NVIDIA Pipeline (`larp-gpu`, `larp-shader`, `larp-pipeline`, `shaders/replace/`):**
  - DXGI adapter selection preferring discrete NVIDIA GeForce (`0x10DE`) over Intel integrated graphics (`adapter.rs`), TDR / device-removed telemetry (`tdr.rs`), D3D12 host translation (`host.rs`) paired with verified Microsoft Agility SDK (`D3D12/D3D12Core.dll`), DXIL replacement shaders compiled via DXC, and optional Streamline / DLSS / FSR / XeSS runtime resolution.
- **CPU & Storage (`larp-core`, `larp-formats`, `hardware.rs`, `advisor.rs`, `vodka_import.rs`, `ziplogs.rs`):**
  - Runtime Intel CPUID + ISA feature detection (`SSE4.2`, `AVX`, `AVX2`, `FMA`, `BMI1`, `BMI2`, Hybrid P/E), runtime-dispatched AVX2 BC7 texture handling (`bcpack.rs`), hardware profile recommendations (`low-memory`, `balanced`, `quality`), strict `%APPDATA%\Zetra\Launcher\` storage layout (`policy.rs`), copy-only VODKA migration (`import-vodka`), and sanitized diagnostic ZIP packaging (`zip-logs`).

## 2. Desktop Launcher (`HyperportLauncher.exe`)

Built independently from `launcher/` using **Tauri v2**, a Rust backend (`launcher/src-tauri`), and a TypeScript/Vite frontend (`launcher/src`):

- **Zetra Green & Black (`zetra-green`) UI:** Play/Dashboard, Game & Paths, Graphics, Upscaling & Frame Generation, Shader Preparation, Console with `Export ZIP`, PC Setup, Verified Runtimes (`SHA-256`), and Safe Save/VODKA Importer (`Import VODKA Folder`).
- **Process & Config Contract:** Launcher writes configuration (`launcher-config.json`), manages profiles, validates paths, and spawns `Hyperport.exe` asynchronously with explicit `LARP_*` / `HYPERPORT_*` environment isolation.
- **Updates:** Targets GitHub Releases (`mr-zetra/hyperport`) with SHA-256 verification against `SHA256SUMS.txt` and atomic binary replacement.
