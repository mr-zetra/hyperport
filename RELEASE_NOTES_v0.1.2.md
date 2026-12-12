# Hyperport v0.1.2 (Stable Latest)

## Launcher (`HyperportLauncher.exe` v0.1.2)
- User-triggered **Stop** cleanly clears the crash-recovery marker (`safe-mode.marker`) so subsequent Play runs stay at full VRAM budget and use the precompiled pipeline cache.
- Slim release packaging (`Hyperport-win64.zip`) omits third-party downloadable runtimes; use the **Runtimes** tab or `get-runtimes.ps1` to download/verify D3D12 Agility SDK, Streamline, DLSS, FSR, and XeSS on demand.
- Updated built-in What's New dialog and release channel metadata for `v0.1.2`.

## Client Runtime (`Hyperport.exe` v0.1.2)
- Fixed `LARP_MFG_UNLOCKER=0` / `off` / `false` handling in Streamline so disabled overrides never attempt to `LoadLibraryW` a literal `0` DLL path (`os error 126`).
- Crash-recovery Safe Mode preserves the precompiled pipeline cache and full DXGI VRAM budget (3.8 GB cap + isolated `pipelines/safe-mode` directory are reserved for explicit `--safe-strict` troubleshooting runs).
- Throttled speculative in-world PSO compilation workers (1 steady background worker on `<= 16`-thread CPUs) while keeping requested draw PSOs responsive, preventing `PC 98%` CPU saturation and shader stutter spikes.

## Fixes & Optimizations
- Stops unwanted 1.2 GB PCIe shared-RAM VRAM spills on 6–8 GB GPUs caused by false Safe Mode activation after stopping a session from the launcher.
- Avoids in-world recompilation of 83,000+ pipelines after clean launcher stops for steadier 30–60+ FPS native frame pacing alongside DLSS, FSR, XeSS, FG, and MFG.

## Contributors
- Zetra (`mr-zetra`)
- Special Thanks: `skuza-oss/vodka`, `larpcity/larp`, `Androtim/MiniXS`
