// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted for HYPERPORT (Powered by Zetra) from MiniXS (`apps/larp/src/advisor.rs`).

//! Startup hardware & driver health advisor for `Hyperport.exe`.
//!
//! Checks (read-only, sub-millisecond, no admin required):
//! 1. Whether an NVIDIA GPU still has the default 512 MiB shader heap (`0x001ABC0F`),
//!    which can cause `0x887A0005` Device Lost crashes.
//! 2. Whether desktop RAM is running below its SMBIOS rated speed (XMP/EXPO off).
//! 3. Whether the host meets Intel or AMD x64 (4+ logical cores, SSE4.2+) baselines.
//!
//! Set `HYPERPORT_NO_ADVISOR=1` or `LARP_NO_ADVISOR=1` to silence.

#[cfg(windows)]
pub fn check(own: &str, heap: Option<Option<u32>>) {
    if std::env::var("HYPERPORT_NO_ADVISOR")
        .or_else(|_| std::env::var("LARP_NO_ADVISOR"))
        .is_ok_and(|v| v.trim() == "1")
    {
        return;
    }

    let cpu = crate::hardware::detect_cpu();
    if !cpu.meets_baseline {
        eprintln!(
            "advisor: CPU {} ({}, {} logical cores, sse4.2={}) is below the Intel/AMD 4+ thread SSE4.2 baseline.",
            cpu.brand, cpu.vendor, cpu.logical_cores, cpu.sse42
        );
    }

    if let Some(heap_mb) = heap
        && heap_mb.is_none_or(|mb| mb < 1024)
    {
        eprintln!(
            "advisor: NVIDIA driver shader cache heap is below 1024 MiB ({:?}); this can cause 0x887A0005 device resets.",
            heap_mb
        );
        eprintln!("advisor: Run `{own} nvprofile` from an elevated prompt or apply it in Hyperport Launcher -> PC Setup.");
    }

    if let Some((configured, rated)) = check_ram_below_rated() {
        eprintln!(
            "advisor: RAM is running at {configured} MT/s below its rated {rated} MT/s (XMP/EXPO may be disabled in BIOS)."
        );
    }
}

#[cfg(not(windows))]
pub fn check(_own: &str, _heap: Option<Option<u32>>) {}

#[cfg(windows)]
fn check_ram_below_rated() -> Option<(u16, u16)> {
    const RSMB: u32 = u32::from_be_bytes(*b"RSMB");
    unsafe extern "system" {
        fn GetSystemFirmwareTable(provider: u32, id: u32, buf: *mut u8, size: u32) -> u32;
    }
    // SAFETY: query size first, then read SMBIOS table into sized buffer.
    let size = unsafe { GetSystemFirmwareTable(RSMB, 0, std::ptr::null_mut(), 0) };
    if !(16..=4 * 1024 * 1024).contains(&size) {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    // SAFETY: `buf` holds `size` writable bytes.
    let got = unsafe { GetSystemFirmwareTable(RSMB, 0, buf.as_mut_ptr(), size) };
    if got < 16 {
        return None;
    }
    let data = &buf[8..got as usize];
    let mut i = 0usize;
    let mut worst: Option<(u16, u16)> = None;
    while i + 4 <= data.len() {
        let kind = data[i];
        let len = data[i + 1] as usize;
        if len < 4 || i + len > data.len() {
            break;
        }
        if kind == 17 && len >= 0x22 {
            let mem_size = u16::from_le_bytes([data[i + 0x0C], data[i + 0x0D]]);
            let rated = u16::from_le_bytes([data[i + 0x15], data[i + 0x16]]);
            let configured = u16::from_le_bytes([data[i + 0x20], data[i + 0x21]]);
            if mem_size != 0
                && (2400..20000).contains(&rated)
                && configured >= 1600
                && configured + 200 < rated
            {
                worst = Some(match worst {
                    Some((c, r)) if c <= configured => (c, r),
                    _ => (configured, rated),
                });
            }
        }
        let mut j = i + len;
        while j + 1 < data.len() {
            if data[j] == 0 && data[j + 1] == 0 {
                j += 2;
                break;
            }
            j += 1;
        }
        i = j;
    }
    worst
}
