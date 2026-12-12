# HYPERPORT

**Powered by Zetra** | License: **GNU GPL-3.0-or-later** | GitHub: `https://github.com/mr-zetra/hyperport`

HYPERPORT is an independent Windows x64 compatibility runtime (`Hyperport.exe`) and Tauri v2 desktop launcher (`HyperportLauncher.exe`) integrating unified source components from VODKA (`b4193766`), MiniXS (`8a58d63b`), and Larp (`83dd1af6`).

## Packaged Release (`dist/Hyperport/`)

- **`HyperportLauncher.exe`** — Independent Tauri v2 **Hyperport Launcher** (always binds to `Hyperport.exe` and runtimes in its own folder; windowed workstation interface with custom branding, Game & Paths, Graphics, independent Shader preparation, Universal Mods manager, Console log download & error extraction, PC Setup checks, Credits tab, and GitHub updater).
- **`Hyperport.exe`** — Independent compatibility runtime with Intel CPUID/ISA detection, discrete NVIDIA GeForce DXGI selection + D3D12 translation (`FL12_1`, `SM6.6`, `Tier3`, `DXR_Tier=12`), TDR telemetry, DXIL shader translation + compiled replacement shaders, universal `.asi`/`.dll` mod loading, Xbox HLE + MNK mapping, and Safe Mode crash recovery.
- **`D3D12/`** — SHA-256 verified Microsoft DirectX 12 Agility SDK (`D3D12Core.dll`).
- **`shader-replace/`** — Precompiled DXIL replacement shaders, views, and interface files.
- **`licenses/`**, **`THIRD_PARTY_NOTICES.txt`**, **`get-runtimes.ps1`** — Preserved GPL-3.0-or-later / MIT notices and verified optional runtime installer script.

## Build From Source

Requires Windows 10/11 x64, Rust `1.98.1`, MSVC Build Tools, Windows SDK (with `dxc.exe`), and Node.js:

```powershell
pwsh -File tools\build.ps1
```

Launch `dist\Hyperport\HyperportLauncher.exe` after building.

## Storage & Original Game Protection

All Hyperport configs, profiles, caches, translated shaders, compiled pipelines, mods, saves, and logs live outside the game installation under **`%APPDATA%\Zetra\Launcher\`** (or a user-configured SSD cache folder). See [docs/READ_ONLY_GAME_PROTECTION.md](docs/READ_ONLY_GAME_PROTECTION.md).

## Documentation

- [Build & Test Report](docs/BUILD_AND_TEST.md)
- [Known Limitations & Milestones](docs/KNOWN_LIMITATIONS.md)
- [Performance & Benchmark Scope](docs/PERFORMANCE_RESULTS.md)
- [Source Provenance](SOURCE_PROVENANCE.md) & [Feature Provenance Matrix](docs/FEATURE_PROVENANCE.md)
- [Architecture](docs/ARCHITECTURE.md)
