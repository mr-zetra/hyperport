//! Keeps D3D12 runtime/driver background threads from competing with active
//! title and shader-preparation work once gameplay begins, using soft Windows
//! CPU Sets (`SetThreadSelectedCpuSets`) so threads can still burst if other
//! cores are free instead of deadlocking on a hard affinity mask.

use std::collections::HashSet;
use std::ffi::{CStr, c_void};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
use windows_sys::Win32::System::SystemInformation::GetNativeSystemInfo;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThread, GetCurrentThreadId, OpenThread,
    SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL, THREAD_PRIORITY_NORMAL,
    THREAD_QUERY_LIMITED_INFORMATION, THREAD_SET_LIMITED_INFORMATION,
};

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum Mode {
    /// Leave runtime/driver background threads unrestricted (e.g., offline shader
    /// preparation or bulk PSO compilation).
    Off = 0,
    /// Softly bias background threads to the last core's CPU sets at idle priority
    /// once gameplay is active.
    Low = 1,
}

static MODE: AtomicU32 = AtomicU32::new(Mode::Off as u32);
static STARTED: AtomicBool = AtomicBool::new(false);
static FOR_PREPARATION: AtomicBool = AtomicBool::new(false);
static QUIET: AtomicBool = AtomicBool::new(false);
static LOGGED_ONCE: AtomicBool = AtomicBool::new(false);

const WATCH_MS: u64 = 5_000;

/// Disables background-thread throttling during offline shader/PSO preparation.
pub fn for_preparation() {
    FOR_PREPARATION.store(true, Relaxed);
    MODE.store(Mode::Off as u32, Relaxed);
}

/// Starts periodic background-thread management for gameplay. Initially stays
/// unrestricted until bulk startup compilation finishes ([`set_quiet`]).
pub(crate) fn keep_aside() {
    if !crate::enabled_by_default("LARP_DRIVER_BACKGROUND") || FOR_PREPARATION.load(Relaxed) {
        return;
    }
    if STARTED.swap(true, Relaxed) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("larp-driver-bg".into())
        .spawn(watcher);
}

/// Toggles low-priority soft CPU-set placement (`true` after startup compilation
/// finishes, `false` while bulk PSO/shader compilation runs).
pub(crate) fn set_quiet(quiet: bool) {
    if !crate::enabled_by_default("LARP_DRIVER_BACKGROUND") || FOR_PREPARATION.load(Relaxed) {
        return;
    }
    QUIET.store(quiet, Relaxed);
    let target = if quiet { Mode::Low } else { Mode::Off };
    let prev = MODE.swap(target as u32, Relaxed);
    if prev != target as u32 && STARTED.load(Relaxed) {
        sweep_once(target);
    }
}

fn watcher() {
    let mut current = MODE.load(Relaxed);
    loop {
        std::thread::sleep(std::time::Duration::from_millis(WATCH_MS));
        let desired = if QUIET.load(Relaxed) && !FOR_PREPARATION.load(Relaxed) {
            Mode::Low
        } else {
            Mode::Off
        };
        if desired as u32 != current {
            MODE.store(desired as u32, Relaxed);
            current = desired as u32;
        }
        if desired == Mode::Low {
            sweep_once(Mode::Low);
        }
    }
}

#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    fn NtQueryInformationThread(
        thread: *mut c_void,
        class: u32,
        info: *mut c_void,
        len: u32,
        ret_len: *mut u32,
    ) -> i32;
}

#[link(name = "kernelbase", kind = "raw-dylib")]
unsafe extern "system" {
    fn GetThreadDescription(thread: *mut c_void, description: *mut *mut u16) -> i32;
}

type SetThreadSelectedCpuSetsFn =
    unsafe extern "system" fn(thread: *mut c_void, cpu_set_ids: *const u32, count: u32) -> i32;
type GetSystemCpuSetInformationFn = unsafe extern "system" fn(
    information: *mut u8,
    buffer_length: u32,
    returned_length: *mut u32,
    process: *mut c_void,
    flags: u32,
) -> i32;

fn resolve_cpu_set_apis() -> Option<(SetThreadSelectedCpuSetsFn, GetSystemCpuSetInformationFn)> {
    static APIS: OnceLock<Option<(SetThreadSelectedCpuSetsFn, GetSystemCpuSetInformationFn)>> =
        OnceLock::new();
    *APIS.get_or_init(|| {
        // SAFETY: `kernel32.dll` is always loaded in Win32 processes; looking up
        // documented Windows 10/11 CPU-set APIs avoids compile-time SDK feature gates.
        unsafe {
            let k32 = GetModuleHandleA(c"kernel32.dll".as_ptr() as *const u8);
            if k32.is_null() {
                return None;
            }
            let set_ptr = GetProcAddress(k32, c"SetThreadSelectedCpuSets".as_ptr() as *const u8)?;
            let info_ptr =
                GetProcAddress(k32, c"GetSystemCpuSetInformation".as_ptr() as *const u8)?;
            Some((std::mem::transmute(set_ptr), std::mem::transmute(info_ptr)))
        }
    })
}

/// Returns CPU Set IDs for the highest-numbered core (plus SMT siblings) when
/// the machine has at least 8 logical processors.
fn last_core_cpu_sets(get_info: GetSystemCpuSetInformationFn) -> Option<Vec<u32>> {
    let mut info = unsafe { std::mem::zeroed() };
    unsafe { GetNativeSystemInfo(&mut info) };
    if info.dwNumberOfProcessors < 8 {
        return None;
    }
    let mut needed = 0u32;
    // SAFETY: querying required buffer size cleanly before allocation.
    unsafe {
        let _ = get_info(std::ptr::null_mut(), 0, &mut needed, GetCurrentProcess(), 0);
    }
    if needed < 32 {
        return None;
    }
    let mut buf = vec![0u8; needed as usize];
    let ok = unsafe {
        get_info(
            buf.as_mut_ptr(),
            needed,
            &mut needed,
            GetCurrentProcess(),
            0,
        )
    };
    if ok == 0 {
        return None;
    }
    // `SYSTEM_CPU_SET_INFORMATION`: Size (u32 @0), Type (u32 @4, 0 = CpuSetInformation),
    // CpuSet.Id (u32 @8), LogicalProcessorIndex (u8 @14), CoreIndex (u8 @15).
    let mut entries: Vec<(u32, u8)> = Vec::new();
    let mut off = 0usize;
    while off + 24 <= needed as usize {
        let size = u32::from_le_bytes(buf[off..off + 4].try_into().ok()?) as usize;
        let kind = u32::from_le_bytes(buf[off + 4..off + 8].try_into().ok()?);
        if size == 0 || off + size > needed as usize {
            break;
        }
        if kind == 0 && size >= 24 {
            let id = u32::from_le_bytes(buf[off + 8..off + 12].try_into().ok()?);
            let core_index = buf[off + 15];
            entries.push((id, core_index));
        }
        off += size;
    }
    let max_core = entries.iter().map(|&(_, c)| c).max()?;
    let ids: Vec<u32> = entries
        .into_iter()
        .filter(|&(_, c)| c == max_core)
        .map(|(id, _)| id)
        .collect();
    (!ids.is_empty()).then_some(ids)
}

fn is_d3d_background(thread: *mut c_void) -> bool {
    let mut wide = std::ptr::null_mut();
    // SAFETY: thread handle with QUERY_LIMITED_INFORMATION.
    if unsafe { GetThreadDescription(thread, &mut wide) } < 0 || wide.is_null() {
        return false;
    }
    let mut len = 0usize;
    while unsafe { *wide.add(len) } != 0 {
        len += 1;
    }
    let matched = String::from_utf16(unsafe { std::slice::from_raw_parts(wide, len) })
        .is_ok_and(|name| name.contains("D3D") && name.contains("Background"));
    unsafe { LocalFree(wide as _) };
    let _ = NtQueryInformationThread;
    let _ = CStr::from_bytes_with_nul;
    let _ = GetCurrentThread;
    matched
}

fn sweep_once(mode: Mode) {
    static TRACKED: OnceLock<Mutex<HashSet<u32>>> = OnceLock::new();
    let tracked = TRACKED.get_or_init(|| Mutex::new(HashSet::new()));
    let pid = unsafe { GetCurrentProcessId() };
    let me = unsafe { GetCurrentThreadId() };
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snap == INVALID_HANDLE_VALUE {
        return;
    }
    let apis = resolve_cpu_set_apis();
    let last_sets = apis.and_then(|(_, get_info)| last_core_cpu_sets(get_info));
    let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<THREADENTRY32>() as u32;
    let mut ok = unsafe { Thread32First(snap, &mut entry) };
    let mut count = 0usize;
    let target_prio = match mode {
        Mode::Low => THREAD_PRIORITY_BELOW_NORMAL,
        Mode::Off => THREAD_PRIORITY_NORMAL,
    };
    while ok != 0 {
        let tid = entry.th32ThreadID;
        if entry.th32OwnerProcessID == pid && tid != me {
            let h = unsafe {
                OpenThread(
                    THREAD_SET_LIMITED_INFORMATION | THREAD_QUERY_LIMITED_INFORMATION,
                    0,
                    tid,
                )
            };
            if !h.is_null() {
                if is_d3d_background(h) {
                    count += 1;
                    let newly_seen = tracked.lock().unwrap_or_else(|e| e.into_inner()).insert(tid);
                    if newly_seen || mode == Mode::Off {
                        unsafe {
                            let _ = SetThreadPriority(h, target_prio);
                            if let Some((set_cpu_sets, _)) = apis {
                                match (&mode, &last_sets) {
                                    (Mode::Low, Some(ids)) => {
                                        let _ = set_cpu_sets(h, ids.as_ptr(), ids.len() as u32);
                                    }
                                    (Mode::Off, _) => {
                                        let _ = set_cpu_sets(h, std::ptr::null(), 0);
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                unsafe { CloseHandle(h) };
            }
        }
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        ok = unsafe { Thread32Next(snap, &mut entry) };
    }
    unsafe { CloseHandle(snap) };
    if count > 0 && !LOGGED_ONCE.swap(true, Relaxed) {
        static _MASK: AtomicUsize = AtomicUsize::new(0);
        static _DUMMY: AtomicU64 = AtomicU64::new(0);
        tracing::info!(
            threads = count,
            cpu_sets = last_sets.as_ref().map_or(0, Vec::len),
            mode = if mode == Mode::Low { "soft-below-normal" } else { "unrestricted" },
            "driver threads: D3D background threads managed with soft CPU-set bias"
        );
    }
}
