// SPDX-License-Identifier: GPL-3.0-or-later
// HYPERPORT (Powered by Zetra) safe importer for user-supplied VODKA cache/pipeline/saves/shaders.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use walkdir::WalkDir;

#[derive(Debug, Default)]
pub struct ImportSummary {
    pub copied_files: usize,
    pub skipped_existing: usize,
    pub total_bytes: u64,
}

fn copy_tree_atomic(src: &Path, dst: &Path, overwrite: bool, summary: &mut ImportSummary) -> Result<()> {
    if !src.is_dir() {
        return Ok(());
    }
    for entry in WalkDir::new(src).into_iter().filter_map(Result::ok) {
        let path = entry.path();
        let rel = path.strip_prefix(src)?;
        let target = dst.join(rel);
        if entry.file_type().is_dir() {
            fs::create_dir_all(&target)?;
            continue;
        }
        if !entry.file_type().is_file() {
            continue;
        }
        if target.exists() && !overwrite {
            summary.skipped_existing += 1;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let part = target.with_extension("import.tmp");
        let bytes = fs::copy(path, &part)
            .with_context(|| format!("copying {} -> {}", path.display(), target.display()))?;
        fs::rename(&part, &target)?;
        summary.copied_files += 1;
        summary.total_bytes += bytes;
    }
    Ok(())
}

/// Imports user-copied VODKA cache, pipelines, saves (`data`), and replacement shaders
/// from `source_root` into `%APPDATA%\Zetra\Launcher\` without modifying `source_root`.
pub fn import_vodka_data(source_root: &Path, overwrite: bool) -> Result<ImportSummary> {
    anyhow::ensure!(
        source_root.is_dir(),
        "source folder does not exist: {}",
        source_root.display()
    );
    let cfg = larp_core::Config::load()?;
    cfg.ensure_zetra_layout()?;

    let mut summary = ImportSummary::default();

    let mappings: Vec<(PathBuf, PathBuf)> = vec![
        (source_root.join("cache").join("shaders"), cfg.cache_dir.join("shaders")),
        (source_root.join("cache").join("pipelines"), cfg.cache_dir.join("pipelines")),
        (source_root.join("cache").join("dstorage"), cfg.cache_dir.join("dstorage")),
        (source_root.join("cache").join("images"), cfg.cache_dir.join("images")),
        (source_root.join("shaders"), cfg.cache_dir.join("shaders")),
        (source_root.join("shader-replace"), cfg.cache_dir.join("shaders").join("replacement")),
        (source_root.join("pipelines"), cfg.cache_dir.join("pipelines")),
        (source_root.join("data"), cfg.data_dir.clone()),
        (source_root.join("mods"), cfg.mods_dir.clone()),
        (source_root.join("saves"), cfg.data_dir.join("7952987A").join("storage")),
    ];

    for (src, dst) in mappings {
        if src.is_dir() {
            copy_tree_atomic(&src, &dst, overwrite, &mut summary)?;
        }
    }

    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_vodka_tree_without_touching_source() {
        let base = std::env::temp_dir().join(format!("hyperport-vodka-import-{}", std::process::id()));
        let src = base.join("vodka-src");
        let dst = base.join("zetra-dst");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(src.join("shaders")).unwrap();
        fs::create_dir_all(src.join("pipelines")).unwrap();
        fs::create_dir_all(src.join("data").join("7952987A")).unwrap();
        fs::write(src.join("shaders").join("s1.bin"), b"dxil").unwrap();
        fs::write(src.join("pipelines").join("p1.pso"), b"pso").unwrap();
        fs::write(src.join("data").join("7952987A").join("save.dat"), b"save").unwrap();

        let mut summary = ImportSummary::default();
        copy_tree_atomic(&src.join("shaders"), &dst.join("cache/shaders"), false, &mut summary).unwrap();
        copy_tree_atomic(&src.join("pipelines"), &dst.join("cache/pipelines"), false, &mut summary).unwrap();
        copy_tree_atomic(&src.join("data"), &dst.join("data"), false, &mut summary).unwrap();

        assert_eq!(summary.copied_files, 3);
        assert_eq!(fs::read(dst.join("cache/shaders/s1.bin")).unwrap(), b"dxil");
        assert_eq!(fs::read(src.join("shaders/s1.bin")).unwrap(), b"dxil");
        fs::remove_dir_all(&base).unwrap();
    }
}
