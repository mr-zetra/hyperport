//! Estimates how far Windows can still expand active page files.
//!
//! System-managed page files grow on demand once commit approaches the current
//! limit. Reporting low current commit headroom as an exhaustion error produces
//! false warnings when gigabytes of automatic growth remain available.

use std::sync::OnceLock;

const MB: u64 = 1 << 20;
const GB: u64 = 1 << 30;

type PageFile = (char, Option<u64>);

#[derive(Debug, Clone, Copy)]
struct Volume {
    size: u64,
    free: u64,
}

fn letter(path: &str) -> Option<char> {
    let (before, _) = path.split_once(':')?;
    before.chars().next_back().filter(char::is_ascii_alphabetic)
}

fn page_files(asked: &[String], existing: &[String]) -> Vec<PageFile> {
    let own = asked.iter().filter_map(|line| {
        let most = line.split_whitespace().next_back().and_then(|word| word.parse::<u64>().ok());
        Some((letter(line)?, most.filter(|&mb| mb > 0).map(|mb| mb.saturating_mul(MB))))
    });
    let picked = asked.iter().any(|line| line.trim_start().starts_with('?'));
    let found = existing.iter().filter(|_| picked).filter_map(|path| Some((letter(path)?, None)));
    own.chain(found).collect()
}

fn room(files: &[PageFile], now: u64, ram: u64, volume: impl Fn(char) -> Option<Volume>) -> u64 {
    let (mut most, mut free) = (0u64, 0u64);
    for &(drive, asked) in files {
        let Some(v) = volume(drive) else { continue };
        let sized_by_windows = ram.saturating_mul(3).max(4 * GB).min(v.size / 8);
        most = most.saturating_add(asked.unwrap_or(sized_by_windows));
        free = free.saturating_add(v.free.saturating_sub(GB));
    }
    most.saturating_sub(now).min(free)
}

#[cfg(windows)]
fn list(value: &str) -> Vec<String> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_MULTI_SZ, RegGetValueW};
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let key = wide(r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management");
    let value = wide(value);
    let mut buffer = vec![0u16; 2048];
    let mut bytes = (buffer.len() * 2) as u32;
    // SAFETY: NUL-terminated wide strings and buffer size matching `bytes`.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_MULTI_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != 0 {
        return Vec::new();
    }
    let filled = &buffer[..(bytes as usize / 2).min(buffer.len())];
    filled.split(|&c| c == 0).filter(|text| !text.is_empty()).map(String::from_utf16_lossy).collect()
}

#[cfg(windows)]
fn volume(drive: char) -> Option<Volume> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let root = [drive as u16, u16::from(b':'), u16::from(b'\\'), 0];
    let (mut size, mut free) = (0u64, 0u64);
    // SAFETY: NUL-terminated drive root path and valid output pointers.
    let ok = unsafe { GetDiskFreeSpaceExW(root.as_ptr(), std::ptr::null_mut(), &mut size, &mut free) } != 0;
    ok.then_some(Volume { size, free })
}

/// Returns how many additional bytes Windows can add to configured page files.
#[cfg(windows)]
pub(crate) fn growth() -> u64 {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    static FILES: OnceLock<Vec<PageFile>> = OnceLock::new();
    let files = FILES.get_or_init(|| page_files(&list("PagingFiles"), &list("ExistingPageFiles")));
    // SAFETY: zeroed plain struct with `dwLength` initialized.
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: sized `MEMORYSTATUSEX` pointer.
    if files.is_empty() || unsafe { GlobalMemoryStatusEx(&mut m) } == 0 {
        return 0;
    }
    room(files, m.ullTotalPageFile.saturating_sub(m.ullTotalPhys), m.ullTotalPhys, volume)
}

#[cfg(not(windows))]
pub(crate) fn growth() -> u64 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(of: &[&str]) -> Vec<String> {
        of.iter().map(|&s| s.to_owned()).collect()
    }

    #[test]
    fn page_files_parse_system_and_explicit_entries() {
        let existing = lines(&[r"\??\C:\pagefile.sys"]);
        assert_eq!(page_files(&lines(&[r"?:\pagefile.sys"]), &existing), [('C', None)]);
        assert_eq!(page_files(&lines(&[r"C:\pagefile.sys 0 0"]), &existing), [('C', None)]);
        assert_eq!(page_files(&lines(&[r"C:\pagefile.sys"]), &existing), [('C', None)]);
        let two = lines(&[r"c:\pagefile.sys 65536 65536", r"D:\pagefile.sys 1024 8192"]);
        assert_eq!(page_files(&two, &existing), [('c', Some(64 * GB)), ('D', Some(8 * GB))]);
        assert_eq!(page_files(&[], &[]), []);
    }

    #[test]
    fn room_respects_volume_caps_and_fixed_limits() {
        let big = |_| Some(Volume { size: 1000 * GB, free: 200 * GB });
        assert_eq!(room(&[('C', None)], 2 * GB, 16 * GB, big), 46 * GB);
        let small = |_| Some(Volume { size: 240 * GB, free: 200 * GB });
        assert_eq!(room(&[('C', None)], 2 * GB, 16 * GB, small), 28 * GB);
        assert_eq!(room(&[('C', Some(64 * GB))], 64 * GB, 32 * GB, big), 0);
        assert_eq!(room(&[('C', Some(8 * GB))], 2 * GB, 32 * GB, big), 6 * GB);
    }
}
