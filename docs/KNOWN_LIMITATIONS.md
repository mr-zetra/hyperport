# Known Limitations & Runtime Notes

- **DirectX 12 Only:** Hyperport standardizes exclusively on **DirectX 12 + Resizable BAR (`GPUUploadHeapSupported`)**. Vulkan backends and runtime bundles were retired in `v0.1.3`.
- **Optional Proprietary Runtimes:** Upscaling and frame generation libraries (**NVIDIA DLSS / Streamline / MFG Unlocker**, **AMD FSR**, **Intel XeSS**, **DirectX 12 Agility SDK**, **SDL3**) are not bundled directly inside the GPL repository or release archive. Install or repair them from the Launcher's **Runtimes** tab (using SHA-256 verified downloads via `scripts/get-runtimes.ps1`).
- **GPU Budget & Settings Tuning:** On 8 GB VRAM GPUs at higher resolutions, keep **Texture Detail** at `default` or `-1`/`-2` if encountering memory pressure or `0x887A0005` under extreme scene streaming.
- **Shader Preparation:** After updating to a new Hyperport version, run **Prepare Shaders** (`Full` recommended on first launch) to rebuild shader translations once while reusing compatible driver pipelines and existing saves.
- **Experimental Weather Overrides:** `LARP_WEATHER_FIX` is disabled by default (`HYPERPORT_FORCE_WEATHER_FIX=1` opt-in only) to avoid weather-pass GPU timeouts on supported drivers.
