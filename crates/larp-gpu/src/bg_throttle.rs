//! In-world driver shader-compiler thread throttler (`LARP_THROTTLE_D3D_BG`).
//!
//! NVIDIA (`nvgpucomp64.dll`) and AMD (`amdxc64.dll`) shader-compiler background
//! workers can preempt command-list recording and submission threads on
//! mainstream CPUs once in the world, causing frame-time spikes. After startup
//! warmup finishes and 120 in-world frames (`draws > 100`) have elapsed, this
//! module lowers only verified driver compiler threads to `BELOW_NORMAL`.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{OnceLock, mpsc};
use std::time::{Duration, Instant};

pub(crate) const MIN_IN_WORLD_FRAMES: u64 = 120;
pub(crate) const MIN_IN_WORLD_DRAWS: u64 = 100;
const SWEEP_INTERVAL_MS: u64 = 4_000;

static SWEEPS: OnceLock<Option<mpsc::SyncSender<()>>> = OnceLock::new();
static WARMUP_DONE: AtomicBool = AtomicBool::new(false);
static IN_WORLD_FRAMES: AtomicU64 = AtomicU64::new(0);
static LAST_DRAWN: AtomicU64 = AtomicU64::new(0);
static THROTTLED_ONCE: AtomicBool = AtomicBool::new(false);

pub(crate) fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        !std::env::var("LARP_THROTTLE_D3D_BG").is_ok_and(|v| {
            let v = v.trim();
            v == "0" || v.eq_ignore_ascii_case("off") || v.eq_ignore_ascii_case("false")
        })
    })
}

pub(crate) fn mark_warmup_done() {
    if enabled() {
        SWEEPS.get_or_init(|| {
            let (tx, rx) = mpsc::sync_channel(1);
            match std::thread::Builder::new().name("hyperport-driver-scan".into()).spawn(move || scan_loop(rx)) {
                Ok(_) => Some(tx),
                Err(error) => {
                    tracing::warn!(%error, "driver thread scans disabled: worker unavailable");
                    None
                }
            }
        });
        WARMUP_DONE.store(true, Ordering::Release);
    }
}

fn scan_loop(rx: mpsc::Receiver<()>) {
    while !crate::cacheprune::exiting() {
        match rx.recv_timeout(Duration::from_secs(4)) {
            Ok(()) if !crate::cacheprune::exiting() => sweep_priorities(),
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            _ => break,
        }
    }
}

fn request_scan(tx: &mpsc::SyncSender<()>, last: &AtomicU64, now_ms: u64) {
    let stamp = now_ms.saturating_add(1);
    let prev = last.load(Ordering::Relaxed);
    if (prev == 0 || stamp.saturating_sub(prev) >= SWEEP_INTERVAL_MS)
        && last.compare_exchange(prev, stamp, Ordering::Relaxed, Ordering::Relaxed).is_ok()
    {
        let _ = tx.try_send(());
    }
}

#[inline]
pub(crate) fn description_matches(desc: &str) -> bool {
    let lower = desc.to_ascii_lowercase();
    if lower.starts_with("larp-") || lower.starts_with("hyperport-") {
        return false;
    }
    lower.contains("d3d background") || lower.contains("shadercomp") || lower.contains("nvgpucomp")
}

#[inline]
pub(crate) fn module_is_compiler(module_path: &str) -> Option<&'static str> {
    let file = module_path
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(module_path)
        .to_ascii_lowercase();
    match file.as_str() {
        "nvgpucomp64.dll" => Some("nvgpucomp64.dll"),
        "amdxc64.dll" => Some("amdxc64.dll"),
        _ => None,
    }
}

#[inline]
pub(crate) fn ready_to_throttle(warmup_done: bool, in_world_frames: u64) -> bool {
    warmup_done && in_world_frames >= MIN_IN_WORLD_FRAMES
}

pub(crate) fn tick_present() {
    if !enabled() {
        return;
    }
    let warmup_done = WARMUP_DONE.load(Ordering::Acquire);
    if !warmup_done {
        return;
    }
    let mut frames = IN_WORLD_FRAMES.load(Ordering::Relaxed);
    if frames < MIN_IN_WORLD_FRAMES {
        let now_drawn = crate::draw::drawn();
        let prev_drawn = LAST_DRAWN.swap(now_drawn, Ordering::Relaxed);
        if now_drawn.saturating_sub(prev_drawn) > MIN_IN_WORLD_DRAWS {
            frames = IN_WORLD_FRAMES.fetch_add(1, Ordering::Relaxed) + 1;
        }
        if !ready_to_throttle(warmup_done, frames) {
            return;
        }
    }
    static START: OnceLock<Instant> = OnceLock::new();
    static LAST: AtomicU64 = AtomicU64::new(0);
    if let Some(Some(tx)) = SWEEPS.get() {
        request_scan(tx, &LAST, START.get_or_init(Instant::now).elapsed().as_millis() as u64);
    }
}

fn sweep_priorities() {
    #[cfg(all(windows, target_arch = "x86_64"))]
    {
        use std::collections::HashSet;
        use std::ffi::c_void;
        use std::sync::Mutex;
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE, LocalFree};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First,
            Thread32Next,
        };
        use windows_sys::Win32::System::LibraryLoader::{
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
            GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            GetModuleFileNameW, GetModuleHandleExW,
        };
        use windows_sys::Win32::System::Threading::{
            GetCurrentProcessId, OpenThread, SetThreadPriority,
            THREAD_PRIORITY_BELOW_NORMAL, THREAD_QUERY_LIMITED_INFORMATION,
            THREAD_SET_LIMITED_INFORMATION,
        };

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

        static SEEN: OnceLock<Mutex<(HashSet<u32>, HashSet<u32>)>> = OnceLock::new();

        // SAFETY: Win32 process/thread snapshot APIs on current process.
        let me = unsafe { GetCurrentProcessId() };
        let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return;
        }
        let mut tids: Vec<u32> = Vec::with_capacity(64);
        let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
        entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
        if unsafe { Thread32First(snap, &mut entry) } != 0 {
            loop {
                if entry.th32OwnerProcessID == me && entry.th32ThreadID != 0 {
                    tids.push(entry.th32ThreadID);
                }
                entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
                if unsafe { Thread32Next(snap, &mut entry) } == 0 {
                    break;
                }
            }
        }
        unsafe { CloseHandle(snap) };

        let state = SEEN.get_or_init(|| Mutex::new((HashSet::new(), HashSet::new())));
        let Ok(mut guard) = state.try_lock() else { return };
        let (throttled, skipped) = &mut *guard;
        if skipped.len() > 4096 {
            skipped.clear();
        }
        const THREAD_QUERY_SET_WIN32_START_ADDRESS: u32 = 9;
        let mut newly_throttled = 0usize;
        let mut labels: Vec<String> = Vec::new();
        let mut name_buf = [0u16; 512];

        for tid in tids {
            if throttled.contains(&tid) || skipped.contains(&tid) {
                continue;
            }
            // SAFETY: querying limited thread info and priority on own process.
            let h = unsafe {
                OpenThread(THREAD_QUERY_LIMITED_INFORMATION | THREAD_SET_LIMITED_INFORMATION, 0, tid)
            };
            if h.is_null() {
                skipped.insert(tid);
                continue;
            }
            let mut matched_label: Option<String> = None;
            let mut is_own = false;

            let mut desc_ptr: *mut u16 = std::ptr::null_mut();
            // SAFETY: valid handle & out pointer.
            if unsafe { GetThreadDescription(h, &mut desc_ptr) } >= 0 && !desc_ptr.is_null() {
                let mut len = 0usize;
                // SAFETY: bounded scan of NUL-terminated UTF-16 string freed via LocalFree.
                unsafe {
                    while len < 256 && *desc_ptr.add(len) != 0 {
                        len += 1;
                    }
                    let desc = String::from_utf16_lossy(std::slice::from_raw_parts(desc_ptr, len));
                    LocalFree(desc_ptr.cast());
                    let lower = desc.to_ascii_lowercase();
                    if lower.starts_with("larp-") || lower.starts_with("hyperport-") {
                        is_own = true;
                    } else if description_matches(&desc) {
                        matched_label = Some(desc);
                    }
                }
            }

            if !is_own && matched_label.is_none() {
                let mut start_addr = 0usize;
                // SAFETY: querying win32 start address of own thread.
                let st = unsafe {
                    NtQueryInformationThread(
                        h,
                        THREAD_QUERY_SET_WIN32_START_ADDRESS,
                        (&raw mut start_addr).cast(),
                        std::mem::size_of::<usize>() as u32,
                        std::ptr::null_mut(),
                    )
                };
                if st >= 0 && start_addr != 0 {
                    let mut module = std::ptr::null_mut();
                    // SAFETY: address lookup with UNCHANGED_REFCOUNT.
                    let ok = unsafe {
                        GetModuleHandleExW(
                            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS
                                | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                            start_addr as *const u16,
                            &mut module,
                        )
                    };
                    if ok != 0 && !module.is_null() {
                        // SAFETY: valid module handle.
                        let written = unsafe {
                            GetModuleFileNameW(module, name_buf.as_mut_ptr(), name_buf.len() as u32)
                        } as usize;
                        if written > 0 && written < name_buf.len() {
                            let path = String::from_utf16_lossy(&name_buf[..written]);
                            if let Some(m) = module_is_compiler(&path) {
                                matched_label = Some(m.to_owned());
                            }
                        }
                    }
                }
            }

            if let Some(label) = matched_label {
                // SAFETY: valid handle opened with THREAD_SET_LIMITED_INFORMATION.
                let ok = unsafe { SetThreadPriority(h, THREAD_PRIORITY_BELOW_NORMAL) };
                if ok != 0 {
                    throttled.insert(tid);
                    newly_throttled += 1;
                    if labels.len() < 4 && !labels.contains(&label) {
                        labels.push(label);
                    }
                } else {
                    skipped.insert(tid);
                }
            } else {
                skipped.insert(tid);
            }
            // SAFETY: valid thread handle.
            unsafe { CloseHandle(h) };
        }

        if newly_throttled > 0 && !THROTTLED_ONCE.swap(true, Ordering::Relaxed) {
            tracing::info!(
                threads = newly_throttled,
                modules = ?labels,
                "bg_throttle: lowered driver shader-compiler thread priority to BELOW_NORMAL"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiler_thread_matching_is_strict() {
        assert!(description_matches("D3D Background Thread"));
        assert!(description_matches("ShaderComp Worker"));
        assert!(!description_matches("hyperport-submit-ahead"));
        assert!(!description_matches("larp-list-0"));
        assert_eq!(module_is_compiler("C:\\Windows\\System32\\nvgpucomp64.dll"), Some("nvgpucomp64.dll"));
        assert_eq!(module_is_compiler("C:\\Windows\\System32\\amdxc64.dll"), Some("amdxc64.dll"));
        assert_eq!(module_is_compiler("C:\\Windows\\System32\\d3d12core.dll"), None);
        assert!(!ready_to_throttle(false, 200));
        assert!(!ready_to_throttle(true, 119));
        assert!(ready_to_throttle(true, 120));
    }
}
