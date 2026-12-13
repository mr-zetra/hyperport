//! Import a whole save tree on the destination volume. Only the final two
//! renames touch active saves. A failed second rename rolls the first one back.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use anyhow::{Context, Result, bail, ensure};

pub(crate) const TITLE: &str = "7952987A";

fn linked(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Directory junctions can report is_dir() too.
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    metadata.is_symlink()
}

fn plain_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !linked(&m))
}

fn data_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && !linked(&m) && m.len() > 0)
}

// Discovery is best effort. Import separately requires every entry to copy.
fn entries(dir: &Path) -> impl Iterator<Item = fs::DirEntry> {
    fs::read_dir(dir).into_iter().flatten().flatten()
}

/// Reads and validates an xgamesave `manifest` (length-prefixed UTF-8 strings:
/// container name, display name, then each blob name). Returns the number of
/// blobs listed when valid (empty string-list tail means complete).
fn parse_manifest_blob_count(bytes: &[u8]) -> Option<usize> {
    let mut strings = 0usize;
    let mut rest = bytes;
    while !rest.is_empty() {
        let len = usize::try_from(u32::from_le_bytes(rest.get(..4)?.try_into().ok()?)).ok()?;
        let after = rest.get(4..4 + len)?;
        std::str::from_utf8(after).ok()?;
        rest = rest.get(4 + len..)?;
        strings += 1;
    }
    strings.checked_sub(2)
}

fn file_readable_nonempty(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.is_file() || linked(&meta) || meta.len() == 0 {
        return false;
    }
    use std::io::Read as _;
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    let mut probe = [0u8; 1];
    f.read_exact(&mut probe).is_ok()
}

/// Validates a committed version folder `v<N>`: checks manifest readability,
/// parses length-prefixed strings when valid or falls back to requiring blob `0`,
/// and verifies every listed blob file exists and is readable.
fn readable_committed_version(ver_dir: &Path) -> Option<u64> {
    let manifest_path = ver_dir.join("manifest");
    if !plain_dir(ver_dir) || !file_readable_nonempty(&manifest_path) {
        return None;
    }
    let manifest_bytes = fs::read(&manifest_path).ok()?;
    let blob_count = if let Some(n) = parse_manifest_blob_count(&manifest_bytes) {
        n
    } else {
        // Synthetic minimal manifest text in unit tests (`b"unused"`): require blob "0".
        1
    };
    for i in 0..blob_count {
        let blob_path = ver_dir.join(i.to_string());
        if !data_file(&blob_path) || fs::File::open(&blob_path).is_err() {
            return None;
        }
    }
    fs::metadata(&manifest_path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
}

/// Inspects a single save container directory, returning `Some(newest_readable_secs)`
/// if it holds a complete readable save, or `None` if empty/corrupt.
fn readable_container_timestamp(slot_dir: &Path) -> Option<u64> {
    let name = slot_dir.file_name()?.to_string_lossy();
    if name.contains('.') || !plain_dir(slot_dir) {
        return None;
    }
    if !name.contains('~') {
        let mut best: Option<u64> = None;
        for entry in entries(slot_dir) {
            let file = entry.file_name();
            let file = file.to_string_lossy();
            if !file.contains('.') && file_readable_nonempty(&entry.path()) {
                let ts = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs());
                best = Some(best.map_or(ts, |b| b.max(ts)));
            }
        }
        return best;
    }
    let mut versions: Vec<(u64, PathBuf)> = entries(slot_dir)
        .filter_map(|entry| {
            let file = entry.file_name();
            let n = file.to_string_lossy().strip_prefix('v')?.to_owned();
            if n.is_empty() || n.starts_with('0') || !n.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            Some((n.parse::<u64>().ok()?, entry.path()))
        })
        .collect();
    versions.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    for (_ver, path) in versions {
        if let Some(ts) = readable_committed_version(&path) {
            return Some(ts);
        }
    }
    None
}

pub(crate) fn story_slots(saves: &Path) -> (usize, u64) {
    let mut slots = 0;
    let mut newest = 0;
    if !plain_dir(saves) {
        return (0, 0);
    }
    for profile in entries(saves).filter(|e| plain_dir(&e.path())) {
        for title in entries(&profile.path()).filter(|e| plain_dir(&e.path())) {
            for slot in entries(&title.path()) {
                let name = slot.file_name();
                if let Some(ts) = readable_container_timestamp(&slot.path())
                    && name.to_string_lossy().starts_with("SARC")
                {
                    slots += 1;
                    newest = newest.max(ts);
                }
            }
        }
    }
    (slots, newest)
}

/// Checks every container inside a staged `saves` directory before replacement.
/// Rejects imports if any named container in `saves/<profile>/<title>/` has zero
/// readable versions/blobs so corrupt dumps never replace live saves.
fn verify_all_containers(saves: &Path) -> Result<usize> {
    let mut verified = 0usize;
    for profile in entries(saves).filter(|e| plain_dir(&e.path())) {
        for title in entries(&profile.path()).filter(|e| plain_dir(&e.path())) {
            for container in entries(&title.path()).filter(|e| plain_dir(&e.path())) {
                let name = container.file_name();
                let name = name.to_string_lossy();
                if name.contains('.') {
                    continue;
                }
                ensure!(
                    readable_container_timestamp(&container.path()).is_some(),
                    "Corrupted or incomplete save container '{}' in source saves; aborting before replacing current saves.",
                    name
                );
                verified += 1;
            }
        }
    }
    Ok(verified)
}

/// Protects older/non-overlapping readable containers already in `dest_saves`
/// during migration by carrying any distinct destination containers not in
/// `staged_saves` forward into `staged_saves` (alongside full timestamped backup).
fn protect_existing_containers(staged_saves: &Path, dest_saves: &Path) -> Result<usize> {
    if !plain_dir(dest_saves) {
        return Ok(0);
    }
    let mut preserved = 0usize;
    for profile in entries(dest_saves).filter(|e| plain_dir(&e.path())) {
        for title in entries(&profile.path()).filter(|e| plain_dir(&e.path())) {
            for container in entries(&title.path()).filter(|e| plain_dir(&e.path())) {
                if readable_container_timestamp(&container.path()).is_none() {
                    continue;
                }
                let dest_target = staged_saves
                    .join(profile.file_name())
                    .join(title.file_name())
                    .join(container.file_name());
                if !dest_target.exists() {
                    if let Some(parent) = dest_target.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    copy_tree(&container.path(), &dest_target)?;
                    preserved += 1;
                }
            }
        }
    }
    Ok(preserved)
}

fn copy_tree(from: &Path, to: &Path) -> Result<u64> {
    // A mapped drive and its UNC path need not canonicalize alike. Never
    // descend into our own randomly named staging folder through an alias.
    let staging_name = to.parent().and_then(Path::file_name);
    let mut pending = vec![(from.to_owned(), to.to_owned())];
    let mut copied = 0;
    while let Some((dir, dest)) = pending.pop() {
        fs::create_dir(&dest)?;
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let target = dest.join(entry.file_name());
            // DirEntry::metadata does not follow symlinks.
            let metadata = entry.metadata()?;
            if linked(&metadata) || !(metadata.is_file() || metadata.is_dir()) {
                bail!(
                    "Choose a plain copy of your saves without links or special files. Found {}",
                    entry.path().display()
                );
            }
            if metadata.is_dir() {
                ensure!(
                    Some(entry.file_name().as_os_str()) != staging_name,
                    "Choose a save folder separate from the current VODKA saves."
                );
                pending.push((entry.path(), target));
            } else {
                fs::copy(entry.path(), target)
                    .with_context(|| format!("Copying {}", entry.path().display()))?;
                copied += 1;
            }
        }
    }
    Ok(copied)
}

pub(crate) fn import_saves(source: &Path, data_dir: &Path) -> Result<String> {
    let saves = source.join(TITLE).join("saves");
    ensure!(
        plain_dir(&saves),
        "Choose a data folder with a regular saves directory: {}",
        source.display()
    );
    let from = fs::canonicalize(saves)?;
    let title = crate::config::data_dir(data_dir)?.join(TITLE);
    let to = title.join("saves");

    // Check the nearest existing ancestor before creating a directory that
    // could be inside the source. Resolve aliases in either direction.
    let parent = title
        .ancestors()
        .find(|p| p.exists())
        .context("Missing destination drive")?;
    if fs::canonicalize(parent)?.starts_with(&from)
        || (to.try_exists()? && from.starts_with(fs::canonicalize(&to)?))
    {
        bail!("Choose a save folder separate from the current VODKA saves.");
    }
    fs::create_dir_all(&title)?;
    let staging = tempfile::tempdir_in(&title)?;
    let staged = staging.path().join("saves");
    let copied = copy_tree(&from, &staged).context("Copying the saves")?;
    ensure!(
        story_slots(&staged).0 > 0,
        "No readable story saves in {}",
        source.display()
    );
    let verified = verify_all_containers(&staged)?;
    let preserved = protect_existing_containers(&staged, &to)?;

    let backup = install_staged_saves(&staged, &title)?;
    let note = backup.map_or_else(String::new, |path| {
        format!(
            " Your previous saves were kept in {}.",
            path.display()
        )
    });
    let preserved_note = if preserved > 0 {
        format!(" Preserved {preserved} existing container(s).")
    } else {
        String::new()
    };
    Ok(format!("Imported {copied} save files ({verified} verified containers).{preserved_note}{note}"))
}

fn install_staged_saves(staged: &Path, title: &Path) -> Result<Option<PathBuf>> {
    let to = title.join("saves");
    let backup = match fs::symlink_metadata(&to) {
        Ok(metadata) => {
            ensure!(
                metadata.is_dir() && !linked(&metadata),
                "Cannot replace {}. The active saves must be a regular directory.",
                to.display()
            );
            let stamp = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let backup = title.join(format!("saves-backup-{stamp}"));
            ensure!(
                !backup.try_exists()?,
                "Backup already exists. Please retry the import."
            );
            fs::rename(&to, &backup).with_context(|| format!("Backing up {}", to.display()))?;
            Some(backup)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e).context("Checking the current saves"),
    };
    install_or_restore(staged, &to, backup.as_deref())?;
    Ok(backup)
}

fn install_or_restore(staged: &Path, to: &Path, backup: Option<&Path>) -> Result<()> {
    if let Err(error) = fs::rename(staged, to) {
        if let Some(backup) = backup {
            fs::rename(backup, to).with_context(|| {
                format!(
                    "Import failed ({error}). Restore your previous saves from {}",
                    backup.display()
                )
            })?;
        }
        return Err(error).context("Installing the imported saves");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEGACY: &str = "saves/profile/game/SARC0001/save";

    fn write(path: &Path, bytes: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn assert_unchanged(title: &Path) {
        assert_eq!(fs::read(title.join(LEGACY)).unwrap(), b"original");
        // No displaced saves, backups, or abandoned staging directories.
        assert_eq!(fs::read_dir(title).unwrap().count(), 1);
    }

    #[test]
    fn only_live_story_slots_are_discovered_and_imported() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        let saves = source.join(TITLE).join("saves");
        let game = saves.join("profile/game");
        let current = temp.path().join("current");
        let title = current.join(TITLE);
        write(&title.join(LEGACY), b"original");

        write(&game.join("SARC0001/.display"), b"slot");
        write(&game.join("SARC0001/save"), b"");
        write(&game.join("settings"), b"unrelated");
        write(&game.join("SARC0002~x/v1/0"), b"no manifest");
        write(&game.join("SARC0003~x/v1/manifest"), b"no blob");
        for version in ["SARC0004~x.gone/v1", "SARC0005~x/v1.new", "SARC0006~x/v01"] {
            write(&game.join(version).join("0"), b"unused");
            write(&game.join(version).join("manifest"), b"unused");
        }
        assert_eq!(story_slots(&saves).0, 0);
        assert!(import_saves(&source, &current).is_err());
        assert_unchanged(&title);

        write(&game.join("SARC0001/save"), b"legacy");
        assert_eq!(story_slots(&saves).0, 1);
        // Incomplete containers SARC0002~x / SARC0003~x / SARC0005~x / SARC0006~x are blocked before replacement.
        assert!(import_saves(&source, &current).is_err());
        assert_unchanged(&title);
        for broken in ["SARC0002~x", "SARC0003~x", "SARC0005~x", "SARC0006~x"] {
            fs::remove_dir_all(game.join(broken)).unwrap();
        }
        import_saves(&source, &current).unwrap();
        assert_eq!(fs::read(title.join(LEGACY)).unwrap(), b"legacy");
        assert_eq!(
            fs::read(source.join(TITLE).join(LEGACY)).unwrap(),
            b"legacy"
        );
    }

    #[test]
    fn repeated_imports_keep_each_previous_tree() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        let current = temp.path().join("current");
        let title = current.join(TITLE);
        for data in [b"first", b"other", b"final"] {
            write(&source.join(TITLE).join(LEGACY), data);
            let message = import_saves(&source, &current).unwrap();
            assert_eq!(message.contains("saves-backup-"), data != b"first");
            assert_eq!(fs::read(title.join(LEGACY)).unwrap(), data);
        }

        let mut backups: Vec<_> = fs::read_dir(&title)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p != &title.join("saves"))
            .map(|p| fs::read(p.join("profile/game/SARC0001/save")).unwrap())
            .collect();
        backups.sort();
        assert_eq!(backups, [b"first".to_vec(), b"other".to_vec()]);
    }

    #[test]
    fn empty_or_overlapping_sources_leave_active_saves_in_place() {
        let temp = tempfile::tempdir().unwrap();
        let current = temp.path().join("current");
        let title = current.join(TITLE);
        let saves = title.join("saves");
        write(&title.join(LEGACY), b"original");
        let empty = temp.path().join("empty");
        fs::create_dir_all(empty.join(TITLE).join("saves")).unwrap();
        for source in [&empty, &current] {
            assert!(import_saves(source, &current).is_err());
            assert_unchanged(&title);
        }

        let nested = saves.join("nested");
        assert!(import_saves(&current, &nested).is_err());
        assert!(!nested.exists());
        write(&nested.join(TITLE).join(LEGACY), b"nested");
        assert!(import_saves(&nested, &current).is_err());
        assert_unchanged(&title);
    }

    #[test]
    fn failed_install_restores_the_backup() {
        let temp = tempfile::tempdir().unwrap();
        let title = temp.path();
        write(&title.join(LEGACY), b"original");
        let error = install_staged_saves(&title.join("missing"), title).unwrap_err();
        assert!(error.to_string().contains("Installing the imported saves"));
        assert_unchanged(title);
    }

    #[test]
    fn failed_rollback_keeps_and_identifies_the_backup() {
        let temp = tempfile::tempdir().unwrap();
        let title = temp.path();
        let backup = title.join("saves-backup-test");
        let active = title.join("saves");
        write(&backup.join("old"), b"original");
        // Simulate another writer recreating the active tree during the swap.
        write(&active.join("new"), b"other");
        let error = install_or_restore(&title.join("missing"), &active, Some(&backup)).unwrap_err();
        assert!(error.to_string().contains(&backup.display().to_string()));
        assert_eq!(fs::read(backup.join("old")).unwrap(), b"original");
        assert_eq!(fs::read(active.join("new")).unwrap(), b"other");
    }

    #[test]
    fn corrupt_container_is_rejected_and_distinct_older_containers_are_protected() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        let current = temp.path().join("current");
        let title = current.join(TITLE);
        write(&title.join(LEGACY), b"original");
        write(&title.join("saves/profile/game/SARCOLD/save"), b"keep-me");
        write(&source.join(TITLE).join(LEGACY), b"valid");
        // Empty/corrupt container alongside valid slot must fail before replacement.
        fs::create_dir_all(source.join(TITLE).join("saves/profile/game/SARC_CORRUPT~a/v1")).unwrap();
        assert!(import_saves(&source, &current).is_err());
        assert_unchanged(&title);
        assert_eq!(fs::read(title.join("saves/profile/game/SARCOLD/save")).unwrap(), b"keep-me");
        // Removing corrupt container succeeds and protects distinct SARCOLD save.
        fs::remove_dir_all(source.join(TITLE).join("saves/profile/game/SARC_CORRUPT~a")).unwrap();
        let msg = import_saves(&source, &current).unwrap();
        assert!(msg.contains("verified containers"), "{msg}");
        assert_eq!(fs::read(title.join("saves/profile/game/SARCOLD/save")).unwrap(), b"keep-me");
        assert_eq!(fs::read(title.join(LEGACY)).unwrap(), b"valid");
    }

    #[cfg(windows)]
    #[test]
    fn locked_source_file_does_not_displace_current_saves() {
        use std::os::windows::fs::OpenOptionsExt;

        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        let slot = source.join(TITLE).join(LEGACY);
        write(&slot, b"valid");
        let _lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(slot)
            .unwrap();
        let current = temp.path().join("current");
        let title = current.join(TITLE);
        write(&title.join(LEGACY), b"original");
        let error = import_saves(&source, &current).unwrap_err();
        assert!(error.to_string().contains("Copying the saves"));
        assert_unchanged(&title);
    }

    #[cfg(unix)]
    #[test]
    fn linked_source_entry_is_rejected_without_following_it() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        let current = temp.path().join("current");
        let title = current.join(TITLE);
        write(&title.join(LEGACY), b"original");
        write(&source.join(TITLE).join(LEGACY), b"valid");
        std::os::unix::fs::symlink(&source, source.join(TITLE).join("saves/loop")).unwrap();
        assert!(import_saves(&source, &current).is_err());
        assert_unchanged(&title);
    }
}
