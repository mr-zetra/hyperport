use serde::Serialize;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hardware {
    pub gpu: Option<String>,
    pub arch: String,
    pub vendor_id: Option<u32>,
    pub vram_bytes: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_height: Option<u32>,
    pub logical_cores: usize,
    pub os: String,
    pub driver: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform_label: Option<String>,
}

fn detect_platform_label() -> String {
    let arch = std::env::consts::ARCH;
    let wine = {
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn GetModuleHandleA(lp_module_name: *const u8) -> *mut core::ffi::c_void;
                fn GetProcAddress(h_module: *mut core::ffi::c_void, lp_proc_name: *const u8) -> *mut core::ffi::c_void;
            }
            // SAFETY: null-terminated ASCII static literals.
            unsafe {
                let ntdll = GetModuleHandleA(c"ntdll.dll".as_ptr().cast());
                !ntdll.is_null() && !GetProcAddress(ntdll, c"wine_get_version".as_ptr().cast()).is_null()
            }
        }
        #[cfg(not(windows))]
        {
            false
        }
    };
    if wine {
        "Linux / Proton (Experimental)".to_owned()
    } else if cfg!(target_os = "windows") && arch == "aarch64" {
        "Windows ARM64 (Experimental)".to_owned()
    } else if cfg!(target_os = "windows") && arch == "x86_64" {
        "Windows x64".to_owned()
    } else if cfg!(target_os = "linux") {
        format!("Linux {arch} (Experimental)")
    } else {
        format!("{} {arch} (Experimental)", std::env::consts::OS)
    }
}

pub(crate) fn ultrawide_display(ultrawide: bool, display: Option<(u32, u32)>) -> Option<(u32, u32)> {
    display.filter(|(width, height)| {
        ultrawide && (640..=7680).contains(width) && (360..=4320).contains(height)
    })
}

pub(crate) fn auto_output(console: &str, ultrawide: bool, display: Option<(u32, u32)>) -> String {
    match ultrawide_display(ultrawide, display) {
        Some((width, height)) => format!("{width}x{height}"),
        None => default_resolution(console, display).into(),
    }
}

pub(crate) fn default_resolution(console: &str, display: Option<(u32, u32)>) -> &'static str {
    let x = console == "series-x";
    let Some((width, height)) = display else {
        return if x { "3840x2160" } else { "1920x1080" };
    };
    let cap = if x { 3840 * 2400 } else { 2560 * 1440 };
    crate::settings::SETTINGS
        .iter()
        .find(|def| def.key == "resolution")
        .unwrap()
        .choices
        .iter()
        .filter_map(|choice| {
            let (w, h) = choice.text.split_once('x')?;
            let (w, h) = (w.parse::<u32>().ok()?, h.parse::<u32>().ok()?);
            let same_aspect = u64::from(w) * u64::from(height) == u64::from(h) * u64::from(width);
            (w <= width && h <= height && w * h <= cap).then_some(((same_aspect, w * h), choice.text))
        })
        .max_by_key(|&(rank, _)| rank)
        .map_or("1280x720", |(_, size)| size)
}

#[cfg(windows)]
pub(crate) fn primary_display() -> Option<(u32, u32)> {
    #[repr(C)]
    struct DevModeW {
        dm_device_name: [u16; 32],
        dm_spec_version: u16,
        dm_driver_version: u16,
        dm_size: u16,
        dm_driver_extra: u16,
        dm_fields: u32,
        _union: [u8; 16],
        dm_color: i16,
        dm_duplex: i16,
        dm_y_resolution: i16,
        dm_tt_option: i16,
        dm_collate: i16,
        dm_form_name: [u16; 32],
        dm_log_pixels: u16,
        dm_bits_per_pel: u32,
        dm_pels_width: u32,
        dm_pels_height: u32,
        dm_display_flags: u32,
        dm_display_frequency: u32,
        dm_icm_method: u32,
        dm_icm_intent: u32,
        dm_media_type: u32,
        dm_dither_type: u32,
        dm_reserved1: u32,
        dm_reserved2: u32,
        dm_panning_width: u32,
        dm_panning_height: u32,
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumDisplaySettingsW(device_name: *const u16, mode_num: u32, dev_mode: *mut DevModeW) -> i32;
    }
    const ENUM_CURRENT_SETTINGS: u32 = u32::MAX;
    let mut mode: DevModeW = unsafe { std::mem::zeroed() };
    mode.dm_size = std::mem::size_of::<DevModeW>() as u16;
    // SAFETY: EnumDisplaySettingsW writes current primary display dimensions into the sized struct.
    let ok = unsafe { EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut mode) };
    (ok != 0 && mode.dm_pels_width > 0 && mode.dm_pels_height > 0)
        .then_some((mode.dm_pels_width, mode.dm_pels_height))
}

#[cfg(not(windows))]
pub(crate) fn primary_display() -> Option<(u32, u32)> {
    None
}

pub(crate) fn architecture(name: Option<&str>) -> String {
    adapter_family(name.unwrap_or_default()).into()
}

// Keep this classifier in sync with larp-gpu's overlay/advisor.rs.
fn adapter_family(adapter: &str) -> &'static str {
    let lower = adapter.trim_end_matches('\0').to_ascii_lowercase();
    if lower.contains("rtx") {
        for word in lower.split_ascii_whitespace() {
            match word {
                "blackwell" => return "blackwell",
                "ada" => return "ada",
                "quadro" => return "turing",
                _ => {}
            }
        }
    }
    if let Some((_, suffix)) = lower.split_once("rx") {
        let model = suffix.trim_start().as_bytes();
        if model.iter().take_while(|b| b.is_ascii_digit()).count() == 4 {
            return match model[0] {
                b'5' => "rdna1",
                b'6' => "rdna2",
                b'7' => "rdna3",
                b'9' => "rdna4",
                _ => "unknown",
            };
        }
    }
    let name = lower.replace(' ', "").replace("(tm)", "").replace("(r)", "");
    for (model, arch) in [
        ("titanrtx", "turing"),
        ("rtxa", "ampere"),
        ("rtx2050", "ampere"),
        ("rtx20", "turing"),
        ("gtx16", "turing"),
        ("gtx10", "pascal"),
        ("gtx9", "maxwell"),
        ("rtx30", "ampere"),
        ("rtx40", "ada"),
        ("rtx50", "blackwell"),
        ("rx590", "polaris"),
        ("rx580", "polaris"),
        ("rx570", "polaris"),
        ("rx560", "polaris"),
        ("rx550", "polaris"),
        ("rx480", "polaris"),
        ("rx470", "polaris"),
        ("radeonvii", "vega"),
        ("rxvega", "vega"),
        ("vegagraphics", "vega"),
        ("radeon780m", "rdna3"),
        ("radeon760m", "rdna3"),
        ("radeon880m", "rdna3"),
        ("radeon890m", "rdna3"),
        ("radeon680m", "rdna2"),
        ("radeon660m", "rdna2"),
        ("intelarc", "arc"),
        ("irisxe", "xe"),
        ("uhdgraphics", "uhd"),
        ("hdgraphics", "uhd"),
    ] {
        if name.contains(model) {
            return arch;
        }
    }
    if name.contains("geforcegtx") {
        return "geforce";
    }
    "unknown"
}

fn format_driver(vendor_id: u32, umd: i64) -> String {
    let v = umd as u64;
    let a = (v >> 48) & 0xffff;
    let b = (v >> 32) & 0xffff;
    let c = (v >> 16) & 0xffff;
    let d = v & 0xffff;
    if vendor_id == 0x10de {
        let joined = c * 10000 + d;
        let minor = joined % 100;
        let major = (joined / 100) % 1000;
        format!("{major}.{minor:02}")
    } else {
        format!("{a}.{b}.{c}.{d}")
    }
}

#[cfg(windows)]
pub fn detect() -> Hardware {
    use windows::{
        Wdk::System::SystemServices::RtlGetVersion,
        Win32::{
            Graphics::Dxgi::{
                CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
                DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE, IDXGIAdapter1, IDXGIDevice, IDXGIFactory1,
                IDXGIFactory6,
            },
            System::SystemInformation::OSVERSIONINFOW,
        },
        core::Interface,
    };

    let mut version = OSVERSIONINFOW {
        dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    let chosen = unsafe {
        CreateDXGIFactory1::<IDXGIFactory1>()
            .ok()
            .and_then(|factory| {
                let preferred = factory.cast::<IDXGIFactory6>().ok();
                let mut candidates: Vec<_> = (0..)
                    .map_while(|index| {
                        preferred
                            .as_ref()
                            .map_or_else(
                                || factory.EnumAdapters1(index),
                                |f| {
                                    f.EnumAdapterByGpuPreference::<IDXGIAdapter1>(
                                        index,
                                        DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
                                    )
                                },
                            )
                            .ok()
                    })
                    .filter_map(|adapter| adapter.GetDesc1().ok().map(|desc| (adapter, desc)))
                    .filter(|(_, desc)| desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0)
                    .collect();
                if let Some(gpu) = candidates
                    .iter()
                    .filter(|(_, d)| matches!(d.VendorId, 0x10de | 0x1002 | 0x8086))
                    .max_by_key(|(_, d)| d.DedicatedVideoMemory)
                    .cloned()
                {
                    Some(gpu)
                } else {
                    candidates.drain(..).next()
                }
            })
    };
    let (gpu, vendor_id, vram_bytes, driver) = match chosen {
        Some((adapter, desc)) => {
            let name = String::from_utf16_lossy(&desc.Description)
                .trim_end_matches('\0')
                .to_owned();
            let umd = unsafe { adapter.CheckInterfaceSupport(&IDXGIDevice::IID).ok() };
            let driver = umd.map(|v| format_driver(desc.VendorId, v));
            (
                Some(name),
                Some(desc.VendorId),
                Some(desc.DedicatedVideoMemory),
                driver,
            )
        }
        None => (None, None, None, None),
    };
    let os = if unsafe { RtlGetVersion(&mut version) }.is_ok() {
        let name = if version.dwBuildNumber >= 22000 {
            "Windows 11"
        } else {
            "Windows"
        };
        format!(
            "{name} · {}.{}.{}",
            version.dwMajorVersion, version.dwMinorVersion, version.dwBuildNumber
        )
    } else {
        "Windows".into()
    };
    let arch = architecture(gpu.as_deref());
    let display = primary_display();
    Hardware {
        gpu,
        arch,
        vendor_id,
        vram_bytes,
        display_width: display.map(|(w, _)| w),
        display_height: display.map(|(_, h)| h),
        logical_cores: std::thread::available_parallelism().map_or(1, usize::from),
        os,
        driver,
        platform_label: Some(detect_platform_label()),
    }
}

#[cfg(not(windows))]
pub fn detect() -> Hardware {
    Hardware {
        gpu: None,
        arch: "unknown".into(),
        vendor_id: None,
        vram_bytes: None,
        display_width: None,
        display_height: None,
        logical_cores: std::thread::available_parallelism().map_or(1, usize::from),
        os: std::env::consts::OS.to_owned(),
        driver: None,
        platform_label: Some(detect_platform_label()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adapter_names_identify_only_known_families() {
        for (name, arch) in [
            ("GeForce RTX 2080 Ti", "turing"),
            ("NVIDIA GeForce RTX 3070 Laptop GPU", "ampere"),
            ("rtx4060ti", "ada"),
            ("NVIDIA GeForce RTX 5090", "blackwell"),
            ("NVIDIA GeForce GTX 1070", "pascal"),
            ("NVIDIA GeForce GTX 970", "maxwell"),
            ("AMD Radeon RX 5700 XT", "rdna1"),
            ("AMD Radeon RX 580", "polaris"),
            ("AMD Radeon RX 6700 XT", "rdna2"),
            ("Radeon RX 7900XTX", "rdna3"),
            ("RX 9070 XT", "rdna4"),
            ("AMD Radeon(TM) 780M", "rdna3"),
            ("Intel(R) Arc(TM) A770 Graphics", "arc"),
            ("Intel Arc B580", "arc"),
            ("Intel(R) Iris(R) Xe Graphics", "xe"),
            ("Intel UHD Graphics", "uhd"),
            ("GeForce GTX 1660 SUPER", "turing"),
            ("Microsoft Basic Display Adapter", "unknown"),
        ] {
            assert_eq!(architecture(Some(name)), arch, "{name}");
        }
        assert_eq!(architecture(None), "unknown");
    }

    #[test]
    fn auto_resolution_respects_display_aspect_and_console_budget() {
        for (display, s, x) in [
            (None, "1920x1080", "3840x2160"),
            (Some((3840, 2400)), "1920x1200", "3840x2400"),
            (Some((3840, 2160)), "2560x1440", "3840x2160"),
            (Some((3440, 1440)), "2560x1440", "3440x1440"),
            (Some((2880, 1800)), "1920x1200", "2560x1600"),
            (Some((1366, 768)), "1280x720", "1280x720"),
            (Some((1024, 600)), "1280x720", "1280x720"),
        ] {
            assert_eq!(default_resolution("series-s", display), s);
            assert_eq!(default_resolution("series-x", display), x);
            assert_eq!(auto_output("series-s", false, display), s);
            assert_eq!(auto_output("series-x", false, display), x);
        }
    }

    #[test]
    fn auto_ultrawide_output_is_the_display_size() {
        for console in ["series-s", "series-x"] {
            for (w, h) in [(3840, 1600), (5120, 2160), (5120, 1440), (3440, 1440), (2560, 1080), (1920, 1080)] {
                assert_eq!(auto_output(console, true, Some((w, h))), format!("{w}x{h}"));
            }
            for display in [None, Some((7681, 2160)), Some((5120, 4321)), Some((639, 360)), Some((640, 359))] {
                assert_eq!(auto_output(console, true, display), default_resolution(console, display));
            }
        }
    }
}
