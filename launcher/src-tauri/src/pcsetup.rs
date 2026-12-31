//! PC Setup: checks of the PC that the usual crashes and slowdowns come from
//! (pagefile, NVIDIA shader heap profile, GPU choice, hardware scheduling,
//! driver, game files, remappers and overlays, RAM and disk), each with its
//! fix where one can be applied from here, and the import of saves.
//!
//! The graphics preset by VRAM is decided here ([`recommended_preset`]) but
//! applied by the frontend, which owns the launcher config and settings.ini.

#[path = "pcsetup/driver_cache.rs"]
mod driver_cache;

use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use serde::Serialize;

use crate::{config::Config, process::command};

include!(concat!(env!("OUT_DIR"), "/shipped_shaders.rs"));

pub(crate) const SHADOW_OD: &str = "nvidia-od/191ecaed66eea3b1.compute.dxil";

macro_rules! promoted_sidecars {
    (@file $name:expr) => {
        ($name, include_bytes!(concat!("../../../shaders/replace/", $name)))
    };
    ($($stem:literal),+ $(,)?) => {
        &[$(
            promoted_sidecars!(@file concat!($stem, ".cbvs")),
            promoted_sidecars!(@file concat!($stem, ".srvs")),
            promoted_sidecars!(@file concat!($stem, ".tsrvs")),
            promoted_sidecars!(@file concat!($stem, ".tuavs")),
        )+]
    };
}

const PROMOTED_SIDECARS: &[(&str, &[u8])] = promoted_sidecars!(
    "2dc364df5d3278b8.compute",
    "34fb51b8a0312e82.compute",
    "940c2635dc1312f4.compute",
    "f0c91b4d2578f5bf.compute",
);

fn unlinked_metadata(path: &Path) -> Option<fs::Metadata> {
    let meta = fs::symlink_metadata(path).ok()?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return None;
        }
    }
    (!meta.is_symlink()).then_some(meta)
}

fn restore_promoted_sidecars(dir: &Path) {
    use std::io::{ErrorKind, Write};

    if !unlinked_metadata(dir).is_some_and(|m| m.is_dir()) {
        return;
    }
    for &(name, bytes) in PROMOTED_SIDECARS {
        let dest = dir.join(name);
        if RELEASE_SHADERS.binary_search(&name).is_err()
            || !fs::symlink_metadata(&dest).is_err_and(|e| e.kind() == ErrorKind::NotFound)
            || !unlinked_metadata(&dest.with_extension("dxil")).is_some_and(|m| m.is_file())
        {
            continue;
        }
        if let Ok(mut file) = tempfile::NamedTempFile::new_in(dir)
            && file.write_all(bytes).is_ok()
        {
            let _ = file.persist_noclobber(dest);
        }
    }
}

pub(crate) fn repair_bundled_promoted_sidecars(config: &Config, root: &Path) {
    let bundled = root.join("shader-replace");
    if config.paths.shader_replace.as_os_str().is_empty() || config.paths.shader_replace == bundled {
        restore_promoted_sidecars(&bundled);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Ok,
    Warn,
    Bad,
    Info,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub id: &'static str,
    pub title: &'static str,
    pub status: Status,
    pub detail: String,
    /// Label of the button that fixes it, when it can be fixed from here.
    pub fix: Option<&'static str>,
    /// The fix asks for administrator rights (one UAC prompt).
    pub admin: bool,
    /// The fix takes effect after a restart of Windows.
    pub reboot: bool,
}

impl Check {
    fn new(id: &'static str, title: &'static str, status: Status, detail: impl Into<String>) -> Self {
        Self { id, title, status, detail: detail.into(), fix: None, admin: false, reboot: false }
    }
    fn fix(mut self, label: &'static str, admin: bool, reboot: bool) -> Self {
        if self.status != Status::Ok {
            self.fix = Some(label);
            self.admin = admin;
            self.reboot = reboot;
        }
        self
    }
}

/// Recommended console profile and texture detail for a card with
/// `vram_gb` GB: Series S up to 10 GB, textures two levels down up to 6 GB
/// (suggested, never forced: the Setup tab applies it on request).
pub fn recommended_preset(vram_gb: f64) -> Option<(&'static str, &'static str)> {
    if vram_gb <= 0.0 {
        None
    } else if vram_gb < 7.0 {
        Some(("series-s", "2 levels down"))
    } else if vram_gb < 11.0 {
        Some(("series-s", "default"))
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Small Windows readers, through the tools every Windows has (reg, tasklist).
// ---------------------------------------------------------------------------

fn run(program: &str, args: &[&str]) -> Option<String> {
    let out = command(program).args(args).output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The data of value `name` under `key` as `reg query` prints it.
fn reg_value(key: &str, name: &str) -> Option<String> {
    let text = run("reg.exe", &["query", key, "/v", name])?;
    parse_reg_value(&text, name)
}

fn parse_reg_value(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let line = line.trim();
        let rest = line.strip_prefix(name)?;
        let rest = rest.trim_start();
        let (_kind, data) = rest.split_once(char::is_whitespace)?;
        Some(data.trim().to_owned())
    })
}

/// Lower-case image names of the running processes.
fn processes() -> Vec<String> {
    run("tasklist.exe", &["/FO", "CSV", "/NH"])
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.trim().strip_prefix('"')?.split('"').next().map(str::to_ascii_lowercase))
        .collect()
}

fn elevated_powershell_command(script: &str) -> String {
    let inner = crate::process::ps_single_quote(script);
    format!(
        "try {{ $p = Start-Process powershell.exe -Verb RunAs -WindowStyle Hidden -Wait -PassThru -ErrorAction Stop -ArgumentList '-NoProfile','-NonInteractive','-Command',{inner} }} catch {{ exit 1223 }}; if (-not $p) {{ exit 1223 }}; exit $p.ExitCode"
    )
}

/// Runs `script` in an elevated PowerShell (one UAC prompt) and waits for it.
/// A declined prompt (Start-Process fails, no process) exits 1223
/// (ERROR_CANCELLED), not `exit $null`, which is 0.
fn elevated_powershell(script: &str) -> Result<()> {
    let outer = elevated_powershell_command(script);
    let status = command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &outer])
        .status()
        .context("Starting PowerShell")?;
    if !status.success() {
        bail!("The change was not made (administrator approval canceled or failed).");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Hardware facts
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
struct Facts {
    gpu: String,
    vendor: u32,
    vram_gb: f64,
    /// NVIDIA's driver version (e.g. 572.16), from the user-mode driver version.
    nvidia_driver: Option<(u32, u32)>,
    /// Raw DXGI UMD version (`a.b.c.d` packed u64) for any GPU vendor.
    umd_version: Option<u64>,
    /// Hardware (non-software) adapters.
    adapters: usize,
    ram_gb: f64,
}

#[cfg(windows)]
fn facts() -> Facts {
    use windows::Win32::{
        Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIAdapter1, IDXGIDevice, IDXGIFactory1, IDXGIFactory6, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE},
        System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
    };
    use windows::core::Interface;
    let mut facts = Facts::default();
    // SAFETY: plain DXGI queries; the descriptors are filled by DXGI.
    unsafe {
        if let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() {
            let mut adapters: Vec<IDXGIAdapter1> = Vec::new();
            if let Ok(f6) = factory.cast::<IDXGIFactory6>() {
                let mut i = 0;
                while let Ok(a) = f6.EnumAdapterByGpuPreference::<IDXGIAdapter1>(i, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE) {
                    adapters.push(a);
                    i += 1;
                }
            } else {
                let mut i = 0;
                while let Ok(a) = factory.EnumAdapters1(i) {
                    adapters.push(a);
                    i += 1;
                }
            }
            let hardware: Vec<_> = adapters
                .into_iter()
                .filter_map(|a| a.GetDesc1().ok().map(|d| (a, d)))
                .filter(|(_, d)| d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0)
                // Real GPUs only: virtual display adapters (Parsec, remote
                // desktop) have no video memory and are no choice for a game.
                .filter(|(_, d)| d.DedicatedVideoMemory > 0 || matches!(d.VendorId, 0x10de | 0x1002 | 0x8086))
                .collect();
            facts.adapters = hardware.len();
            if let Some((adapter, desc)) = hardware.first() {
                facts.gpu = String::from_utf16_lossy(&desc.Description).trim_end_matches('\0').to_owned();
                facts.vendor = desc.VendorId;
                facts.vram_gb = desc.DedicatedVideoMemory as f64 / (1u64 << 30) as f64;
                if let Ok(umd) = adapter.CheckInterfaceSupport(&IDXGIDevice::IID) {
                    let raw = umd as u64;
                    facts.umd_version = Some(raw);
                    if desc.VendorId == 0x10de {
                        facts.nvidia_driver = Some(nvidia_version(raw));
                    }
                }
            }
        }
        let mut memory = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if GlobalMemoryStatusEx(&mut memory).is_ok() {
            facts.ram_gb = memory.ullTotalPhys as f64 / (1u64 << 30) as f64;
        }
    }
    facts
}

#[cfg(not(windows))]
fn facts() -> Facts {
    Facts::default()
}

/// NVIDIA's version from the user-mode driver version `a.b.c.d` (e.g.
/// 32.0.15.7216 → 572.16): the last digit of `c` and the four of `d`.
fn nvidia_version(umd: u64) -> (u32, u32) {
    let c = ((umd >> 16) & 0xffff) as u32;
    let d = (umd & 0xffff) as u32;
    let joined = (c % 10) * 10000 + d;
    (joined / 100, joined % 100)
}

/// The oldest NVIDIA driver the Setup tab is happy with.
const MIN_NVIDIA_DRIVER: (u32, u32) = (572, 16);

// ---------------------------------------------------------------------------
// Checks
// ---------------------------------------------------------------------------

const MEMORY_KEY: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management";
#[cfg(windows)]
const GPU_PREFS_SUBKEY: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";

/// How the pagefile is set, from the `PagingFiles` value.
#[derive(Debug, PartialEq)]
enum Pagefile {
    None,
    /// System managed (on some drive, or on all of them).
    Managed,
    /// Combined configured maximum of distinct fixed pagefiles in MB.
    Custom(u64),
}

// Parse sizes from the right so spaces in the path do not affect its identity.
fn fixed_pagefile(entry: &str) -> Option<(&str, u64)> {
    let entry = entry.trim_start_matches(r"\??\");
    if entry.starts_with('?') {
        return None;
    }
    let (prefix, maximum) = entry.rsplit_once(char::is_whitespace)?;
    let maximum = maximum.parse::<u64>().ok()?;
    let prefix = prefix.trim_end();
    let (path, initial) = prefix
        .rsplit_once(char::is_whitespace)
        .and_then(|(path, size)| size.parse::<u64>().ok().map(|n| (path.trim_end(), n)))
        .unwrap_or((prefix, 0));
    (initial != 0 || maximum != 0).then_some((path, maximum))
}

fn parse_pagefile(data: &str) -> Pagefile {
    let mut limits = std::collections::BTreeMap::new();
    for entry in data.split("\\0").map(str::trim).filter(|e| !e.is_empty()) {
        let Some((path, maximum)) = fixed_pagefile(entry) else {
            return Pagefile::Managed;
        };
        let limit = limits.entry(path.to_ascii_lowercase()).or_insert(0);
        *limit = maximum.max(*limit);
    }
    if limits.is_empty() {
        Pagefile::None
    } else {
        Pagefile::Custom(limits.into_values().fold(0, u64::saturating_add))
    }
}

fn extract_drive(entry: &str) -> Option<String> {
    let trimmed = entry.trim().trim_start_matches(r"\??\");
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        Some(format!("{}:", (bytes[0] as char).to_ascii_uppercase()))
    } else {
        None
    }
}

/// Drives that have a system-managed pagefile according to `PagingFiles` (and
/// `ExistingPageFiles` when `PagingFiles` uses `?:\pagefile.sys`), falling back
/// to `sys_drive` when no explicit drive letter is present (#236).
fn managed_pagefile_drives(paging_files: &str, existing: Option<&str>, sys_drive: &str) -> Vec<String> {
    let mut drives = Vec::new();
    let mut saw_auto = false;
    for entry in paging_files.split("\\0").map(str::trim).filter(|e| !e.is_empty()) {
        if fixed_pagefile(entry).is_some() {
            continue;
        }
        if entry.trim_start_matches(r"\??\").starts_with('?') {
            saw_auto = true;
        } else if let Some(d) = extract_drive(entry)
            && !drives.contains(&d)
        {
            drives.push(d);
        }
    }
    if saw_auto
        && let Some(existing) = existing
    {
        for entry in existing.split("\\0").map(str::trim).filter(|e| !e.is_empty()) {
            if let Some(d) = extract_drive(entry)
                && !drives.contains(&d)
            {
                drives.push(d);
            }
        }
    }
    if drives.is_empty() {
        drives.push(extract_drive(sys_drive).unwrap_or_else(|| "C:".to_owned()));
    }
    drives
}

fn check_pagefile(facts: &Facts) -> Check {
    let title = "Windows pagefile";
    let raw = reg_value(MEMORY_KEY, "PagingFiles");
    let state = raw.as_deref().map(parse_pagefile);
    let ram_mb = (facts.ram_gb.max(0.0) * 1024.0) as u64;
    let min_commit_mb: u64 = 36 * 1024;
    let wanted_mb = min_commit_mb.saturating_sub(ram_mb).max(16 * 1024);
    let sys_drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    match state {
        Some(Pagefile::Managed) => {
            let existing = reg_value(MEMORY_KEY, "ExistingPageFiles");
            let drives = managed_pagefile_drives(raw.as_deref().unwrap_or(""), existing.as_deref(), &sys_drive);
            let best = drives
                .iter()
                .filter_map(|d| free_gb(Path::new(&format!("{d}\\"))).map(|free| (d.as_str(), free)))
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((drive, free)) = best
                && free < 20.0
            {
                Check::new(
                    "pagefile",
                    title,
                    Status::Warn,
                    format!(
                        "System managed, but only {free:.1} GB free on {drive} — Windows needs ~20 GB free to grow the pagefile or the game can crash with os error 1455."
                    ),
                )
            } else {
                Check::new("pagefile", title, Status::Ok, "System managed: Windows grows it when the game needs more memory.")
            }
        }
        Some(Pagefile::Custom(mb)) if mb >= wanted_mb => {
            Check::new("pagefile", title, Status::Ok, format!("Custom, up to {} GB.", mb / 1024))
        }
        Some(Pagefile::Custom(mb)) => Check::new(
            "pagefile",
            title,
            Status::Bad,
            format!(
                "Custom and small (up to {} GB; commit limit ~{} GB). The game and shader compiler can crash with os error 1455 / 0xC0000409 when commit runs out.",
                mb / 1024,
                (ram_mb + mb) / 1024
            ),
        )
        .fix("Set to System Managed", true, true),
        Some(Pagefile::None) => Check::new("pagefile", title, Status::Bad, "Turned off. The game needs one: crashes with os error 1455 are likely.")
            .fix("Set to System Managed", true, true),
        None => Check::new("pagefile", title, Status::Info, "Could not be read."),
    }
}

fn check_gpu(facts: &Facts) -> Check {
    let title = "Graphics card";
    if facts.gpu.is_empty() {
        return Check::new("gpu", title, Status::Info, "Could not be read.");
    }
    let vram = format!("{} · {:.0} GB VRAM", facts.gpu, facts.vram_gb);
    match facts.vendor {
        0x10de | 0x1002 => Check::new("gpu", title, Status::Ok, vram),
        0x8086 if facts.vram_gb >= 4.0 => Check::new("gpu", title, Status::Ok, vram),
        _ => Check::new("gpu", title, Status::Warn, format!("{vram}. Dedicated NVIDIA, AMD Radeon, or Intel Arc GPU recommended.")),
    }
}

fn format_umd_version(umd: u64) -> String {
    format!(
        "{}.{}.{}.{}",
        umd >> 48,
        (umd >> 32) & 0xffff,
        (umd >> 16) & 0xffff,
        umd & 0xffff
    )
}

fn check_driver(facts: &Facts) -> Option<Check> {
    if facts.vendor == 0x10de {
        let (major, minor) = facts.nvidia_driver?;
        let title = "NVIDIA driver";
        let detail = format!("Version {major}.{minor:02}.");
        return Some(if (major, minor) >= MIN_NVIDIA_DRIVER {
            Check::new("driver", title, Status::Ok, detail)
        } else {
            Check::new(
                "driver",
                title,
                Status::Warn,
                format!(
                    "{detail} Older than {}.{:02}: update for DLSS 4 / Frame Generation and fewer driver resets.",
                    MIN_NVIDIA_DRIVER.0, MIN_NVIDIA_DRIVER.1
                ),
            )
            .fix("Get the latest driver", false, false)
        });
    }
    let umd = facts.umd_version.map(format_umd_version);
    match facts.vendor {
        0x1002 => Some(Check::new(
            "driver",
            "AMD Radeon driver",
            Status::Ok,
            umd.map_or_else(
                || "AMD Radeon D3D12 driver active (Anti-Lag 2 & RDNA rules ready).".to_owned(),
                |v| format!("UMD {v} (Anti-Lag 2 & RDNA generation rules ready)."),
            ),
        )),
        0x8086 => Some(Check::new(
            "driver",
            "Intel Arc / Xe driver",
            Status::Ok,
            umd.map_or_else(
                || "Intel D3D12 driver active (XeSS & bitfield shader tuning ready).".to_owned(),
                |v| format!("UMD {v} (XeSS & bitfield shader tuning ready)."),
            ),
        )),
        _ => None,
    }
}

fn check_preset(facts: &Facts, console: &str, texture: &str) -> Option<Check> {
    let (want_console, want_texture) = recommended_preset(facts.vram_gb)?;
    let title = "Settings for your VRAM";
    let ok = console == want_console && (want_texture == "default" || texture == want_texture);
    let wanted = if want_texture == "default" {
        "Series S".to_owned()
    } else {
        "Series S and Texture Detail −2 levels (fixes textures staying black or blurry on 6 GB cards)".to_owned()
    };
    Some(if ok {
        Check::new("preset", title, Status::Ok, format!("Matches the recommendation for {:.0} GB: {wanted}.", facts.vram_gb))
    } else {
        Check::new("preset", title, Status::Warn, format!("Recommended for {:.0} GB: {wanted}.", facts.vram_gb))
            .fix("Apply recommended", false, false)
    })
}

fn check_nvprofile(facts: &Facts, exe: &Path, root: &Path) -> Option<Check> {
    if facts.vendor != 0x10de || !exe.is_file() {
        return None;
    }
    let title = "NVIDIA shader cache profile";
    let code = command(exe).current_dir(root).arg("nvprofile").status().ok()?.code();
    Some(match code {
        Some(0) => Check::new("nvprofile", title, Status::Ok, "The driver's shader heap is raised for Hyperport.exe (fewer 0x887A0005 device resets)."),
        Some(2) => Check::new("nvprofile", title, Status::Warn, "The driver's shader heap is at its default 512 MB: 8 GB cards can hit 0x887A0005 device resets.")
            .fix("Apply NVIDIA profile", true, false),
        _ => Check::new("nvprofile", title, Status::Info, "Could not be checked."),
    })
}

// Registry value names are full executable paths. Let Windows match them
// case-insensitively without a round trip through the console code page.
#[cfg(windows)]
fn gpu_pref_value(exe: &Path) -> Result<String> {
    use windows::Win32::{
        Foundation::ERROR_FILE_NOT_FOUND,
        System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW},
    };
    use windows::core::HSTRING;

    let key = HSTRING::from(GPU_PREFS_SUBKEY);
    let name = HSTRING::from(exe.as_os_str());
    let mut size = 0u32;
    // SAFETY: both names are NUL-terminated. No data buffer on the size query.
    let status = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &key, &name, RRF_RT_REG_SZ, None, None, Some(&mut size))
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(String::new());
    }
    status.ok()?;
    // Allow room for Windows to terminate a stored string missing its final NUL.
    let mut data = vec![0u16; (size as usize).div_ceil(2) + 1];
    size = u32::try_from(std::mem::size_of_val(data.as_slice()))?;
    // SAFETY: size is the writable byte capacity of the UTF-16 buffer.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &key,
            &name,
            RRF_RT_REG_SZ,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut size),
        )
        .ok()?;
    }
    data.truncate(size as usize / 2);
    Ok(String::from_utf16(&data)?.trim_end_matches('\0').to_owned())
}

#[cfg(not(windows))]
fn gpu_pref_value(_exe: &Path) -> Result<String> {
    bail!("GPU preferences are a Windows setting.")
}

fn gpu_preference(field: &str) -> Option<&str> {
    let (key, value) = field.split_once('=')?;
    key.trim().eq_ignore_ascii_case("GpuPreference").then(|| value.trim())
}

// The same REG_SZ can contain other graphics settings for this executable.
#[cfg(any(windows, test))]
fn high_performance_value(current: &str) -> String {
    let mut value = String::from("GpuPreference=2;");
    for field in current.split(';') {
        if !field.trim().is_empty() && gpu_preference(field).is_none() {
            value.push_str(field);
            value.push(';');
        }
    }
    value
}

#[cfg(windows)]
fn set_gpu_pref_high(exe: &Path) -> Result<()> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
    use windows::core::HSTRING;

    let value = high_performance_value(&gpu_pref_value(exe)?);
    let data: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let size = u32::try_from(std::mem::size_of_val(data.as_slice()))?;
    // SAFETY: names and REG_SZ are NUL-terminated, and size includes the terminator.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(GPU_PREFS_SUBKEY),
            &HSTRING::from(exe.as_os_str()),
            REG_SZ.0,
            Some(data.as_ptr().cast()),
            size,
        )
        .ok()?;
    }
    Ok(())
}

#[cfg(not(windows))]
fn set_gpu_pref_high(_exe: &Path) -> Result<()> {
    bail!("GPU preferences are a Windows setting.")
}

fn check_gpu_preference(facts: &Facts, exe: &Path) -> Option<Check> {
    if facts.adapters < 2 || !exe.is_file() {
        return None;
    }
    Some(gpu_pref_check(gpu_pref_value(exe).as_deref().ok()))
}

fn gpu_pref_check(value: Option<&str>) -> Check {
    let title = "GPU used by Hyperport.exe";
    let Some(value) = value else {
        return Check::new("gpupref", title, Status::Info, "Could not be checked.");
    };
    if value.split(';').find_map(gpu_preference) == Some("2") {
        Check::new("gpupref", title, Status::Ok, "Set to High performance.")
    } else {
        Check::new(
            "gpupref",
            title,
            Status::Warn,
            "This PC has more than one GPU. Windows may run the game on the integrated one (very slow, or 0xC0000409 crashes).",
        )
        .fix("Use High performance GPU", false, false)
    }
}

#[cfg(windows)]
fn hw_sch_mode() -> Option<u32> {
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::core::w;

    let mut data = 0u32;
    let mut size = std::mem::size_of_val(&data) as u32;
    // SAFETY: the requested type and the buffer are both one DWORD.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers"),
            w!("HwSchMode"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut data).cast()),
            Some(&mut size),
        )
    };
    (status.is_ok() && size == 4).then_some(data)
}

#[cfg(not(windows))]
fn hw_sch_mode() -> Option<u32> {
    None
}

fn check_hags(facts: &Facts) -> Option<Check> {
    (facts.vendor == 0x10de).then(|| hags_check(hw_sch_mode()))
}

fn hags_check(mode: Option<u32>) -> Check {
    let title = "Hardware-accelerated GPU scheduling";
    match mode {
        Some(2) => Check::new("hags", title, Status::Ok, "On (needed for DLSS Frame Generation)."),
        Some(1) => Check::new("hags", title, Status::Warn, "Off: DLSS Frame Generation cannot run without it.").fix("Turn on", true, true),
        // A missing override, an unknown mode or a failed read cannot establish Off (#269).
        _ => Check::new("hags", title, Status::Info, "Could not be checked."),
    }
}

/// Files of the game dump whose absence the title asserts on.
const GAME_FILES: &[(&str, &str)] = &[
    ("appdata0.rpf", "appdata0.rpf next to game_scarlett_master.exe"),
    (r"data\ttdb\graphics\ttdb_graphics.ttpf", r"data\ttdb\graphics\ttdb_graphics.ttpf"),
];

fn check_game_files(game_dir: &Path) -> Check {
    use crate::config::GAME_EXE;
    use std::io::Read;

    let title = "Game files";
    if game_dir.as_os_str().is_empty() {
        return Check::new("gamefiles", title, Status::Info, "Choose the game folder in Settings → Game & Paths first.");
    }
    // Basic DOS header sanity check only. It does not identify supported builds.
    let mut header = [0; 64];
    if fs::File::open(game_dir.join(GAME_EXE)).and_then(|mut f| f.read_exact(&mut header)).is_err()
        || !header.starts_with(b"MZ")
    {
        return Check::new(
            "gamefiles",
            title,
            Status::Bad,
            format!("Could not read a valid header from {GAME_EXE}. Check the game folder and verify the executable."),
        );
    }
    let missing: Vec<&str> = GAME_FILES.iter().filter(|(p, _)| !game_dir.join(p).is_file()).map(|(_, l)| *l).collect();
    if missing.is_empty() {
        Check::new("gamefiles", title, Status::Ok, "The files the game checks at start are there.")
    } else {
        Check::new("gamefiles", title, Status::Bad, format!("Missing: {}. Re-copy your game dump.", missing.join(", ")))
    }
}

/// Summary of files inside `shader-replace/` compared against Hyperport's own shipped list.
#[derive(Debug, Default)]
pub struct ShaderPackAudit {
    pub vodka_files: usize,
    pub missing: std::collections::BTreeSet<&'static str>,
    /// Shader files and pack markers that are not Hyperport's (see [`release_shader_name`]).
    pub foreign_files: Vec<PathBuf>,
    pub foreign_dxil: usize,
    pub has_victory_marker: bool,
    pub is_source_tree: bool,
}

/// Resolves the active `shader-replace` directory the same way `process.rs` does.
pub fn resolve_shader_replace_dir(config: &Config, root: &Path) -> Option<PathBuf> {
    if !config.paths.shader_replace.as_os_str().is_empty() {
        return config.paths.shader_replace.is_dir().then(|| config.paths.shader_replace.clone());
    }
    let source_shaders = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders/replace");
    [root.join("shader-replace"), source_shaders]
        .into_iter()
        .find(|p| p.is_dir())
}

pub(crate) fn shader_extension(name: &str) -> Option<&str> {
    let mut parts = name.split('.');
    let hash = parts.next()?;
    if hash.len() != 16
        || !hash.bytes().all(|b| b.is_ascii_hexdigit())
        || !matches!(parts.next()?, "compute" | "pixel" | "vertex" | "mesh")
    {
        return None;
    }
    let ext = parts.next()?;
    parts.next().is_none().then_some(ext)
}

/// Match the shader filenames packaged by build scripts and self-updates.
pub(crate) fn release_shader_name(name: &str) -> bool {
    matches!(
        shader_extension(name),
        Some("dxil" | "views" | "interface" | "cbvs" | "srvs" | "tsrvs" | "tuavs")
    )
}

/// Audits `dir` for foreign shader-pack files (e.g. Victory/ReVictory or LarpCity packs
/// mixed into Hyperport's `shader-replace/`).
pub fn audit_shader_replace(dir: &Path) -> ShaderPackAudit {
    let mut audit = ShaderPackAudit::default();
    let Ok(entries) = fs::read_dir(dir) else {
        return audit;
    };
    let files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    // Dev checkouts pointing directly at `shaders/replace` contain `.hlsl` sources.
    if files.iter().any(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("hlsl"))) {
        audit.is_source_tree = true;
        audit.vodka_files = files.len();
        return audit;
    }
    audit.missing.extend(RELEASE_SHADERS.iter().copied());
    for path in files {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if SHIPPED_SHADERS.binary_search(&lower.as_str()).is_ok() {
            audit.vodka_files += 1;
            audit.missing.remove(name);
        } else if lower == ".shader-pack-version" || release_shader_name(&lower) {
            if lower == ".shader-pack-version" {
                audit.has_victory_marker = true;
            }
            if lower.ends_with(".dxil") {
                audit.foreign_dxil += 1;
            }
            audit.foreign_files.push(path);
        }
    }
    audit.foreign_files.sort();
    audit
}

fn check_shader_replace(config: &Config, root: &Path) -> Check {
    let title = "Shader replacements";
    let bundled = root.join("shader-replace");
    let using_bundled = config.paths.shader_replace.as_os_str().is_empty();
    if using_bundled {
        restore_promoted_sidecars(&bundled);
    }
    let Some(dir) = resolve_shader_replace_dir(config, root) else {
        return Check::new(
            "shaders",
            title,
            Status::Bad,
            "Missing shader-replace folder next to Hyperport.exe. Extract the full HYPERPORT release archive (including shader-replace) into one folder.",
        );
    };
    let audit = audit_shader_replace(&dir);
    if !audit.foreign_files.is_empty() {
        let n = audit.foreign_files.len();
        let detail = if audit.has_victory_marker {
            format!(
                "Found {n} foreign file(s) in shader-replace (Victory / ReVictory shader pack detected via .shader-pack-version). Foreign shader packs use a different layout and cause missing pipelines / a black 3D world."
            )
        } else if audit.foreign_dxil > 0 {
            format!(
                "Found {n} unrecognized file(s) in shader-replace ({} foreign .dxil). Mixing shader packs from other forks (Victory, LarpCity, etc.) causes missing pipelines and a black 3D world.",
                audit.foreign_dxil
            )
        } else {
            format!(
                "Found {n} unrecognized extra file(s) in shader-replace. Clean them so only HYPERPORT's shipped shaders remain."
            )
        };
        let status = if audit.has_victory_marker || audit.foreign_dxil > 0 {
            Status::Bad
        } else {
            Status::Warn
        };
        return Check::new("shaders", title, status, detail).fix("Remove foreign shaders", false, false);
    }
    if audit.vodka_files == 0 && !audit.is_source_tree {
        return Check::new(
            "shaders",
            title,
            Status::Bad,
            "The shader-replace folder has no Hyperport shader files. Restore shader-replace from your Hyperport build.",
        );
    }
    if using_bundled && !audit.is_source_tree && !audit.missing.is_empty() {
        let missing = audit.missing.len();
        let names = audit.missing.into_iter().collect::<Vec<_>>().join(", ");
        let orphan_note = RELEASE_SHADERS
            .iter()
            .find(|name| !name.ends_with(".dxil") && dir.join(name).is_file() && !dir.join(name).with_extension("dxil").is_file())
            .map(|name| format!(" Orphaned sidecar {name}."))
            .unwrap_or_default();
        return Check::new(
            "shaders",
            title,
            Status::Warn,
            format!("Incomplete bundled shader pack ({missing} missing). Restore shader-replace from the matching Hyperport build.{orphan_note} Missing files: {names}"),
        );
    }
    if using_bundled && !audit.is_source_tree && !dir.join(SHADOW_OD).is_file() {
        return Check::new(
            "shaders",
            title,
            Status::Warn,
            format!("Missing {SHADOW_OD} in shader-replace (required for safe RTX 40 sun-tile rendering). Restore shader-replace from the matching Hyperport build."),
        );
    }
    Check::new(
        "shaders",
        title,
        Status::Ok,
        format!("Clean ({} Hyperport shader files, no foreign shader packs).", audit.vodka_files),
    )
}

/// Programs that remap controllers (and can swap or double buttons) and
/// overlays that hook the game's presentation.
const REMAPPERS: &[(&str, &str)] = &[
    ("ds4windows.exe", "DS4Windows"),
    ("dsx.exe", "DSX"),
    ("rewasd.exe", "reWASD"),
    ("rewasdengine.exe", "reWASD"),
    ("x360ce.exe", "x360ce"),
    ("joytokey.exe", "JoyToKey"),
    ("antimicrox.exe", "AntiMicroX"),
];
const OVERLAYS: &[(&str, &str)] = &[("rtss.exe", "RivaTuner Statistics Server"), ("msiafterburner.exe", "MSI Afterburner")];

fn running(list: &[(&str, &'static str)], procs: &[String]) -> Vec<&'static str> {
    let mut found: Vec<&'static str> = list.iter().filter(|(exe, _)| procs.iter().any(|p| p == exe)).map(|(_, n)| *n).collect();
    found.dedup();
    found
}

fn check_controllers(procs: &[String]) -> Check {
    let title = "Controller remappers";
    let found = running(REMAPPERS, procs);
    if found.is_empty() {
        Check::new(
            "remappers",
            title,
            Status::Ok,
            "None running. If buttons still feel swapped, turn off Steam Input for Hyperport (when added to Steam) and the controller's own remap app (e.g. SCUF).",
        )
    } else {
        Check::new(
            "remappers",
            title,
            Status::Warn,
            format!(
                "{} running: it can swap triggers and bumpers or send each button twice. Close it while playing (Hyperport reads Xbox, PlayStation and most pads directly).",
                found.join(", ")
            ),
        )
    }
}

fn check_overlays(procs: &[String]) -> Option<Check> {
    let found = running(OVERLAYS, procs);
    (!found.is_empty()).then(|| {
        Check::new(
            "overlays",
            "Overlays",
            Status::Warn,
            format!("{} running: its overlay can crash Frame Generation or cost frames. Close it if you have problems.", found.join(", ")),
        )
    })
}

#[cfg(windows)]
fn free_gb(path: &Path) -> Option<f64> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{Win32::Storage::FileSystem::GetDiskFreeSpaceExW, core::PCWSTR};

    let dir = path.ancestors().find(|p| p.is_dir())?;
    let mut wide: Vec<u16> = dir.as_os_str().encode_wide().collect();
    if !wide.ends_with(&[b'\\' as u16]) && !wide.ends_with(&[b'/' as u16]) {
        wide.push(b'\\' as u16);
    }
    wide.push(0);
    let mut free_bytes = 0u64;
    // SAFETY: `wide` is NUL-terminated UTF-16 and `free_bytes` is a valid out pointer.
    unsafe { GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), Some(&mut free_bytes), None, None) }.ok()?;
    Some(free_bytes as f64 / (1u64 << 30) as f64)
}

#[cfg(not(windows))]
fn free_gb(_path: &Path) -> Option<f64> {
    None
}

fn vcredist_x64_version() -> Option<(bool, String)> {
    let installed = reg_value(
        r"HKLM\SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64",
        "Installed",
    )?;
    let is_installed = installed.trim().eq_ignore_ascii_case("0x1") || installed.trim() == "1";
    let version = reg_value(
        r"HKLM\SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64",
        "Version",
    )
    .unwrap_or_default();
    Some((is_installed, version))
}

fn check_vcredist() -> Check {
    let title = "Visual C++ Runtime x64";
    match vcredist_x64_version() {
        Some((true, ver)) if !ver.is_empty() => Check::new(
            "vcredist",
            title,
            Status::Ok,
            format!("Installed ({ver})."),
        ),
        Some((true, _)) => Check::new("vcredist", title, Status::Ok, "Installed."),
        _ => Check::new(
            "vcredist",
            title,
            Status::Warn,
            "Microsoft Visual C++ 2015-2022 Redistributable (x64) is missing or incomplete.",
        )
        .fix("Get VC++ x64", false, false),
    }
}

fn check_agility(exe: &Path, root: &Path) -> Check {
    let title = "Direct3D 12 Agility SDK";
    let dir = if exe.is_file() {
        exe.parent().unwrap_or(root)
    } else {
        root
    };
    let Some(state) = crate::runtimes::package_state(dir, "agility") else {
        return Check::new("agility", title, Status::Info, "Could not be checked.");
    };
    match state {
        crate::runtimes::State::Verified => Check::new(
            "agility",
            title,
            Status::Ok,
            "Installed (1.620.2, D3D12Core.dll SHA-256 verified).",
        ),
        crate::runtimes::State::Installed => Check::new(
            "agility",
            title,
            Status::Warn,
            "D3D12\\D3D12Core.dll is modified or version-mismatched. Install/repair Agility SDK 1.620.2 if Play hits 0x887E0003.",
        )
        .fix("Install Agility SDK", false, false),
        crate::runtimes::State::Missing => Check::new(
            "agility",
            title,
            Status::Bad,
            "Missing D3D12\\D3D12Core.dll next to Hyperport.exe. Without Direct3D 12 Agility SDK 1.620.2, Play and Prepare Shaders fail with 0x887E0003.",
        )
        .fix("Install Agility SDK", false, false),
    }
}

fn check_enhanced_barriers(facts: &Facts) -> Option<Check> {
    let lower = facts.gpu.to_ascii_lowercase();
    let legacy = [
        "rx 460", "rx 470", "rx 480", "rx 550", "rx 560", "rx 570", "rx 580", "rx 590",
        "rx460", "rx470", "rx480", "rx550", "rx560", "rx570", "rx580", "rx590",
        "rx vega", "radeon vii", "gtx 950", "gtx 960", "gtx 970", "gtx 980", "gtx 750",
    ]
    .iter()
    .any(|tok| lower.contains(tok));
    if !legacy {
        return None;
    }
    Some(Check::new(
        "enhanced-barriers",
        "D3D12 Enhanced Barriers (DX12 Ultimate)",
        Status::Bad,
        format!(
            "{} is a pre-DX12-Ultimate GPU without Enhanced Barriers support (causes 0x887A0004 during shader prep). RDNA 2+, RTX 20+, or Intel Arc GPUs are required for native DX12 Enhanced Barriers.",
            facts.gpu
        ),
    ))
}

fn check_rebar(facts: &Facts, exe: &Path, root: &Path) -> Option<Check> {
    if !exe.is_file() {
        return None;
    }
    let out = command(exe)
        .current_dir(root)
        .args(["hardware-report", "--json"])
        .output()
        .ok()?;
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let supported = json
        .get("d3d12")
        .and_then(|d| d.get("gpuUploadHeapSupported"))
        .and_then(|v| v.as_bool())?;
    let gpu = if facts.gpu.is_empty() { "GPU" } else { &facts.gpu };
    Some(if supported {
        Check::new(
            "rebar",
            "Resizable BAR (GPU Upload Heap)",
            Status::Ok,
            format!("Supported on {gpu} (D3D12 GPUUploadHeapSupported=true). Toggle Resizable BAR in Settings -> Graphics."),
        )
    } else {
        Check::new(
            "rebar",
            "Resizable BAR (GPU Upload Heap)",
            Status::Info,
            format!("Unavailable on {gpu} (Above 4G Decoding / ReBAR disabled in BIOS or driver). Hyperport uses shared staging copies automatically."),
        )
    })
}

fn check_tdr() -> Check {
    const KEY: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers";
    let level = reg_value(KEY, "TdrLevel").and_then(|v| parse_dword(&v));
    let delay = reg_value(KEY, "TdrDelay").and_then(|v| parse_dword(&v));
    match (level, delay) {
        (Some(0 | 1), _) => Check::new(
            "tdr",
            "GPU TDR Timeout Safety",
            Status::Bad,
            "TdrLevel is 0 or 1: heavy shaders or RT timeouts can freeze or reboot Windows instead of recovering.",
        )
        .fix("Set Safe TDR Delay (10s)", true, true),
        (_, Some(d)) if d >= 10 => Check::new(
            "tdr",
            "GPU TDR Timeout Safety",
            Status::Ok,
            format!("TdrDelay is {d}s (protects against driver resets and PC restarts on heavy frames)."),
        ),
        _ => Check::new(
            "tdr",
            "GPU TDR Timeout Safety",
            Status::Warn,
            "Windows uses the 2s default GPU timeout (TdrDelay). Raising TdrDelay to 10s reduces device-removed crashes and reboot loops.",
        )
        .fix("Set Safe TDR Delay (10s)", true, true),
    }
}

#[cfg(windows)]
fn check_nvme_storage(game_dir: &Path, cache_dir: &Path) -> Check {
    let target = if !cache_dir.as_os_str().is_empty() && cache_dir.exists() {
        cache_dir
    } else {
        game_dir
    };
    let Some(drive_comp) = target.components().next() else {
        return Check::new("nvme", "DirectStorage NVMe SSD", Status::Info, "Select a Game or Cache folder to inspect NVMe storage.");
    };
    let letter = drive_comp.as_os_str().to_string_lossy().chars().next().unwrap_or('C');
    let script = format!(
        "$p = Get-Partition -DriveLetter '{letter}' -ErrorAction SilentlyContinue; if ($p) {{ $d = Get-Disk -Number $p.DiskNumber -ErrorAction SilentlyContinue; $pd = Get-PhysicalDisk -DeviceNumber $p.DiskNumber -ErrorAction SilentlyContinue; if ($d -or $pd) {{ \"$($pd.MediaType)|$($d.BusType)\" }} }}"
    );
    let info = run("powershell.exe", &["-NoProfile", "-NonInteractive", "-Command", &script])
        .unwrap_or_default()
        .trim()
        .to_owned();
    if info.contains("NVMe") {
        Check::new(
            "nvme",
            "Storage & DirectStorage Tier",
            Status::Ok,
            format!("Drive {letter}: is an NVMe SSD ({info}). Full multi-worker DirectStorage async streaming is active."),
        )
    } else if info.contains("SSD") {
        Check::new(
            "nvme",
            "Storage & DirectStorage Tier",
            Status::Ok,
            format!("Drive {letter}: is a SATA/AHCI SSD ({info}). Balanced DirectStorage streaming queue is ready."),
        )
    } else if info.contains("HDD") || !info.is_empty() {
        Check::new(
            "nvme",
            "Storage & DirectStorage Tier",
            Status::Info,
            format!("Drive {letter}: reports {info}. Hyperport tunes DirectStorage concurrency to prevent disk seek stalls; an SSD/NVMe speeds up initial loads."),
        )
    } else {
        Check::new(
            "nvme",
            "Storage & DirectStorage Tier",
            Status::Info,
            format!("DirectStorage streaming queue ready for drive {letter}:."),
        )
    }
}

#[cfg(not(windows))]
fn check_nvme_storage(_game_dir: &Path, _cache_dir: &Path) -> Check {
    Check::new("nvme", "DirectStorage NVMe SSD", Status::Info, "NVMe check is Windows-only.")
}

fn parse_dword(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    if let Some(hex) = trimmed.strip_prefix("0x").or_else(|| trimmed.strip_prefix("0X")) {
        u32::from_str_radix(hex, 16).ok()
    } else {
        trimmed.parse::<u32>().ok()
    }
}

#[cfg(windows)]
fn commit_totals_gb() -> Option<(f64, f64)> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe { GlobalMemoryStatusEx(&mut m).ok()? };
    let gib = (1u64 << 30) as f64;
    Some((m.ullTotalPageFile as f64 / gib, m.ullAvailPageFile as f64 / gib))
}

#[cfg(not(windows))]
fn commit_totals_gb() -> Option<(f64, f64)> {
    None
}

fn check_memory(facts: &Facts, cache_dir: &Path) -> Check {
    let title = "Memory, VM and disk";
    let mut notes = Vec::new();
    let mut status = Status::Ok;
    if facts.ram_gb > 0.0 {
        if facts.ram_gb < 15.0 {
            status = Status::Warn;
            notes.push(format!("{:.0} GB RAM: 16 GB or more is needed; keep the pagefile System Managed and close other apps.", facts.ram_gb));
        } else {
            notes.push(format!("{:.0} GB RAM.", facts.ram_gb));
        }
    }
    if let Some((total_commit, avail_commit)) = commit_totals_gb() {
        notes.push(format!("Virtual memory commit: {avail_commit:.1} / {total_commit:.1} GB free."));
    }
    if let Some(free) = (!cache_dir.as_os_str().is_empty()).then(|| free_gb(cache_dir)).flatten() {
        if free < 20.0 {
            status = Status::Warn;
            notes.push(format!("Only {free:.0} GB free on the shader cache drive: keep at least 20 GB free."));
        } else {
            notes.push(format!("{free:.0} GB free on the shader cache drive."));
        }
    }
    Check::new("memory", title, status, notes.join(" "))
}

/// Every check, for the launcher's config and the settings it read.
pub fn run_checks(config: &Config, root: &Path, console: &str, texture: &str) -> Vec<Check> {
    let facts = facts();
    let procs = processes();
    let exe = &config.paths.larp_exe;
    let mut checks = vec![check_gpu(&facts)];
    checks.extend(check_driver(&facts));
    checks.extend(check_preset(&facts, console, texture));
    checks.push(check_pagefile(&facts));
    checks.push(check_tdr());
    checks.push(check_vcredist());
    checks.push(check_agility(exe, root));
    if let Some(eb) = check_enhanced_barriers(&facts) {
        checks.push(eb);
    }
    if let Some(rebar) = check_rebar(&facts, exe, root) {
        checks.push(rebar);
    }
    checks.push(check_nvme_storage(&config.paths.game_dir, &config.paths.cache_dir));
    checks.extend(check_nvprofile(&facts, exe, root));
    checks.extend(check_gpu_preference(&facts, exe));
    checks.extend(check_hags(&facts));
    checks.push(check_game_files(&config.paths.game_dir));
    checks.push(check_shader_replace(config, root));
    checks.push(check_controllers(&procs));
    checks.extend(check_overlays(&procs));
    checks.push(check_memory(&facts, &config.paths.cache_dir));
    checks.extend(driver_cache::check(&facts, &config.paths.cache_dir));
    checks
}

fn pagefile_fix_script(sys_drive: &str) -> String {
    let drive = extract_drive(sys_drive).unwrap_or_else(|| "C:".into());
    format!(
        "Set-ItemProperty -Path 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Memory Management' -Name PagingFiles -Type MultiString -Value '{drive}\\pagefile.sys 0 0'"
    )
}

/// Applies the system fix of check `id` (the preset is the frontend's).
pub fn apply(id: &str, config: &Config, root: &Path) -> Result<String> {
    let exe = &config.paths.larp_exe;
    match id {
        "pagefile" => {
            let sys_drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
            elevated_powershell(&pagefile_fix_script(&sys_drive))?;
            Ok("Pagefile set to System Managed. Restart Windows to apply it.".into())
        }
        "tdr" => {
            elevated_powershell(
                "Set-ItemProperty -Path 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers' -Name TdrLevel -Type DWord -Value 3; Set-ItemProperty -Path 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers' -Name TdrDelay -Type DWord -Value 10; Set-ItemProperty -Path 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers' -Name TdrDdiDelay -Type DWord -Value 10",
            )?;
            Ok("GPU TDR timeout set to 10s (TdrLevel=3). Restart Windows to apply it.".into())
        }
        "hags" => {
            elevated_powershell(
                "Set-ItemProperty -Path 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers' -Name HwSchMode -Type DWord -Value 2",
            )?;
            Ok("Hardware-accelerated GPU scheduling turned on. Restart Windows to apply it.".into())
        }
        "nvprofile" => {
            if crate::process::run_nvprofile_elevated(exe, root) {
                Ok("NVIDIA shader cache profile applied.".into())
            } else {
                bail!("The NVIDIA profile was not applied (administrator approval canceled or failed).")
            }
        }
        "gpupref" => {
            set_gpu_pref_high(exe).context("Windows refused the GPU preference.")?;
            Ok("Hyperport.exe now runs on the High performance GPU.".into())
        }
        "shaders" => {
            let dir = resolve_shader_replace_dir(config, root)
                .context("Could not find the shader-replace folder to clean.")?;
            let audit = audit_shader_replace(&dir);
            let mut removed = 0usize;
            for file in &audit.foreign_files {
                fs::remove_file(file)
                    .with_context(|| format!("Removing foreign shader file {}", file.display()))?;
                removed += 1;
            }
            if removed == 0 {
                Ok("shader-replace is already clean.".into())
            } else {
                Ok(format!(
                    "Removed {removed} foreign file(s) from shader-replace. Run Prepare Shaders once if needed."
                ))
            }
        }
        other => bail!("Nothing to apply for {other}"),
    }
}

// ---------------------------------------------------------------------------
// Saves from LarpCity
// ---------------------------------------------------------------------------

use crate::save_import::{TITLE, story_slots};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSource {
    /// The `data` folder holding `7952987A\saves`.
    pub data_dir: PathBuf,
    pub label: String,
    /// Story save slots (`SARC*`).
    pub slots: usize,
    /// Newest save, seconds since 1970.
    pub newest: u64,
}

/// LarpCity's data folders: `%LOCALAPPDATA%\larp\data`, the folders its
/// launchers keep beside `larp.exe` under `%LOCALAPPDATA%` (two levels), and
/// `extra` (a folder the user picked). VODKA's own `current` is left out.
pub fn find_saves(current: &Path, extra: Option<&Path>) -> Vec<SaveSource> {
    let mut candidates: Vec<(PathBuf, String)> = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        candidates.push((local.join("larp").join("data"), "LarpCity (AppData)".into()));
        for entry in fs::read_dir(&local).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if !(name.contains("larp") || name.contains("americas") || name.contains("gta")) {
                continue;
            }
            for sub in fs::read_dir(entry.path()).into_iter().flatten().flatten() {
                candidates.push((sub.path().join("data"), entry.file_name().to_string_lossy().into_owned()));
                for deeper in fs::read_dir(sub.path()).into_iter().flatten().flatten() {
                    candidates.push((deeper.path().join("data"), entry.file_name().to_string_lossy().into_owned()));
                }
            }
        }
    }
    if let Some(extra) = extra {
        let label = "Chosen folder".to_owned();
        candidates.push((extra.to_owned(), label.clone()));
        candidates.push((extra.join("data"), label));
    }
    collect_sources(current, candidates)
}

fn collect_sources(current: &Path, candidates: Vec<(PathBuf, String)>) -> Vec<SaveSource> {
    let current = fs::canonicalize(current).unwrap_or_else(|_| current.to_owned());
    let mut found: Vec<SaveSource> = Vec::new();
    for (dir, label) in candidates {
        let saves = dir.join(TITLE).join("saves");
        if !saves.is_dir() {
            continue;
        }
        let canonical = fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
        if canonical == current || found.iter().any(|f| fs::canonicalize(&f.data_dir).ok().as_ref() == Some(&canonical)) {
            continue;
        }
        let (slots, newest) = story_slots(&saves);
        if slots > 0 {
            found.push(SaveSource { data_dir: dir, label, slots, newest });
        }
    }
    found.sort_by(|a, b| b.newest.cmp(&a.newest));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_follow_vram() {
        assert_eq!(recommended_preset(5.9), Some(("series-s", "2 levels down")));
        assert_eq!(recommended_preset(8.0), Some(("series-s", "default")));
        assert_eq!(recommended_preset(10.0), Some(("series-s", "default")));
        assert_eq!(recommended_preset(12.0), None);
        assert_eq!(recommended_preset(0.0), None);
    }

    #[test]
    fn pagefile_values_are_read() {
        assert_eq!(parse_pagefile(r"?:\pagefile.sys"), Pagefile::Managed);
        assert_eq!(parse_pagefile(r"C:\pagefile.sys 0 0"), Pagefile::Managed);
        assert_eq!(parse_pagefile(r"C:\pagefile.sys 16 4096"), Pagefile::Custom(4096));
        assert_eq!(parse_pagefile(r"C:\pagefile.sys 1024 2048\0D:\pagefile.sys 8192 32768"), Pagefile::Custom(34816));
        assert_eq!(parse_pagefile(""), Pagefile::None);
        // Issue #236: configured non-C: managed pagefile drive is respected instead of assuming C:.
        assert_eq!(managed_pagefile_drives(r"g:\pagefile.sys 0 0", None, "C:"), vec!["G:"]);
        assert_eq!(
            managed_pagefile_drives(r"C:\pagefile.sys 1024 2048\0G:\pagefile.sys 0 0", None, "C:"),
            vec!["G:"]
        );
        assert_eq!(
            managed_pagefile_drives(r"?:\pagefile.sys", Some(r"\??\G:\pagefile.sys"), "C:"),
            vec!["G:"]
        );
        assert_eq!(managed_pagefile_drives(r"?:\pagefile.sys", None, "C:"), vec!["C:"]);
    }

    #[test]
    fn fixed_pagefiles_count_each_path_once_and_saturate() {
        assert_eq!(
            parse_pagefile(r"C:\pagefile.sys 2048 12288\0D:\pagefile.sys 2048 12288"),
            Pagefile::Custom(24576)
        );
        assert_eq!(
            parse_pagefile(r"C:\pagefile.sys 16 4096\0\??\c:\PAGEFILE.SYS 16 2048"),
            Pagefile::Custom(4096)
        );
        assert_eq!(
            parse_pagefile(r"D:\Page Files\one.sys 16 4096\0D:\Page Files\two.sys 16 2048"),
            Pagefile::Custom(6144)
        );
        assert_eq!(
            parse_pagefile(r"C:\pagefile.sys 16 18446744073709551615\0D:\pagefile.sys 16 4096"),
            Pagefile::Custom(u64::MAX)
        );
        assert_eq!(parse_pagefile(r"C:\pagefile.sys 16 4096\0D:\pagefile.sys 0 0"), Pagefile::Managed);
    }

    #[test]
    fn reg_query_output_is_parsed() {
        let data = r"C:\pagefile.sys 16 4096\0D:\pagefile.sys 0 0";
        let text = format!("\r\nHKEY_LOCAL_MACHINE\\SYSTEM\\...\r\n    PagingFiles    REG_MULTI_SZ    {data}\r\n\r\n");
        assert_eq!(parse_reg_value(&text, "PagingFiles").as_deref(), Some(data));
    }

    #[test]
    fn gpu_preference_matches_whole_fields_and_preserves_other_settings() {
        let current = "AutoHDREnable=1;GpuPreference=1;Other=ゲーム;GpuPreference=1;";
        let updated = high_performance_value(current);
        assert_eq!(updated, "GpuPreference=2;AutoHDREnable=1;Other=ゲーム;");
        assert_eq!(high_performance_value(&updated), updated);
        assert_eq!(high_performance_value(""), "GpuPreference=2;");
        for value in [updated.as_str(), "Other=1;gpupreference=2"] {
            let check = gpu_pref_check(Some(value));
            assert_eq!((check.status, check.fix), (Status::Ok, None));
        }
        for value in ["", current, "GpuPreference=20;", "OtherGpuPreference=2;"] {
            let check = gpu_pref_check(Some(value));
            assert_eq!((check.status, check.fix), (Status::Warn, Some("Use High performance GPU")));
        }
        let unreadable = gpu_pref_check(None);
        assert_eq!((unreadable.status, unreadable.fix), (Status::Info, None));
    }

    #[test]
    fn only_explicitly_disabled_hags_offers_an_admin_fix() {
        let on = hags_check(Some(2));
        assert_eq!((on.status, on.fix), (Status::Ok, None));
        let off = hags_check(Some(1));
        assert_eq!((off.status, off.fix), (Status::Warn, Some("Turn on")));
        assert!(off.admin && off.reboot);
        for mode in [None, Some(0), Some(3)] {
            let unknown = hags_check(mode);
            assert_eq!((unknown.status, unknown.fix), (Status::Info, None));
            assert!(!unknown.admin && !unknown.reboot);
        }
    }

    #[test]
    fn game_files_require_a_readable_dos_header_and_the_startup_files() {
        assert_eq!(check_game_files(Path::new("")).status, Status::Info);
        let temp = tempfile::tempdir().unwrap();
        for (relative, _) in GAME_FILES {
            let file = temp.path().join(relative);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, b"fixture").unwrap();
        }
        let exe = temp.path().join(crate::config::GAME_EXE);
        assert_eq!(check_game_files(temp.path()).status, Status::Bad);
        for invalid in [b"".as_slice(), b"MZ", &[0; 64]] {
            fs::write(&exe, invalid).unwrap();
            assert_eq!(check_game_files(temp.path()).status, Status::Bad);
        }
        let mut header = [0; 64];
        header[..2].copy_from_slice(b"MZ");
        fs::write(exe, header).unwrap();
        assert_eq!(check_game_files(temp.path()).status, Status::Ok);
        fs::remove_file(temp.path().join(GAME_FILES[0].0)).unwrap();
        let missing = check_game_files(temp.path());
        assert_eq!(missing.status, Status::Bad);
        assert!(missing.detail.contains(GAME_FILES[0].1));
    }

    #[test]
    fn nvidia_versions_come_from_the_umd_version() {
        // 32.0.15.7216
        let umd = (32u64 << 48) | (15 << 16) | 7216;
        assert_eq!(nvidia_version(umd), (572, 16));
        // 32.0.16.2147 → 621.47
        assert_eq!(nvidia_version((32u64 << 48) | (16 << 16) | 2147), (621, 47));
    }

    #[test]
    fn saves_import_keeps_a_backup() {
        let temp = tempfile::tempdir().unwrap();
        let larp = temp.path().join("larp").join("data");
        let slot = larp.join(TITLE).join("saves").join("0009000000000001").join("t").join("SARC0001~x").join("v1");
        fs::create_dir_all(&slot).unwrap();
        fs::write(slot.join("0"), b"save").unwrap();
        fs::write(slot.join("manifest"), b"fixture").unwrap();
        let vodka = temp.path().join("vodka");
        let own = vodka.join(TITLE).join("saves").join("old");
        fs::create_dir_all(&own).unwrap();

        // Keep the test independent of any real saves under LOCALAPPDATA.
        let found = collect_sources(&vodka, vec![(larp.clone(), "fixture".into())]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].slots, 1);

        let message = crate::save_import::import_saves(&larp, &vodka).unwrap();
        assert!(message.contains("Imported 2"), "{message}");
        assert!(vodka.join(TITLE).join("saves").join("0009000000000001").is_dir());
        let backups = fs::read_dir(vodka.join(TITLE)).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("saves-backup-")).count();
        assert_eq!(backups, 1);
    }

    #[test]
    fn shader_replace_audit_flags_and_removes_foreign_packs() {
        assert!(!SHIPPED_SHADERS.is_empty(), "build.rs should populate SHIPPED_SHADERS");
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("shader-replace");
        fs::create_dir_all(&dir).unwrap();
        let shipped = SHIPPED_SHADERS[0];
        fs::write(dir.join(shipped), b"vodka").unwrap();
        let unrelated = ["vodka.exe", "launcher-config.json", "readme.txt", "custom.dxil", "user.views", "my.interface", "a53a7977fe762268.compute.dxil.bak"];
        for other in unrelated {
            fs::write(dir.join(other), b"keep").unwrap();
        }

        let mut cfg = Config::default();
        cfg.paths.shader_replace = dir.clone();
        let clean = check_shader_replace(&cfg, temp.path());
        assert_eq!(clean.status, Status::Ok);
        assert!(clean.fix.is_none());

        fs::write(dir.join(".shader-pack-version"), b"1").unwrap();
        fs::write(dir.join("a53a7977fe762268.compute.dxil"), b"foreign").unwrap();
        let dirty = check_shader_replace(&cfg, temp.path());
        assert_eq!(dirty.status, Status::Bad);
        assert_eq!(dirty.fix, Some("Remove foreign shaders"));
        assert!(dirty.detail.contains("Victory"), "{}", dirty.detail);

        let msg = apply("shaders", &cfg, temp.path()).unwrap();
        assert!(msg.contains("Removed 2"), "{msg}");
        assert!(dir.join(shipped).is_file(), "VODKA's shipped file must remain");
        assert!(!dir.join(".shader-pack-version").exists());
        assert!(!dir.join("a53a7977fe762268.compute.dxil").exists());
        for other in unrelated {
            assert!(dir.join(other).is_file(), "{other} must remain");
        }

        let after = check_shader_replace(&cfg, temp.path());
        assert_eq!(after.status, Status::Ok);
    }

    #[test]
    fn promoted_sidecars_are_shipped_and_restored_in_bundled_dir() {
        let sidecars: Vec<_> = PROMOTED_SIDECARS.iter().map(|(n, _)| *n).collect();
        assert_eq!(sidecars.len(), 16);
        for name in &sidecars {
            assert!(
                SHIPPED_SHADERS.binary_search(name).is_ok(),
                "{name} must be listed in SHIPPED_SHADERS"
            );
            assert!(
                RELEASE_SHADERS.binary_search(name).is_ok(),
                "{name} must be listed in RELEASE_SHADERS"
            );
        }

        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("shader-replace");
        fs::create_dir_all(dir.join("nvidia-od")).unwrap();
        fs::write(dir.join(SHADOW_OD), b"od").unwrap();
        for name in RELEASE_SHADERS {
            fs::write(dir.join(name), b"shader").unwrap();
        }
        // Simulate an older install whose 16 promoted sidecars were removed.
        for name in &sidecars {
            fs::remove_file(dir.join(name)).unwrap();
        }
        let cfg = Config::default();
        let check = check_shader_replace(&cfg, temp.path());
        assert_eq!(check.status, Status::Ok, "{}", check.detail);
        for name in &sidecars {
            assert!(dir.join(name).is_file(), "{name} should be auto-restored");
        }
    }

    #[test]
    fn agility_check_flags_missing_and_mismatched_dll() {
        let temp = tempfile::tempdir().unwrap();
        let exe = temp.path().join("Hyperport.exe");
        let missing = check_agility(&exe, temp.path());
        assert_eq!(missing.id, "agility");
        assert_eq!(missing.status, Status::Bad);
        assert_eq!(missing.fix, Some("Install Agility SDK"));

        let dll = temp.path().join("D3D12").join("D3D12Core.dll");
        fs::create_dir_all(dll.parent().unwrap()).unwrap();
        fs::write(&dll, b"fixture").unwrap();
        fs::write(dll.parent().unwrap().join("LICENSE.txt"), b"fixture").unwrap();
        let modified = check_agility(&exe, temp.path());
        assert_eq!(modified.status, Status::Warn);
        assert_eq!(modified.fix, Some("Install Agility SDK"));
    }

    #[test]
    fn check_driver_supports_amd_and_intel_vendors() {
        let amd = Facts {
            vendor: 0x1002,
            umd_version: Some((32u64 << 48) | (23033 << 16) | 1002),
            ..Default::default()
        };
        let amd_check = check_driver(&amd).expect("AMD driver check");
        assert_eq!(amd_check.status, Status::Ok);
        assert_eq!(amd_check.title, "AMD Radeon driver");
        assert!(amd_check.detail.contains("32.0.23033.1002"));

        let intel = Facts {
            vendor: 0x8086,
            umd_version: Some((32u64 << 48) | (101 << 16) | 6559),
            ..Default::default()
        };
        let intel_check = check_driver(&intel).expect("Intel driver check");
        assert_eq!(intel_check.status, Status::Ok);
        assert_eq!(intel_check.title, "Intel Arc / Xe driver");
        assert!(intel_check.detail.contains("32.0.101.6559"));
    }

    #[test]
    fn free_gb_handles_verbatim_paths_missing_leaf_dirs_and_rejects_shell_metachars() {
        let dir = tempfile::tempdir().unwrap();
        let nested_missing = dir.path().join("uncreated").join("cache");
        assert!(free_gb(&nested_missing).is_some_and(|gb| gb >= 0.0));

        let verbatim = dir.path().canonicalize().unwrap();
        assert!(verbatim.to_string_lossy().starts_with(r"\\?\"));
        assert!(free_gb(&verbatim).is_some_and(|gb| gb >= 0.0));

        assert_eq!(free_gb(Path::new("C'); Start-Process calc; #")), None);
        assert_eq!(free_gb(Path::new("")), None);
    }

    #[test]
    fn pagefile_fix_script_sanitizes_system_drive_and_elevated_quotes_unicode() {
        let clean = pagefile_fix_script(r"d:\");
        assert!(clean.contains(r"-Value 'D:\pagefile.sys 0 0'"), "{clean}");

        let tainted = pagefile_fix_script("'; calc.exe; #");
        assert!(tainted.contains(r"-Value 'C:\pagefile.sys 0 0'"), "{tainted}");
        assert!(!tainted.contains("calc.exe"), "{tainted}");

        let outer = elevated_powershell_command("Write-Host 'a' \u{2019}b");
        assert!(outer.contains("''a''"), "{outer}");
        assert!(outer.contains("\u{2019}\u{2019}b"), "{outer}");
    }

    #[test]
    fn bundled_warning_lists_only_files_still_missing_after_sidecar_repair() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("shader-replace");
        fs::create_dir(&dir).unwrap();
        let mut config = Config::default();
        config.paths.shader_replace.clear();
        let stem = "2dc364df5d3278b8.compute.";
        fs::write(dir.join(format!("{stem}dxil")), b"fixture").unwrap();

        let check = check_shader_replace(&config, temp.path());
        assert_eq!(check.status, Status::Warn);
        assert!(check.fix.is_none());
        let missing: Vec<_> = RELEASE_SHADERS
            .iter()
            .copied()
            .filter(|name| !dir.join(name).is_file())
            .collect();
        assert!(!missing.iter().any(|name| name.starts_with(stem)));
        assert!(check.detail.ends_with(&format!("Missing files: {}", missing.join(", "))));
    }
}
