# Build and Test Report

**Host & Toolchain:** Windows x64, Rust `1.98.1`, MSVC (`x86_64-pc-windows-msvc`), Windows SDK, DXC, Node.js / Vite.
**Isolation Guarantee:** All automated builds and tests ran strictly read-only on game inputs without modifying system AppData or original game directories.

## Single Packaged Distribution (`dist/Hyperport/`)

| Artifact | Status |
| --- | --- |
| `Hyperport.exe` | PASS (release offline build, SHA-256 verified) |
| `HyperportLauncher.exe` | PASS (release offline build, single-folder sibling binding) |
| `D3D12/D3D12Core.dll` | PASS (Agility SDK 1.620.2, SHA-256 verified) |

## Automated Test & Verification Results

| Suite / Check | Result |
| --- | --- |
| `hyperport-runtime` unit tests (`cargo test --offline`) | **PASS** — 29 passed, 0 failed, 1 ignored (`benchmark_card_range_scratch_reuse`) |
| `larp-core` unit tests | **PASS** — 15 passed, 0 failed, 0 ignored |
| `larp-formats` unit tests | **PASS** — 41 passed, 0 failed, 2 ignored |
| `larp-gpu` unit tests | **PASS** — 430 passed, 0 failed, 14 ignored |
| `larp-hle` unit tests | **PASS** — 131 passed (`130` + `1` serial), 0 failed, 2 ignored |
| `hyperport-launcher` Rust tests (`cargo test --offline`) | **PASS** — 65 passed, 0 failed, 0 ignored (`launcher_prefers_sibling_runtime_in_its_own_folder`) |
| Launcher Frontend TypeScript & Vite bundle (`npm run build`) | **PASS** — `tsc --noEmit && vite build`, 34 modules built |
| Live `Hyperport.exe hardware-report` | **PASS** — Dynamic Intel CPUID/ISA, RAM, discrete NVIDIA GeForce DXGI selection, and D3D12 capability detection |
| Live `Hyperport.exe validate-game` | **PASS** — Read-only PE32+ and BLAKE3 integrity verification |
