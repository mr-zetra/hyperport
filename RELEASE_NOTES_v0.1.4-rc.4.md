# Hyperport v0.1.4-rc.4 (Test Release Candidate Hotfix)

> **Test Pre-Release (`v0.1.4-rc.4`)** — Hotfixes the `0x887A0005` (`0x887A0001` `DXGI_ERROR_INVALID_CALL`) GPU device-removed crash introduced on the first DLSS-G active frame in `v0.1.4-rc.3`, while preserving all cinematic letterbox black-bar stabilization and PSO pre-warm un-throttling fixes.

## Hotfix Details (`v0.1.4-rc.4`)

- **Eliminated Null UAV Descriptor Call (`crates/larp-gpu/src/dlssfg.rs`)**: Replaced the dual-UAV `(u0, u1)` compute shader binding—which invoked `CreateUnorderedAccessView(None, None, None, ...)` for the unused descriptor slot and triggered `0x887A0001` -> `0x887A0005` on first Frame Generation evaluation—with separate single-UAV (`u0`) compute shaders (`LETTERBOX_MASK2_HLSL` and `LETTERBOX_MASK4_HLSL`).
- **Validated Resource Formats & Flags (`sanitize_letterbox_vectors`, `input_copies`)**: Added explicit checks reading the actual `src.GetDesc().Format` (mapping typeless color formats cleanly instead of assuming swap-chain format), skipping `DENY_SHADER_RESOURCE` / MSAA surfaces, and verifying `TEXTURE2D` / `MipLevels == 1` / `DepthOrArraySize == 1` before enabling UAV creation on motion-vector copies (`LARP_LETTERBOX_MV=0` diagnostic toggle available).

## Preserved from `v0.1.4-rc.3` & `v0.1.4-rc.2`

- **Cinematic Black-Bar Stabilization (`dlssfg.rs`, `xefg.rs`)**: GPU Letterbox Motion-Vector Sanitizer across DLSS-G / MFG and FSR-FG, single-plane `BUFFER_HUDLESS` gating, and `camera_cut()` temporal history resets across sudden shot cuts.
- **World-Entry & Gameplay PSO Un-Throttling (`pipeline/make.rs`)**: Prevents standby-cached RAM (`~1.5 GiB` free with `28+ GiB` virtual commit) on 16 GB Windows 11 PCs from starving background PSO workers.
- **VRAM Spill Headroom & Diagnostics**: `cardmem::residency_target()`, proactive `heaps::trim_idle_card_spare()`, `mips::Store::trim()`, 1-click Console **Send Report**, and Safe Mode FG/MFG preservation (`2×–6×`).

## Contributors

- **Zetra** (`mr-zetra`) — Integration, Architecture, Builds & Testing
- Special Thanks: `skuza-oss/vodka`, `larpcity/larp`, `Androtim/MiniXS`
