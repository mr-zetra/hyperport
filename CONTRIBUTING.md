# Contributing to Hyperport

Thank you for helping improve **Hyperport**!

## Ground Rules

1. **Keep Game Directories Read-Only:** Never commit code or scripts that write saves, caches, `.ini` files, or logs into the user's GTA VI installation folder. All mutable runtime/launcher files belong under `%APPDATA%\Zetra\Launcher\` (or an explicit external cache folder / portable folder).
2. **Never Commit Personal Paths or Credentials:** Never include machine-specific paths, usernames, tokens, or copyrighted game assets in commits, docs, logs, or tests.
3. **No Third-Party Proprietary Binaries in Git:** Proprietary runtime DLLs (DLSS / Streamline, FSR, XeSS, Agility SDK binaries, MFG unlocker) are verified and fetched externally via `scripts/get-runtimes.ps1` and must never be committed to source control.
4. **Preserve Licensing Headers:** Hyperport is licensed under **GPL-3.0-or-later**. Keep existing copyright and license notices intact.

## Development Workflow

1. Fork `https://github.com/mr-zetra/hyperport` and create a feature or fix branch from `main`.
2. Ensure all frontend localization keys stay synchronized across all 12 locale files (`launcher/src/locales/*.ts`):
   ```powershell
   cd launcher
   npm run build
   npm test
   ```
3. Run workspace Rust tests and build verification:
   ```powershell
   cmd /c 'call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && powershell -NoProfile -ExecutionPolicy Bypass -File tools\build.ps1'
   ```
4. Open a pull request describing what changed, why it is needed, and which hardware/tests you verified.
