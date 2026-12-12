# Known Limitations and Milestone Status

| Milestone | Status | Evidence & Notes |
| --- | --- | --- |
| 1. Clean source integration | **PASS** | Unified VODKA (`b4193766`), MiniXS (`8a58d63b`), and Larp (`83dd1af6`) across workspace crates, runtime, and Tauri v2 launcher. |
| 2. Reproducible runtime build (`Hyperport.exe`) | **PASS** | Compiled offline with `/Brepro` determinism and compiled shader-replace artifacts. |
| 3. Reproducible launcher build (`HyperportLauncher.exe`) | **PASS** | Built Vite/TypeScript bundle + Tauri v2 Rust backend; 65/65 Rust tests pass. |
| 4. Hardware detection | **PASS** | Verified dynamic Intel CPUID/ISA detection, RAM check, and discrete NVIDIA GeForce DXGI + D3D12 capability probing. |
| 5. Read-only game directory validation | **PASS** | Verified BLAKE3 & PE32+ validation without touching source bytes; policy tests enforce external `%APPDATA%\Zetra\Launcher\` storage. |
| 6–8. Runtime startup, shaders, and pipeline caching | **PARTIAL** | CLI modes (`--version`, `hardware-report`, `validate-game`, `census`, `prepare-fixture`), DXIL replacement compilation, and unit suites pass; full end-to-end compatibility validation continues per title update. |
| 9–16. Menu rendering, gameplay, streaming, stability, mission progression, regression benchmarks | **NOT TESTED** | Pending public regression suite across supported Windows hardware configurations. |

Optional upscalers (`DLSS`, `DLAA`, `FSR`, `XeSS`, `Reflex`, `Frame Generation` / `MFG`) require verified runtime DLLs installed via `get-runtimes.ps1` or placed under `%APPDATA%\Zetra\Launcher\dlls\` and are reported active only when initialized at runtime.
