# Hyperport v0.1.4-rc.2 (Test Release Candidate)

> **Test Pre-Release (`v0.1.4-rc.2`)** — Focuses on eliminating the `1.0 GB` PCIe shared-RAM VRAM spill and `dropped=435` eviction hitches measured in `v0.1.4-rc.1.5` on 8 GB RTX GPUs (`1% low: 9 fps -> smoother pacing`), plus 1-click **Send Report** diagnostics in the Launcher Console.

## Launcher

- **1-Click `Send Report` Diagnostics**: Added a **Send Report** button in the Console toolbar that generates a sanitized `hyperport-logs-*.zip`, copies a clean Markdown hardware/version/error summary to the clipboard, and opens GitHub Issues so testers can submit crashes and frame logs cleanly over the network.
- **3-Memory & Heap Allocation Presets**: Optimized **1024 MB Compact** (`keptMipsMb: 128`, High VM) and **2048 MB Balanced** (`keptMipsMb: 256`, Balanced VM) presets alongside **Auto**, plus Dual-Channel **What's New** (`Latest Stable` + `Test RC`).

## Client Runtime

- **DXGI Spill Headroom (`crates/larp-gpu/src/cardmem.rs`)**: Added `Figures::residency_target()` reserving `448–640 MiB` (`budget / 14` with DLSS/FSR/XeSS/FG/RR) on `< 10 GiB` GPUs so adaptive distant-band thinning (`Pressure::step`) and `pager` elastic budget trimming activate **before** Windows spills `1.0 GB` over PCIe into shared system RAM.
- **Proactive Idle Card Heap Reclaim (`crates/larp-gpu/src/heaps.rs`)**: Updated `trim_idle_card_spare()` with a `1.5s` pressure reclaim window (`SPARE_IDLE_PRESSURE_MS`) draining fragmented idle `Card` (`64 MiB`) and `CardTilesFixed` (`4 MiB`) blocks back to DXGI before eviction hitches begin.
- **Early Mip Cache Shedding & Sparse Compaction (`crates/larp-gpu/src/mips.rs`)**: Aligned `Store::trim()` and sparse texheap compaction to `residency_target()`, reclaiming kept-mip memory gracefully without mid-drive `113–151 ms` eviction spikes.

## Fixes & Optimizations

- Targets the `card_mb=6572`, `shared 1.0 GB`, `heaps' free space 771–899 MB`, `dropped=435`, and `1% low: 9 fps` spikes recorded in `v0.1.4-rc.1.5`.
- Preserves all `v0.1.4-rc.1.5` & `v0.1.4-rc.1` foundations: FG/MFG (`2×–6×`) preserved across non-strict recovery, P-core PSO `notify_all` priority lift, `NVMe`/`SATA SSD`/`HDD` DirectStorage scaling, `LARP_MIP_BIAS=auto-soft`, and Pure DirectX 12 + ReBAR.

## Contributors

- **Zetra** (`mr-zetra`) — Integration, Architecture, Builds & Testing
- Special Thanks: `skuza-oss/vodka`, `larpcity/larp`, `Androtim/MiniXS`
