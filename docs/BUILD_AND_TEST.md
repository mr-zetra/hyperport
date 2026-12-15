# Build and Test Report (`v0.1.6`)

**Host & Toolchain:** Windows x64, Rust `1.98.1` (`x86_64-pc-windows-msvc`), Visual Studio 2022 MSVC Build Tools, Windows SDK (`dxc.exe`), Node.js & npm (`Vite` + TypeScript).  
**Isolation Guarantee:** Automated builds and unit tests run offline and never mutate original game files or user AppData directories.

## Packaged Release Artifacts (`dist/Hyperport/` & `dist/release/`)

| Artifact | Purpose |
| --- | --- |
| `Hyperport.exe` | Windows x64 compatibility runtime (`hyperport-runtime`, fat LTO) |
| `HyperportLauncher.exe` | Tauri v2 desktop launcher (embedded Vite bundle & elevation manifest) |
| `shader-replace/` | Precompiled DXIL replacement shaders, guarded `nvidia-od/` compute variant, views, interface, and binding sidecar declarations |
| `licenses/` & `THIRD_PARTY_NOTICES.txt` | GPL-3.0-or-later and third-party MIT/notice files |
| `get-runtimes.ps1` | SHA-256 verified optional runtime downloader |
| `dist/release/Hyperport-win64.zip` + `SHA256SUMS.txt` | Clean distribution archive (excludes third-party downloaded runtime DLLs) |

## Automated Test Results (`v0.1.6`)

| Suite / Check | Result |
| --- | --- |
| `hyperport-runtime` unit tests | **PASS** — 80 passed, 0 failed, 1 ignored (`benchmark_card_range_scratch_reuse`) |
| `larp-core` unit tests | **PASS** — 15 passed, 0 failed |
| `larp-formats` unit tests | **PASS** — 85 passed, 0 failed, 2 ignored |
| `larp-gpu` unit tests | **PASS** — 992 passed, 0 failed, 39 ignored |
| `larp-hle` unit tests | **PASS** — 422 passed (`1` + `421`), 0 failed, 6 ignored |
| `larp-ultrawide` unit tests | **PASS** — 28 passed, 0 failed |
| `larp-game` unit & doc tests | **PASS** — 80 passed + 4 doc tests, 0 failed |
| `larp-loader` unit & integration tests | **PASS** — 36 passed + 2 integration tests, 0 failed, 1 ignored |
| `larp-pipeline` unit tests | **PASS** — 8 passed, 0 failed |
| `larp-shader` unit & integration tests | **PASS** — 279 passed + 12 integration tests, 0 failed, 7 ignored |
| `hyperport-launcher` Rust tests | **PASS** — 86 passed, 0 failed |
| Launcher Frontend (`npm run build && npm test`) | **PASS** — `tsc --noEmit`, `vite build` (35 modules), & 5/5 Node localization/UI tests across all 12 locales |
