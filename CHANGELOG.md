# Changelog

All notable changes to **Hyperport** are documented below. Full per-version notes are archived under [`docs/releases/`](docs/releases/).

---

## [v0.7.5](docs/releases/v0.7.5.md) — New Year Special 2027 (Tight-Switch Partial-Isolation Fix, Complete `shared_spill()`, 10 GB DXCache Backoff, FSR `HUDLess` & Physical-RAM Debounce)

- **Tight Replacement Switch Isolation Fix (`poolheap.rs`)**: Added `skip_partial_isolation_on_tight_switch()` gating `isolate_tiled_conflicts()` inside `try_layout()` when `replacing == true` and tight (`>= 82%` VRAM budget or `>= 256 MiB` `shared_spill()`), stopping `isolated=144` (`1,822 MB`) extra-heap allocations pushing Streamline to `7,485 / 6,901 MB` (`5.1–5.4 FPS` dip on `dlss → fsr` / `xess → TAAU`).
- **Complete `shared_spill()` Migration (`poolheap.rs`, `cardmem/trim.rs`, `dlss/nr.rs`)**: Migrated all 6 remaining raw `shared_used()` pressure gates (`poolheap.rs` ×4, `trim.rs` ×1, `nr.rs` ×1) to baseline-relative `cardmem::shared_spill()`.
- **10 GB DXCache Zero-New-View Rescan Fix (`drivercache.rs`)**: Raised `PRESSURE_RETRIM_MAX_COOLDOWN_MS` to `900 s` (`15 min`), jumped slow empty passes on `>= 8 GiB` mapped caches straight to `600–900 s`, tracked `ZERO_NEW_VIEW_STREAK`, and stamped `look` passes `>= 4 GiB` to stop the `2,024 ms` rescan 31 s after `look 5`.
- **FSR 3.1.6 `HUDLess` Color Integration (`fsrfg.rs`, `dlssfg.rs`)**: Passed clean pre-overlay `&pictures.kept` (`STATE_COMPUTE_READ`) into `ffxConfigureDescFrameGeneration.hudless` whenever `planes_over > 0` (opt-out: `LARP_FSR_FG_HUDLESS=0`) and logged `hudless=true/false` in the first-frame `INFO` diagnostic.
- **Honest `commit_pressure` Reporting, Debounce & Warning Cleanup (`commit_pressure.rs`, `settings.rs`)**: Added `Trigger` classification (`physical RAM low` vs `commit headroom low` vs `both`) with `ram_free_mib`/`ram_total_mib`, required 2 consecutive low samples before entering `Critical` from physical RAM (`< 512 MiB` emergency stays immediate), removed duplicate unreachable match arms at `settings.rs:576–577`, and preserved **44 unique What's New timeline entries (`v0.1.0` → `v0.7.5`)**.
- **Community `v0.7.4` Report Fixes (`weather.rs`, `launcher/src-tauri/src/main.rs`, `server_sync.rs`)**: Removed literal `0x887A0006` from benign `LARP_WEATHER_FIX=1 ignored` safety notice and excluded it from Launcher error extraction (ending false `Errors: 1 · runtime-error` alerts seen on RTX 2080 `cf1e3fc5`/`4d795c10`), and stopped attaching stale prior-session `crashes.log` files to `shader-prepare` ZIPs (`fadad0eb`). Confirmed RTX 2080 `isolated=191/230/155` (`8,211/6,970 MB`, `15 MB` free RAM) matches fix #1 above.

---

## [v0.7.4](docs/releases/v0.7.4.md) — New Year Special 2027 (Real Shared-Spill Baseline, NR Auto-Scale, Proactive Switch Layout, FSR Driving & Streamline Fixes)

- **Baseline-Relative Shared Memory Spill (`cardmem.rs`, `placeline.rs`, `trim.rs`, `mips.rs`, `poolheap.rs`, `host.rs`, `dlssfg.rs`)**: Added `SHARED_BASELINE` + `cardmem::shared_spill()` so Windows 11 WDDM 3.2 `NonLocal` usage (`1.1–1.3 GiB`) no longer triggers false-positive spill throttling, DLSS-G teardowns, or unnecessary queue drains (`1619 → 1619`).
- **Neural Rendering Unblocked + Auto-Scale (`dlss/nr.rs`)**: Removed the permanent `shared_used >= 512 MiB` hard block in `fits_live_feature_budget()`, added automatic `100% → 75% → 50%` VRAM-aware scale step-down on `≤ 10 GiB` cards, and exposed exact headroom/auto-scale reasons inside `nr::status()`.
- **Proactive Compact Switch Layout (`poolheap.rs`)**: Checked `skip_whole_isolation_on_tight_switch()` *before* `try_layout()` during live pool replacements on tight GPUs, fixing the `3.5–7.0 FPS` lock caused by double-allocating `1,822 MB` isolated + `757 MB` tiled over live old pools.
- **FSR 2× Driving Anti-Ghosting & Streamline Thread-Safety (`dlssfg.rs`, `fsrfg.rs`, `streamline.rs`)**: Tightened `fg_artifact_guards` resets (`65 ms` balanced / `48 ms` strict) and proportional `65%`/`50%` MV spike clamping (fixing `58 ms` rear-bumper stretching seen in `135444.png`), upgraded first-frame FG input logs to `INFO`, enforced present-thread affinity on `slDLSSGGetState`, deduplicated `slDLSSGSetOptions()` per Reflex frame, and calmed `14×` DLSS-G re-arm churn (`180` presents / `30 s` cooldown).
- **Observable Experimental UI, Polaris Pre-Flight & Worker `v0.7.4` (`rt.rs`, `settings.rs`, `pcsetup.rs`, `hyperport-server`)**: Added live F10 status readouts + `INFO` toggle logs for `rt_safe_opaque` and `fg_artifact_guards`, added Launcher `check_enhanced_barriers` for Polaris/Vega/Maxwell (`0x887A0004`), expanded `RELEASE_TIMELINE` to **43 unique entries (`v0.1.0` → `v0.7.4`)**, raised D1 heartbeat coalescing to `4 min` (`60 min` meta touch, `90 s` stats cache, quota cooldown), and added exact crash-signature bucketing (`relay-removal`, `enhanced-barriers`, `device-hung`, `oom`).

---

## [v0.7.3](docs/releases/v0.7.3.md) — New Year Special 2027 (DXCache Backoff, 8 GB NR Guard, 3-Engine MV Sanitizer & `v0.1.0`–`v0.7.3` History)

- **DXCache Adaptive Retrim Backoff (`crates/larp-gpu/src/drivercache.rs`)**: Fixed the `493–1,212 ms` every-8 s zero-new-view retrim storm seen on `10,240 MB` mapped caches in the `17:16` `v0.7.2` RTX 5060 playtest (`8 s → 20 s → 45 s → 90 s → 120 s` exponential backoff, `≥ 60 s` immediately after slow empty passes `≥ 150 ms`, resets on new views or RAM recovery).
- **8 GB Neural Rendering Admission Guard (`crates/larp-gpu/src/dlss/nr.rs`)**: Added `fits_live_feature_budget()` + deterministic `memory_blocked_for()` reserving estimated NGX feature memory (`~420 MB` at `1080p`) alongside `base_bytes` and blocking activation at `≥ 512 MiB` shared spill on `≤ 10 GiB` GPUs.
- **Compact Tight-Switch Layout & Verified Spill Recovery (`poolheap.rs`, `residency_priority.rs`)**: Lowered `skip_whole_isolation_on_tight_switch` from `92%` / `512 MiB` shared to `82%` / `256 MiB` shared (stops `7,221 / 6,906 MB` double-buffer spikes during `DLSS ↔ FSR ↔ XeSS` switches) and verified `fence.GetCompletedValue() >= 1` after `EnqueueMakeResident`.
- **3-Engine GPU Anti-Ghosting Parity (`dlssfg.rs`, `xefg.rs`)**: Wired the shared GPU `NaN`/`Inf`/velocity-spike/letterbox motion-vector sanitizer into Intel **`XeSS-FG`** (`xefg::tag`) ahead of `RES_MOTION_VECTOR` tagging matching **DLSS-G** and **FSR-FG**.
- **Overlay VRAM Clarity, Theme Sync & Launcher Architecture Badge (`larp-overlay`, `hardware.rs`, `main.ts`)**: Unified F9/F10 VRAM bars against DXGI budget with explicit `(target X.X)` labels, synced `Theme::ZETRA_GREEN` exactly to `launcher/src/style.css` (`#040706` / `#18b064` / `#26c473`), surfaced **`Windows x64` / `ARM64 (Experimental)` / `Linux / Proton (Experimental)`** in the Play hardware strip, expanded `RELEASE_TIMELINE` to **42 unique entries (`v0.1.0` → `v0.7.3`)** with **11 mojibake lines repaired**, scrubbed legacy `plugged.host` placeholders from `hyperport-server/.env.example`, and deployed live Cloudflare Worker **`v0.7.3`**.

---

## v0.7.2 — New Year Special 2027 (Anti-Ghosting, Experimental Matrix & Full History)

- **Universal Anti-Ghosting & FSR-FG Driving Fix (`dlssfg.rs`, `fsrfg.rs`, `xefg.rs`)**: Upgraded the existing GPU compute pass inside `dlssfg.rs` (zero extra barriers or passes) with full-frame `NaN` / `Inf` / `> 4096` velocity-spike motion-vector sanitization across **DLSS-G & FSR-FG**, sanitized DLSS-G `jitter`/`mvec_scale` and XeSS-FG `jitter`/`vectors_scale`/`frame_render_time` (`1.0..=150.0` ms) with `upscaler_epoch()` history resets, and wired the opt-in 3-part-synced Experimental **`fg_artifact_guards`** setting (`balanced` default / `off` / `strict`, `LARP_FG_ARTIFACT_GUARDS`) tightening hitch resets (`80 ms` balanced / `55 ms` strict), driving `camera_cut` bounds, and automatic letterbox MV zeroing under `strict`.
- **Grand Experimental Platform Matrix (`docs/PLATFORM_SUPPORT.md`, `scripts/launch-linux-experimental.sh`, `vendor.rs`)**: Added honest documentation & clean-room Proton/Wine/VKD3D-Proton launcher script (`LARP_HEAP_DIRECT=0`, `LARP_JOIN_EDGES=0`, `VKD3D_CONFIG=dxr11,force_raw_va_cbv`), `vendor::host_arch_label()` diagnostics, and clear labeling of **Linux OS** and **Windows ARM64 (WoA/Prism)** as **`EXPERIMENTAL`** alongside the hard 32-bit `x86` `4 GiB` VA explanation.
- **Full What's New History Preserved (`launcher/src/main.ts`)**: Kept **every historical version entry (`v0.4.8` → `v0.7.1`)** directly inside `RELEASE_TIMELINE` beneath **`v0.7.2`** while unifying all highlights in `BUILTIN_WHATS_NEW` under `v0.7.2`.
- **All `v0.7.1` Memory, Hardening & Lean D1 Upgrades Included**: Early `<= 9 GiB` cold-mip trimming across all GPU vendors, `1.5 GiB` physical RAM hysteresis, Anti-Lag 2 `GetModuleHandleExW` ownership guard, `fp8_wmma_allowed` spoof guard, opt-in `rt_safe_opaque` (`LARP_RT_FORCE_OPAQUE=1`), per-session `launcher.log` rotation, stale `vram-observed.json` cleanup, accurate `Avg FPS` Frame Time, diff-gated `saveConfig()`, single canonical logo cleanup, and `15×` leaner Cloudflare D1 backend (`0003` migration + `120 s` upsert coalescing + `90 s` heartbeats + per-instance crash dedup).

---

## v0.7.1 — Consolidated Reborn Stability, All-GPU Relief & Lean D1 Release

- **All-GPU `<= 9 GiB` Early VRAM Trim & `1.5 GiB` RAM Hysteresis (`vendor.rs`, `cardmem/trim.rs`, `commit_pressure.rs`)**: Extended `Tier::Warm` (`>= 80%`) cold-mip trimming via `early_tight_vram_trim()` to **all `<= 9 GiB` GPUs** (RTX 5060, RTX 4060, RTX 3070/3060 Ti, GTX 1070/1080, RX 7600, Arc A750) while keeping `submit_queue_cap()` AMD-only; added `RAM_TIGHT_FROM = 1.5 GiB` hysteresis leaving `Critical` physical RAM (eliminating 100× `Tight <-> Critical` oscillation); and invoked `drivercache::on_low_ram()` proactively from `commit_pressure::note()`.
- **Cloudflare D1 `15×` Write-Amp Elimination (`hyperport-server` migration `0003` + `worker.js` + `launcher/src/main.ts`)**: Fixed the `96,380 / 100,000` daily D1 row-write burn (and `580` HTTP `500` uncaught exceptions from earlier version `63130ec5`) by dropping 4 redundant secondary indexes on `main_sessions`, adding `120 s` conditional `ON CONFLICT ... DO UPDATE ... WHERE` write coalescing, raising visible launcher heartbeat cadence to `90 s`, extending pruning to `6 h`, switching Discord embed footers to dynamic `APP_VERSION`, and deduplicating `Top Crash Signatures (24h)` per `instance_id`.
- **Clean-Room Safety & Opt-In `rt_safe_opaque` (`antilag.rs`, `vendor.rs`, `rt.rs`, 3-Part Settings Sync)**: Added `GetModuleHandleExW(FROM_ADDRESS | UNCHANGED_REFCOUNT)` module-ownership verification inside AMD Anti-Lag 2 before invoking driver exports, added `vendor::fp8_wmma_allowed()` PCI-ID spoof guard, and wired the opt-in Experimental **`rt_safe_opaque`** setting (`off` default, `LARP_RT_FORCE_OPAQUE=1`) across **Launcher ↔ Runtime ↔ F10 Menu** to isolate RDNA3 / RX 7600 any-hit RT hangs.
- **Single-Session Telemetry, Diff-Gated Config & DMCA/Asset Hygiene**: Rotated `launcher.log` → `launcher.prev.log` on every launch and sliced error/telemetry reads from the latest `=== Hyperport ` marker; cleared stale `vram-observed.json` at launch; fixed `Frame Time` readout (`1000 / Avg FPS`); diff-gated `saveConfig()`; removed unused duplicate `assets/branding/logo*.png` files; and scrubbed local path/icon leftovers from `CHANGELOG.md` and `docs/releases/v0.1.3*.md`.

---

## v0.7.0 — New Year Special 2027 (All Consolidated Updates & Fixes)

- **All-Switch 5-FPS Lock & WDDM Spill-Collapse Fix (`cardmem/trim.rs`, `poolheap.rs`, `residency_priority.rs`, `dlssfg.rs`)**: Upgraded `trim_now_for_switch()` and `poolheap::place()` to reclaim `kept_mips`, idle heaps, copy slabs, and aux lists synchronously across **every** `Upscaler <-> Native`, Frame Generation, and MFG multiplier transition; blocked tight swaps (`>= 92%` VRAM or `>= 512 MiB` shared) from falling back to bloated whole-format heaps (`753 -> 908 MB`); lowered sustained spill-recovery triggers (`12 -> 8` frames); reset backoff on placement retirements; and added batch-level residency recovery telemetry (`elapsed_ms`, `deny_ok`, `fallback_ok`, `evict_failed`).
- **RX 7600 / `<= 9 GiB` AMD Tiered Queue Cap (`vendor.rs`)**: Capped queued `submitahead` batches at **`4`** at `Tier::Warm/Critical` and **`2`** at `Tier::Over`, paired with early `Tier::Warm` (`>= 80%`) cold-mip evacuation against `0x887A0005/06` TDR pileups.
- **FSR FG Finite Camera Guards & Optical-Flow Reset (`fsrfg.rs`, `dlssfg.rs`)**: Normalized `cameraNear < cameraFar` planes under `DEPTH_INVERTED`, clamped `frame_ms` (`1.0..=150.0` ms), sanitized non-finite `jitter`/`vectors_scale`/`fov`/`position`/camera axes (auto-resetting optical flow on corrupt frames), and reset history on hitches + `upscaler_epoch()` switches (`LARP_FSR_FG_SWAP_PLANES=1`).
- **Hardened Cloudflare Worker (`hyperport-server`)**: Added lazy `workerStartedMs` uptime initialization alongside shared PoP Edge Cache (`5 min` releases / `60 s` stats), release-fingerprint D1 write suppression (fixing the `580` HTTP `500` D1 quota spike), `4 s` upstream timeouts, and top-level `try/catch` error shields preserving Discord ZIP delivery.
- **Consolidated `v0.7.0` Feature & Fix Catalog (Unified in What's New)**: 30s DLSS-G `0xbad00001` circuit breaker, clean `shader-prepare` bundles, Arc B580 `copy_list` retry + `GetDeviceRemovedReason`, bounded 4,096-entry negative compute PSO cache (`0x80070057`), DXR Tier 1.1 gating, `/GUARD:CF` + release-only `/DEBUG:NONE` + `+crt-static` (`0` REA exposures), demand-paged `SEC_RESERVE` commit, lazy commit pressure tiers, `4-8 MiB` `ownedslab` slot reuse, `16 MiB / 8 ms` `ramtrim`, `8 s` DXCache retrims & RAM-scaled margins (`1/2/3 GiB`, `20%` RAM `2-6 GiB`), `MFG-Unlocker v1.8.2`, `2×–6×` MFG, Reflex 2.0/Frame Warp, Neural Rendering, Ray Reconstruction, XeSS `ID3D12PipelineLibrary` pre-warm + live `xefg` rebuild, `FSR 4`, lockup-free Native TAAU, VRR, Hybrid P/E scheduling, `FenceCall` batching, `phase_room`, AVX2 `vptest` & `fast_bcpack`, `vehlock`+`vehfree`, 64-bit XMA SIMD mixer, `IoRing`/`Overlapped` DirectStorage, Royal Emerald & Obsidian Launcher/Portal (`logo-nobg.png` & `logo-bg.png`), 17 WebAudio SFX + auto-ducked ambient presets, `50,000`-line zero-drop Console, `F3` overlay screenshots, Alt-Tab/occlusion stability, `.zip`/load-ordered Mods Manager, `os error 4551` 1-click PowerShell copy, per-launch `crashes.log` rotation, quieted GFX10 descriptor skips, `Top Crash Signatures (24h)`, and GitHub `HEAD` rate-limit fallback.

---

## v0.6.8 — New Year Special 2027 (All Consolidated Updates & Fixes)

- **Widened DLSS-G `0xbad00001` Circuit Breaker (`streamline.rs`)**: Expanded the 5-failure trip window from **`15 s` → `30 s`** to catch real `16.5 s`-spaced RTX 3060 / driver `621.47` evaluate failure bursts seen in report `1279bfa3` (`167` errors on `4x` DLSS-G MFG).
- **Clean `shader-prepare` Telemetry (`launcher/src-tauri/src/server_sync.rs`)**: Stopped attaching stale prior-play `vram-observed.json` files to `shader-prepare` diagnostic ZIPs (eliminating `91,800`-sample carry-over seen in `b019d373`).
- **Cloudflare Worker D1 Quota & `500` Error-Shield (`hyperport-server`)**: Fixed the `580` HTTP `500` uncaught-exception spike (`02:00–05:30 AM IST` → `0%` at `00:00 UTC` D1 quota reset) with shared Edge Cache (`caches.default`: 5 min releases / 60 s stats), release-fingerprint change detection skipping redundant `main_releases` D1 writes, `4 s` upstream fetch timeouts, `3 min` admin-embed throttling, `60 min` pruning, and graceful D1/top-level `try/catch` fallback (Discord ZIP delivery preserved during D1 errors).
- **All Consolidated `v0.6.8` Highlights**: FSR FG normalized `cameraNear < cameraFar` clip planes + `frame_ms` clamp (`1.0..=150.0` ms) + hitch/`upscaler_epoch` resets + non-finite guards (`LARP_FSR_FG_SWAP_PLANES=1`); pre-replace `AliasPool` `trim_now_for_switch()` (`>= 85%` VRAM or `>= 256 MiB` shared) & RAM-scaled DXCache low-RAM re-trim (`20%` RAM, `2..=6 GiB`); Arc B580 `copy_list()` retry + `GetDeviceRemovedReason` reporting; release-only `/DEBUG:NONE` + `/GUARD:CF` hardening (`0` REA exposures); RDNA3 `<= 9 GiB` AMD early `Tier::Warm` trim & `submitahead` queue cap (`4`); bounded 4,096-entry negative compute PSO cache (`0x80070057`); `os error 4551` 1-click PowerShell exclusion copy; per-launch `crashes.log` rotation & preserved `sessionPeakUsedMb`/`sessionMaxPressureLevel`; lazy commit pressure tiers, `repromote_live_all()` exponential backoff, `16 MiB / 8 ms` `ramtrim`, `MFG-Unlocker v1.8.2`, `2×–6×` MFG & VRR, DXR Tier 1.1 gating, Hybrid P/E scheduling, `vehlock`+`vehfree`, quieted GFX10 descriptor-as-data skips, Royal Emerald & Obsidian Launcher/Portal UI, 17 procedural WebAudio SFX voices + auto-ducked ambient music, zero-drop 500-row streaming Console, `F3` overlay screenshots, `.zip`/load-ordered Mods Manager, and Cloudflare Workers + D1 SQLite relay with crash-signature clustering and GitHub `HEAD` rate-limit fallback.

---

## v0.6.7 — New Year Special 2027 (All Consolidated Updates & Fixes)

- **FSR Frame Generation Driving & Ghosting Fix (`fsrfg.rs`, `dlssfg.rs`, `dlss.rs`)**: Normalized `cameraNear < cameraFar` clip planes passed to `ffxDispatchDescFrameGenerationPrepareV2` (fixing the swapped `[far, near]` bug under `DEPTH_INVERTED`), clamped `frame_ms` (`1.0..=150.0` ms), guarded non-finite `vectors_scale` / `jitter` / `fov`, reset optical-flow history after `> 100–120 ms` hitches and across every live `DLSS ↔ FSR ↔ XeSS ↔ TAAU` upscaler switch via `upscaler_epoch()`, and added `LARP_FSR_FG_SWAP_PLANES=1`.
- **8 GB / 16 GB 5-FPS Spill-Collapse Protection (`poolheap.rs`, `drivercache.rs`)**: Triggered `trim_now_for_switch()` before `replacing = true` `AliasPool` rebuilds whenever VRAM exceeds `85%` of budget or shared memory exceeds `256 MiB`, and scaled DXCache low-RAM re-trim thresholds to `20%` of physical RAM (`2..=6 GiB`) so 16 GB PCs reclaim mapped shader views before free memory collapses.
- **Intel Arc B580 Copy-Queue Hardening (`host.rs`)**: Added one retry of `copy_list()` before fatal abort and logged `GetDeviceRemovedReason` status.
- **Release-Only `/DEBUG:NONE` Hardening (`tools/build.ps1`)**: Passes `/DEBUG:NONE` alongside `/Brepro`, `/GUARD:CF`, and `+crt-static` exclusively for release builds to clear bare CodeView PDB paths in REA audits while preserving `debug = 2` in `[profile.diagnostics]`.
- **Consolidated `v0.6.7` Highlights (Everything Shipped & Hardened Together)**: RDNA3 `<= 9 GiB` AMD early `Tier::Warm` VRAM trim & `submitahead` queue cap (`4`), bounded 4,096-entry negative compute PSO cache (`0x80070057`), DLSS-G `0xbad00001` 5-failure / 15s circuit breaker, per-launch `crashes.log` rotation, preserved `sessionPeakUsedMb`/`sessionMaxPressureLevel`, RAM-scaled DXCache margins (`1/2/3 GiB`), `os error 4551` 1-click PowerShell exclusion copy, lazy commit pressure tiers, `repromote_live_all()` exponential backoff, `16 MiB / 8 ms` `ramtrim`, `MFG-Unlocker v1.8.2`, `2×–6×` MFG & VRR, DXR Tier 1.1 gating, Hybrid P/E scheduling, `vehlock`+`vehfree`, quieted GFX10 descriptor-as-data skips, Royal Emerald & Obsidian Launcher/Portal UI, 17 procedural WebAudio SFX voices + auto-ducked ambient music, zero-drop 500-row streaming Console, `F3` overlay screenshots, `.zip`/load-ordered Mods Manager, and Cloudflare Workers + D1 SQLite relay with crash-signature clustering and GitHub `HEAD` rate-limit fallback.

---

## v0.6.6 — RDNA3 Flight Cap, REA-Verified Hardening (`/guard:cf` & PDB Strip) & `4551` Helper

- **RDNA3 / `<= 9 GiB` AMD Submit-Queue Depth Cap (`vendor.rs`, `cardmem/trim.rs`, `submitahead.rs`)**: Added `vendor::submit_queue_cap()` capping queued `submitahead` batches at `4` whenever tight `<= 9 GiB` AMD GPUs reach `Tier::Warm` (`>= 80%` VRAM), preventing deep mesh/compute flight pileups into 8–9 s TDR hangs (`57c7a83f`).
- **REA-Verified Release Hardening (`.cargo/config.toml`, `Cargo.toml`, `launcher/src-tauri/Cargo.toml`)**: Enabled **`/GUARD:CF`** linker flag and **`debug = false` / `strip = "symbols"`** on release profiles (keeping `[profile.diagnostics]` at `debug = 2`), clearing `native.pdb_path` exposure on both `Hyperport.exe` and `HyperportLauncher.exe`. Verified `d3dcompiler_47.dll` is intentionally used by `arc.rs`, `host.rs`, `indirect.rs`, `mesh_rest.rs`, and `rt.rs`.
- **Smart App Control (`os error 4551`) 1-Click Recovery (`launcher/src/main.ts`)**: Added **Copy Exclusion Command** button copying the exact Administrator PowerShell `Add-MpPreference -ExclusionPath` command for the user's Hyperport folder.

---

## v0.6.5 — Crash Hardening, Negative PSO Cache, FG Circuit Breaker & Clean Telemetry

- **RX 7600 / `<= 9 GiB` AMD Early VRAM Relief (`cardmem/trim.rs`)**: Triggered cold-mip evacuation already at `Tier::Warm` (`>= 80%`) on tight `<= 9 GiB` AMD GPUs before WDDM shared spill escalates toward `103%` saturation (`0x887A0005/06` mitigation).
- **Negative Compute PSO Cache (`pipeline/host.rs`)**: Added a bounded 4,096-entry cache for permanently refused `0x80070057` (`E_INVALIDARG`) compute PSOs so future draws skip driver retries in `< 1 µs` (eliminating GTX 1660 Ti `12.8 FPS` 1% low retry stalls).
- **DLSS-G `0xbad00001` Circuit Breaker (`streamline.rs`, `dlssfg.rs`)**: Automatically trips after **5 evaluate failures within 15s**, cleanly disabling DLSS-G and freeing Streamline VRAM instead of stalling in evaluate loops (resets cleanly when switching generators).
- **Clean Session Telemetry (`process.rs`, `vram.rs`, `cardmem/observed.rs`)**: Rotated `crashes.log` → `crashes-prev.log` before each `Kind::Play` launch (eliminating stale historical crash carry-over into clean reports) and preserved `sessionPeakUsedMb`, `sessionMaxPressureLevel`, and `sessionOverTargetSamples` across live upscaler switches.
- **RAM-Scaled DXCache Headroom (`drivercache.rs`)**: Added `ram_scaled_margin()` (`1 GiB` on `>= 32 GiB`, `2 GiB` on `12–32 GiB`, `3 GiB` on `< 12 GiB` RAM) to reduce `Tight ↔ Critical` commit pressure oscillations on 16 GB RAM hosts.
- **Launcher Audio Ducking & Worker Crash Clustering (`audio.ts`, `worker.js`)**: Smoothly ducks Launcher ambient music while `Hyperport.exe` runs (`setMusicDuck`), and adds `Top Crash Signatures (24h)` auto-grouping `(gpu_arch + error_code)` to the Cloudflare Worker private monitor embed.

---

## v0.6.4 — Hyperport Reborn Complete Release

- **Memory, VRAM & WDDM Spill Recovery**: Added lazy commit pressure tiers (`Normal → Tight → Critical`), drained-queue `repromote_live_all()` with **`15s → 30s → 60s → 120s`** exponential backoff, `3 GiB+` spill protection across 4–16+ GB GPUs, `16 MiB / 8 ms` acute low-RAM `ramtrim` slices, **`8s`** low-RAM `drivercache` retrims, and `XeSS` pre-switch cache trimming.
- **Frame Generation, Upscalers & Smooth Switching**: Eliminated the native `TAAU` switch lockup when leaving `DLSS`/`FSR`/`XeSS`, freed idle FG buffers on transitions, unified **`MFG-Unlocker v1.8.2`** (SHA-256 verified), skipped redundant `slDLSSGSetOptions(Off)` calls in `dlssg_rearm()`/`resizing()` when already off, deduplicated Streamline `0xbad00001`/`manageVRAM` spam, validated 4K `HUDLessColor` dimensions, and refined `PresentQueue` + VRR (`vrr_mode`).
- **Full Fidelity & Multi-Vendor GPU/CPU Support**: Defaulted to full Series X fidelity with native mip LOD clarity, DXR Tier 1.1 shader-replacement gating (GTX 10/16 & RX 5000 fix), staggered sparse unmaps, fair VRAM-based GPU ranking, NVIDIA/AMD/Intel (`FSR 4`, Arc atomic64) parity, Hybrid P/E scheduling, `vehlock` + `vehfree`, WDDM batching, and submit-ahead.
- **CI Fix & Log/Telemetry Hygiene**: Normalized `pipeline.rs` inside `inline_v2::legacy_pass()` so `legacy_v1_fingerprint` passes cleanly, demoted known optional GFX10 `a descriptor read only as data` skips from `WARN` to `DEBUG`, coalesced `title memory by address` uncopied-page fault warnings (1st `WARN`, repeats every 64th at `DEBUG`), isolated `shader-prepare` telemetry from stale play-session metrics, and fixed `fps1Low` (`onePercentLow`) + true session-mean `fpsAvg`.
- **Reborn UI, Studio WebAudio, Console & Mods**: Unified **`logo-nobg.png`** & **`logo-bg.png`** branding in Royal Emerald & Obsidian clay/glass style, added 17 procedural WebAudio SFX voices with **Emerald / Obsidian / Pulse** ambient presets, zero-drop streaming Console (500-row window + `Top (#1)` / `Earlier` / `Newer` / `Latest`), `F3` overlay screenshots (5 s timeout), Alt-Tab/occlusion handling, `.zip` mod extraction, `MenyooDX12.dll` auto-rename, `.hyperport-mod-order.json` ordering, and `os error 4551` / `0x887A0004` diagnostics.
- **Cloudflare Workers + D1 Serverless Backend**: Batched `DB.batch()` queries, 10s edge stats caching, **5-minute D1-backed release caching with GitHub HTML `HEAD` rate-limit fallback** (eliminating false `GitHub: DOWN` monitor status), HTTP `429 Retry-After` webhook retries, and automatic multipart Discord ZIP diagnostics.

---

## v0.6.31 — False Shader-Warning Relief & DMCA Hygiene (`v0.6.3 → v0.6.31`)

- **Eliminated False `runtime-error` Shader Noise (`crates/larp-gpu/src/pipeline.rs`)**: Demoted known untranslatable optional GFX10 compute shaders (`a descriptor read only as data is not supported` after `with_measured_descriptors` retry) from `WARN` to `DEBUG`, stopping bogus error alerts on healthy RTX 3060 (`40 Avg / 94.1 End FPS`), RTX 5090, RX 7600, and Arc B580 runs.
- **DMCA Hygiene Scrub (`shaders/disabled/foliage_mesh_common.hlsli`)**: Removed the last commercial title string in shader comments; audited all 1,317 tracked files for zero leaked webhooks/tokens or `portwatch` strings.
- **Separate `hyperport-server` Source Commit**: Initialized clean git repository inside `hyperport-server` (excluding `target/`, `.wrangler/`, `node_modules/`, `.env`).

---

## v0.6.3 — Spill-Loop Backoff, XeSS Pre-Switch Trim, DXCache Relief & Clean Telemetry (`v0.6.2 → v0.6.3`)

- **Residency Recovery Backoff (`crates/larp-gpu/src/poolheap.rs`)**: Measured `shared_used()` before/after `repromote_live_all()` with **`15s → 30s → 60s → 120s`** exponential backoff when shared memory fails to shrink, preventing repeated queue-draining `Evict` + `MakeResident` stalls on full 8 GB cards.
- **XeSS Pre-Switch Trim (`crates/larp-gpu/src/xess.rs`)**: Invoked `cardmem::trim::trim_now_for_switch()` ahead of `xessCreateContext` / `xessBuildPipelines` to free spare caches before XeSS allocates scratch resources.
- **Faster Low-RAM DXCache Retrim & Honest Spill Telemetry (`drivercache.rs`, `cardmem.rs`)**: Cut `PRESSURE_RETRIM_COOLDOWN_MS` from `12s` to `8s` and updated `vram-observed.json` sampling to record active WDDM spill pressure (`>= 512 MiB` shared + `>= 85%` budget).
- **Shader-Prepare Telemetry Isolation (`launcher/src/main.ts`)**: Cleared `fpsAvg`/`onePercentLow`/`frameMs` and scoped error extraction strictly to the current run's log buffer on `shader-prepare` reports, eliminating stale prior-session carry-over (`HP-MAIN-58850DED`).

---

## v0.6.2 — Official Reborn Branding, Studio WebAudio, MFG v1.8.2 & Edge Load Balancing (`v0.6.1 → v0.6.2`)

- **Unified Official Branding & Redesigned Portal**: Replaced mixed legacy logos across Launcher, executable icons (`icon.ico` from `logo-bg.png`), website (`hyperport-server/static`), and `README.md` with crisp true-alpha **`logo-nobg.png`** and **`logo-banner.png`/`.jpg`**, plus refined Royal Emerald & Obsidian clay/glass styling.
- **Studio Procedural WebAudio (`launcher/src/audio.ts`, `config.rs`, `main.ts`)**: Added 17 distinct filtered WebAudio SFX voices, consolidated `syncLauncherAudio()`, wired independent SFX/Music volume fields (`serde(default)`), and added selectable **Emerald / Obsidian / Pulse** ambient presets.
- **MFG-Unlocker v1.8.2, Streamline Rate-Limiting & Crash Diagnostics**: Unified `get-runtimes.ps1`, `runtimes.rs`, `main.ts`, and 12 locale packs on **`dashdogy/MFG-Unlocker v1.8.2`**; added atomic cooldown deduplication for `0xbad00001` / `manageVRAM` bursts in `streamline.rs`; added friendly `os error 4551` & `0x887A0004` recovery notices; and scrubbed residual comment/test identifiers.
- **Cloudflare Workers + D1 Load Balancing (`hyperport-server/cloudflare`)**: Added `worker_state` D1 migration (`0002_kv_state.sql`), batched `DB.batch()` queries, 10s edge stats caching, 10-min throttled session pruning, HTTP `429 Retry-After` retries, `*/5 * * * *` cron trigger, and private secret-only live real-member Discord embed updates (`POST ?wait=true` → `PATCH /messages/{id}`).

---

## v0.6.1 — Native Switch Lockup Fix, WDDM Spill Recovery & Telemetry Accuracy (`v0.6.0 → v0.6.1`)

- **Native TAAU Switch 5 FPS Lockup Fix (`dlssfg`, `dlss`)**: Fixed DLSS FG remaining active (`Generator::Dlss` with `no_inputs` VRAM retained) across `XeSS/DLSS/FSR → Game Default (TAAU)` transitions by checking `!dlss::on()` in `dlssfg::wanted()`, tightening `retain_when_off()` bounds (`384 MiB` / `over_target()`), and invoking `dlssfg::on_upscaler_switching()` + `cardmem::trim::trim_now_for_switch()` before native target reallocation.
- **WDDM Shared-VRAM Recovery & 4–6 GB Spill Guard (`host`, `poolheap`, `residency_priority`, `cardmem`)**: Wired drained-queue `repromote_live_all()` (`Host::settle` → `Evict` + `EnqueueMakeResident`/`MakeResident`) to migrate WDDM-spilled heaps back into Dedicated VRAM (`15s` cooldown, `512 MiB` / `85%` triggers) and lowered `SPILL_GUARD_MIN_DEDICATED` to `3 GiB` to protect 4–6 GB GPUs as well as 8–16+ GB cards.
- **Faster Low-RAM DXCache Trimming (`drivercache`, `ramtrim`)**: Reduced low-RAM retrim cooldown (`25s → 12s`) and added `16 MiB` (`PRESSURE_SLICE_BYTES`) / `8 ms` (`PRESSURE_BUDGET`) trimming under `< 2 GiB` free RAM (`acute_pressure`).
- **Telemetry Accuracy & F10 Hint Fix (`launcher`, `hyperport-server`, `larp-hle`)**: Renamed Tauri `submit_bug_report` param `fps_1low` → `one_percent_low` (`onePercentLow`) to eliminate `fps1Low: null`, replaced tail-only `fpsAvg` with true session mean (`computeSessionAvgFps`) rounded to 1 decimal, added 1-decimal rounding in `worker.js`, and updated the stale F10 `"System page"` tooltip to `"Runtimes page"`.

---

## v0.6.0 — Hyperport Reborn (`v0.5.1 → v0.6.0`)

- **Cloudflare Workers + D1 SQLite Backend (`hyperport-server/cloudflare`)**: Replaced retired hosting with a zero-cost serverless HTTPS backend & Discord `FormData` multipart `.zip` relay, unified Main channel endpoints, GitHub/GTAHub release caching, and structured auto-telemetry (`shader-prepare`, `session`, `low-perf`, `low-spec`, `runtime-error`, `crash`).
- **DMCA Hygiene & 100% Fidelity Defaults**: Removed `.portwatch`, duplicate decode tables, and commercial title strings across core/launcher/12 locales; moved NVIDIA driver profile management to `apps/hyperport-runtime/src/nvprofile.rs`; gated `cardmem::adaptive_drop` behind opt-in env flags; defaulted new configs to `series-x` with `DiscreteHighPerformance` VRAM-fair GPU selection across NVIDIA, AMD, and Intel.
- **Engine, Capture & Multi-GPU Stability (`rt`, `shader_replace`, `sparse`, `ownedslab`, `dlssfg`, `sampler`, `host`, `capture`)**: Gated RT replacements on DXR Tier 1.1 (eliminating GTX 10/16 & RX 5000 `0x80070057` errors), staggered sparse unmapping (`idle_unmap_cap`), validated Streamline `HUDLessColor` dimensions, wired `WM_KEYDOWN` `F3` overlay capture with `5s` timeout, and released topmost focus across Alt-Tab / Snipping Tool / `DXGI_STATUS_OCCLUDED`.
- **Unlimited Console & Mods Load Order (`launcher`)**: Built zero-drop windowed Console streaming with `Top (#1)` / `Earlier` / `Newer` / `Latest`, `.zip` mod archive extraction, automatic proxy `dxgi.dll` rename to `MenyooDX12.dll`, persistent `.hyperport-mod-order.json` sorting, and duplicate/ASI-host conflict detection.

---

## v0.5.1 — CPU L1 PSO Cache, Restartless XeSS-FG & 50K Console Streaming (`v0.5.0 → v0.5.1`)

- **CPU Hot Paths & Off-Thread COM Reaping (`larp-hle`, `larp-gpu`)**: Added per-thread 256-entry L1 PSO cache with teardown tracking, CPUID-gated AVX2 `vptest` sparse scanning, vehicle free-list corruption/loop guards (`vehfree` + `vehlock`), and default-on off-thread COM retirement (`LARP_OPT_RELEASE_HELD`).
- **Restartless XeSS-FG, Background Pre-Warming & F3 Overlay Capture**: Added `ID3D12PipelineLibrary` XeSS pre-warming, async Neural Rendering shader compilation, live `xefg` swap-chain rebuilds in `Host::present`, `300 ms` Alt-Tab/screen-share DLSS-G focus debounce, and `F3` overlay screenshots captured after F9/F10 rendering.
- **Multi-Vendor GPU Widening & Console Upgrades**: Tightened `< 14 GiB` `4 MiB` card slabs, extended `ramtrim` to `PAGE_READWRITE` driver-cache views with `<= 16 GiB` startup deferral, widened Polaris/Vega/APU & Intel UHD/Iris Xe detection, skipped pre-Turing GTX Streamline probes without an unlocker, and eliminated `1,500`-line truncation (`50,000` stored lines).

---

## v0.5.0 — Subrender Boost, Switch-Freeze Elimination & 4–16 GB Tier Scaling (`v0.4.9 → v0.5.0`)

- **CPU, Subrender & Switch Latency**: Enabled `LARP_SUBRENDER_SKIP_YIELD`, `LARP_SUBRENDER_WAVE_BOOST`, and `LARP_SUBRENDER_TARGETED_WAKE` by default; isolated DirectStorage workers (`BELOW_NORMAL`); disabled multi-group `sendprep` splits on `<= 12T` CPUs; subtracted `settle` waits in `Host::submit`; replaced synchronous `trim_now_for_switch` storms with async `trim::wake()`; and prebuilt XeSS PSOs during context init.
- **4–16 GB VRAM & Physical-RAM Scalability**: Fixed `CommitPressure` missing low physical RAM behind pagefile growth; enabled `AliasPool` sharing up to `17 GiB` on `12–16 GB` GPUs; moved `ownedslab::SHARED` onto slot-reusing `4–8 MiB` swept heaps; enabled `copyheaps` packing for `tight_budget()` GPUs; shrank `PC` heaps to `32 MiB`; lowered `LARP_BURY_LAG` (`12`) and `kept_limit` (`48–128 MiB` on `4–6 GB`); and added intermediate `whole: [R11G11B10]` alias isolation fallback.
- **GTX/Intel Recognition & Launcher/UPI Sync**: Added GTX/TITAN & Intel `translation_supported` recognition, fixed Maxwell GM200 PCI detection, displayed `Pool::FedHeap` in F9 VRAM breakdown, migrated defaults to `60 FPS`, auto-rebound `shader-replace`, integrated `UPI (mushi@junio)` QR assets, fixed Console `WRN`/`ERR` counts & duplicate exports, and stamped `HYPERPORT_BUILD_ID` (`0.5.0`).

---

## v0.4.9 — Non-Blocking Residency Recovery, Physical-RAM WarmPool & 60 FPS Preset (`v0.4.8 → v0.4.9`)

- **Hitch Elimination & Non-Blocking Recovery**: Replaced blocking queue-draining `Evict` + `EnqueueMakeResident` stalls inside `repromote_live_heaps` with non-blocking `SetResidencyPriority(HIGH)` + spill cache trimming, and separated settled wait time from `pre_prep_ms` telemetry.
- **Copy-Slab Budget & Low-RAM WarmPool Caps**: Fixed `LARP_COPY_SLAB_BUDGET` latching `false` before DXGI adapter figures initialized, enforced `commit.min(physical)` `WarmPool` caps + `low_ram` growth clamping on `<= 16 GiB` PCs, raised `lowram` floor to `3 GiB`, and doubled `ramtrim` slices below `2 GiB` free RAM.
- **Overlay Advisor, 60 FPS Preset & Vendor Policy CI**: Fixed false `"Turn off Neural Rendering"` warnings when NR is inactive (`nr::epoch() != 0 && nr::reserve_active()`), updated Optimal Preset to `60 FPS` + ReBAR, and aligned `fsr4model`, `igdext`, and `nvapi_cvv` vendor policies with zero `larp-gpu` warnings.

---

## [v0.4.8](docs/releases/v0.4.8.md) — Commit/RAM Relief, All-Pool Spill Recovery, WDDM Batching & Launcher Startup Rules (`v0.4.7 → v0.4.8`)

- **System RAM, Commit & VRAM Spill Recovery (`xmem`, `main.rs`, `host`, `ownedslab`, `heaps`, `pager`, `cardheld`, `oomretry`, `dlssfg`, `sharpen`, `mips`)**: Switched `XMemAllocatePhysicalPages` to lazy `SEC_RESERVE` commit on `<= 20 GiB` RAM PCs (`LARP_XMEM_LAZY_COMMIT`) with `ERROR_COMMITMENT_LIMIT` backoff retries (`LARP_COMMIT_RETRY`) and tightened `mimalloc` purge delay (`10 ms` on `<= 16 GiB` RAM); swept finished auxiliary command-list pools (`SMALL_LISTS`, `SMALL_COMPUTE_LISTS`, `COPY_LISTS`) so shadow buffers cannot leak; auto-enabled `LARP_COPY_SLAB_BUDGET` on `<= 12 GiB` GPUs; added synchronous empty heap/slab/kept-mip reclaim before `repromote_live_all`; extended reclaim tracking to `Pool::Bind`, `FrameGen`, and `Sharpen`; lowered 8 GB Series X category cap (`1664 MiB`); added PDH local-VRAM contention sampling (`cardheld`); and added `oomretry` cache-reclaim retries around heap/texture allocation failures.
- **CPU Pacing, OM Bind Dedup & Multi-Vendor GPU Support (`submitahead`, `queue`, `bg_throttle`, `draw`, `phase_room`, `advisor`, `nvapi_cvv`, `igdext`, `fsr4model`)**: Added `LARP_WDDM_BATCH` coalescing, `MOST_QUEUED = 128`, spin-before-park, allocation-free `FenceCall`, and power-throttling opt-out in `submitahead`; throttled in-world driver compiler threads (`nvgpucomp64.dll` / `amdxc64.dll`) via `bg_throttle`; added redundant `OMSetRenderTargets` elision (`LARP_V2_BIND_DEDUP`); added 128-slot render-phase ring room waits (`LARP_PHASE_QUEUE_WAIT`); added NVIDIA PCI device-ID detection so all Turing/Ampere cards reliably hold Preset K; added NVAPI CPU-Visible VRAM heaps (`LARP_CVV`), Intel Arc A-series typed 64-bit atomic emulation (`LARP_ARC_ATOMIC64`), and AMD FSR 4 provider selection (`LARP_FSR4_MODEL`).
- **Launcher Rules 1–9 & Portal Sync (`launcher`, `hyperport-server`)**: Added automatic required runtime installation before Play, boot-session + build-aware shader prep stamps, automatic initial safe PC setup + bundled `shader-replace` resolution, non-blocking automatic session/crash telemetry, blended Main Server online player counter, always-active auto-update checks, and cleaned legacy UI/runtime copy.

---

## [v0.4.7](docs/releases/v0.4.7.md) — Multi-Pool WDDM Spill Recovery, 4–12 GB VRAM Pacing, FSR Barrier Flush & Enhanced Readback Sync (`v0.4.6 → v0.4.7`)

- **All-Pool WDDM Residency Recovery (`residency_priority`, `resource`, `placedrt`, `shadow`, `poolheap`, `cardmem::trim`, `mips`)**: Extended residency reclaim tracking across all live every-frame `HIGH`-priority heaps and committed resources (`AliasPool`, committed `Textures`, standalone `placedrt` heaps, and `FedHeap`) with weak COM-safe handle tracking, zero-floor cold-mip purge (`trim_cold_for_spill`), and chunked `Evict` + `EnqueueMakeResident` / `MakeResident` recovery on drained GPU queues so `4–8 GB` GPUs never lock at `4–6 FPS` after live upscaler/FG transitions.
- **Spill Prevention, Block Sizing & Host RAM Relief (`texheap`, `cardmem`, `drivercache`)**: Switched D3D12MA pool top blocks to `16 MiB` below `9 GiB` (`4/6/8 GB` cards) and `32 MiB` across `9–13 GiB` (`10–12 GB` cards), paused block growth during active WDDM shared-memory spills (`>= 192 MiB` shared at `>= 85%` budget), lowered background cold-mip spill thresholds (`128 MiB`), and accelerated NVIDIA DXCache working-set trimming below `3 GiB` free RAM (`25 s` cooldown).
- **FSR Dispatch Barrier Flush, Enhanced Readback Sync & FG Lock Telemetry (`fsr`, `barriers`, `copyback::readbacks`, `dlssfg`, `host`)**: Flushes queued `HostList` resource barriers ahead of `ffxDispatch`, replaces legacy UAV readback barriers with scoped `ACCESS_COPY_SOURCE` enhanced barriers (`around_buffer_reads`), and isolates `fg_lock_ms` / `fg_submit_ms` / `fg_present_ms` in hitch telemetry.

---

## [v0.4.6](docs/releases/v0.4.6.md) — Universal GPU & CPU Coverage, Memory Recovery & Portal Upgrade (`v0.4.2 → v0.4.6`)

- **Universal GPU & CPU Coverage (`placedrt`, `advisor`, `hardware.rs`, `budget.rs`, `overlay::advisor`)**: Enabled standalone 64 KiB-aligned RT placement (`placedrt`) across all supported **NVIDIA (GTX 900/10/16 & RTX 20/30/40/50)**, **AMD Radeon (Polaris, Vega, RDNA 1–4)**, and **Intel (Arc, Iris Xe, UHD)** D3D12 adapters; fixed `apps/hyperport-runtime::advisor` to use `!cpu.meets_baseline` across both **Intel and AMD x64 CPUs**; and unified full multi-vendor GPU classification in both Launcher and overlay advisor.
- **UPI Support & v0.4.6 Sync (`launcher`, `hyperport-server`, `README.md`)**: Integrated **UPI (`mushi@junio` + `upi_qr.jpeg`)** support modal across Launcher, Portal Website, and README; synced `0.4.6` across all manifests and bundled all `v0.4.5` switch-isolation, low-RAM (`< 2 GiB` physical free RAM), `mimalloc` purge (`60 ms`), `title_cpu` spin/CAS/WaitOnAddress, `dlss::sanitize` `3x3` NaN recovery, and automatic failed-session telemetry improvements.

---

## [v0.4.5](docs/releases/v0.4.5.md) — CPU Frame Pacing, Non-Blocking Memory Recovery & Morphic Platform Upgrade (`v0.4.2 → v0.4.5`)

- **Non-Blocking Switch Isolation & Emergency Reclaim (`poolheap`, `placedrt`, `cardmem::commit`, `lowram`, `hyperport-runtime`)**: Fixed `fits_with_switch` double-counting FG headroom + `reserve()` to preserve `R11G11B10` HDR isolation across upscaler transitions, removed synchronous `Evict` + `MakeResident` stalls from `on_replaced_pool_freed`, extended `placedrt` to all NVIDIA Blackwell GPUs, expanded `cardmem::commit::reclaim_emergency` (idle card/PC spares + cold mips), tightened `lowram::look` on `< 2 GiB` physical free RAM, and tuned `mimalloc` `MI_OPTION_PURGE_DELAY` (`60 ms` on `<= 16 GiB` RAM).
- **CPU Spin/CAS/Queue Pacing & HDR NaN Recovery (`larp-loader::title_cpu`, `dlss::sanitize`)**: Applied verified retail `1.0.2.1` CPU spin (`lock`, `pop`, `bit`, `heap`, `div`), `lock xadd`, and `WaitOnAddress` queue backoff patches, and upgraded `dlss::sanitize` from `0.0` black-tile fill to `3x3` finite neighbor mean recovery.
- **Legacy GPU Compatibility, Auto-Telemetry & Forest Green Portal (`launcher`, `hyperport-server`)**: Recognized `GTX 10` (`pascal`) / `GTX 9` (`maxwell`) cards and restricted `LARP_SL_PRELOAD=1` to RTX GPUs, wired automatic failed-session crash/error upload + `7952987A/settings.ini` + `vram-observed.json` reporting, upgraded Launcher & 3-in-1 Server portal UIs (`#148f52` forest green / `#050807` obsidian), and added live Console search and VRAM headroom delta badges.

---

## [v0.4.2](docs/releases/v0.4.2.md) — Switch `R11G11B10` Preservation, Paging Recovery & Low-RAM Copy-Slab Trim (`v0.4.1 → v0.4.2`)

- **Preserve `R11G11B10` Isolation Across 8 GB Upscaler Switches (`poolheap`)**: Triggers `cardmem::trim::trim_now_for_switch()` before replacement AliasPool layout (`replacing=true`) and `xess::dispatch` first-time `xessD3D12Init`, and trims the oversized `384 MiB` transition penalty down to `32 MiB` only when shared spill is `>= 1 GiB` so `R11G11B10` HDR isolation (`protected_bytes`) is kept instead of falling back to `own_formats=[]`.
- **Eliminate Post-Switch Synchronous WDDM Paging Thrashes (`poolheap`, `residency_priority`, `host`)**: Replaces unconditional synchronous `Evict`+`MakeResident` in `replaced alias pool freed` with `poolheap::on_replaced_pool_freed`, which trims caches non-destructively and only re-pins via `Evict`+`MakeResident` when `>= 384 MiB` local budget headroom exists (otherwise re-asserting `HIGH` priority cleanly via `reassert_high_heaps`).
- **Low-RAM Copy-Slab Sweep (`ownedslab`)**: Allows `ownedslab::sweep` to trim idle copy slabs on `lowram` systems (`<= 16 GiB` RAM) even before VRAM exceeds target.

---

## [v0.4.1](docs/releases/v0.4.1.md) — Cold-Mip Fix, DXGI/Spill Thread Debounce & Heap Re-Promotion Tuning (`v0.4.0 → v0.4.1`)

- **Cold Kept-Mip Trimming Fix (`mips::Store::release`)**: Fixed `s.kept_at` storing a raw frame counter instead of `host::moment()`, which caused `host::long_ago` to saturate to `0` and kept `cold_mips_dropped` stuck at `0` while VRAM overflowed into shared memory (`kept_mb` / `cold_mips_dropped`). Added regression unit tests covering `moment`-packed `kept_at` aging and `take_cold` idle eviction.
- **DXGI Budget Notification & Spill-Guard Thread Throttling**: Added `100 ms` event coalescing in `cardmem::trim::watch_adapter` to eliminate `90,000+` unpark wakeup storms per minute, and rate-limited `WddmSpillGuard` (`12 s` trim cooldown, `30 s` no-op backoff, suppress zero-byte logs) to stop per-second `larp-spill-trim` thread churn.
- **WDDM Heap Re-Promotion & NR+FG Switch Stability**: Raised `poolheap::note_gpu_wait` thresholds (`>= 50 ms` frame wait with `>= 768 MiB` shared spill, `30 s` cooldown, `>= 256 MiB` free local headroom), updated `LAST_REPROMOTE_MS` after eviction-triggered heap re-promotion (`repromote_live_heaps`), and added `trim_now_for_switch()` before Neural Rendering context allocation.
- **Unified Launcher & Server v0.4.1**: Removed residual `Tester` / `Tester Build` UI badges from the Launcher sidebar and Settings feed, bumped runtime, launcher, and `hyperport-server` packages to `v0.4.1`.

---

## [v0.4.0](docs/releases/v0.4.0.md) — Memory, Pacing, Visual Fidelity & Platform Engineering Upgrade (`v0.3.5 → v0.4.0`)

- **Priority Zero — VRAM Management Rework (`4–16+ GB` GPUs)**:
  - Enabled cold kept-mip scanning and trimming (`mips::take_cold` + `cardmem::trim::cold_mips_due`) across all `4–16+ GB` cards (`32/64/96 MiB` urgency floors, expanded candidate scan), added pre-driver `admission` tracking, added `placedrt` standalone RT heaps for low-VRAM NVIDIA GPUs, added `texslab` (`4 MiB` bitmask slabs + `8 MiB` heaps for `<= 1 MiB` textures), added `coldtargets` idle AliasPool copy eviction, added `512 MiB` AliasPool sub-heap splitting (`LARP_ALIAS_HEAP_MAX_MB`), synchronous empty card heap draining in `heaps::trim_idle_card_spare`, `LARP_PAGING_SHED` urgent reclaim on `residency` paging stalls, and DXGI `RegisterVideoMemoryBudgetChangeNotificationEvent` wakeups.
- **System RAM, Virtual Memory & Title Allocator Telemetry**:
  - Fixed `XMemGetWorkingSetStatistics` to track title-only working set and `gpu_optimal` allocations instead of full host process commit; released `XMemMapPhysicalPages` lock around GPU remapping waits; vectorized `build_zero_loop_thunk` (`movdqa` SSE zeroing); added `commit_pressure` (`Normal / Tight / Critical`) wired to `HYPERPORT_VIRTUAL_MEMORY` + growable Windows pagefile estimation (`overlay::pagefile::growth`); scaled `ramtrim` intervals cleanly across `8/16 GB` and `20+ GB` RAM systems.
- **CPU/GPU Frame Pacing, Descriptor & Pipeline Efficiency**:
  - Added `wide_small` cost-aware inline execution vs proportional worker wakeups, `depthmem` background NVIDIA depth pre-warming, `cardawake` (`LARP_CARD_AWAKE`) GPU clock maintenance across dark/menu frames via `reflex::lift`, `directslab` concurrency guard (`GROWING` mutex), `descriptor::lent` dynamic bundle slot lending from staged slack + `descriptor::room` retry-on-exhaustion, `pipeline::repeats` state/container hashing cache, and `hooks::node_lock` (`LARP_NODE_LOCK_PAIR`) motion lock pairing.
- **Graphics Visual Fixes & Opt-Out Polish**:
  - Added `hair` (`LARP_HAIR_TILE_SHADOWS`) sun tile shadow bit-28 patch, extended `tree_quality` / `imposter_quality` LOD ranges (`tree_keys` + `trees_asked` / `trees_fixed` in `larp-hle` & `run.rs`) to eliminate vanishing distant trees above retail presets, enabled `LARP_RT_PREBUILD_MEMO` by default, and added `LARP_D16_BIAS` opt-out control for 16-bit depth bias scaling.
- **Overlay Telemetry, Unified Launcher Sync & Server v0.4.0**:
  - Renamed overlay commit meter to **`Commit`** with growable pagefile headroom, lowered shared GPU spill display threshold to `64 MiB`, scaled VRAM pool legend thresholds for `4–6 GB` GPUs, exposed overlay/position/scale/opacity & stick sensitivity/curve controls in `controls.ts`, defaulted `submit_ahead` to `true`, removed dead `LARP_DSTORAGE_NVME`, updated `MFG-Unlocker v1.8.1` badge, unified Launcher release & server UI to the Main channel, eliminated `Box::leak` in `hyperport-server`, added `/reports` per-client rate limiting, fixed per-tag `html_url`, and tuned DB pollers.

---

## [v0.3.5](docs/releases/v0.3.5.md) — Cold-Mip Scan Fix, Faster Switch Recovery & Non-Blocking Server (`v0.2.8 → v0.3.5`)

- **Urgency-Scaled Cold Kept-Mip Reclamation (`mips::trim_cold`)**: Fixed `take_cold` stopping at a recently touched head entry in `self.kept`; scans up to `128` candidates and scales idle thresholds (`1.5s / 30 frames` over-budget or `>= 1 GiB` shared spill; `4s / 60 frames` at `>= 90%`; `12s / 180 frames` calm) with up to `32 MiB` burst drops per pass.
- **Immediate Pre-Switch Scratch Flush & Sub-Second Recovery**: Runs `sharpen::trim_disabled()` directly inside `trim_now_for_switch` and triggers `trim_now_for_switch` before incoming FSR/XeSS context creation, tightens `8 GB` `Series S` (`36%` / `2496 MiB`) / `Series X` (`30%` / `2048 MiB`) category targets, and speeds up `poolheap::note_gpu_wait` / `repromote_due` (`6` frames, `8s` cooldown, clean streak reset).
- **Non-Blocking 3-in-1 Server (`v0.3.5`)**: Moved `post_heartbeat` MySQL upserts onto a bounded async background task with `30s` debounce and updated server portal assets to `v0.3.5`.

---

## [v0.3.4](docs/releases/v0.3.4.md) — Upscaler Switch Residency Recovery & 8 GB VRAM Headroom (`v0.2.8 → v0.3.4`)

- **Upscaler & Native Switch WDDM Recovery**: Added queue-drained `Evict` + `MakeResident` re-promotion (`residency_priority::repromote_heaps` + `poolheap::repromote_live_heaps`) when retired `AliasPool` heaps finish freeing or sustained shared-memory GPU waits occur, pre-layout switch cache & cold-mip trimming (`trim_now_for_switch`), switch-overlap margin checks inside `AliasPolicy::fits_with_switch`, and `sharpen::release_on_native` to drop the `61 MiB` sharpening scratch target when switching to Native TAAU.
- **4–12 GB Cold Mip Trimming & Shared-Spill Guard**: Unlocked `mips::trim_cold` (`64 MiB` over-budget floor) under over-budget or `>= 768 MiB` shared-memory spill on `4–12 GB` GPUs, triggered spill cache trimming when shared memory exceeds `900 MiB` at `88%+` local use, blocked PC→VRAM copy promotions in `placeline` while shared memory is `>= 640 MiB`, and tuned `8 GB` `Series S` / `Series X` category streaming caps (`2688 MiB` / `2176 MiB`).
- **Cumulative v0.2.8 → v0.3.4 Platform Improvements**: Bundles `MFGUnlocker 1.8.1` live `2×–6×` MFG and `XeSS-FG`, async `XeSS` context compilation, `Steadier Sound`, `Saved Draw Distance`, persistent `F9` overlay & custom hotkeys, cold-start Native Focus Mode fixes, `LARP_MESH_DRAIN`, and `3-in-1` Main Server optimizations.

---

## [v0.3.3](docs/releases/v0.3.3.md) — MFG 1.8.1, Low-VRAM/RAM Stability, Mesh Drain & Server Speedup (`v0.2.8 → v0.3.3`)

- **MFG / Frame Generation, Live Switching & XeSS-FG Fixes**: Upgraded verified `MFGUnlocker` runtime from `1.7.3` to `1.8.1`, pre-armed Streamline (`LARP_SL_PRELOAD`) and `MFGUnlocker` across `Off` and `FSR` startup profiles so switching `FSR ↔ DLSS` and `2×–6×` MFG live in `F10` works without restarting, eliminated synchronous `XeSS` pipeline build stalls during live switches, and enabled `XeSS-FG` multiplier routing up to `6×`.
- **8 GB VRAM & System RAM Protection**: Added immediate upscaler-switch heap & slab reclamation (`trim_now_for_switch`) plus unlocked `dlssfg` retired list drops to eliminate `100%+` upscaler-switch VRAM spikes, separated GPU-pressure release gating (`CARD_SHORT`), kept `CARDED` shadow pruning active when idle, gated compute alias publication behind initial piece uploads (`pieces::ready`), optimized snapshot zero-wiping (`SNAPSHOT_WIPE_LEAST`), tightened `pager::auto_category_target_for_pool` across `4/6/8 GB` (`Series S` vs `Series X`), demoted retired `AliasPool` heaps to `NORMAL` priority, added exponential `ResetViews` backoff (`3..96` frames), and added bounded 2 ms `LARP_RAM_TRIM` `VirtualUnlock` trimming.
- **Audio, Draw Distance, Persistent Overlay, Hotkeys & Server Polish**: Added **Steadier Sound** (`150 ms` decode lead + Pro Audio MMCSS scheduling + MMCSS failure hints + `2 s` spatial fallback backoff & reentry safety + `16 ms` idle SDL tick), **Saved Draw Distance** initialization restore (`lod_init`), persistent **`perf_overlay`** (`Off/Simple/Full`) state sync, customizable **`menu_key` / `panel_key` / `first_person_key`** hotkeys, HDR swap-chain SDR refusal memory, **`LARP_MESH_DRAIN`**, and 3-in-1 Main Server DB/cache/heartbeat optimizations.

---

## [v0.3.2](docs/releases/v0.3.2.md) — VRAM & Low-Spec Memory Overhaul, Shader & Readback Fixes (`v0.2.8 → v0.3.2`)

- **4–16+ GB VRAM & 8–16+ GB RAM Overhaul**: Added `< 7 GiB` `16 MiB` `texheap` pools (`BLOCK_TINY`), `4 MiB` / `64 KiB`-slot `card_pool` with `D3D12_RESIDENCY_PRIORITY_HIGH`, UMA `process_budget` scaling, `rt::trim_spare_slabs`, low-RAM warm-cap backoff (`on_low_ram` / `drivercache`), `LARP_DEFER_LISTS` opt-in gating, and `StreamPressure` DirectStorage backlog awareness.
- **Shader Translator, Visuals & DirectStorage Upgrades**: Added `larp-shader` `opt::values` (`LARP_PLACE_VALUES`), RDNA 2 local irradiance lane masks, RDNA 3 `LARP_HELPER_AT_ENTRY`, `8×8` local shadow tile & road moire replacement shaders (`shaders/replace/` + `ROADS`), phone selfie `ReadbackRows` (`PlacedFootprint::host_rows`), `dlss::sanitize` NaN/Inf cleanup, manual `mip_bias` preservation, ultrawide `FOV_ASPECT_CALL` patching, and DirectStorage reader priority `shield` + `class == 3` FIFO scheduling.
- **Diagnostics, Smart MFGUnlocker & Cumulative Fixes**: Added conditional `MFGUnlocker` loading (`dlss_fg_runtime`), NVIDIA DXCache estimator (`driver_cache.rs`), 3-run auto-DRED (`gpu_details.rs`), bounded failure termination (`host::ending`), freeze telemetry (`stall::freeze`), `recguard` / `script_guard` / `script_report`, plus all `v0.3.1` cold-start Native Focus Mode & `AliasPool` fixes.

---

## [v0.3.1](docs/releases/v0.3.1.md) — Cold-Start Native Focus Fix, AliasPool Leak Elimination & Cross-GPU Polish (`v0.2.8 → v0.3.1`)

- **Native TAAU Cold-Start Focus Mode (`CapsLock`) & AliasPool Leak Fix**: Added D3D12 discard-zeroing (`zero_textures` via cached RTV clears and zero-source copies in `resource.rs` & `barriers.rs`), active `Replaced` heap rescanning (`poolheap::replaced_due` + `descriptor::unmake_placed_in` + `stage::purge_placed_in`), fixed `protected_bytes` ESRAM accounting, wired `queue_taa_for_switch` across disk sync & `F10`, and lowered transient copy-heap residency priority (`HIGH` → `NORMAL` in `copyheaps.rs`) — eliminating cold-start green/yellow Focus Mode blocks and the `761 → 1518 MiB` `AliasPool` upscaler-switch VRAM leak.
- **Ray Reconstruction Water Guides, Reflection Tiles & Cross-GPU Upgrades**: Added `rr::water` / `keep_water` conversion guides and `ReflectionTiles` (`with_own_tiles`) separation across GI transitions, kept non-FP8 RTX 20/30 cards on DLSS Preset `K`, fixed second-DXCache `LARGE_VIEW` junction probing (`drivercache.rs`), avoided double-stacking `mip_bias` onto title-biased samplers, added `HeapPassGate::pending_owner` & `frame::generation_owns_flip` pacing polish, plus `1080p`/`2K`/`4K` multi-GPU scaling, `TextureSharpness`, `16×` anisotropic filtering, `FullReflections`, `Series S`/`X` parity, and `F9` Virtual Memory telemetry.
- **Launcher Fullscreen ACL Fix & CI Hygiene**: Added Tauri `allow-is-fullscreen` / `allow-set-fullscreen` permissions for the Launcher Fullscreen toggle, fixed `shadow::idle_sweep_tests` RAM-aware assertions for CI runners, and cleared compiler warnings.

---

## [v0.3.0](docs/releases/v0.3.0.md) — Multi-GPU 60+ FPS, Native Focus Fix & Unified Main Release (`v0.2.8 → v0.3.0`)

- **1080p / 2K / 4K 60+ FPS & Broad GPU/CPU/Console Scaling**: Upgraded cache-pack serialization, Intel Arc per-list allocators, 6-band mip bias tuning, `16×` anisotropic filtering, Texture Sharpness (`Sharp`/`Soft`), Full-Detail Reflections, `Series S` & `Series X` parity, and `Native TAAU` / `DLSS 5/4.5 NR` / `FSR 3.1/4.0+` / `XeSS` / `FG & MFG` (`2×–6×`) pipelines across GTX 10, RTX 20–50, AMD RDNA 1–4, and Intel Arc/Xe hardware.
- **Native Focus Mode (`CapsLock`) Tile Fix & Shader/Water Stability**: Resolved Native-only Focus Mode block artifacts via ESRAM tiled 2D cross-format/different-size RT/UAV alias isolation (`poolheap.rs`) without introducing daylight sun/shadow boxes, restored water pass ordering synchronization (`water_order`), and repaired `larp-shader` table constant lowering.
- **Virtual Memory Overlay, Launcher Parity & Unified Main Server**: Added live `Virtual mem` consumption telemetry to the `F9` performance HUD, synchronized Texture Sharpness / 16x Anisotropic Filtering / Full-Detail Reflections across Launcher & `F10` menus, added a dedicated Fullscreen window toggle, and unified Main Server + dynamic database persistence across all releases.

---

## [v0.2.8](docs/releases/v0.2.8.md) — Verified 16×16 Tile Fix & Clean-CI Release (`v0.2.7 → v0.2.8`)

- **Confirmed 16×16 Sun/Shadow/Lighting Tile Resolution**: Verified in-game across Native TAAU, DLSS, FSR, and XeSS with deterministic FNV-1a 64-bit content + include + DXC compiler hashing in `apps/hyperport-runtime/build.rs`, ensuring all 96 shipped shaders (plus `nvidia-od`) compile cleanly to the 9-bit wide-tile layout.
- **Clean-Checkout CI & Staging Fix**: Fixed `apps/hyperport-runtime/build.rs` failing on fresh CI runners (`Hyperport Release` / `Hyperport CI`) by creating `target/shader-replace/` (`std::fs::create_dir_all(&out)`) before writing `.views`/`.interface`/`.dxil` outputs and keeping `.stamps` separated under `target/shader-replace-stamps/`.
- **Multi-GPU & Runtime Convergence**: Includes Blackwell DXC 1.9 structured-shadow validation, headless WARP `Host::create` test support, `FedCbvCopy` / `GlobalTableGate` synchronization, VRR `Auto` detection fix, FSR FG waitable timer cadence, DLSS-G 100 ms gap reset, and XeSS-FG idle bypass.

---

## [v0.2.7](docs/releases/v0.2.7.md) — Shader Build Fix & 16×16 Tile Resolution (`v0.2.6 → v0.2.7`)

- **16×16 Sun/Shadow/Lighting Box Root-Cause Fix (All Modes)**: Fixed `build.rs` using timestamp-only checks that left stale pre-`v0.2.5` 8-bit tile `.dxil` binaries (`191ecaed66eea3b1.compute.dxil`, `b8f3f7979d6bbc50.compute.dxil`, and lighting shaders) inside `target/shader-replace/` even after upgrading `.hlsl` sources to the 9-bit wide-tile layout; replaced timestamp checks with deterministic FNV-1a content + include + DXC compiler stamps (including `nvidia-od/191ecaed66eea3b1.compute.dxil`), eliminated the 8-bit/9-bit shader mismatch causing `16×16` sunlit/shadow box artifacts across Native TAAU, DLSS, FSR, and XeSS, added DXC 1.9 structured-shadow validation, and fixed `warp_fed_prelude` headless CI device selection.

---

## [v0.2.6](docs/releases/v0.2.6.md) — Hotfix & Rendering Convergence Release (`v0.2.5 → v0.2.6`)

- **16×16 Box & Shader Artifact Hotfix (All Modes)**: Eliminated the `v0.2.5` rectangular `16×16` light, shadow, and bright-side box artifacts across **Native TAAU, DLSS, FSR, and XeSS** by implementing fed-CBV snapshots (`FedCbvCopy` / `fed_cbv_snapshot` / `PreludeWork::FedSnapshots` / `HairSnapshot`) and `Steady::Held` UAV barrier tracking, synchronizing striped `GlobalTableGate` descriptor rewrites, enabling subrender Lighting/Phase-11 splits (`LARP_LIGHTING_SPLIT`, `LARP_P11_SPLIT`, `LARP_LIGHTING_A1_SYNC`) by default, protecting temporal upscaler jitter (`taa` guard), and retiring the experimental `915ed81ea580a276.compute` and 4 foliage mesh shaders (`96` clean shipped shaders).
- **VRR, Presentation, Upscaler & Frame Generation Fixes**: Fixed non-VRR monitor `Auto` detection (`DRIVER_GSYNC == 2` / `DRIVER_FREESYNC == 2`), moved display-rate queries off the `Present` hot path into swap-chain creation/resize and `WM_DISPLAYCHANGE`, upgraded **FSR FG** pacing to a high-resolution waitable timer + `Cadence` controller, upgraded **DLSS-G** `SlHistory` 100 ms gap reset + format normalization, cleared `OBSERVED` on **XeSS-FG** disable/error and skipped idle compute waits, and added the NVIDIA `>=580.00` Ray Reconstruction driver guard.
- **Stability, RT, Rain, Input & Storage Polish**: Scoped RT position ordering strictly to RDNA2 (preserving RDNA3/4 throughput), added the `#4984` indirect-clamp warm shader probe, synced `ModAtmosphere`/`ModPrecipitation` rain skies (`LARP_RAIN_FIX` default ON), added recording-task `Sleep(0)` yield skip, 32K long-path normalization, DualSense 128-centered stick precision & trigger release retry, 16 GiB RAM idle retention tuning (`8_000 ms`), `BELOW_NORMAL` D3D background thread priority, synchronous shader disk-cache fallback, and legacy `00000000` profile preservation.

---

## [v0.2.5](docs/releases/v0.2.5.md) — Ultimate Polished Stable Release (`v0.2.0 → v0.2.5`)

- **FPS Targets & Smooth Frame Pacing**: Engineered for **30–60+ FPS Native TAAU**, **60+ FPS Upscaling** (DLSS / FSR / XeSS), and **90–120+ FPS with Frame Generation & 2×–6× Multi-Frame Generation** via dedicated `PresentQueue` frame pacing, live **`Smooth frame pacing`** (`frame_pacing` / `LARP_FRAME_PACING`), **`120 FPS` frame-rate cap** (`Auto / 20 / 30 / 40 / 60 / 120`), atomic descriptor pools, and P-core / Ring E-core CPU topology scheduling.
- **Neural Rendering Ultra, Ray Tracing Ultra & Shader Fixes**: Fixed **DLSS 5 Neural Rendering Ultra** (`SignedNgx` & `openNR`), **Ray Tracing Ultra** & **Ray Reconstruction** G-buffer conversion / guide rings, wait-free prebuilt BLAS compaction, dedicated 4 MiB RT slab heaps, clean **mirrors** & safe Phase 11 / lighting splits, 9-bit wide lighting tiles, `inline_v2` shader specialization, upgraded water/bloom/shadow replacement shaders, and Focus Mode / Mobile Case DoF integrity.
- **New Emerald `H` Logo, Launcher UI & Translucent `F9`/`F10` HUD**: Replaced launcher, runtime, Windows multi-size `.ico`, and 3-in-1 portal icons/headers with the new `logo` and transparent `logonobg` emerald `H` mark; redesigned Launcher Play/Settings with expandable MiB-precision VRAM headroom + observed `vram-observed.json` last-run breakdown, Auto + Ultrawide display matching, Live Sync badges, 12-locale parity, and translucent **Forest Green & Black** `F9`/`F10` overlays (`larp-overlay`) branded to **Zetra** with independent left/right stick sensitivity curves, `vrr_mode`, `F3` Capture keybind, and `Fullscreen`.
- **Multi-Vendor Devices, DirectStorage, Audio & Security**: Verified support across **NVIDIA GTX / RTX 20–50**, **AMD RDNA 1–4** (incl. **RDNA 4 Navi 48** gather barriers & DCC preservation), **Intel Arc A & B-series**, and **Intel / AMD CPUs**; upgraded **DirectStorage** with GhostFilter admission + NVTEX1 bypass + AVX2 `fast_bcpack`, fixed **`64-bit` XMA** audio quantization, hardened `HyperportLauncher.exe` against proxy DLL hijacking (`/DEPENDENTLOADFLAG:0x800` + `SetDefaultDllDirectories`), prevented `bindings.ini` creation inside read-only game directories, pruned stale `.dxil` sidecars, upgraded `launcher.log` to 5 MiB size rotation, and cleaned obsolete temporary files.

---

## [v0.2.0](docs/releases/v0.2.0.md) — Main Stable Release (v0.1.6 → v0.2.0 Convergence)

- **8 GB+ VRAM & Memory Overhaul**: Added slot-reusing 4 MiB producer-segregated copy slabs (`LARP_COPY_SLAB_REUSE`), wait-free prebuilt BLAS compaction, dedicated 4 MiB RT slabs, `CardGeometryTiles` (16/32 MiB), `32 MiB` small card heaps, `LARP_COPY_ADMIT_RESERVE_MB`, 60-frame calm promotion gate, `0.5 s` over-budget sparse tile unmap (`PRESSURE_IDLE_US`), elastic pager shrink (`#3521`), eliminated the progressive `2.4 GB` `AliasPool` upscaler-switch leak, and added `VirtualFree` allocator guards (`hostheap` + `vmem`).
- **Three Waves of CPU/GPU Draw & Descriptor Speedups**: Integrated `StagedMemo`, `TransientTableCache`, `FlatBundleCache`, `BundleRecordCache`, `FedTableSrvCache`, `read_records_table_batch`, `raw_at_fast`, static Root Signature 1.1 `Sent` tracking, empty state-only thin command list elision, async compute prelude split (`split_async_prelude`), lock-free paged `RangeSet`, per-stage root-signature overflow retry (`#2810`), and non-blocking device-removal diagnostics (`#2752`).
- **Focus Mode, Mobile Case, Lighting, Shaders & Sync Fixes**: Replaced pass-skipping DoF detours with clean lens-closing DoF (`f-number = 1000.0`), fixed `wide_tiles` bit-0 corruption, unified water transmission shader (`6f225b641c5b0708`), added Wave32 pixel lane masking (`#2573`), native AMD `LARP_JOIN_EDGES` empty join-edge bypass (`#164`) + tinted-glass exclusion (`#1928`) + `hash_amd_settings` isolation, fixed XeSS FG teardown crashes & native 1440p crashes, and added hardware-verified **G-SYNC / FreeSync / Adaptive Sync (`vrr_mode`)** + **NVIDIA Reflex 2.0 / Frame Warp** pacing.
- **DirectStorage, Audio, Input & Main Server Focus**: Added persistent 8 GiB plain-ZLIB DirectStorage decode cache with uninitialized `libdeflate` buffers & OOM eviction retry, upgraded `xma.rs` (64-bit bit reservoir, SIMD `to_i16`, `#1020`), added `SM_SWAPBUTTON` swapped mouse support, upgraded to Clay/Glassmorphism Royal Green UI + 3-in-1 Main Server focus with one-time `migratedV020Main` config migration.

---

## [v0.1.6](docs/releases/v0.1.6.md) — Neural Rendering, XeSS Frame Gen & Shadow Tile Fix (Stable)

- **Daylight 16×16 Shadow Tile Fix (Full FPS Preserved)**: Routed the two affected sun-tile compute shaders through unpromoted bindings while keeping promoted-binding FPS gains everywhere else, fixed promoted-binding write-ordering/cache hazards, added automatic `gi_ultra` startup repair, added experimental `Rain Fix` (`LARP_RAIN_FIX`), and hardened `shader-replace/` recursive pruning + `.cbvs`/`.srvs`/`.tsrvs`/`.tuavs` handling.
- **Multi-Vendor GPU/CPU & Long-Session Stability**: Added **Intel Arc B570/B580 `mesh_rest`** DXGI hang protection (`LARP_MESH_REST`), **Intel Xe2 DXIL `Ubfe`** byte-extract lowering, **4-stage dynamic VRAM governor** (`LARP_DYNAMIC_VRAM`), per-pool D3D12 **residency priorities** (`LARP_RESIDENCY_PRIORITY`) + small-VRAM copy-slab stop-grow (`TIGHT_SLACK`), **stale kept descriptor sweep** (`LARP_SWEEP_STALE_KEPT`) and **32-list auxiliary command pool trim** (`reclaim_idle_aux_lists`) to prevent leaks across 1–2 hr sessions, **`LARP_INDIRECT_WAIT`** indirect PSO completion guarantees, **`O(log N)` DirectStorage destination hazard indexing** + `zlib-rs` fallback, background streaming priority anti-starvation lift (`title_priority`), adaptive deferred list translation (`LARP_DEFER_LISTS=auto`), demand-driven recording workers (default Auto thread count), `16 MiB` GPU detile scratch pooling, off-thread heap teardown, `watchdog_lock` spin backoff, and XMA/SMT audio mixer stall fixes + `audio_mix_unlock()`.
- **Universal Startup & Overlay Accuracy**: Built with static CRT linkage (`+crt-static`) to eliminate missing `MSVCP140`/`VCRUNTIME140` DLL launch failures on clean Windows PCs, added WebView2/startup error dialogs, Agility SDK (`D3D12Core.dll`) readiness & pre-launch checks, multi-vendor (NVIDIA/AMD/Intel) PC Setup driver diagnostics, fixed `Prepare Shaders` (`--prepare-mode`) CLI arguments and 16 promoted sidecar auto-repair, and improved `F9` overlay consistency + loading-screen `F9` polling (`50 ms`).
- **DLSS 5 Neural Rendering (RTX 20/30/40/50 & Workstation), Frame Warp & Sharpness Polish**: Added opt-in 1-click Neural Rendering runtime packages (`dlss-nr` signed NGX for RTX 50 & `dlss-nr-compat` unsigned openNR for RTX 20/30/40, plus workstation RTX Ada/Blackwell/A-series detection and `25%` scale), 1-click **NVIDIA Reflex 2 Frame Warp 310.7** (`dlss-latewarp`, `1.0°–4.0°`), zero-copy **XeSS RCAS/CAS sharpening** (fixed double-sharpen UAV self-hazard) + **`Ultra Quality Plus` (`105`)**, active `auto-soft` MIP bias across live **Native → DLSS/FSR/XeSS** switches, preserved **R11G11B10 alias pool isolation** on 8 GiB runtime resets (fixing vertical rainbow stripe corruption), zero-tear default flip presentation (`Allow Tearing` off), `first_person` / `first_person_fov` (`70°–120°`), `panel_scale` (`75%–200%`), **SDL3 `3.4.22`**, antivirus retry staging (`persist_staged`) on `settings.ini` / `bindings.ini`, `GetDiskFreeSpaceExW` free-space checks, and `Map / View` camera shortcuts.
- **Intel XeSS Frame Gen & 2×–6× FG/MFG Sync**: Fixed `frame_generator = xess` teardown & live swap-chain rebuild ordering (dropping swap-chain & FG COM refs before `xefgSwapChainDestroy`/`xellDestroyContext` to eliminate `libxell.dll` crashes), fixed `F9` overlay DLSS-G multiplier readout (`dlss_presented_each`), `LARP_XESS_FG_PATH` routing, `5×`/`6×` clamp to XeSS `4×` max, and synchronized DLSS `2×–6×` MFG & FSR `2×` between Launcher, `F10` menu, and `settings.ini`.
- **Pipeline & Runtime**: Enabled `-enable-16bit-types` DXIL compilation, `--prepare-mode` / `--mode` CLI alias compatibility, and `reserve_low4g_cushion()`.

---

## [v0.1.5](docs/releases/v0.1.5.md) — Universal PC Update (Stable)

- **Universal CPU & GPU Support**: Added Intel & AMD CPU compatibility thunks (`insertq`), parachute exception guards, and discrete multi-vendor adapter selection across **NVIDIA (GTX & RTX)**, **AMD Radeon (RDNA 1–4)**, and **Intel Arc/Xe** GPUs.
- **Bidirectional `F10` ↔ Launcher Sync**: Fixed live switching across **DLSS, FSR, XeSS, TAAU**, **2× Frame Gen / 3×–6× Multi-Frame Generation**, and `F9` performance overlay accuracy.
- **Multitasking, Alt-Tab & Capture Stability**: Opted render and submit-ahead threads out of Windows `EcoQoS` power throttling (`AboveNormal` + MMCSS), added triple-buffered presentation, fixed DXGI `ResizeBuffers` focus hangs, and preserved FG motion history across brief focus changes.
- **Built-in `F3` Lossless Screenshots**: Added customizable full-resolution PNG capture supporting 8-bit SDR, 10-bit HDR10 PQ, and 16-bit scRGB outputs.
- **DirectStorage, Shaders, Ultrawide & Audio**: Integrated Windows 11 `IoRing` + Windows 10 `Overlapped` async I/O, Ultra GI / water / fog shader fixes, **Streamline OTA + 6× DLSS-G MFG**, **Anti-Lag cadence pacing**, **VI-Ultrawide `v0.1.11`**, **2048-pt AVX2 FFT reverb**, and spatial audio fallback.
- **Ray Tracing & Crash Fixes**: Resolved deferred RT acceleration structure `0x887A0005` / `0x887A0006` TDR crashes and gated unstable legacy weather overrides.
- **Launcher Redesign**: Royal Green & Black (`zetra-green`) theme, auto-elevated launch manifest, `F11` fullscreen toggle, 1,500-line rolling console flood protection, **Clear Shader Cache / Clear All Caches**, and two-column **What's New** timeline.

---

## [v0.1.4](docs/releases/v0.1.4.md) — Stability, Mods & Memory Tiers

Includes [`rc.1`](docs/releases/v0.1.4-rc.1.md) · [`rc.1.5`](docs/releases/v0.1.4-rc.1.5.md) · [`rc.2`](docs/releases/v0.1.4-rc.2.md) · [`rc.3`](docs/releases/v0.1.4-rc.3.md) · [`rc.4`](docs/releases/v0.1.4-rc.4.md) · [`rc.5`](docs/releases/v0.1.4-rc.5.md)

- One-click GitHub & GitLab (`WorldSmithTrainerVI`) mod downloads, SHA-256 verification, toggle, and clean uninstall.
- Fixed D3D12 null UAV `0x887A0005` letterbox crashes, `camera_cut()` temporal resets, and `EcoQoS` compiler throttling.
- Added `1024 MB Compact` & `2048 MB Balanced` memory presets, storage-tier detection, and 1-click console error reporting.

---

## [v0.1.3](docs/releases/v0.1.3.md) — DirectX 12 + ReBAR Standardization

Includes [`rc1`](docs/releases/v0.1.3-rc1.md) · [`rc2`](docs/releases/v0.1.3-rc2.md) · [`rc3`](docs/releases/v0.1.3-rc3.md) · [`rc.final`](docs/releases/v0.1.3-rc.final.md)

- Standardized on DirectX 12 + Resizable BAR (`GPUUploadHeapSupported`) and `LARP_SUBMIT_AHEAD=1`.
- Added Fullscreen / Borderless / Windowed display modes, Runtime Updater, older release rollback, Discord Rich Presence, and 12-language localization.

---

## [v0.1.2](docs/releases/v0.1.2.md) — Upscalers, Frame Generation & Controls

- Integrated DLSS, FSR, XeSS, 2×–6× FG/MFG, `F9` Telemetry Overlay, sequential save commits, import conflict protection, and PlayStation controller (`Auto`/`Native`/`SDL3`) routing.

---

## [v0.1.1](docs/releases/v0.1.1.md) — Initial Unified Release

- Unified `Hyperport.exe` runtime and `HyperportLauncher.exe` with strict read-only game isolation and DXIL shader translation.
