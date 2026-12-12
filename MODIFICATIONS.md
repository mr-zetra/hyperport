# Modifications Log

Summary of source-level changes made in **HYPERPORT** relative to upstream snapshots:

1. **Workspace Unification (`Cargo.toml`, `.cargo/config.toml`, `rust-toolchain.toml`):**
   - Unified all 13 compatibility crates (`crates/*`) and `apps/hyperport-runtime` (`Hyperport.exe`) under Rust `1.98.1`, `edition = "2024"`, `resolver = "3"`, `/Brepro` deterministic linking, and LTO release profiles.
2. **Per-User Zetra Storage & Strict Read-Only Game Protection (`crates/larp-core/src/policy.rs`, `config.rs`, `logging.rs`, `mnk.rs`):**
   - Replaced legacy `%APPDATA%\app.skuza.vodka` / `%LOCALAPPDATA%\Larp` defaults with `%APPDATA%\Zetra\Launcher\` (`config/`, `profiles/{auto,low-memory,balanced,quality,custom}/`, `cache/`, `logs/`, `reports/`, `temp/`, `backups/`), plus `hyperport-portable.txt` portable mode and `HYPERPORT_HOME` override.
   - Added `ensure_outside_game_dir()` so caches, saves, logs, and writable `bindings.ini` files can never be written inside the user's GTA VI game folder.
3. **NVIDIA-First & Intel-Safe Runtime Selection (`crates/larp-gpu/src/adapter.rs`, `tdr.rs`, `host.rs`, `hardware.rs`):**
   - Replaced blind `D3D12CreateDevice(None, ...)` with NVIDIA GeForce (`0x10DE`) discrete adapter preference (`Why::NvidiaGeForce`), TDR diagnostics (`tdr.rs`), and CPUID/ISA runtime detection (`SSE4.2`, `AVX`, `AVX2`, `FMA`, `BMI1`, `BMI2`, Hybrid P/E).
4. **Stability & Recovery (`crashguard.rs`, `safe_mode.rs`, `advisor.rs`, `ziplogs.rs`, `vodka_import.rs`):**
   - Integrated MiniXS null child vtable crash guard, SMBIOS RAM advisor, sanitized ZIP log exporter, Larp Safe Mode crash recovery, and copy-only VODKA save/cache/config importer.
5. **Independent Green & Black Tauri v2 Desktop Launcher (`launcher/`):**
   - Rebranded to **HYPERPORT | POWERED BY ZETRA** with `zetra-green` Green & Black theme default, `Hyperport.exe` process management, `export_diagnostics`, `validate_game`, `import_vodka_data`, and `mr-zetra/hyperport` GitHub Releases updater.
