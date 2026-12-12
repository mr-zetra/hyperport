// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted for HYPERPORT (Powered by Zetra) from MiniXS (`apps/larp/src/ziplogs.rs`).

//! `Hyperport.exe zip-logs`: bundles logs, settings, and sanitized hardware info
//! into `%APPDATA%\Zetra\Launcher\reports\hyperport-logs-*.zip`, stripping the Windows username.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};

pub fn sanitize_text(input: &str) -> String {
    let mut out = input.to_owned();
    if let Ok(user) = std::env::var("USERNAME")
        && user.len() >= 2
    {
        out = out.replace(&format!("C:\\Users\\{user}"), "C:\\Users\\<user>");
        out = out.replace(&format!("c:\\users\\{user}"), "c:\\users\\<user>");
        out = out.replace(&format!("C:/Users/{user}"), "C:/Users/<user>");
        out = out.replace(&format!("\\Users\\{user}\\"), "\\Users\\<user>\\");
    }
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn next_zip_path(out_dir: &Path, stamp: u64) -> PathBuf {
    let first = out_dir.join(format!("hyperport-logs-{stamp}.zip"));
    if !first.exists() {
        return first;
    }
    for suffix in 1u64.. {
        let candidate = out_dir.join(format!("hyperport-logs-{stamp}-{suffix}.zip"));
        if !candidate.exists() {
            return candidate;
        }
    }
    unreachable!("finite directory cannot contain every u64 suffix")
}

fn write_zip(dest: &Path, entries: &[(String, Vec<u8>)]) -> Result<()> {
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest)
        .with_context(|| format!("creating {}", dest.display()))?;
    let mut central = Vec::new();
    let mut offset = 0u32;

    for (name, data) in entries {
        let name_bytes = name.as_bytes();
        let crc = crc32(data);
        let size = data.len() as u32;

        let mut local = Vec::with_capacity(30 + name_bytes.len());
        local.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        local.extend_from_slice(&20u16.to_le_bytes());
        local.extend_from_slice(&0u16.to_le_bytes());
        local.extend_from_slice(&0u16.to_le_bytes());
        local.extend_from_slice(&0u16.to_le_bytes());
        local.extend_from_slice(&0u16.to_le_bytes());
        local.extend_from_slice(&crc.to_le_bytes());
        local.extend_from_slice(&size.to_le_bytes());
        local.extend_from_slice(&size.to_le_bytes());
        local.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        local.extend_from_slice(&0u16.to_le_bytes());
        local.extend_from_slice(name_bytes);

        f.write_all(&local)?;
        f.write_all(data)?;

        central.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);

        offset = offset.wrapping_add((local.len() + data.len()) as u32);
    }

    let cd_offset = offset;
    let cd_size = central.len() as u32;
    f.write_all(&central)?;

    let count = entries.len() as u16;
    f.write_all(&0x0605_4B50u32.to_le_bytes())?;
    f.write_all(&0u16.to_le_bytes())?;
    f.write_all(&0u16.to_le_bytes())?;
    f.write_all(&count.to_le_bytes())?;
    f.write_all(&count.to_le_bytes())?;
    f.write_all(&cd_size.to_le_bytes())?;
    f.write_all(&cd_offset.to_le_bytes())?;
    f.write_all(&0u16.to_le_bytes())?;
    Ok(())
}

fn write_zip_unique(out_dir: &Path, stamp: u64, entries: &[(String, Vec<u8>)]) -> Result<PathBuf> {
    write_zip_unique_with(out_dir, stamp, entries, write_zip)
}

fn write_zip_unique_with(
    out_dir: &Path,
    stamp: u64,
    entries: &[(String, Vec<u8>)],
    mut write: impl FnMut(&Path, &[(String, Vec<u8>)]) -> Result<()>,
) -> Result<PathBuf> {
    loop {
        let dest = next_zip_path(out_dir, stamp);
        match write(&dest, entries) {
            Ok(()) => return Ok(dest),
            Err(error)
                if error.chain().any(|cause| {
                    cause
                        .downcast_ref::<io::Error>()
                        .is_some_and(|io_error| io_error.kind() == io::ErrorKind::AlreadyExists)
                }) => {}
            Err(error) => return Err(error),
        }
    }
}

pub fn run(out_override: Option<&Path>) -> Result<PathBuf> {
    let cfg = larp_core::Config::load()?;
    let exe = std::env::current_exe().context("locating Hyperport.exe")?;
    let bin_dir = exe.parent().unwrap_or_else(|| Path::new("."));

    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let hw = sanitize_text(&crate::hardware::format_text_report(
        &crate::hardware::collect_system_report(),
    ));
    entries.push(("hardware-report.txt".to_owned(), hw.into_bytes()));

    let mut version_info = format!(
        "client_version={}\nbuild_id={}\n",
        env!("CARGO_PKG_VERSION"),
        env!("HYPERPORT_BUILD_ID"),
    );
    if let Some((total_ram, avail_ram, _, avail_commit, total_commit)) =
        larp_gpu::system_virtual_memory()
    {
        use std::fmt::Write;
        let _ = writeln!(
            version_info,
            "ram_total_mb={}\nram_avail_mb={}\ncommit_total_mb={}\ncommit_avail_mb={}",
            total_ram >> 20,
            avail_ram >> 20,
            total_commit >> 20,
            avail_commit >> 20,
        );
    }
    entries.push(("runtime-version.txt".to_owned(), sanitize_text(&version_info).into_bytes()));

    let mut add_file = |zip_name: String, path: &Path| {
        if let Ok(text) = fs::read_to_string(path) {
            let clean = sanitize_text(&text);
            entries.push((zip_name, clean.into_bytes()));
        }
    };

    for sub in ["launcher", "runtime", "shader", "gpu", "crash", ""] {
        let dir = if sub.is_empty() {
            cfg.logs_dir.clone()
        } else {
            cfg.logs_dir.join(sub)
        };
        if let Ok(rd) = fs::read_dir(&dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("log"))
                    && let Some(name) = p.file_name().map(|n| n.to_string_lossy().into_owned())
                {
                    let prefix = if sub.is_empty() { "logs".to_owned() } else { format!("logs/{sub}") };
                    add_file(format!("{prefix}/{name}"), &p);
                }
            }
        }
    }

    for dir in [bin_dir.join("logs")] {
        if let Ok(rd) = fs::read_dir(&dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("log"))
                    && let Some(name) = p.file_name().map(|n| n.to_string_lossy().into_owned())
                {
                    add_file(format!("logs/bin/{name}"), &p);
                }
            }
        }
    }

    for fname in ["launcher.json", "runtime.json", "graphics.json", "hardware.json", "bindings.ini", "settings.ini"] {
        let p = cfg.config_dir.join(fname);
        if p.is_file() {
            add_file(format!("config/{fname}"), &p);
        }
    }

    if let Ok(rd) = fs::read_dir(&cfg.data_dir) {
        for ent in rd.flatten() {
            let sub = ent.path();
            if sub.is_dir() {
                let title_id = sub.file_name().unwrap_or_default().to_string_lossy();
                for fname in ["crashes.log", "settings.ini"] {
                    let p = sub.join(fname);
                    if p.is_file() {
                        add_file(format!("data/{title_id}/{fname}"), &p);
                    }
                }
            }
        }
    }

    let out_dir = match out_override {
        Some(dir) => dir.to_path_buf(),
        None => cfg.reports_dir.clone(),
    };
    larp_core::ensure_outside_repo(&out_dir)?;
    larp_core::ensure_outside_game_dir(&out_dir, cfg.game_dir.as_deref())?;
    fs::create_dir_all(&out_dir)?;

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let zip_path = write_zip_unique(&out_dir, stamp, &entries)?;
    for (name, _) in &entries {
        println!("in the zip: {name}");
    }
    let kb = fs::metadata(&zip_path).map_or(0, |m| m.len()).div_ceil(1024);
    println!("Logs zipped ({kb} KB, usernames sanitized): {}", zip_path.display());
    Ok(zip_path)
}

#[cfg(test)]
mod zip_path_tests {
    use super::{next_zip_path, sanitize_text, write_zip, write_zip_unique, write_zip_unique_with};

    #[test]
    fn zip_path_uses_a_suffix_instead_of_replacing_an_existing_archive() {
        let dir = std::env::temp_dir().join(format!("hyperport-zip-path-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let first = next_zip_path(&dir, 42);
        assert_eq!(first.file_name().unwrap(), "hyperport-logs-42.zip");
        std::fs::write(&first, b"keep this archive").unwrap();

        let second = next_zip_path(&dir, 42);
        assert_eq!(second.file_name().unwrap(), "hyperport-logs-42-1.zip");
        std::fs::write(&second, b"keep this archive too").unwrap();

        let third = next_zip_path(&dir, 42);
        assert_eq!(third.file_name().unwrap(), "hyperport-logs-42-2.zip");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn unique_writer_retries_on_race_and_never_truncates() {
        let dir = std::env::temp_dir().join(format!("hyperport-zip-race-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut attempts = 0;
        let path = write_zip_unique_with(&dir, 42, &[], |dest, entries| {
            attempts += 1;
            if attempts == 1 {
                std::fs::write(dest, b"claimed").unwrap();
                return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists).into());
            }
            write_zip(dest, entries)
        })
        .unwrap();

        assert_eq!(attempts, 2);
        assert_eq!(path.file_name().unwrap(), "hyperport-logs-42-1.zip");
        assert!(write_zip(&path, &[]).is_err());
        let _ = write_zip_unique(&dir, 99, &[]).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sanitizer_strips_active_username() {
        if let Ok(user) = std::env::var("USERNAME")
            && user.len() >= 2
        {
            let sample = format!("path=C:\\Users\\{user}\\AppData\\Roaming\\Zetra");
            assert_eq!(sanitize_text(&sample), "path=C:\\Users\\<user>\\AppData\\Roaming\\Zetra");
        }
    }
}
