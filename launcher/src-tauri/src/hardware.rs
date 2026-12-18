use serde::Serialize;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hardware {
    pub gpu: Option<String>,
    pub arch: String,
    pub vendor_id: Option<u32>,
    pub vram_bytes: Option<usize>,
    pub logical_cores: usize,
    pub os: String,
    pub driver: Option<String>,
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
                b'6' => "rdna2",
                b'7' => "rdna3",
                b'9' => "rdna4",
                _ => "unknown",
            };
        }
    }
    let name = lower.replace(' ', "");
    for (model, arch) in [
        ("titanrtx", "turing"),
        ("rtxa", "ampere"),
        ("rtx2050", "ampere"),
        ("rtx20", "turing"),
        ("gtx16", "turing"),
        ("rtx30", "ampere"),
        ("rtx40", "ada"),
        ("rtx50", "blackwell"),
        ("intel(r)arc", "arc"),
        ("intelarc", "arc"),
    ] {
        if name.contains(model) {
            return arch;
        }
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
                if let Some(nv) = candidates
                    .iter()
                    .filter(|(_, d)| d.VendorId == 0x10de)
                    .max_by_key(|(_, d)| d.DedicatedVideoMemory)
                    .cloned()
                {
                    Some(nv)
                } else if let Some(gpu) = candidates
                    .iter()
                    .filter(|(_, d)| matches!(d.VendorId, 0x1002 | 0x8086))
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
    Hardware {
        gpu,
        arch,
        vendor_id,
        vram_bytes,
        logical_cores: std::thread::available_parallelism().map_or(1, usize::from),
        os,
        driver,
    }
}

#[cfg(not(windows))]
pub fn detect() -> Hardware {
    Hardware {
        gpu: None,
        arch: "unknown".into(),
        vendor_id: None,
        vram_bytes: None,
        logical_cores: std::thread::available_parallelism().map_or(1, usize::from),
        os: std::env::consts::OS.to_owned(),
        driver: None,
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
            ("AMD Radeon RX 6700 XT", "rdna2"),
            ("Radeon RX 7900XTX", "rdna3"),
            ("RX 9070 XT", "rdna4"),
            ("Intel(R) Arc(TM) A770 Graphics", "arc"),
            ("Intel Arc B580", "arc"),
            ("Intel UHD Graphics", "unknown"),
            ("GeForce GTX 1660 SUPER", "turing"),
        ] {
            assert_eq!(architecture(Some(name)), arch, "{name}");
        }
        assert_eq!(architecture(None), "unknown");
    }
}
