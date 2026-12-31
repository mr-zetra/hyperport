# Hyperport Reborn — Platform & Architecture Support Matrix

> **Honest Compatibility Note:** Windows x64 is the production Tier-1 runtime. All other targets below are explicitly labeled **`EXPERIMENTAL`** or explain hard OS/address-space limits.

| Platform / Architecture | Status | Details & Guidance |
| --- | --- | --- |
| **Windows 10 / 11 `x64`** | **Tier 1 — Production** | Primary native binaries (`Hyperport.exe`, `HyperportLauncher.exe`) built with `/GUARD:CF`, release-only `/DEBUG:NONE`, `+crt-static`, DirectX 12 Agility SDK `1.620.2`, ReBAR, DirectStorage (`IoRing` / `Overlapped`), DLSS / FSR / XeSS / TAAU, and `2×–6×` MFG. |
| **Linux OS (`x64` via Proton / Wine / VKD3D-Proton)** | **EXPERIMENTAL** | Run via [`scripts/launch-linux-experimental.sh`](../scripts/launch-linux-experimental.sh) with Wine-safe defaults (`LARP_HEAP_DIRECT=0`, `LARP_JOIN_EDGES=0`, `VKD3D_CONFIG=dxr11,force_raw_va_cbv`, XDG cache directory). NVIDIA Streamline/DLSS-G & Reflex 2 depend on Proton-Experimental / DXVK-NVAPI; FSR & XeSS remain driver-dependent. |
| **Windows 11 `ARM64` (WoA / Prism)** | **EXPERIMENTAL** | Runs through Windows 11 Prism x64 emulation where D3D12 feature level 12_0+ drivers exist. Vendor-specific SDKs (`nvngx_*.dll`, `amdxc64.dll`, `libxess.dll`) require native x64/ARM64 driver support; native ARM64 builds are not shipped yet. |
| **`x86` (32-bit OS / Process)** | **Unsupported (Hard Limit)** | Translating a 64-bit console guest with `> 4 GiB` virtual memory, shader caches, and D3D12 heaps exceeds the 32-bit `4 GiB` virtual address space ceiling. Use a 64-bit Windows 10/11 or Linux x64 host. |

## Graphics API Support

- **DirectX 12 Ultimate / DirectX 12 Core (Primary):** Full Agility SDK `1.620.2` path across NVIDIA GTX/RTX, AMD Radeon Polaris/Vega/RDNA 1–4, and Intel Arc / Iris Xe / UHD.
- **DirectX 11 (Diagnostic Only):** DirectX 12 translation features (mesh shaders, enhanced barriers, DXR Tier 1.1, GPU Upload Heaps) require a DX12-capable adapter & driver; DX11-only legacy adapters receive clear upfront diagnostics rather than silent crashes.
