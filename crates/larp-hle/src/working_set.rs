//! Keeps the process's soft minimum working set above a floor so Windows trims
//! other processes before paging out active GTA VI / runtime allocations.
//!
//! When free RAM drops low during extended gameplay or multitasking, Windows
//! can aggressively trim process working sets back to disk, causing heavy page
//! faults on subsequent frames. Setting a soft minimum working set (2-8 GiB,
//! clamped to half of physical RAM) instructs the OS to trim processes above
//! their minimum first while still allowing contraction under severe pressure.

use windows_sys::Win32::System::Memory::{
    QUOTA_LIMITS_HARDWS_MAX_DISABLE, QUOTA_LIMITS_HARDWS_MIN_DISABLE, SetProcessWorkingSetSizeEx,
};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

const GB: u64 = 1 << 30;

fn disabled() -> bool {
    ["HYPERPORT_WORKING_SET", "LARP_WORKING_SET", "YOTIKZ_WORKING_SET"]
        .iter()
        .any(|var| {
            std::env::var(var).is_ok_and(|v| {
                let v = v.trim();
                v == "0" || v.eq_ignore_ascii_case("off") || v.eq_ignore_ascii_case("false")
            })
        })
}

/// Raises the soft minimum working set to half of physical RAM (clamped to
/// 2-8 GiB), stepping down by halves until Windows accepts it.
pub fn keep() {
    if disabled() {
        tracing::info!("memory: soft working-set floor disabled via environment");
        return;
    }
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: sized struct initialized with dwLength for GlobalMemoryStatusEx.
    if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 || status.ullTotalPhys == 0 {
        return;
    }
    let total = status.ullTotalPhys;
    let mut minimum = (total / 2).clamp(2 * GB, 8 * GB);
    while minimum >= GB {
        // SAFETY: current-process pseudo-handle with soft quota flags only.
        let set = unsafe {
            SetProcessWorkingSetSizeEx(
                GetCurrentProcess(),
                minimum as usize,
                total as usize,
                QUOTA_LIMITS_HARDWS_MIN_DISABLE | QUOTA_LIMITS_HARDWS_MAX_DISABLE,
            )
        } != 0;
        if set {
            tracing::info!(
                minimum_gb = format_args!("{:.1}", minimum as f64 / GB as f64),
                pc_gb = format_args!("{:.1}", total as f64 / GB as f64),
                "memory: soft working-set minimum raised; OS trims idle processes before this runtime"
            );
            return;
        }
        minimum /= 2;
    }
    tracing::warn!(
        error = %std::io::Error::last_os_error(),
        "memory: unable to raise soft working-set minimum"
    );
}
