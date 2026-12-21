//! Variable Refresh Rate (VRR) engine for NVIDIA G-SYNC, AMD FreeSync, and
//! VESA Adaptive Sync on Windows 10/11 DirectX 12.
//!
//! Coordinates three layers simultaneously:
//! 1. **Swap-chain presentation**: keeps `DXGI_PRESENT_ALLOW_TEARING` active in
//!    borderless/windowed flip-model so DWM cedes frame pacing to G-SYNC / FreeSync.
//! 2. **Hardware / display detection**: queries `EnumDisplaySettingsW` monitor
//!    refresh rate (`Hz`), `IDXGIFactory5` tearing capability, NVIDIA DRS
//!    `VRR_MODE_ID` (`nvapi64.dll`), and AMD Display Library (`atiadlxx.dll`)
//!    FreeSync status when present.
//! 3. **Low-latency VRR frame ceiling**: computes `floor(Hz - Hz^2 / 3600)`
//!    (for `Hz > 60`, else `Hz - 2` at `48..=60 Hz`) and passes the resulting
//!    microsecond interval / FPS ceiling into NVIDIA Reflex (`NvAPI_D3D_SetSleepMode`
//!    and Streamline `slReflexSetOptions`) and AMD Anti-Lag 2 (`ApiDataV1::max_fps`)
//!    so rendered/generated frames stay inside the monitor's VRR window.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::OnceLock;

/// User-selectable VRR coordination mode (`vrr_mode` / `LARP_VRR`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Mode {
    Auto = 0,
    Gsync = 1,
    Freesync = 2,
    Off = 3,
}

impl Mode {
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::Gsync,
            2 => Self::Freesync,
            3 => Self::Off,
            _ => Self::Auto,
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "auto" | "on" | "1" | "true" => Some(Self::Auto),
            "gsync" | "g-sync" | "g_sync" => Some(Self::Gsync),
            "freesync" | "free-sync" | "free_sync" | "adaptive" => Some(Self::Freesync),
            "off" | "0" | "false" | "disabled" => Some(Self::Off),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Gsync => "gsync",
            Self::Freesync => "freesync",
            Self::Off => "off",
        }
    }
}

/// Active hardware VRR flavor resolved from the GPU vendor, driver, and monitor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Backend {
    None = 0,
    AdaptiveSync = 1,
    Gsync = 2,
    FreeSync = 3,
}

impl Backend {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::AdaptiveSync,
            2 => Self::Gsync,
            3 => Self::FreeSync,
            _ => Self::None,
        }
    }
}

static WANTED_MODE: AtomicU8 = AtomicU8::new(Mode::Auto as u8);
static ENV_INIT: OnceLock<()> = OnceLock::new();

static MONITOR_HZ: AtomicU32 = AtomicU32::new(0);
static DXGI_TEARING_OK: AtomicBool = AtomicBool::new(false);
static DRIVER_GSYNC: AtomicU8 = AtomicU8::new(0); // 0=unknown, 1=off, 2=on
static DRIVER_FREESYNC: AtomicU8 = AtomicU8::new(0); // 0=unknown, 1=off, 2=on

/// NVIDIA DRS `VRR_MODE_ID` (from NvApiDriverSettings.h): 0=Disabled, 1=FS, 2=FS+Win, 3=Default.
const NVDRS_VRR_MODE_ID: u32 = 0x1194_F158;
const NVDRS_GET_BASE_PROFILE: u32 = 0xDA84_66A0;
const NVDRS_CREATE_SESSION: u32 = 0x0694_D52E;
const NVDRS_DESTROY_SESSION: u32 = 0xDAD9_CFF8;
const NVDRS_LOAD_SETTINGS: u32 = 0x375D_BD6B;
const NVDRS_GET_SETTING: u32 = 0x73BF_8338;

fn init_env_once() {
    ENV_INIT.get_or_init(|| {
        if let Ok(raw) = std::env::var("LARP_VRR")
            && let Some(parsed) = Mode::parse(&raw)
        {
            WANTED_MODE.store(parsed as u8, Ordering::Release);
            tracing::info!(mode = parsed.as_str(), "vrr: initial mode from LARP_VRR");
        }
    });
}

/// Sets the active VRR mode (`0=auto`, `1=gsync`, `2=freesync`, `3=off`) and pushes
/// updated pacing intervals to Reflex / Streamline / Anti-Lag 2.
pub fn ask(mode: Mode) {
    let _ = ENV_INIT.set(());
    let prev = WANTED_MODE.swap(mode as u8, Ordering::AcqRel);
    if prev != mode as u8 {
        tracing::info!(mode = mode.as_str(), hz = monitor_hz(), "vrr: mode updated");
        reapply_low_latency_pacing();
    }
}

/// Current configured VRR mode.
pub fn mode() -> Mode {
    init_env_once();
    Mode::from_u32(u32::from(WANTED_MODE.load(Ordering::Acquire)))
}

/// Trigger Reflex / Anti-Lag 2 re-evaluation when VRR mode or monitor refresh changes.
pub(crate) fn reapply_low_latency_pacing() {
    crate::reflex::refresh_vrr_pacing();
    crate::antilag::refresh_vrr_pacing();
}

/// Computes the low-latency VRR frame-rate ceiling for a monitor at `hz` Hz.
/// Keeps frame times inside the VRR window (`floor(Hz - Hz^2 / 3600)` above 60 Hz,
/// or `hz - 2` at `48..=60 Hz`) so neither G-SYNC nor FreeSync hits VSync backpressure.
pub fn vrr_cap_fps(hz: u32) -> Option<u32> {
    if hz < 48 {
        return None;
    }
    if hz <= 60 {
        return Some(hz.saturating_sub(2).max(46));
    }
    let hz_f = f64::from(hz);
    let cap = (hz_f - (hz_f * hz_f) / 3600.0).floor() as u32;
    Some(cap.max(48).min(hz.saturating_sub(1)))
}

/// Minimum frame interval in microseconds to pass to NVIDIA Reflex / Streamline when
/// VRR is active (`0` when VRR is off or monitor refresh is below 48 Hz).
pub(crate) fn reflex_min_interval_us() -> u32 {
    if active_backend() == Backend::None {
        return 0;
    }
    let hz = monitor_hz();
    let Some(cap) = vrr_cap_fps(hz) else {
        return 0;
    };
    (1_000_000u32).saturating_div(cap.max(1))
}

/// Maximum FPS ceiling to pass to AMD Anti-Lag 2 when VRR is active (`0` when inactive).
pub(crate) fn antilag_max_fps() -> u32 {
    if active_backend() == Backend::None {
        return 0;
    }
    vrr_cap_fps(monitor_hz()).unwrap_or(0)
}

/// Live detected refresh rate of the monitor hosting the game window, in Hz (`0` if unknown).
pub fn monitor_hz() -> u32 {
    MONITOR_HZ.load(Ordering::Relaxed)
}

/// Updates live DXGI tearing support and display refresh rate from the window's monitor,
/// plus read-only vendor VRR probes (NVIDIA DRS / AMD ADL). Called when creating or moving
/// the swap chain.
pub(crate) fn observe_display(hwnd_raw: usize, tearing_supported: bool) {
    DXGI_TEARING_OK.store(tearing_supported, Ordering::Relaxed);
    let hz = query_hwnd_refresh_hz(hwnd_raw);
    if let Some(hz) = hz {
        let prev = MONITOR_HZ.swap(hz, Ordering::Relaxed);
        if prev != hz {
            tracing::info!(
                hz,
                tearing_supported,
                vrr_cap = ?vrr_cap_fps(hz),
                mode = mode().as_str(),
                "vrr: detected monitor refresh rate"
            );
            reapply_low_latency_pacing();
        }
    }
    probe_vendor_vrr_once();
}

fn query_hwnd_refresh_hz(hwnd_raw: usize) -> Option<u32> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::Graphics::Gdi::{
            DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, GetMonitorInfoW,
            MONITOR_DEFAULTTONEAREST, MONITORINFOEXW, MonitorFromWindow,
        };
        use windows::Win32::UI::WindowsAndMessaging::IsIconic;
        let hwnd = HWND(hwnd_raw as *mut c_void);
        if hwnd.0.is_null() {
            return None;
        }
        // SAFETY: `MONITORINFOEXW` zeroed with `cbSize` set; valid Win32 calls for `hwnd`.
        unsafe {
            // Minimized / iconic windows can transiently report fallback display modes; preserve last known Hz.
            if IsIconic(hwnd).as_bool() {
                return None;
            }
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            if monitor.0.is_null() {
                return None;
            }
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if !GetMonitorInfoW(monitor, (&raw mut info.monitorInfo)).as_bool() {
                return None;
            }
            let mut dm = DEVMODEW {
                dmSize: size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            if EnumDisplaySettingsW(
                windows::core::PCWSTR(info.szDevice.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut dm,
            )
            .as_bool()
                && dm.dmDisplayFrequency > 1
            {
                return Some(dm.dmDisplayFrequency);
            }
        }
    }
    None
}

fn probe_vendor_vrr_once() {
    static PROBED: OnceLock<()> = OnceLock::new();
    PROBED.get_or_init(|| {
        if crate::vendor::nvidia() {
            let gsync = probe_nvidia_gsync_drs();
            DRIVER_GSYNC.store(if gsync { 2 } else { 1 }, Ordering::Relaxed);
            tracing::info!(gsync_drs_enabled = gsync, "vrr: probed NVIDIA G-SYNC DRS state");
        } else if crate::vendor::amd() {
            let fs = probe_amd_freesync_adl();
            DRIVER_FREESYNC.store(if fs { 2 } else { 1 }, Ordering::Relaxed);
            tracing::info!(freesync_adl_active = fs, "vrr: probed AMD FreeSync ADL state");
        }
    });
}

fn probe_nvidia_gsync_drs() -> bool {
    let Ok(query) = crate::reflex::interface() else {
        return false;
    };
    #[repr(C)]
    struct Setting {
        version: u32,
        id: u32,
        name: [u16; 2048],
        kind: u32,
        place: u32,
        is_current_predefined: u32,
        is_predefined_valid: u32,
        predefined: [u8; 4100],
        current_dword: u32,
        current_rest: [u8; 4096],
    }
    let version = |size: usize| 0x0001_0000 | size as u32;
    // SAFETY: verified NVAPI DRS query ordinals (shared with `nvprofile`), read-only session.
    unsafe {
        let create = query(NVDRS_CREATE_SESSION);
        let destroy = query(NVDRS_DESTROY_SESSION);
        let load = query(NVDRS_LOAD_SETTINGS);
        let base_prof = query(NVDRS_GET_BASE_PROFILE);
        let get = query(NVDRS_GET_SETTING);
        if [create, destroy, load, base_prof, get].iter().any(|p| p.is_null()) {
            return true; // NVAPI present without readable DRS; assume DXGI VRR capability.
        }
        type CreateFn = unsafe extern "C" fn(*mut *mut c_void) -> i32;
        type SessionFn = unsafe extern "C" fn(*mut c_void) -> i32;
        type BaseFn = unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> i32;
        type GetFn = unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut Setting) -> i32;

        let mut session = std::ptr::null_mut();
        if std::mem::transmute::<_, CreateFn>(create)(&mut session) != 0 || session.is_null() {
            return true;
        }
        let ok = (|| {
            if std::mem::transmute::<_, SessionFn>(load)(session) != 0 {
                return true;
            }
            let mut profile = std::ptr::null_mut();
            if std::mem::transmute::<_, BaseFn>(base_prof)(session, &mut profile) != 0 || profile.is_null() {
                return true;
            }
            let mut setting: Setting = std::mem::zeroed();
            setting.version = version(size_of::<Setting>());
            let status = std::mem::transmute::<_, GetFn>(get)(session, profile, NVDRS_VRR_MODE_ID, &mut setting);
            if status != 0 {
                // Default G-SYNC driver policy when no explicit override exists is active on VRR displays.
                return true;
            }
            setting.current_dword != 0
        })();
        let _ = std::mem::transmute::<_, SessionFn>(destroy)(session);
        ok
    }
}

fn probe_amd_freesync_adl() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::FreeLibrary;
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        let name: Vec<u16> = "atiadlxx.dll\0".encode_utf16().collect();
        // SAFETY: optional read-only probe of AMD Display Library (`atiadlxx.dll`).
        let module = unsafe { LoadLibraryW(name.as_ptr()) };
        if module.is_null() {
            return true; // Modern Adrenalin / DXGI VRR works without legacy ADL loaded.
        }
        let has_fs = unsafe { GetProcAddress(module, c"ADL2_Display_FreeSyncCap_Get".as_ptr().cast()) }.is_some()
            || unsafe { GetProcAddress(module, c"ADL2_Display_FreeSyncState_Get".as_ptr().cast()) }.is_some();
        unsafe { FreeLibrary(module) };
        has_fs
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Resolves which VRR backend is active right now for the F9 overlay and low-latency pacing.
pub fn active_backend() -> Backend {
    let m = mode();
    if m == Mode::Off {
        return Backend::None;
    }
    let tearing_ok = DXGI_TEARING_OK.load(Ordering::Relaxed);
    if !tearing_ok {
        return Backend::None;
    }
    match m {
        Mode::Gsync => {
            if crate::vendor::nvidia() && DRIVER_GSYNC.load(Ordering::Relaxed) != 1 {
                Backend::Gsync
            } else {
                Backend::AdaptiveSync
            }
        }
        Mode::Freesync => {
            if crate::vendor::amd() && DRIVER_FREESYNC.load(Ordering::Relaxed) != 1 {
                Backend::FreeSync
            } else {
                Backend::AdaptiveSync
            }
        }
        Mode::Auto => {
            if crate::vendor::nvidia() && DRIVER_GSYNC.load(Ordering::Relaxed) != 1 {
                Backend::Gsync
            } else if crate::vendor::amd() && DRIVER_FREESYNC.load(Ordering::Relaxed) != 1 {
                Backend::FreeSync
            } else {
                Backend::AdaptiveSync
            }
        }
        Mode::Off => Backend::None,
    }
}

/// Short value formatted for the F9 performance overlay (<= 18 chars so `"Sync"` fits 30 cols).
#[allow(dead_code)]
pub(crate) fn overlay_label() -> String {
    let backend = active_backend();
    let hz = monitor_hz();
    if backend == Backend::None {
        return if crate::host::vsync_requested() {
            "VSync".to_owned()
        } else {
            "Off".to_owned()
        };
    }
    let tag = match backend {
        Backend::Gsync => "G-SYNC",
        Backend::FreeSync => "FreeSync",
        Backend::AdaptiveSync => "VRR",
        Backend::None => "Off",
    };
    if let Some(cap) = vrr_cap_fps(hz) {
        if hz != cap {
            return format!("{tag} {hz}Hz ({cap})");
        }
        return format!("{tag} {hz}Hz");
    }
    if hz > 0 {
        format!("{tag} {hz}Hz")
    } else {
        tag.to_owned()
    }
}

/// Human-readable VRR status shown in the F10 settings menu.
pub fn status() -> String {
    let m = mode();
    if m == Mode::Off {
        return "VRR Disabled (Off).".to_owned();
    }
    let hz = monitor_hz();
    let tearing_ok = DXGI_TEARING_OK.load(Ordering::Relaxed);
    let backend = active_backend();
    if !tearing_ok {
        return "DXGI flip-model tearing unavailable on this adapter/display.".to_owned();
    }
    let name = match backend {
        Backend::Gsync => "NVIDIA G-SYNC",
        Backend::FreeSync => "AMD FreeSync",
        Backend::AdaptiveSync => "Adaptive Sync VRR",
        Backend::None => "Off",
    };
    match (hz, vrr_cap_fps(hz)) {
        (h, Some(cap)) if h > 0 => format!(
            "{name} active at {h} Hz (low-latency VRR ceiling {cap} fps)."
        ),
        (h, None) if h > 0 => format!("{name} tearing enabled ({h} Hz display below 48 Hz VRR floor)."),
        _ => format!("{name} ready (awaiting window monitor query)."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vrr_ceiling_keeps_fps_cleanly_inside_refresh_window() {
        assert_eq!(vrr_cap_fps(30), None);
        assert_eq!(vrr_cap_fps(47), None);
        assert_eq!(vrr_cap_fps(60), Some(58));
        assert_eq!(vrr_cap_fps(120), Some(116));
        assert_eq!(vrr_cap_fps(144), Some(138));
        assert_eq!(vrr_cap_fps(165), Some(157));
        assert_eq!(vrr_cap_fps(240), Some(224));
        assert_eq!(vrr_cap_fps(360), Some(324));
    }

    #[test]
    fn overlay_label_fits_thirty_column_panel() {
        MONITOR_HZ.store(360, Ordering::Relaxed);
        DXGI_TEARING_OK.store(true, Ordering::Relaxed);
        WANTED_MODE.store(Mode::Freesync as u8, Ordering::Relaxed);
        let label = overlay_label();
        assert!("Sync ".len() + label.len() <= 30, "label too wide: {label}");
        WANTED_MODE.store(Mode::Auto as u8, Ordering::Relaxed);
        MONITOR_HZ.store(0, Ordering::Relaxed);
        DXGI_TEARING_OK.store(false, Ordering::Relaxed);
    }

    #[test]
    fn mode_parsing_covers_all_variants() {
        assert_eq!(Mode::parse("auto"), Some(Mode::Auto));
        assert_eq!(Mode::parse("g-sync"), Some(Mode::Gsync));
        assert_eq!(Mode::parse("FreeSync"), Some(Mode::Freesync));
        assert_eq!(Mode::parse("off"), Some(Mode::Off));
        assert_eq!(Mode::parse("unknown"), None);
    }
}
