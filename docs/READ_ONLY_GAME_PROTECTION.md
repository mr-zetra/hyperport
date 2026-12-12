# Read-Only Game File Protection Policy

Hyperport treats the user's GTA VI installation directory (`<game-dir>`) and title executable (`game_scarlett_master.exe`) as **strictly read-only inputs**.

## Enforcement Mechanisms

1. **Path Policy Guard (`crates/larp-core/src/policy.rs`):**
   - `ensure_outside_game_dir()` validates that runtime cache, save data, logs, reports, backups, and temporary directories are never located inside or beneath the active game folder.
2. **Per-User Isolated Root (`%APPDATA%\Zetra\Launcher\`):**
   - All mutable files (`config/`, `profiles/`, `cache/`, `logs/`, `reports/`, `temp/`, `backups/`, `bindings.ini`) live under `%APPDATA%\Zetra\Launcher\` (or portable folder only when `hyperport-portable.txt` is explicitly placed next to the executable outside any game folder).
3. **Mouse & Keyboard Bindings Protection (`crates/larp-hle/src/modules/gameinput/mnk.rs` & `launcher/src-tauri/src/process.rs`):**
   - Existing `bindings.ini` in the game folder is only ever read (never written or auto-created). Any generated or edited `bindings.ini` is stored inside Hyperport's Zetra data directory.
4. **Before/After Launch Hash Verification (`apps/hyperport-runtime/src/run.rs`):**
   - `Hyperport.exe` computes the BLAKE3 hash of the title executable before launching and checks it again on clean exit.
5. **Safe Legacy Data Import (`apps/hyperport-runtime/src/vodka_import.rs`):**
   - Importing saves or configs from `<source-dir>` performs strictly read-only reads on the source folder and writes only to Hyperport's Zetra directory.
