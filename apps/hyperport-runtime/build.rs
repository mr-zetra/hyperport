//! Exports the two data symbols the D3D12 loader reads to pick the Agility
//! SDK's runtime (`src/agility.rs`), and compiles the replacement shaders.
//!
//! The replacement shaders (`shaders/replace/`, its `README.md`) are loaded
//! by the layer from `target/shader-replace/`, compiled. They are compiled
//! here so that no build of the program leaves them out or behind their
//! sources: each `<16 hex>.<stage>.hlsl` into `<16 hex>.<stage>.dxil` when
//! that is missing or older than the source or than any include (`*.hlsli`,
//! `*.h` under `shaders/`); and a `.views` or `.interface` file beside a
//! source is copied beside the output. A file that fails, or is misnamed,
//! fails the build.
//!
//! The compiler is dxc: the one `DXC` names, else on a Windows host the
//! newest of the Windows Kits, else `dxc` on the path. Flags: `-O3` (dxc's
//! default, stated); validation on, which also writes the container's hash
//! (native D3D12 refuses a container without one outside developer mode);
//! `-Qstrip_reflect` drops the reflection part, which no runtime reads.
//!
//! The script runs again when anything under `shaders/` changes, and when
//! the output folder does: a compiled file taken out of it (to see a fault
//! go with a replacement) is put back by the next build. A build that
//! wrote into that folder is therefore followed by one more run of the
//! script, which writes nothing.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/EXPORT:D3D12SDKVersion,DATA");
        println!("cargo:rustc-link-arg-bins=/EXPORT:D3D12SDKPath,DATA");
        embed_app_icon();
    }
    replacements();
    build_id();
}

/// Compiles `launcher/src-tauri/icons/icon.ico` into a Win32 resource object
/// (`ICON` ID `1`) so `Hyperport.exe` carries the Hyperport branding icon in
/// Explorer, taskbar, and its game window.
fn embed_app_icon() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let icon = manifest_dir
        .join("..")
        .join("..")
        .join("launcher")
        .join("src-tauri")
        .join("icons")
        .join("icon.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    if !icon.is_file() {
        return;
    }
    let Some(rc_exe) = find_windows_kit_tool("rc.exe") else {
        println!("cargo:warning=rc.exe not found; Hyperport.exe built without embedded icon");
        return;
    };
    let Some(out_dir) = std::env::var_os("OUT_DIR").map(PathBuf::from) else {
        return;
    };
    let rc_file = out_dir.join("hyperport_icon.rc");
    let res_file = out_dir.join("hyperport_icon.res");
    let icon_escaped = icon.to_string_lossy().replace('\\', "/");
    let rc_body = format!("1 ICON \"{icon_escaped}\"\n");
    if std::fs::write(&rc_file, rc_body).is_ok() {
        let status = Command::new(&rc_exe)
            .args(["/nologo", "/fo"])
            .arg(&res_file)
            .arg(&rc_file)
            .status();
        if status.is_ok_and(|s| s.success()) && res_file.is_file() {
            println!("cargo:rustc-link-arg-bins={}", res_file.display());
        } else {
            println!("cargo:warning=rc.exe failed to compile hyperport_icon.rc");
        }
    }
}

fn find_windows_kit_tool(tool: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let kits = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
        let mut found: Vec<PathBuf> = std::fs::read_dir(kits)
            .into_iter()
            .flatten()
            .flatten()
            .map(|version| version.path().join("x64").join(tool))
            .filter(|exe| exe.is_file())
            .collect();
        found.sort();
        if let Some(newest) = found.pop() {
            return Some(newest);
        }
    }
    None
}

/// Embeds `HYPERPORT_BUILD_ID` (set by release scripts to the commit
/// and a per-build nonce; `dev` otherwise) as `BUILD_ID` in `main.rs`.
fn build_id() {
    println!("cargo:rerun-if-env-changed=HYPERPORT_BUILD_ID");
    println!("cargo:rerun-if-env-changed=VODKA_BUILD_ID");
    let id = std::env::var("HYPERPORT_BUILD_ID")
        .ok()
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var("VODKA_BUILD_ID").ok().filter(|v| !v.is_empty()));
    println!("cargo:rustc-env=HYPERPORT_BUILD_ID={}", id.as_deref().unwrap_or("dev"));
}

const STAGES: [(&str, &str); 4] = [("compute", "cs_6_6"), ("pixel", "ps_6_6"), ("vertex", "vs_6_6"), ("mesh", "ms_6_6")];

/// The target profile of a file named `<16 hex>.<stage>` (without its
/// extension); `None` for any other name.
fn profile(name: &str) -> Option<&'static str> {
    let (hash, stage) = name.split_once('.')?;
    if hash.len() != 16 || !hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return None;
    }
    STAGES.iter().find(|(s, _)| *s == stage).map(|(_, p)| *p)
}

fn fnv1a_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x1000_0000_01b3);
    }
    hash
}

/// Deterministic FNV-1a 64-bit digest of all `.hlsli`/`.h` includes under `dir`,
/// sorted by path so content changes always invalidate compiled `.dxil` outputs
/// regardless of source file modification timestamps.
fn hash_includes(dir: &Path) -> u64 {
    fn collect(root: &Path, dir: &Path, files: &mut Vec<(String, PathBuf)>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect(root, &path, files);
            } else if matches!(path.extension().and_then(|e| e.to_str()), Some("hlsli" | "h")) {
                let rel = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
                files.push((rel, path));
            }
        }
    }
    let mut files = Vec::new();
    collect(dir, dir, &mut files);
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for (rel, path) in files {
        h = fnv1a_update(h, rel.as_bytes());
        h = fnv1a_update(h, &[0xff]);
        if let Ok(bytes) = std::fs::read(&path) {
            h = fnv1a_update(h, &(bytes.len() as u64).to_le_bytes());
            h = fnv1a_update(h, &bytes);
        }
    }
    h
}

fn dxc_signature(dxc_path: &Path) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    h = fnv1a_update(h, dxc_path.to_string_lossy().as_bytes());
    if let Ok(out) = Command::new(dxc_path).arg("--version").output() {
        h = fnv1a_update(h, &out.stdout);
        h = fnv1a_update(h, &out.stderr);
    }
    if let Ok(meta) = std::fs::metadata(dxc_path) {
        h = fnv1a_update(h, &meta.len().to_le_bytes());
    }
    h
}

fn shader_stamp(source_path: &Path, profile: &str, opt: &str, include_hash: u64, dxc_sig: u64) -> String {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    h = fnv1a_update(h, include_hash.to_le_bytes().as_slice());
    h = fnv1a_update(h, dxc_sig.to_le_bytes().as_slice());
    h = fnv1a_update(h, profile.as_bytes());
    h = fnv1a_update(h, &[0xfe]);
    h = fnv1a_update(h, opt.as_bytes());
    if let Ok(bytes) = std::fs::read(source_path) {
        h = fnv1a_update(h, &(bytes.len() as u64).to_le_bytes());
        h = fnv1a_update(h, &bytes);
    }
    format!("{h:016x}\n")
}

fn stamp_matches(to: &Path, stamp_path: &Path, expected_stamp: &str) -> bool {
    to.is_file()
        && std::fs::read_to_string(stamp_path).is_ok_and(|existing| existing == expected_stamp)
}

fn sidecar_matches(from: &Path, to: &Path) -> bool {
    match (std::fs::read(from), std::fs::read(to)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn dxc() -> PathBuf {
    if let Some(named) = std::env::var_os("DXC").filter(|d| !d.is_empty()) {
        return named.into();
    }
    if let Some(newest) = find_windows_kit_tool("dxc.exe") {
        return newest;
    }
    "dxc".into()
}

/// One file compiled; written beside the output and renamed, so a reader
/// never sees half a file, and on failure the old output stays.
fn compile(dxc: &Path, from: &Path, to: &Path, profile: &str, opt: &str, stamp: (&Path, &str)) -> Result<(), String> {
    let part = to.with_extension("dxil.part");
    let run = Command::new(dxc)
        .args([
            "-nologo",
            "-T",
            profile,
            "-E",
            "main",
            "-HV",
            "2021",
            "-enable-16bit-types",
            opt,
            "-Qstrip_reflect",
        ])
        .arg(from)
        .arg("-Fo")
        .arg(&part)
        .output()
        .map_err(|e| format!("dxc ({}) did not start: {e}; name the compiler in DXC", dxc.display()))?;
    if !run.status.success() {
        return Err(format!("{}:\n{}", from.display(), String::from_utf8_lossy(&run.stderr)));
    }
    std::fs::rename(&part, to).map_err(|e| format!("{}: {e}", to.display()))?;
    if let Some(parent) = stamp.0.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(stamp.0, stamp.1);
    Ok(())
}

// The output directory is locked across builds. Within a build every job
// owns a distinct destination (and staging file). Limit parallel DXC memory
// use even on large machines, and keep cargo -j1 serial.
fn compile_pending(compiler: &Path, jobs: Vec<(&Path, PathBuf, &str, &str, PathBuf, String)>, failed: &mut Vec<String>) {
    if jobs.is_empty() {
        return;
    }
    let workers = std::env::var("NUM_JOBS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(1)
        .clamp(1, 4)
        .min(jobs.len());
    let queue = std::sync::Mutex::new(jobs.into_iter());
    let worker = || {
        std::iter::from_fn(|| queue.lock().unwrap().next())
            .filter_map(|(from, to, profile, opt, stamp_path, stamp_val)| {
                compile(compiler, from, &to, profile, opt, (&stamp_path, &stamp_val)).err()
            })
            .collect::<Vec<_>>()
    };
    std::thread::scope(|scope| {
        let others: Vec<_> = (1..workers).map(|_| scope.spawn(worker)).collect();
        failed.extend(worker());
        for handle in others {
            failed.extend(handle.join().unwrap());
        }
    });
    failed.sort_unstable();
}

fn replacements() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let shaders = repo.join("shaders");
    let sources = shaders.join("replace");
    let out = repo.join("target").join("shader-replace");
    let stamps_dir = repo.join("target").join("shader-replace-stamps");
    println!("cargo:rerun-if-changed={}", shaders.display());
    println!("cargo:rerun-if-changed={}", out.display());
    println!("cargo:rerun-if-env-changed=DXC");
    let Ok(entries) = std::fs::read_dir(&sources) else {
        return;
    };
    let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    files.sort();
    std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{}: {e}", out.display()));
    std::fs::create_dir_all(&stamps_dir).unwrap_or_else(|e| panic!("{}: {e}", stamps_dir.display()));
    // Debug, release and cross-target builds share this output, even with
    // separate Cargo target directories. Serialize the freshness check and
    // publication so another build cannot rename the same DXC staging file.
    let guard = std::fs::File::options().create(true).truncate(false).read(true).write(true)
        .open(repo.join("target").join("shader-replace.lock"))
        .expect("open shader replacement build lock");
    guard.lock().expect("lock shader replacement outputs");
    let compiler = dxc();
    let include_hash = hash_includes(&shaders);
    let dxc_sig = dxc_signature(&compiler);
    let mut jobs = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    let mut expected_outputs = std::collections::BTreeSet::<String>::new();
    for path in &files {
        let (Some(name), Some(kind)) =
            (path.file_stem().and_then(|s| s.to_str()), path.extension().and_then(|e| e.to_str()))
        else {
            continue;
        };
        if !matches!(kind, "hlsl" | "views" | "interface" | "cbvs" | "srvs" | "tsrvs" | "tuavs") {
            continue;
        }
        let Some(profile) = profile(name) else {
            failed.push(format!("{}: not named <16 hex digits>.<compute|pixel|vertex|mesh>.{kind}", path.display()));
            continue;
        };
        if kind != "hlsl" {
            let file_name = format!("{name}.{kind}");
            expected_outputs.insert(file_name.clone());
            let to = out.join(&file_name);
            if !sidecar_matches(path, &to)
                && let Err(e) = std::fs::copy(path, &to)
            {
                failed.push(format!("{}: {e}", to.display()));
            }
            continue;
        }
        let dxil_name = format!("{name}.dxil");
        expected_outputs.insert(dxil_name.clone());
        let to = out.join(&dxil_name);
        let o3_stamp_path = stamps_dir.join(format!("{name}.O3.stamp"));
        let o3_stamp = shader_stamp(path, profile, "-O3", include_hash, dxc_sig);
        if !stamp_matches(&to, &o3_stamp_path, &o3_stamp) {
            jobs.push((path.as_path(), to, profile, "-O3", o3_stamp_path, o3_stamp));
        }
        if name == "191ecaed66eea3b1.compute" {
            let dir = out.join("nvidia-od");
            std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
            println!("cargo:rerun-if-changed={}", dir.display());
            let od = dir.join(format!("{name}.dxil"));
            let od_stamp_path = stamps_dir.join(format!("{name}.Od.stamp"));
            let od_stamp = shader_stamp(path, profile, "-Od", include_hash, dxc_sig);
            if !stamp_matches(&od, &od_stamp_path, &od_stamp) {
                jobs.push((path.as_path(), od, profile, "-Od", od_stamp_path, od_stamp));
            }
        }
    }
    // Prune stale outputs from removed sources so foreign .dxil warnings cannot trigger.
    if let Ok(existing) = std::fs::read_dir(&out) {
        for entry in existing.flatten() {
            let path = entry.path();
            if path.is_file()
                && let Some(file_name) = path.file_name().and_then(|n| n.to_str())
                && !expected_outputs.contains(file_name)
            {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    if let Ok(od_existing) = std::fs::read_dir(out.join("nvidia-od")) {
        for entry in od_existing.flatten() {
            let path = entry.path();
            if path.is_file()
                && path.file_name().and_then(|n| n.to_str()) != Some("191ecaed66eea3b1.compute.dxil")
            {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    compile_pending(&compiler, jobs, &mut failed);
    assert!(failed.is_empty(), "replacement shaders:\n{}", failed.join("\n"));
}
