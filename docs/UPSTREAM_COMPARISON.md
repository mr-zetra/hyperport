# Upstream comparison

| Release compared with main | Same CRC and size | Changed | Release only | Main only |
| --- | ---: | ---: | ---: | ---: |
| VODKA 0.6.3 | 951 | 0 | 0 | 0 |
| MiniXS 2.2.0-rc.2 | 400 | 152 | 21 | 0 |
| Larp 1.3.1 | 274 | 347 | 1 | 104 |
| MiniXS Launcher 0.2.19 | 81 | 0 | 0 | 0 |

| Area | Evidence |
| --- | --- |
| PE | All three runtime release layout.rs copies have distinct SHA-256 hashes. Selected VODKA's dependency-free primitives per project priority. Its full parser depends on object and thiserror. |
| Shader | VODKA and Larp release shader_cache.rs describe translator- and rule-aware cache keys. |
| PSO blobs | VODKA, MiniXS and Larp describe per-pipeline D3D12 blobs keyed by shaders, root signatures and state. MiniXS documents Windows adapter/driver/PIX scoping, integrity framing and publication through rename. No runtime comparison or benchmark yet. |
| Graphics and memory | VODKA and Larp releases provide residency.rs. MiniXS release NOTICE identifies imported GPU and memory changes. |
| Compatibility | All three release trees contain larp-loader and larp-hle. Title-specific semantics remain under review. |
| Launcher | MiniXS Launcher and VODKA Launcher declare Tauri 2, React/TypeScript/Vite frontend, and native DXGI/GitHub update workflows. Hyperport integrates and rebrands the Tauri v2 launcher (`HyperportLauncher.exe`) with the Zetra Green & Black (`zetra-green`) UI, `%APPDATA%\Zetra\Launcher` storage isolation, VODKA import, and sanitized diagnostics export. |

The three pinned runtime manifests declare GPL-3.0-or-later, object 0.41.0, thiserror 2.0.21 and windows 0.62.2. Their toolchain files pin Rust 1.98.1. MiniXS Launcher declares GPL-3.0-or-later. Root licence text and nested notices were inventoried. Clean upstream builds and a complete transitive redistribution review remain pending. The incorporated code adds zero Cargo dependencies.

Public repositories [VODKA](https://github.com/skuza-oss/vodka), [MiniXS](https://github.com/Androtim/MiniXS), [Larp](https://github.com/larpcity/larp), [MiniXS Launcher](https://github.com/Androtim/MiniXS-Launcher). PortWatch was inaccessible during this audit.

The supplied extracted Larp FULL directory contains a nested Larp folder. The separately supplied Larp directory includes its bin directory, build notes, configuration and setup scripts. VODKA Win64 includes two executables, licences, setup scripts and shader replacements. These folders were examined as packaging references. Their binaries and scripts were not run or bundled.
