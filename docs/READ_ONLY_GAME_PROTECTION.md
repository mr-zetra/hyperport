# Read-Only Game File Protection Policy

Hyperport treats the user's console title installation directory (`<game-dir>`) and title executable (`game_scarlett_master.exe`) as **strictly read-only inputs**.

## Enforcement Mechanisms

1. **Path Policy Guard (`crates/larp-core/src/policy.rs`):**
   - `ensure_outside_game_dir()` blocks caches, save data, logs, reports, screenshots, backups, and temporary files from being placed inside or beneath the active game directory.
2. **Per-User Isolated Storage (`%APPDATA%\Zetra\Launcher\`):**
   - All mutable runtime/launcher files (`config/`, `profiles/`, `cache/`, `logs/`, `reports/`, `temp/`, `backups/`, `mods/`, `bindings.ini`) live under `%APPDATA%\Zetra\Launcher\` (or an external user-selected cache directory, or portable mode when `hyperport-portable.txt` sits next to the launcher outside any game folder).
3. **Mouse & Keyboard Bindings Protection (`crates/larp-hle/src/modules/gameinput/mnk.rs` & `launcher/src-tauri/src/process.rs`):**
   - Any existing `bindings.ini` in the game folder is only ever read; all saved edits and generated keybinds (such as `Screenshot = F3`) write exclusively inside Hyperport's Zetra config directory.
4. **Before/After Launch Hash Verification (`apps/hyperport-runtime/src/run.rs`):**
   - `Hyperport.exe` computes and logs the BLAKE3 hash of the title executable on startup without modifying any files inside `<game-dir>`.
5. **Safe Save & Cache Imports (`launcher/src-tauri/src/save_import.rs`):**
   - Legacy save/data imports validate containers, perform copy-only reads from source paths, and preserve automatic backups before replacing existing saves.
