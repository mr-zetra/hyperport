//! Tracks pipelines whose driver compilation crashed cleanly via a mapped
//! `compiling.slots` file and skips them on restart (`crashed.txt`).
//!
//! Covers unrecoverable faults (access violations outside SEH-filtered reads,
//! illegal instructions, stack overflows) across NVIDIA, AMD, and Intel driver
//! compilers so repeated startups do not crash on the same pipeline.

use std::cell::Cell;
use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

const SLOTS: usize = 64;
const SLOT: usize = 128;
const FREE: u8 = 0;
const COMPILING: u8 = 1;
const CRASHED: u8 = 2;

struct Guard {
    slots: usize,
    listed: HashSet<String>,
}

static GUARD: OnceLock<Option<Guard>> = OnceLock::new();
static NEXT_SLOT: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static MINE: Cell<usize> = const { Cell::new(0) };
    static IN_USE: Cell<bool> = const { Cell::new(false) };
}

fn guard() -> Option<&'static Guard> {
    GUARD.get_or_init(set_up).as_ref()
}

fn set_up() -> Option<Guard> {
    let dir = super::blobs::dir()?;
    let list_file = dir.join("crashed.txt");
    let build: String = crate::shader_cache::translation_settings()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let stamp = format!("# build {build}");
    let mut kept = std::fs::read_to_string(&list_file).unwrap_or_default();
    if !kept.is_empty() && !kept.lines().any(|l| l.trim() == stamp) {
        tracing::info!(
            file = %list_file.display(),
            "pipelines: resetting prior crashed-pipeline list for new translator build"
        );
        let _ = std::fs::remove_file(&list_file);
        kept.clear();
    }
    let mut listed: HashSet<String> = kept
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_owned)
        .collect();
    let slots = map(&dir.join("compiling.slots"))?;
    // SAFETY: exclusive process-lifetime mapped region of SLOTS * SLOT bytes before any slot is used.
    let bytes = unsafe { std::slice::from_raw_parts_mut(slots as *mut u8, SLOTS * SLOT) };
    let mut new = Vec::new();
    for slot in bytes.chunks_exact(SLOT) {
        let len = usize::from(slot[1]).min(SLOT - 2);
        if slot[0] == CRASHED
            && let Ok(key) = std::str::from_utf8(&slot[2..2 + len])
            && !key.is_empty()
            && listed.insert(key.to_owned())
        {
            new.push(key.to_owned());
        }
    }
    bytes.fill(FREE);
    if !new.is_empty() {
        let mut text = std::fs::read_to_string(&list_file).unwrap_or_else(|_| {
            format!(
                "# Pipelines the graphics driver's compiler crashed on (skipped on restart).\n\
                 # Delete this file to retry after a driver update.\n{stamp}\n"
            )
        });
        for key in &new {
            text.push_str(key);
            text.push('\n');
        }
        if let Err(e) = std::fs::write(&list_file, text) {
            tracing::warn!(file = %list_file.display(), error = %e, "pipelines: failed to persist crashed.txt");
        }
        tracing::warn!(
            pipelines = new.len(),
            file = %list_file.display(),
            "pipelines: skipped pipelines that faulted driver compiler on previous run"
        );
    } else if !listed.is_empty() {
        tracing::info!(
            pipelines = listed.len(),
            file = %list_file.display(),
            "pipelines: skipping pipelines recorded in crashed.txt"
        );
    }
    #[cfg(windows)]
    add_handler();
    Some(Guard { slots, listed })
}

#[cfg(windows)]
fn map(file: &std::path::Path) -> Option<usize> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Memory::{
        CreateFileMappingW, FILE_MAP_WRITE, MapViewOfFile, PAGE_READWRITE,
    };
    let f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(file)
        .ok()?;
    if f.metadata().ok()?.len() != (SLOTS * SLOT) as u64 {
        f.set_len((SLOTS * SLOT) as u64).ok()?;
    }
    // SAFETY: process-lifetime file mapping of `file`.
    unsafe {
        let mapping = CreateFileMappingW(
            f.as_raw_handle(),
            std::ptr::null(),
            PAGE_READWRITE,
            0,
            (SLOTS * SLOT) as u32,
            std::ptr::null(),
        );
        if mapping.is_null() {
            return None;
        }
        let view = MapViewOfFile(mapping, FILE_MAP_WRITE, 0, 0, SLOTS * SLOT);
        std::mem::forget(f);
        (!view.Value.is_null()).then_some(view.Value as usize)
    }
}

#[cfg(not(windows))]
fn map(_file: &std::path::Path) -> Option<usize> {
    None
}

pub(crate) fn guard_making<T>(
    key: &str,
    shaders: &dyn std::fmt::Debug,
    make: impl FnOnce() -> Option<T>,
) -> Option<T> {
    let Some(g) = guard() else {
        return make();
    };
    if g.listed.contains(key) {
        static SAID: Mutex<Option<HashSet<String>>> = Mutex::new(None);
        let first = SAID
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(HashSet::new)
            .insert(key.to_owned());
        if first {
            tracing::warn!(key, ?shaders, "host pipeline: skipped (driver compiler crashed previously)");
        }
        return None;
    }
    let slot = MINE.with(|m| {
        if m.get() == 0 {
            let n = NEXT_SLOT.fetch_add(1, Ordering::Relaxed);
            if n < SLOTS {
                m.set(g.slots + n * SLOT);
            }
        }
        m.get()
    });
    if slot == 0 || IN_USE.with(Cell::get) {
        return make();
    }
    let bytes = key.as_bytes();
    let len = bytes.len().min(SLOT - 2);
    // SAFETY: exclusive thread slot of `SLOT` bytes in mapped region.
    unsafe {
        let p = slot as *mut u8;
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p.add(2), len);
        p.add(1).write_volatile(len as u8);
        p.write_volatile(COMPILING);
    }
    IN_USE.with(|u| u.set(true));
    let made = make();
    IN_USE.with(|u| u.set(false));
    // SAFETY: same thread slot.
    unsafe { (slot as *mut u8).write_volatile(FREE) };
    made
}

#[cfg(windows)]
fn add_handler() {
    use windows_sys::Win32::Foundation::EXCEPTION_ACCESS_VIOLATION;
    use windows_sys::Win32::System::Diagnostics::Debug::{
        AddVectoredExceptionHandler, EXCEPTION_CONTINUE_SEARCH, EXCEPTION_POINTERS,
    };
    unsafe extern "system" fn on_fault(info: *mut EXCEPTION_POINTERS) -> i32 {
        const ENDING: [i32; 5] = [
            EXCEPTION_ACCESS_VIOLATION,
            0xC000_001D_u32 as i32,
            0xC000_0096_u32 as i32,
            0xC000_0094_u32 as i32,
            0xC000_00FD_u32 as i32,
        ];
        // SAFETY: OS exception record valid for handler duration.
        let code = unsafe {
            info.as_ref()
                .and_then(|i| i.ExceptionRecord.as_ref())
                .map_or(0, |r| r.ExceptionCode)
        };
        if ENDING.contains(&code) && IN_USE.with(Cell::get) {
            let slot = MINE.with(Cell::get);
            if slot != 0 {
                // SAFETY: exclusive thread slot.
                unsafe { (slot as *mut u8).write_volatile(CRASHED) };
            }
        }
        EXCEPTION_CONTINUE_SEARCH
    }
    // SAFETY: read-only inspection + volatile slot mark, always continues search.
    unsafe { AddVectoredExceptionHandler(1, Some(on_fault)) };
}
