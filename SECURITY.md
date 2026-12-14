# Security Policy

## Reporting a Vulnerability

If you discover a security issue, unsafe privilege escalation vector, untrusted binary download bypass, or arbitrary write outside Hyperport's sandboxed storage directories:

1. **Do not** open a public issue with exploit details.
2. Contact **Zetra (`mr-zetra`)** privately via GitHub security advisories (`https://github.com/mr-zetra/hyperport/security/advisories/new`).
3. Include clear reproduction steps, affected version (e.g., `v0.1.5`), and any relevant redacted logs.

## Security Boundaries Enforced by Hyperport

- **SHA-256 Runtime & Update Verification:** GitHub self-updates and `get-runtimes.ps1` verify SHA-256 digests (`SHA256SUMS.txt` / pinned hashes) before extracting or replacing binaries.
- **Trusted Download Hosts:** Launcher updater and mod downloaders validate allowed GitHub / GitLab release hosts before fetching artifacts.
- **Game Directory Isolation:** `ensure_outside_game_dir()` blocks runtime/launcher writes inside the user's game folder.
