//! Native & universal mods: every `.dll` and `.asi` in the `mods` folder
//! beside `Hyperport.exe`, in `HYPERPORT_MODS_DIR` / `LARP_MODS_DIR`, or in
//! `%APPDATA%\Zetra\Launcher\mods\` (plus one subdirectory level deep for
//! packaged mods) is loaded before the title starts. `LARP_NO_MODS=1` /
//! `HYPERPORT_NO_MODS=1` disables mod loading.
//!
//! Files ending in `.disabled` are skipped. The `.asi` files beside a plugin
//! host ([`ASI_HOSTS`], e.g. ViceHook / ScriptHook) are left to that host
//! once it loads; if the host fails, they are loaded directly as fallback.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Plugin hosts that load the `.asi` files beside them themselves.
const ASI_HOSTS: &[&str] = &[
    "vicehook.dll",
    "scripthookv.dll",
    "scripthookvi.dll",
    "asiloader.dll",
    "vise.dll",
    "viseloader.dll",
    "visehost.dll",
];

/// What happened to one mod file in [`load_folders`].
#[derive(Debug, PartialEq, Eq)]
enum ModEvent {
    /// Loaded.
    Loaded(PathBuf),
    /// `LoadLibraryW` failed with this Windows error.
    Failed(PathBuf, u32),
    /// An `.asi` beside a plugin host that loaded: the host loads it. Loaded
    /// here as well, it would run twice, or fail with error 126 when it sorts
    /// before the host DLL it imports.
    LeftToHost { asi: PathBuf, host: PathBuf },
}

#[cfg(windows)]
fn load_library(path: &Path) -> Result<(), u32> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut std::ffi::c_void;
        fn GetLastError() -> u32;
    }
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    // SAFETY: a NUL-terminated UTF-16 path; the module stays loaded for the process.
    let handle = unsafe { LoadLibraryW(wide.as_ptr()) };
    if handle.is_null() {
        // SAFETY: plain query of this thread's last error.
        Err(unsafe { GetLastError() })
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn load_library(_path: &Path) -> Result<(), u32> {
    Err(0)
}

fn has_ext(path: &Path, ext: &str) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

fn file_stem(path: &Path) -> String {
    path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn parse_mod_order(text: &str) -> Vec<String> {
    let trimmed = text.trim();
    if let Some(inner) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        let mut out = Vec::new();
        let mut cur = String::new();
        let mut in_str = false;
        let mut escape = false;
        for ch in inner.chars() {
            if !in_str {
                if ch == '"' {
                    in_str = true;
                    cur.clear();
                }
                continue;
            }
            if escape {
                cur.push(ch);
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_str = false;
                let norm = cur.trim().to_ascii_lowercase();
                if !norm.is_empty() {
                    out.push(norm);
                }
            } else {
                cur.push(ch);
            }
        }
        return out;
    }
    trimmed
        .lines()
        .map(|l| l.trim().to_ascii_lowercase())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect()
}

fn read_folder_order(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join(".hyperport-mod-order.json"))
        .map(|s| parse_mod_order(&s))
        .unwrap_or_default()
}

/// Loads the mods of `folders` (each one's `.dll` and `.asi` files, the
/// folders in search order) with `load`, by `.hyperport-mod-order.json` (when present)
/// then file name within a folder, a file name already seen in an earlier folder
/// skipped, and tells `event` what happened to each. In a folder with a plugin
/// host, the `.asi` files wait for the host's result: left to the host once it has
/// loaded, else loaded after it, as without a host.
fn load_folders(folders: Vec<Vec<PathBuf>>, load: impl FnMut(&Path) -> Result<(), u32>, event: impl FnMut(ModEvent)) {
    let with_orders = folders.into_iter().map(|files| (Vec::new(), files)).collect();
    load_folders_ordered(with_orders, load, event);
}

fn load_folders_ordered(
    folders: Vec<(Vec<String>, Vec<PathBuf>)>,
    mut load: impl FnMut(&Path) -> Result<(), u32>,
    mut event: impl FnMut(ModEvent),
) {
    let lower = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase());
    let mut seen: HashSet<String> = HashSet::new();
    let mut load_one = |path: PathBuf, event: &mut dyn FnMut(ModEvent)| -> bool {
        match load(&path) {
            Ok(()) => {
                event(ModEvent::Loaded(path));
                true
            }
            Err(code) => {
                event(ModEvent::Failed(path, code));
                false
            }
        }
    };
    for (order, mut files) in folders {
        files.sort_by(|a, b| {
            let rank = |p: &Path| -> usize {
                lower(p)
                    .and_then(|n| order.iter().position(|item| item == &n))
                    .unwrap_or(usize::MAX)
            };
            rank(a).cmp(&rank(b)).then_with(|| a.cmp(b))
        });
        let host = files
            .iter()
            .find(|p| lower(p).is_some_and(|n| ASI_HOSTS.contains(&n.as_str()) && !seen.contains(&n)))
            .cloned();
        let mut waiting: Vec<PathBuf> = Vec::new();
        let mut host_loaded = false;
        for path in files {
            let Some(name) = lower(&path) else { continue };
            if !seen.insert(name) {
                continue;
            }
            if host.is_some() && has_ext(&path, "asi") {
                waiting.push(path);
            } else if host.as_ref() == Some(&path) {
                host_loaded = load_one(path, &mut event);
            } else {
                load_one(path, &mut event);
            }
        }
        for asi in waiting {
            match &host {
                Some(host) if host_loaded => event(ModEvent::LeftToHost { asi, host: host.clone() }),
                _ => {
                    load_one(asi, &mut event);
                }
            }
        }
    }
}

/// The folders mods are read from, in order: `HYPERPORT_MODS_DIR` / `LARP_MODS_DIR`,
/// `mods` beside `Hyperport.exe`, and `%APPDATA%\Zetra\Launcher\mods`.
fn mod_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = std::env::var_os("HYPERPORT_MODS_DIR")
        .or_else(|| std::env::var_os("LARP_MODS_DIR"))
        .filter(|v| !v.is_empty())
    {
        dirs.push(PathBuf::from(dir));
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|d| d.join("mods")))
        && !dirs.contains(&dir)
    {
        dirs.push(dir);
    }
    if let Ok(cfg) = larp_core::Config::load()
        && !dirs.contains(&cfg.mods_dir)
    {
        dirs.push(cfg.mods_dir);
    }
    dirs
}

/// Pending resolution patches. The title can still report a listed size
/// when the mod renders to a different output and UI target.
#[derive(Clone, Copy)]
pub struct UltrawideTarget {
    pub output: (u32, u32),
    pub ui: (u32, u32),
    pub hosted: bool,
}

static ULTRAWIDE_TARGET: std::sync::OnceLock<UltrawideTarget> = std::sync::OnceLock::new();

pub fn ultrawide_target() -> Option<UltrawideTarget> {
    ULTRAWIDE_TARGET.get().copied()
}

/// Starts the built-in VI-Ultrawide ([`larp_ultrawide`]) when
/// `LARP_ULTRAWIDE=1`, its options in `ultrawide\uw-options.ini` beside the
/// executable; or, for a Resolution the title does not list
/// ([`unlisted_resolution`], 3440x1440 or 16:10), only its resolution, aspect and UI
/// patches at that size, whatever the toggle says: the ini is not used
/// then, and the back-buffer block, heaps and page pool stay this layer's
/// (`hooks` capacities and `backbuffer_budget`, sized from that output).
/// `game_dir` is the title's folder (its version check).
pub fn start_ultrawide(game_dir: Option<&Path>) {
    let toggled = std::env::var("LARP_ULTRAWIDE").is_ok_and(|v| v.trim() == "1");
    let custom = unlisted_resolution();
    if !toggled && custom.is_none() {
        return;
    }
    let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|d| d.join("ultrawide"))) else {
        return;
    };
    let started = larp_ultrawide::start_at(dir, game_dir.map(Path::to_path_buf), custom);
    if started.patching
        && let Some(output) = started.res
    {
        let _ = ULTRAWIDE_TARGET.set(UltrawideTarget {
            output,
            ui: started.ui.unwrap_or(output),
            hosted: started.hosted,
        });
        larp_hle::settings::any_size_patches(larp_ultrawide::settle);
    }
    let res = started.res.map_or("the title's own".to_string(), |(w, h)| format!("{w}x{h}"));
    tracing::info!(res = %res, patching = started.patching, toggled, hosted = started.hosted, "ultrawide on");
    match custom {
        Some(_) => eprintln!(
            "Resolution {res} requests the built-in VI-Ultrawide patches by outcome. This preset ignores uw-options.ini."
        ),
        None => eprintln!(
            "Ultrawide on (VI-Ultrawide by outcome): {res} resolution; options in {}.",
            started.ini.display()
        ),
    }
}

/// The Resolution option's size (`LARP_RESOLUTION`) when the title's own
/// mode list does not have it (the 16:10 sizes): those need
/// [`larp_ultrawide`]'s any-resolution patches, which this then starts
/// with that size whatever the Ultrawide toggle says.
fn unlisted_resolution() -> Option<(u32, u32)> {
    let text = std::env::var("LARP_RESOLUTION").ok()?;
    let (w, h) = larp_game::settings::output_choice(&text)?;
    (!larp_game::settings::title_lists(w, h)).then_some((w, h))
}

/// Collects loadable `.dll` and `.asi` files in `dir` and one package subfolder level deep.
fn collect_mod_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return files;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() && (has_ext(&p, "dll") || has_ext(&p, "asi") || has_ext(&p, "vise")) {
            files.push(p);
        } else if p.is_dir()
            && let Ok(sub) = std::fs::read_dir(&p)
        {
            for child in sub.flatten() {
                let cp = child.path();
                if cp.is_file() && (has_ext(&cp, "dll") || has_ext(&cp, "asi") || has_ext(&cp, "vise")) {
                    files.push(cp);
                }
            }
        }
    }
    files
}

/// Loads the `.dll` and `.asi` mods ([`mod_dirs`], [`load_folders`]), unless
/// `HYPERPORT_NO_MODS=1` or `LARP_NO_MODS=1`.
pub fn load_mods() {
    let disabled = std::env::var("HYPERPORT_NO_MODS")
        .or_else(|_| std::env::var("LARP_NO_MODS"))
        .is_ok_and(|v| v.trim() == "1");
    if disabled {
        tracing::info!("mods: off");
        return;
    }
    let folders: Vec<(Vec<String>, Vec<PathBuf>)> = mod_dirs()
        .iter()
        .filter_map(|dir| {
            let files = collect_mod_files(dir);
            (!files.is_empty()).then(|| (read_folder_order(dir), files))
        })
        .collect();
    load_folders_ordered(folders, load_library, |event| match event {
        ModEvent::Loaded(dll) => {
            let name = file_stem(&dll);
            tracing::info!(mod_name = %name, path = %dll.display(), "mod loaded");
            eprintln!("Mod {name} loaded ({}).", dll.display());
        }
        ModEvent::Failed(dll, code) => {
            let name = file_stem(&dll);
            tracing::warn!(mod_name = %name, path = %dll.display(), error = code, "mod failed to load");
            eprintln!("Mod {name} did not load (Windows error {code}): running without it.");
        }
        ModEvent::LeftToHost { asi, host } => {
            let name = file_stem(&asi);
            let host_file = host.file_name().unwrap_or_default().to_string_lossy();
            tracing::info!(mod_name = %name, path = %asi.display(), host = %host.display(), "mod left to its plugin host");
            eprintln!("Mod {name}: left to {host_file}, which loads the .asi files beside it.");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{ModEvent, load_folders};
    use std::path::PathBuf;

    fn run(folders: Vec<Vec<&str>>, fail: &[&str]) -> Vec<ModEvent> {
        let folders = folders.into_iter().map(|f| f.into_iter().map(PathBuf::from).collect()).collect();
        let mut events = Vec::new();
        load_folders(
            folders,
            |p| if fail.iter().any(|f| p.ends_with(f)) { Err(126) } else { Ok(()) },
            |e| events.push(e),
        );
        events
    }

    #[test]
    fn loads_dlls_and_asis_and_skips_duplicate_names() {
        let events = run(vec![vec!["a/menu.dll", "a/trainer.asi"], vec!["b/MENU.dll", "b/other.dll"]], &[]);
        assert_eq!(
            events,
            vec![
                ModEvent::Loaded("a/menu.dll".into()),
                ModEvent::Loaded("a/trainer.asi".into()),
                ModEvent::Loaded("b/other.dll".into()),
            ]
        );
    }

    #[test]
    fn asis_beside_vicehook_are_left_to_it_unless_it_fails() {
        let events = run(vec![vec!["m/x.asi", "m/ViceHook.dll"]], &[]);
        assert_eq!(
            events,
            vec![
                ModEvent::Loaded("m/ViceHook.dll".into()),
                ModEvent::LeftToHost { asi: "m/x.asi".into(), host: "m/ViceHook.dll".into() },
            ]
        );
        let events = run(vec![vec!["m/x.asi", "m/ViceHook.dll"]], &["ViceHook.dll"]);
        assert_eq!(
            events,
            vec![ModEvent::Failed("m/ViceHook.dll".into(), 126), ModEvent::Loaded("m/x.asi".into())]
        );
    }

    #[test]
    fn collect_mod_files_includes_subfolders_and_skips_disabled() {
        let base = std::env::temp_dir().join(format!("hyperport-mods-{}", std::process::id()));
        let sub = base.join("TrainerPack");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(base.join("ScriptHookV.dll"), b"").unwrap();
        std::fs::write(base.join("skip.asi.disabled"), b"").unwrap();
        std::fs::write(sub.join("menu.asi"), b"").unwrap();
        let found = super::collect_mod_files(&base);
        assert_eq!(found.len(), 2);
        assert!(found.iter().any(|p| p.ends_with("ScriptHookV.dll")));
        assert!(found.iter().any(|p| p.ends_with("menu.asi")));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn respects_mod_order_file() {
        let order = super::parse_mod_order("[\"zebra.dll\", \"alpha.dll\"]");
        let mut events = Vec::new();
        super::load_folders_ordered(
            vec![(order, vec!["m/alpha.dll".into(), "m/zebra.dll".into(), "m/beta.dll".into()])],
            |_| Ok(()),
            |e| events.push(e),
        );
        assert_eq!(
            events,
            vec![
                ModEvent::Loaded("m/zebra.dll".into()),
                ModEvent::Loaded("m/alpha.dll".into()),
                ModEvent::Loaded("m/beta.dll".into()),
            ]
        );
    }
}
