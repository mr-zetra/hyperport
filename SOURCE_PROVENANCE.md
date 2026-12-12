# Source Provenance

All upstream sources incorporated into **HYPERPORT** (`mr-zetra/hyperport`, Powered by Zetra) are tracked to exact snapshots audited in [UPSTREAM_MANIFEST.md](UPSTREAM_MANIFEST.md) and [docs/source-audit.json](docs/source-audit.json).

## 1. VODKA Baseline (`vodka-main` / `vodka-0.6.3`, `b41937665944205050d39aca516887a53b2796c9`)

- **Core workspace & runtime crates (`crates/*`):**
  - `larp-core`, `larp-pe`, `larp-loader`, `larp-hle`, `larp-gpu`, `larp-shader`, `larp-formats`, `larp-pipeline`, `larp-game`, `larp-tracy`, `larp-ultrawide`, `larp-deflate`, `larp-opus`
  - Includes VODKA `opt.rs` `REUSE` + `DOM_LOADS` DXIL passes and runtime-dispatched `lanes_avx2` BC7 decoder (`bcpack.rs`).
- **Runtime entrypoint & shader replacement suite:**
  - `apps/hyperport-runtime/` (derived from `apps/larp/`), `shaders/replace/` (163+ active HLSL/DXIL replacement shaders compiled via DXC), `third-party/`, `scripts/`.
- **Desktop launcher baseline (`launcher/`):**
  - Derived from `vodka-main/launcher/` (Tauri v2 + Rust backend + Vite/TypeScript frontend + `src/theme.css`).

## 2. MiniXS Unique Integrations (`MiniXS-main`, `8a58d63b2cd66435ad793b5ccfa008dedda8e1a0`)

| Component | Source File | Destination in Hyperport | Notes / Adaptation |
| --- | --- | --- | --- |
| Adapter selection | `crates/larp-gpu/src/adapter.rs` | `crates/larp-gpu/src/adapter.rs` | Enhanced to prefer discrete NVIDIA GeForce (`0x10DE`) over Intel iGPU (`Why::NvidiaGeForce`) plus DXGI enumeration & live `probe_nvidia_d3d12()` capability report. |
| TDR / device reset diagnostics | `crates/larp-gpu/src/tdr.rs` | `crates/larp-gpu/src/tdr.rs` | Wired into `D3D12CreateDevice` (`host.rs`) via `adapter::make_with_fallback`, `adapter::made_on`, and `tdr::log()`. |
| Child vtable crash guard | `crates/larp-hle/src/crashguard.rs` | `crates/larp-hle/src/crashguard.rs` | Wired with `HYPERPORT_CHILD_GUARD` / `LARP_CHILD_GUARD` env switches. |
| Hardware / SMBIOS RAM advisor | `apps/larp/src/advisor.rs` | `apps/hyperport-runtime/src/advisor.rs` | Integrated into runtime hardware diagnostics. |
| Sanitized diagnostic ZIP export | `apps/larp/src/ziplogs.rs` | `apps/hyperport-runtime/src/ziplogs.rs` | Redacts paths/usernames and packages logs + crash dumps cleanly for `zip-logs` & launcher `export_diagnostics`. |

## 3. Larp Unique Integrations (`larp-main`, `83dd1af615c19d35ec785069f89cf1d80f44560e`)

| Component | Source File | Destination in Hyperport | Notes / Adaptation |
| --- | --- | --- | --- |
| Safe mode & crash marker | `apps/larp/src/safe_mode.rs` | `apps/hyperport-runtime/src/safe_mode.rs` | Updated to `Hyperport Safe Mode`, `%APPDATA%\Zetra\Launcher` logs/crash-marker isolation, and `HYPERPORT_*` overrides. |

## 4. Original Hyperport Engineering (`mr-zetra/hyperport`)

- `apps/hyperport-runtime/src/hardware.rs`: Intel CPUID/ISA probe + Windows RAM check + NVIDIA DXGI/D3D12 feature probe + `low-memory` / `balanced` / `quality` recommendation.
- `apps/hyperport-runtime/src/validate_game.rs`: Read-only PE/BLAKE3 title validator (ensuring zero writes to game directory).
- `apps/hyperport-runtime/src/vodka_import.rs`: Safe copy-only importer from an external legacy folder into `%APPDATA%\Zetra\Launcher\`.
- `crates/larp-core/src/policy.rs`: Strict `%APPDATA%\Zetra\Launcher\` storage layout (`config/`, `profiles/`, `cache/`, `logs/`, `reports/`, `temp/`, `backups/`) and `ensure_outside_game_dir`.
- `launcher/`: Rebranded **HYPERPORT | POWERED BY ZETRA** Tauri v2 desktop application with Zetra Green & Black (`zetra-green`) default theme, `Export ZIP`, `Import VODKA Folder`, and `https://github.com/mr-zetra/hyperport` GitHub auto-updater.
