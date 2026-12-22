//! Shared by the runtime and launcher. A cooperating writer must hold this
//! guard across the last comparison and replacement, even after a retry.
use std::{fs, io, path::Path};

#[cfg(windows)]
pub fn acquire(path: &Path) -> io::Result<fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    const DELETE_ON_CLOSE: u32 = 0x0400_0000;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .custom_flags(DELETE_ON_CLOSE)
        .open(path.with_extension("ini.hyperport-lock"))
}

#[cfg(not(windows))]
pub fn acquire(path: &Path) -> io::Result<fs::File> {
    let lock = fs::OpenOptions::new().write(true).create(true).truncate(false)
        .open(path.with_extension("ini.hyperport-lock"))?;
    lock.try_lock()?;
    Ok(lock)
}

#[cfg(all(windows, test))]
#[test]
fn competing_writers_cannot_interleave() {
    let path = std::env::temp_dir().join(format!("hp-write-{}.ini", std::process::id()));
    let first = acquire(&path).unwrap();
    assert!(acquire(&path).is_err());
    drop(first);
    drop(acquire(&path).unwrap());
    assert!(!path.with_extension("ini.hyperport-lock").exists());
}
