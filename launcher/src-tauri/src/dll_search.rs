//! Keeps mod proxy DLLs beside the launcher out of its own process.
//!
//! `build.rs` limits static imports via `/DEPENDENTLOADFLAG:0x800`; [`restrict`]
//! covers later loads by name (D3D, WebView2, graphics drivers) per process so
//! `Hyperport.exe` still sees mods in the game or runtime folder.

#[cfg(windows)]
pub(crate) fn restrict() {
    const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetDefaultDllDirectories(directory_flags: u32) -> i32;
    }
    // SAFETY: documented process-local flag; not inherited by child processes.
    unsafe {
        let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn main_restricts_the_search_before_anything_else() {
        let source = include_str!("main.rs");
        let body = source.split_once("\nfn main() {").unwrap().1;
        let first: String = body
            .lines()
            .filter(|line| {
                let t = line.trim_start();
                !t.is_empty() && !t.starts_with("//")
            })
            .take(2)
            .collect();
        assert_eq!(
            first.split_whitespace().collect::<String>(),
            "#[cfg(windows)]dll_search::restrict();"
        );
    }
}
