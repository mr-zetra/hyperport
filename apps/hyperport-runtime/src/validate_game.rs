// SPDX-License-Identifier: GPL-3.0-or-later
// HYPERPORT (Powered by Zetra) read-only console game directory validator.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use walkdir::WalkDir;

#[derive(Debug, Clone)]
pub struct GameValidation {
    pub game_dir: PathBuf,
    pub exe_path: PathBuf,
    pub exe_size: u64,
    pub exe_blake3: String,
    pub pe_machine: u16,
    pub pe_sections: u16,
    pub pe_entry_rva: u32,
    pub build_label: Option<String>,
    pub title_id: u32,
    pub has_microsoft_game_config: bool,
    pub has_ttdb_graphics: bool,
    pub rpf_count: usize,
    pub missing_items: Vec<String>,
}

/// Validates a user-selected console game directory strictly read-only. Never opens any file for write.
pub fn validate_read_only(target: &Path) -> Result<GameValidation> {
    anyhow::ensure!(
        target.is_dir(),
        "select the console game directory containing game_scarlett_master.exe (got: {})",
        target.display()
    );
    let game_dir = target.to_path_buf();
    let exe_path = game_dir.join("game_scarlett_master.exe");

    anyhow::ensure!(
        exe_path.is_file(),
        "game_scarlett_master.exe not found inside game directory {}",
        game_dir.display()
    );

    let mut missing_items = Vec::new();
    let meta = fs::metadata(&exe_path).with_context(|| format!("stat {}", exe_path.display()))?;
    let exe_size = meta.len();

    let mut hasher = blake3::Hasher::new();
    let mut file = File::open(&exe_path).with_context(|| format!("opening {}", exe_path.display()))?;
    let mut header_probe = Vec::with_capacity(64 * 1024);
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if header_probe.is_empty() {
            header_probe.extend_from_slice(&buf[..n]);
        }
        hasher.update(&buf[..n]);
    }
    let exe_blake3 = hasher.finalize().to_hex().to_string();

    let all_bytes = fs::read(&exe_path)?;
    let pe_info = larp_pe::ImageInfo::parse(&all_bytes)
        .with_context(|| format!("parsing PE32+ headers of {}", exe_path.display()))?;
    let build_label = larp_game::identify(&exe_blake3).map(|b| b.label.to_owned());

    let cfg_path = game_dir.join("MicrosoftGame.config");
    let has_microsoft_game_config = cfg_path.is_file();
    let title_id = if has_microsoft_game_config {
        let xml = fs::read_to_string(&cfg_path).unwrap_or_default();
        larp_hle::runtime::Title::from_manifest(&xml).id
    } else {
        missing_items.push("MicrosoftGame.config".to_owned());
        0
    };

    let ttdb_path = game_dir
        .join("data")
        .join("ttdb")
        .join("graphics")
        .join("ttdb_graphics.ttpf");
    let has_ttdb_graphics = ttdb_path.is_file();
    if !has_ttdb_graphics {
        missing_items.push("data\\ttdb\\graphics\\ttdb_graphics.ttpf".to_owned());
    }

    let rpf_count = WalkDir::new(&game_dir)
        .max_depth(3)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| {
            e.file_type().is_file()
                && e.path()
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("rpf"))
        })
        .count();
    if rpf_count == 0 {
        missing_items.push("*.rpf game archives".to_owned());
    }

    anyhow::ensure!(
        has_microsoft_game_config || has_ttdb_graphics || rpf_count > 0,
        "game_scarlett_master.exe at {} is not inside a console game directory (missing MicrosoftGame.config, ttdb_graphics.ttpf, and *.rpf archives)",
        game_dir.display()
    );

    Ok(GameValidation {
        game_dir,
        exe_path,
        exe_size,
        exe_blake3,
        pe_machine: pe_info.machine,
        pe_sections: pe_info.sections.len() as u16,
        pe_entry_rva: pe_info.entry_rva,
        build_label,
        title_id,
        has_microsoft_game_config,
        has_ttdb_graphics,
        rpf_count,
        missing_items,
    })
}

pub fn print_validation(v: &GameValidation) {
    println!("HYPERPORT | Read-only game validation");
    println!("Game directory  : {}", v.game_dir.display());
    println!("Executable      : {} ({} bytes)", v.exe_path.display(), v.exe_size);
    println!("Executable BLAKE3: {}", v.exe_blake3);
    println!(
        "PE32+ header    : Machine={:#06x} Sections={} EntryRVA={:#010x}",
        v.pe_machine, v.pe_sections, v.pe_entry_rva
    );
    println!(
        "Build identity  : {}",
        v.build_label.as_deref().unwrap_or("unlisted/custom build")
    );
    println!("Title ID        : {:08X}", v.title_id);
    println!("MicrosoftGame   : {}", v.has_microsoft_game_config);
    println!("ttdb_graphics   : {}", v.has_ttdb_graphics);
    println!("RPF archives    : {}", v.rpf_count);
    if v.missing_items.is_empty() {
        println!("Status          : READY (read-only verified, zero files modified)");
    } else {
        println!("Missing items   : {}", v.missing_items.join(", "));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestDir(PathBuf);

    impl TestDir {
        fn new(label: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "hyperport_validate_test_{label}_{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn minimal_pe64() -> Vec<u8> {
        let mut buf = vec![0u8; 0x200];
        buf[0..2].copy_from_slice(b"MZ");
        buf[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        buf[0x80..0x84].copy_from_slice(b"PE\0\0");
        // COFF header: AMD64 (0x8664), 0 sections, SizeOfOptionalHeader = 0x70
        buf[0x84..0x86].copy_from_slice(&0x8664u16.to_le_bytes());
        buf[0x86..0x88].copy_from_slice(&0u16.to_le_bytes());
        buf[0x94..0x96].copy_from_slice(&0x70u16.to_le_bytes());
        // Optional header magic: PE32+ (0x20b)
        buf[0x98..0x9a].copy_from_slice(&0x020bu16.to_le_bytes());
        buf
    }

    #[test]
    fn rejects_standalone_executable_file_or_bare_exe_folder() {
        let temp = TestDir::new("reject");
        let exe = temp.path().join("game_scarlett_master.exe");
        fs::write(&exe, minimal_pe64()).unwrap();

        let err_file = validate_read_only(&exe).unwrap_err();
        assert!(format!("{err_file:#}").contains("game directory"));

        let err_dir = validate_read_only(temp.path()).unwrap_err();
        assert!(format!("{err_dir:#}").contains("not inside a console game directory"));
    }

    #[test]
    fn accepts_complete_game_directory_read_only() {
        let temp = TestDir::new("accept");
        let game = temp.path().join("game");
        fs::create_dir_all(game.join("data").join("ttdb").join("graphics")).unwrap();
        fs::write(game.join("game_scarlett_master.exe"), minimal_pe64()).unwrap();
        fs::write(
            game.join("MicrosoftGame.config"),
            "<Game><TitleId>01020304</TitleId></Game>",
        )
        .unwrap();
        fs::write(
            game.join("data")
                .join("ttdb")
                .join("graphics")
                .join("ttdb_graphics.ttpf"),
            b"ttpf",
        )
        .unwrap();
        fs::write(game.join("appdata0.rpf"), b"rpf").unwrap();

        let v = validate_read_only(&game).unwrap();
        assert_eq!(v.title_id, 0x01020304);
        assert!(v.missing_items.is_empty());
    }
}
