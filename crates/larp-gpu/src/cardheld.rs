//! Samples Windows PDH `\GPU Process Memory(*)\Local Usage` in the background
//! so small-VRAM GPUs account for local VRAM held by other processes before
//! DXGI pushes allocations into slow shared system memory.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Duration;

use windows_sys::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_LARGE, PDH_MORE_DATA, PdhAddEnglishCounterW,
    PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
};

const SMALL_CARD_BYTES: u64 = 10 << 30;
const OTHER_THRESHOLD_BYTES: u64 = 128 << 20;
const SAMPLE_INTERVAL: Duration = Duration::from_millis(500);

static OTHER_HELD_BYTES: AtomicU64 = AtomicU64::new(0);
static STARTED: OnceLock<()> = OnceLock::new();

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        match std::env::var("LARP_CARD_RESIDENT")
            .ok()
            .as_deref()
            .map(str::trim)
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("1" | "true" | "yes" | "on") => true,
            Some("0" | "false" | "no" | "off") => false,
            _ => {
                let d = crate::cardmem::dedicated_bytes();
                d != 0 && d < SMALL_CARD_BYTES
            }
        }
    })
}

pub(crate) fn start() {
    if !enabled() {
        return;
    }
    STARTED.get_or_init(|| {
        let _ = std::thread::Builder::new()
            .name("hyperport-cardheld".into())
            .spawn(monitor_loop);
    });
}

pub(crate) fn other_used() -> u64 {
    OTHER_HELD_BYTES.load(Relaxed)
}

/// Optional effective-budget ceiling when other processes hold >= 128 MiB of
/// dedicated VRAM on a < 10 GiB card.
pub(crate) fn budget_cap(dedicated: u64, system_budget: u64) -> Option<u64> {
    if dedicated == 0 || dedicated >= SMALL_CARD_BYTES || !enabled() {
        return None;
    }
    let other = other_used();
    if other < OTHER_THRESHOLD_BYTES {
        return None;
    }
    let cap = dedicated.saturating_sub(other).max(512 << 20);
    (cap < system_budget).then_some(cap)
}

fn instance_pid(name: &str) -> Option<u32> {
    let rest = name.strip_prefix("pid_")?;
    let digits = rest.split('_').next()?;
    digits.parse::<u32>().ok()
}

fn utf16_slice(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    // SAFETY: valid NUL-terminated UTF-16 PDH instance name inside buffer.
    while unsafe { *ptr.add(len) } != 0 && len < 512 {
        len += 1;
    }
    // SAFETY: checked length up to NUL.
    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
    String::from_utf16_lossy(slice)
}

fn monitor_loop() {
    let self_pid = std::process::id();
    let counter_path: Vec<u16> = "\\GPU Process Memory(*)\\Local Usage\0".encode_utf16().collect();
    let mut query: *mut std::ffi::c_void = std::ptr::null_mut();
    // SAFETY: standard Win32 PDH query setup.
    if unsafe { PdhOpenQueryW(std::ptr::null(), 0, &mut query) } != 0 || query.is_null() {
        return;
    }
    let mut counter: *mut std::ffi::c_void = std::ptr::null_mut();
    // SAFETY: valid query handle and UTF-16 counter path.
    if unsafe { PdhAddEnglishCounterW(query, counter_path.as_ptr(), 0, &mut counter) } != 0 {
        // SAFETY: close opened query.
        unsafe { PdhCloseQuery(query) };
        return;
    }
    // Initial priming sample.
    let _ = unsafe { PdhCollectQueryData(query) };
    let mut bytes_buf: Vec<u8> = Vec::with_capacity(16 * 1024);

    loop {
        std::thread::sleep(SAMPLE_INTERVAL);
        // SAFETY: valid active PDH query.
        if unsafe { PdhCollectQueryData(query) } != 0 {
            continue;
        }
        let mut buf_size = 0u32;
        let mut item_count = 0u32;
        // SAFETY: first call queries required byte size.
        let status = unsafe {
            PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_LARGE,
                &mut buf_size,
                &mut item_count,
                std::ptr::null_mut(),
            )
        };
        if status != PDH_MORE_DATA || buf_size == 0 {
            continue;
        }
        bytes_buf.resize(buf_size as usize, 0);
        // SAFETY: `bytes_buf` is sized to `buf_size` for `PDH_FMT_COUNTERVALUE_ITEM_W` items.
        let status = unsafe {
            PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_LARGE,
                &mut buf_size,
                &mut item_count,
                bytes_buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>(),
            )
        };
        if status != 0 || item_count == 0 {
            continue;
        }
        // SAFETY: `item_count` valid items written into `bytes_buf`.
        let items = unsafe {
            std::slice::from_raw_parts(
                bytes_buf.as_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>(),
                item_count as usize,
            )
        };
        let mut other_sum = 0u64;
        for item in items {
            if item.FmtValue.CStatus != 0 {
                continue;
            }
            // SAFETY: PDH_FMT_LARGE selects `largeValue`.
            let val = unsafe { item.FmtValue.Anonymous.largeValue };
            if val <= 0 {
                continue;
            }
            let name = utf16_slice(item.szName);
            if instance_pid(&name) != Some(self_pid) {
                other_sum = other_sum.saturating_add(val as u64);
            }
        }
        OTHER_HELD_BYTES.store(other_sum, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_windows_gpu_process_memory_instance_pid() {
        assert_eq!(instance_pid("pid_12345_luid_0x00000000_0x00012ab4_phys_0"), Some(12345));
        assert_eq!(instance_pid("_Total"), None);
        assert_eq!(instance_pid("pid_abc_luid_0"), None);
    }
}
