# Feature Provenance Matrix

| Subsystem / Feature | Origin | Hyperport Destination | Resolution & Verification Status |
| --- | --- | --- | --- |
| PE32+ parser & Xbox XVD / image loader | VODKA (`b4193766`) | `crates/larp-pe/`, `crates/larp-loader/` | Compiled offline; PE census & read-only `validate-game` verified |
| HLE & GameInput MNK mapping | VODKA + Hyperport (`mnk.rs`) | `crates/larp-hle/` | Writable `bindings.ini` redirected to `%APPDATA%\Zetra\Launcher\config\`; unit tests pass |
| Null child vtable crash guard | MiniXS (`8a58d63b`) | `crates/larp-hle/src/crashguard.rs` | Integrated with `HYPERPORT_CHILD_GUARD`; 2 unit tests pass |
| Discrete NVIDIA GeForce DXGI selection & D3D12 probe | MiniXS (`8a58d63b`) + Hyperport | `crates/larp-gpu/src/adapter.rs` | Selects NVIDIA (`0x10DE`) over iGPU (`Why::NvidiaGeForce`); live D3D12 capability probe verified; 8 unit tests pass |
| TDR / Device Removed diagnostics | MiniXS (`8a58d63b`) | `crates/larp-gpu/src/tdr.rs`, `host.rs` | Wired into `D3D12CreateDevice`; 5 unit tests pass |
| DXIL optimization (`REUSE`, `DOM_LOADS`) | VODKA (`b4193766`) | `crates/larp-shader/src/emit/bitcode/opt.rs` | Already present in VODKA baseline; preserved without regression |
| Replacement shader suite | VODKA (`b4193766`) + DXC 1.8 | `shaders/replace/`, `build.rs`, `shader_replace.rs` | Compiled into `target/shader-replace/` and packaged in `dist/Hyperport/shader-replace/` |
| Runtime-dispatched AVX2 BC7 textures | VODKA (`b4193766`) | `crates/larp-formats/src/bcpack.rs` | Runtime CPUID dispatch preserved; 41 format tests pass (2 benchmarks ignored) |
| Intel CPUID + ISA + RAM + GPU Advisor | Hyperport + MiniXS (`advisor.rs`) | `apps/hyperport-runtime/src/{hardware,advisor}.rs` | Dynamic hardware report and profile recommendation verified |
| Read-only game validation & Safe Mode | Hyperport + Larp (`83dd1af6`) | `apps/hyperport-runtime/src/{validate_game,safe_mode}.rs` | Non-destructive BLAKE3 validation verified; unit tests pass |
| Copy-only legacy cache/save importer | Hyperport | `apps/hyperport-runtime/src/vodka_import.rs` | Copies without mutating source; unit tests pass |
| Sanitized diagnostic ZIP export | MiniXS (`ziplogs.rs`) | `apps/hyperport-runtime/src/ziplogs.rs` | Integrated into CLI `zip-logs` and Launcher `export_diagnostics` |
| Windowed Tauri v2 Desktop Launcher | VODKA Launcher (`b4193766`) + Hyperport | `launcher/` (`HyperportLauncher.exe`) | Branded **Hyperport Launcher (Powered by Zetra)**, `mr-zetra/hyperport` updater, **Mods** & **Credits** tabs, `%APPDATA%\Zetra\Launcher` isolation |
