import hashlib
import json
from pathlib import Path
import re
import tomllib
from collections import Counter
from zipfile import ZipFile

project = Path(__file__).resolve().parents[1]
root = project.parent
files = sorted(
    item for folder in ("Sources", "PC Ports", "Launchers", "Dlls", "Mods")
    for item in (root / folder).rglob("*") if item.is_file()
)
archives = {}
payloads = [p for p in files if p.suffix.lower() in {".zip", ".exe", ".dll"}]
digests = {}
for path in payloads:
    with path.open("rb") as stream:
        digests[str(path.relative_to(root))] = hashlib.file_digest(stream, "sha256").hexdigest()
for path in payloads:
    if path.suffix.lower() != ".zip":
        continue
    with ZipFile(path) as archive:
        entries = [entry for entry in archive.infolist() if not entry.is_dir()]
        prefixes = {entry.filename.split("/")[0] for entry in entries}
        flat = {
            entry.filename.partition("/")[2] if len(prefixes) == 1 else entry.filename: entry
            for entry in entries
        }
        manifests = {}
        notices = {}
        for name, entry in flat.items():
            base = name.rsplit("/", 1)[-1].lower()
            if base in {"cargo.toml", "rust-toolchain.toml", "package.json", "tauri.conf.json", "cargo.lock", "package-lock.json"}:
                data = archive.read(entry)
                if base.endswith(".toml"):
                    manifests[name] = tomllib.loads(data.decode("utf-8-sig"))
                elif base in {"package.json", "tauri.conf.json"}:
                    manifests[name] = json.loads(data)
                else:
                    manifests[name] = {"sha256": hashlib.sha256(data).hexdigest()}
            if base.startswith(("license", "notice", "copying")):
                data = archive.read(entry)
                notices[name] = {"sha256": hashlib.sha256(data).hexdigest(),
                                 "first_lines": data.decode("utf-8", "replace").splitlines()[:8]}
        archives[str(path.relative_to(root))] = {
            "payload_root": sorted(prefixes), "zip_comment": archive.comment.decode("ascii", "replace"),
            "entries": len(entries), "suffix_counts": dict(Counter(Path(n).suffix for n in flat)),
            "manifests": manifests, "licences_and_notices": notices,
            "entry_crc32_and_size": {n: [f"{e.CRC:08x}", e.file_size] for n, e in flat.items()},
        }

# Packaged NVIDIA Larp binary is identified by a manifest qualifier.
with ZipFile(root / "PC Ports" / "larp-v1.3.1-windows-FULL.zip") as archive:
    with archive.open("Larp/bin/larp.exe") as stream:
        embedded_larp_hash = hashlib.file_digest(stream, "sha256").hexdigest()

checks = []
for path in files:
    if not (path.name.upper().startswith("SHA256SUMS") or path.suffix == ".sha256"):
        continue
    for line in path.read_text(encoding="utf-8-sig", errors="replace").splitlines():
        match = re.fullmatch(r"([a-fA-F0-9]{64})\s+\*?(.+?)\s*", line.strip())
        if not match:
            continue
        expected, name = match.groups()
        candidates = {p: h for p, h in digests.items() if Path(p).name.casefold() == name.casefold()}
        if name == "larp.exe (Windows NVIDIA)":
            candidates["PC Ports/larp-v1.3.1-windows-FULL.zip!Larp/bin/larp.exe"] = embedded_larp_hash
        checks.append({"manifest": str(path.relative_to(root)), "filename": name,
                       "expected": expected.lower(), "matches": [p for p, h in candidates.items() if h == expected.lower()],
                       "candidates": candidates})
pairs = [
    ("PC Ports/vodka-0.6.3.zip", "Sources/vodka-main.zip"),
    ("PC Ports/MiniXS-2.2.0-rc.2.zip", "Sources/MiniXS-main.zip"),
    ("PC Ports/larp-1.3.1.zip", "Sources/larp-main.zip"),
    ("Launchers/MiniXS-Launcher-0.2.19.zip", "Sources/MiniXS-Launcher-main.zip"),
]
comparisons = []
for left, right in pairs:
    a, b = [archives[str(Path(p))]["entry_crc32_and_size"] for p in (left, right)]
    comparisons.append({"left": left, "right": right, "left_only": sorted(a.keys() - b.keys()),
                        "right_only": sorted(b.keys() - a.keys()),
                        "changed": sorted(k for k in a.keys() & b.keys() if a[k] != b[k]),
                        "same_count": sum(a[k] == b[k] for k in a.keys() & b.keys())})

report = dict(archive_metadata=archives, binary_and_archive_sha256=digests,
              manifest_checks=checks, comparison_by_crc_and_size=comparisons)
(project / "docs" / "source-audit.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
for path, info in archives.items():
    print(path, info["entries"], info["zip_comment"])
for comparison in comparisons:
    print(comparison["left"], comparison["same_count"], *(len(comparison[k]) for k in ("changed", "left_only", "right_only")))
for check in checks:
    print(check["filename"], check["matches"] or ("MISMATCH" if check["candidates"] else "NO LOCAL NAME MATCH"))


