// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted for HYPERPORT (Powered by Zetra) from MiniXS (`crates/larp-gpu/src/adapter.rs`),
// adding explicit discrete NVIDIA GeForce selection over integrated GPUs and D3D12 probe reporting.

//! The graphics card the host device is made on.
//!
//! `D3D12CreateDevice` without an adapter takes DXGI's first one. On a
//! machine with an integrated Intel GPU and a discrete NVIDIA GeForce card
//! (e.g. Core i5-14400 + RTX 5060), that can otherwise pick the integrated GPU.
//!
//! Selection policy:
//! - `HYPERPORT_ADAPTER=<index|name>` or `LARP_ADAPTER=<index|name>` overrides selection.
//! - A Windows per-app Graphics Preference (`UserGpuPreferences`) is honored if set.
//! - Otherwise, discrete GPUs (`DXCore IsIntegrated == false`, or non-integrated
//!   hardware adapters across NVIDIA, AMD, and Intel with the highest VRAM)
//!   are preferred over integrated GPUs (`DXCore IsIntegrated` or `< half VRAM`).
//! - Software adapters (Microsoft Basic Render Driver) are never selected.

use std::sync::OnceLock;

use windows::Win32::Foundation::LUID;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::Interface;

/// A card as DXGI lists it (`EnumAdapters1` order).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub vendor: u32,
    pub device_id: u32,
    /// Dedicated video memory in bytes.
    pub dedicated: u64,
    pub shared: u64,
    /// The software rasterizer (or a remote adapter): never picked.
    pub software: bool,
    /// DXCore's `IsIntegrated` for the card; `None` where DXCore does not say.
    pub integrated: Option<bool>,
    pub luid_low: u32,
    pub luid_high: i32,
}

/// Where the device is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pick {
    /// DXGI's first card, as `D3D12CreateDevice` without an adapter takes it.
    Default,
    /// The card at this place of the listed ones.
    Listed(usize),
}

/// Why a card was picked, for the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Why {
    /// `HYPERPORT_ADAPTER` or `LARP_ADAPTER` named it.
    Asked,
    /// Windows has a per-app graphics preference for this program.
    WindowsPreference,
    /// Not more than one hardware card.
    OnlyOne,
    /// Discrete hardware adapter preferred over an integrated or software adapter.
    DiscreteHighPerformance,
    /// The first hardware card of DXGI's high-performance order.
    HighPerformance,
    /// DXGI gave no high-performance order (no `IDXGIFactory6`).
    NoOrder,
    /// Two dedicated cards; DXGI's first kept.
    FirstLooksDedicated,
}

pub(crate) fn asked_card(listed: &[Listed], asked: &str) -> Option<usize> {
    let asked = asked.trim();
    if asked.is_empty() {
        return None;
    }
    if let Ok(at) = asked.parse::<usize>() {
        return listed.get(at).filter(|card| !card.software).map(|_| at);
    }
    let asked = asked.to_lowercase();
    listed
        .iter()
        .position(|card| !card.software && card.name.to_lowercase().contains(&asked))
}

/// Selects the best host adapter, preferring discrete NVIDIA GeForce over integrated GPUs.
pub(crate) fn automatic(
    listed: &[Listed],
    high_performance_first: &[usize],
    windows_preference: bool,
) -> (Pick, Why) {
    if windows_preference {
        return (Pick::Default, Why::WindowsPreference);
    }
    if listed.iter().filter(|card| !card.software).count() <= 1 {
        return (Pick::Default, Why::OnlyOne);
    }
    // Hyperport universal discrete policy: prefer the highest-VRAM discrete
    // GPU across NVIDIA, AMD, and Intel whenever card 0 is software or integrated.
    if let Some((best_idx, best_card)) = listed
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            !c.software
                && c.integrated != Some(true)
                && (crate::vendor::is_nvidia_id(c.vendor) || crate::vendor::is_amd_or_intel_id(c.vendor))
        })
        .max_by_key(|(_, c)| c.dedicated)
    {
        let first = &listed[0];
        if first.software
            || first.integrated == Some(true)
            || (best_idx != 0 && looks_integrated_beside(first, best_card))
        {
            return (
                if best_idx == 0 {
                    Pick::Default
                } else {
                    Pick::Listed(best_idx)
                },
                Why::DiscreteHighPerformance,
            );
        }
    }
    let first = high_performance_first
        .iter()
        .copied()
        .find(|&at| listed.get(at).is_some_and(|card| !card.software));
    match first {
        Some(0) => (Pick::Default, Why::HighPerformance),
        Some(at) if !looks_integrated_beside(&listed[0], &listed[at]) => {
            (Pick::Default, Why::FirstLooksDedicated)
        }
        Some(at) => (Pick::Listed(at), Why::HighPerformance),
        None => (Pick::Default, Why::NoOrder),
    }
}

fn looks_integrated_beside(first: &Listed, faster: &Listed) -> bool {
    first.software
        || first
            .integrated
            .unwrap_or_else(|| first.dedicated.saturating_mul(2) < faster.dedicated)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Picked<A> {
    pub(crate) card: A,
    pub(crate) first: bool,
    pub(crate) asked: bool,
}

#[allow(dead_code)]
pub(crate) fn make_with_fallback<A, T, E: std::fmt::Display>(
    picked: Option<Picked<A>>,
    mut make: impl FnMut(Option<&A>) -> Result<T, E>,
) -> Result<(T, bool), E> {
    let Some(picked) = picked else {
        return make(None).map(|made| (made, false));
    };
    match make(Some(&picked.card)) {
        Ok(made) => Ok((made, false)),
        Err(error) if picked.first => Err(error),
        Err(error) => {
            if picked.asked {
                tracing::warn!(
                    %error,
                    "host adapter: the card named by HYPERPORT_ADAPTER/LARP_ADAPTER failed; trying DXGI's first card"
                );
            } else {
                tracing::warn!(
                    %error,
                    "host adapter: the picked card failed; trying DXGI's first card (set HYPERPORT_ADAPTER to override)"
                );
            }
            make(None).map(|made| (made, true))
        }
    }
}

pub(crate) fn names_a_preference(value: &str) -> bool {
    value.split(';').any(|item| {
        item.split_once('=').is_some_and(|(key, choice)| {
            let (key, choice) = (key.trim(), choice.trim());
            (key.eq_ignore_ascii_case("GpuPreference") && !choice.is_empty() && choice != "0")
                || (key.eq_ignore_ascii_case("SpecificAdapter") && !choice.is_empty())
        })
    })
}

pub(crate) fn chosen() -> Option<Picked<LUID>> {
    static CHOSEN: OnceLock<Option<Picked<LUID>>> = OnceLock::new();
    CHOSEN.get_or_init(choose).clone()
}

pub(crate) fn chosen_adapter() -> Option<Picked<IDXGIAdapter1>> {
    let picked = chosen()?;
    // SAFETY: plain factory and adapter queries.
    let card = unsafe {
        CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0))
            .and_then(|factory| factory.EnumAdapterByLuid::<IDXGIAdapter1>(picked.card))
            .inspect_err(|e| {
                tracing::warn!(error = %e, "host adapter: picked card gone; DXGI's first used");
            })
            .ok()?
    };
    Some(Picked {
        card,
        first: picked.first,
        asked: picked.asked,
    })
}

static MADE_ON: OnceLock<LUID> = OnceLock::new();

#[allow(dead_code)]
pub(crate) fn made_on(luid: LUID, fell_back: bool) {
    let _ = MADE_ON.set(luid);
    if fell_back {
        tracing::warn!("host adapter: Streamline/FG initialized after fallback to default adapter");
    }
}

pub fn device_card() -> Option<(String, LUID)> {
    let made = MADE_ON.get().and_then(|&luid| {
        // SAFETY: plain factory and adapter queries.
        unsafe {
            CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0))
                .and_then(|factory| factory.EnumAdapterByLuid::<IDXGIAdapter1>(luid))
                .ok()
        }
    });
    // SAFETY: plain factory and adapter queries.
    let adapter = match made.or_else(|| chosen_adapter().map(|picked| picked.card)) {
        Some(adapter) => adapter,
        None => unsafe {
            CreateDXGIFactory1::<IDXGIFactory1>()
                .ok()?
                .EnumAdapters1(0)
                .ok()?
        },
    };
    // SAFETY: descriptor of value fields.
    let desc = unsafe { adapter.GetDesc1() }.ok()?;
    Some((name_of(&desc), desc.AdapterLuid))
}

pub(crate) fn name_of(desc: &DXGI_ADAPTER_DESC1) -> String {
    let len = desc
        .Description
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(desc.Description.len());
    String::from_utf16_lossy(&desc.Description[..len])
}

pub(crate) fn is_software_desc(desc: &DXGI_ADAPTER_DESC1) -> bool {
    let flags = (DXGI_ADAPTER_FLAG_SOFTWARE.0 | DXGI_ADAPTER_FLAG_REMOTE.0) as u32;
    desc.Flags & flags != 0 || (desc.VendorId == 0x1414 && desc.DeviceId == 0x8c)
}

fn listed_of(desc: &DXGI_ADAPTER_DESC1, integrated: Option<bool>) -> Listed {
    Listed {
        name: name_of(desc),
        vendor: desc.VendorId,
        device_id: desc.DeviceId,
        dedicated: desc.DedicatedVideoMemory as u64,
        shared: desc.SharedSystemMemory as u64,
        software: is_software_desc(desc),
        integrated,
        luid_low: desc.AdapterLuid.LowPart,
        luid_high: desc.AdapterLuid.HighPart,
    }
}

type DxCoreCreateFactoryFn = unsafe extern "system" fn(
    *const windows::core::GUID,
    *mut *mut std::ffi::c_void,
) -> windows::core::HRESULT;

fn dxcore_create_fn() -> Option<DxCoreCreateFactoryFn> {
    static FN: OnceLock<Option<DxCoreCreateFactoryFn>> = OnceLock::new();
    *FN.get_or_init(|| {
        use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        use windows::core::{s, w};
        // SAFETY: `DXCoreCreateAdapterFactory` signature matches MSDN; module remains loaded.
        unsafe {
            let module = LoadLibraryW(w!("dxcore.dll")).ok()?;
            let proc = GetProcAddress(module, s!("DXCoreCreateAdapterFactory"))?;
            Some(std::mem::transmute::<_, DxCoreCreateFactoryFn>(proc))
        }
    })
}

fn integrated_of(luids: &[LUID]) -> Vec<Option<bool>> {
    use windows::Win32::Graphics::DXCore::{IDXCoreAdapter, IDXCoreAdapterFactory, IsIntegrated};
    // SAFETY: `dxcore_create_fn` returns `DXCoreCreateAdapterFactory`.
    let factory = dxcore_create_fn().and_then(|create| unsafe {
        let mut raw = std::ptr::null_mut();
        create(&IDXCoreAdapterFactory::IID, &mut raw).ok().ok()?;
        (!raw.is_null()).then(|| IDXCoreAdapterFactory::from_raw(raw))
    });
    luids
        .iter()
        .map(|luid| {
            let factory = factory.as_ref()?;
            // SAFETY: LUID lives through the call and property fits in 8 bytes.
            unsafe {
                let adapter: IDXCoreAdapter = factory.GetAdapterByLuid(luid).ok()?;
                if !adapter.IsPropertySupported(IsIntegrated) {
                    return None;
                }
                let size = adapter.GetPropertySize(IsIntegrated).ok()?;
                let mut value = [0u8; 8];
                if size == 0 || size > value.len() {
                    return None;
                }
                adapter
                    .GetProperty(IsIntegrated, size, value.as_mut_ptr().cast())
                    .ok()?;
                Some(value[..size].iter().any(|&b| b != 0))
            }
        })
        .collect()
}

fn same(a: LUID, b: LUID) -> bool {
    a.LowPart == b.LowPart && a.HighPart == b.HighPart
}

/// Enumerates all DXGI adapters with DXCore integrated status for diagnostics.
pub fn enumerate_adapters() -> Vec<Listed> {
    // SAFETY: plain DXGI factory and adapter enumeration.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return Vec::new();
        };
        let mut descs = Vec::new();
        while let Ok(adapter) = factory.EnumAdapters1(descs.len() as u32) {
            let Ok(desc) = adapter.GetDesc1() else { break };
            descs.push(desc);
        }
        let luids: Vec<LUID> = descs.iter().map(|desc| desc.AdapterLuid).collect();
        let integrated = integrated_of(&luids);
        descs
            .iter()
            .zip(integrated)
            .map(|(desc, i)| listed_of(desc, i))
            .collect()
    }
}

/// Selects the primary discrete NVIDIA GeForce adapter if available.
pub fn select_geforce() -> Option<Listed> {
    let adapters = enumerate_adapters();
    adapters
        .into_iter()
        .filter(|a| !a.software && crate::vendor::is_nvidia_id(a.vendor) && a.integrated != Some(true))
        .max_by_key(|a| a.dedicated)
}

/// Selects the highest-VRAM discrete non-software GPU across all supported vendors (NVIDIA, AMD, Intel).
pub fn select_best_gpu() -> Option<Listed> {
    let adapters = enumerate_adapters();
    let discrete = |a: &Listed| !a.software && a.integrated != Some(true);
    adapters
        .iter()
        .filter(|a| {
            discrete(a)
                && (crate::vendor::is_nvidia_id(a.vendor) || crate::vendor::is_amd_or_intel_id(a.vendor))
        })
        .max_by_key(|a| a.dedicated)
        .or_else(|| adapters.iter().filter(|a| !a.software).max_by_key(|a| a.dedicated))
        .cloned()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct D3d12Capabilities {
    pub feature_level_12_1: bool,
    pub shader_model_6_6: bool,
    pub binding_tier_3: bool,
    pub wave_lane_min: u32,
    pub wave_lane_max: u32,
    pub raytracing_tier: u32,
    pub gpu_upload_heap_supported: bool,
}

/// Probes D3D12 feature level, Shader Model 6.6, Resource Binding Tier 3,
/// wave lane count, and DXR support on the adapter identified by `luid_low`/`luid_high`.
pub fn probe_nvidia_d3d12(luid_low: u32, luid_high: i32) -> Option<D3d12Capabilities> {
    use windows::Win32::Graphics::Direct3D::{D3D_FEATURE_LEVEL_12_0, D3D_FEATURE_LEVEL_12_1};
    use windows::Win32::Graphics::Direct3D12::*;

    // SAFETY: read-only DXGI and D3D12 capability query on the selected adapter.
    unsafe {
        let factory = CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0)).ok()?;
        let adapter = factory
            .EnumAdapterByLuid::<IDXGIAdapter1>(LUID {
                LowPart: luid_low,
                HighPart: luid_high,
            })
            .ok()?;
        let mut device: Option<ID3D12Device> = None;
        D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_12_0, &mut device).ok()?;
        let device = device?;

        let mut fl12_1 = false;
        let levels = [D3D_FEATURE_LEVEL_12_0, D3D_FEATURE_LEVEL_12_1];
        let mut fl_data = D3D12_FEATURE_DATA_FEATURE_LEVELS {
            NumFeatureLevels: levels.len() as u32,
            pFeatureLevelsRequested: levels.as_ptr(),
            MaxSupportedFeatureLevel: D3D_FEATURE_LEVEL_12_0,
        };
        if device
            .CheckFeatureSupport(
                D3D12_FEATURE_FEATURE_LEVELS,
                (&raw mut fl_data).cast(),
                size_of_val(&fl_data) as u32,
            )
            .is_ok()
        {
            fl12_1 = fl_data.MaxSupportedFeatureLevel.0 >= D3D_FEATURE_LEVEL_12_1.0;
        }

        let mut sm = D3D12_FEATURE_DATA_SHADER_MODEL {
            HighestShaderModel: D3D_SHADER_MODEL_6_6,
        };
        let shader_model_6_6 = device
            .CheckFeatureSupport(
                D3D12_FEATURE_SHADER_MODEL,
                (&raw mut sm).cast(),
                size_of_val(&sm) as u32,
            )
            .is_ok()
            && sm.HighestShaderModel.0 >= D3D_SHADER_MODEL_6_6.0;

        let mut opts = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
        let binding_tier_3 = device
            .CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS,
                (&raw mut opts).cast(),
                size_of_val(&opts) as u32,
            )
            .is_ok()
            && opts.ResourceBindingTier.0 >= D3D12_RESOURCE_BINDING_TIER_3.0;

        let mut opts1 = D3D12_FEATURE_DATA_D3D12_OPTIONS1::default();
        let (wave_lane_min, wave_lane_max) = if device
            .CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS1,
                (&raw mut opts1).cast(),
                size_of_val(&opts1) as u32,
            )
            .is_ok()
        {
            (opts1.WaveLaneCountMin, opts1.WaveLaneCountMax)
        } else {
            (0, 0)
        };

        let mut opts5 = D3D12_FEATURE_DATA_D3D12_OPTIONS5::default();
        let raytracing_tier = if device
            .CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS5,
                (&raw mut opts5).cast(),
                size_of_val(&opts5) as u32,
            )
            .is_ok()
        {
            opts5.RaytracingTier.0 as u32
        } else {
            0
        };

        let mut opts16 = D3D12_FEATURE_DATA_D3D12_OPTIONS16::default();
        let gpu_upload_heap_supported = device
            .CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS16,
                (&raw mut opts16).cast(),
                size_of_val(&opts16) as u32,
            )
            .is_ok()
            && opts16.GPUUploadHeapSupported.as_bool();

        Some(D3d12Capabilities {
            feature_level_12_1: fl12_1,
            shader_model_6_6,
            binding_tier_3,
            wave_lane_min,
            wave_lane_max,
            raytracing_tier,
            gpu_upload_heap_supported,
        })
    }
}

fn choose() -> Option<Picked<LUID>> {
    if crate::host::on_wine() {
        return None;
    }
    // SAFETY: plain factory and adapter queries.
    let (listed, luids, order) = unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut descs = Vec::new();
        while let Ok(adapter) = factory.EnumAdapters1(descs.len() as u32) {
            let Ok(desc) = adapter.GetDesc1() else { break };
            descs.push(desc);
        }
        let luids: Vec<LUID> = descs.iter().map(|desc| desc.AdapterLuid).collect();
        let integrated = integrated_of(&luids);
        let listed: Vec<Listed> = descs
            .iter()
            .zip(integrated)
            .map(|(desc, i)| listed_of(desc, i))
            .collect();
        let mut order = Vec::new();
        if let Ok(factory) = factory.cast::<IDXGIFactory6>() {
            let mut at = 0;
            while let Ok(adapter) = factory.EnumAdapterByGpuPreference::<IDXGIAdapter1>(
                at,
                DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
            ) {
                at += 1;
                let Ok(desc) = adapter.GetDesc1() else { break };
                if let Some(place) = luids.iter().position(|&l| same(l, desc.AdapterLuid)) {
                    order.push(place);
                }
            }
        }
        (listed, luids, order)
    };
    for (at, card) in listed.iter().enumerate() {
        tracing::info!(
            at,
            name = %card.name,
            vendor = format_args!("{:#06x}", card.vendor),
            dedicated_mb = card.dedicated >> 20,
            software = card.software,
            integrated = ?card.integrated,
            "host adapters: listed"
        );
    }
    let asked = std::env::var("HYPERPORT_ADAPTER")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| {
            std::env::var("LARP_ADAPTER")
                .ok()
                .filter(|v| !v.trim().is_empty())
        });
    let mut pick = None;
    if let Some(asked) = &asked {
        match asked_card(&listed, asked) {
            Some(at) => pick = Some((Pick::Listed(at), Why::Asked)),
            None => tracing::warn!(
                asked = %asked,
                "host adapter: HYPERPORT_ADAPTER/LARP_ADAPTER names no hardware card listed; falling back"
            ),
        }
    }
    let (pick, why) = pick.unwrap_or_else(|| automatic(&listed, &order, windows_preference()));
    let at = match pick {
        Pick::Default => 0,
        Pick::Listed(at) => at,
    };
    if let Some(card) = listed.get(at) {
        tracing::info!(
            at,
            name = %card.name,
            vendor = format_args!("{:#06x}", card.vendor),
            dedicated_mb = card.dedicated >> 20,
            why = ?why,
            "host adapter: the device is made on this card (set HYPERPORT_ADAPTER to override)"
        );
    }
    match pick {
        Pick::Default => None,
        Pick::Listed(at) => luids.get(at).map(|&card| Picked {
            card,
            first: at == 0,
            asked: why == Why::Asked,
        }),
    }
}

fn windows_preference() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let wide = |s: &std::ffi::OsStr| -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        s.encode_wide().chain(std::iter::once(0)).collect()
    };
    let key = wide(std::ffi::OsStr::new(
        r"Software\Microsoft\DirectX\UserGpuPreferences",
    ));
    let value = wide(exe.as_os_str());
    let mut buffer = vec![0u16; 512];
    let mut bytes = (buffer.len() * 2) as u32;
    // SAFETY: terminated strings and buffer sized in `bytes`.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != 0 {
        return false;
    }
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    let text = String::from_utf16_lossy(&buffer[..len]);
    let named = names_a_preference(&text);
    if named {
        tracing::info!(preference = %text, "host adapter: Windows' preference followed");
    }
    named
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, vendor: u32, dedicated_mb: u64) -> Listed {
        Listed {
            name: name.to_owned(),
            vendor,
            device_id: 0,
            dedicated: dedicated_mb << 20,
            shared: 0,
            software: false,
            integrated: None,
            luid_low: 0,
            luid_high: 0,
        }
    }

    fn picked(card: &'static str, first: bool) -> Picked<&'static str> {
        Picked {
            card,
            first,
            asked: true,
        }
    }

    fn basic_render() -> Listed {
        Listed {
            software: true,
            ..card("Microsoft Basic Render Driver", 0x1414, 0)
        }
    }

    fn hybrid() -> Vec<Listed> {
        vec![
            card("Intel(R) UHD Graphics 730", crate::vendor::INTEL, 128),
            card("NVIDIA GeForce RTX 5060", crate::vendor::NVIDIA, 8192),
            basic_render(),
        ]
    }

    #[test]
    fn hybrid_intel_nvidia_prefers_geforce() {
        assert_eq!(
            automatic(&hybrid(), &[1, 0, 2], false),
            (Pick::Listed(1), Why::DiscreteHighPerformance)
        );
    }

    #[test]
    fn hybrid_intel_radeon_prefers_discrete_radeon() {
        let amd_rig = vec![
            card("Intel(R) UHD Graphics 730", crate::vendor::INTEL, 128),
            card("AMD Radeon RX 9070 XT", crate::vendor::AMD, 16384),
            basic_render(),
        ];
        assert_eq!(
            automatic(&amd_rig, &[1, 0, 2], false),
            (Pick::Listed(1), Why::DiscreteHighPerformance)
        );
    }

    #[test]
    fn windows_per_app_preference_is_followed() {
        assert_eq!(
            automatic(&hybrid(), &[1, 0, 2], true),
            (Pick::Default, Why::WindowsPreference)
        );
    }

    #[test]
    fn one_hardware_card_keeps_the_default() {
        let one = vec![
            card("NVIDIA GeForce RTX 5060", crate::vendor::NVIDIA, 8192),
            basic_render(),
        ];
        assert_eq!(
            automatic(&one, &[0, 1], false),
            (Pick::Default, Why::OnlyOne)
        );
        assert_eq!(automatic(&[], &[], false), (Pick::Default, Why::OnlyOne));
    }

    #[test]
    fn first_card_already_nvidia_keeps_default() {
        let listed = vec![
            card("NVIDIA GeForce RTX 5060", crate::vendor::NVIDIA, 8192),
            card("Intel(R) UHD Graphics 730", crate::vendor::INTEL, 128),
        ];
        assert_eq!(
            automatic(&listed, &[0, 1], false),
            (Pick::Default, Why::HighPerformance)
        );
    }

    #[test]
    fn software_adapter_is_never_picked() {
        assert_eq!(
            automatic(&hybrid(), &[2, 1, 0], false),
            (Pick::Listed(1), Why::DiscreteHighPerformance)
        );
        assert_eq!(asked_card(&hybrid(), "2"), None);
        assert_eq!(asked_card(&hybrid(), "basic render"), None);
    }

    #[test]
    fn adapter_lookup_by_index_or_name() {
        let listed = hybrid();
        assert_eq!(asked_card(&listed, "0"), Some(0));
        assert_eq!(asked_card(&listed, " 1 "), Some(1));
        assert_eq!(asked_card(&listed, "rtx 5060"), Some(1));
        assert_eq!(asked_card(&listed, "uhd"), Some(0));
        assert_eq!(asked_card(&listed, "7"), None);
        assert_eq!(asked_card(&listed, "  "), None);
    }

    #[test]
    fn user_gpu_preferences_values() {
        assert!(names_a_preference("GpuPreference=2;"));
        assert!(names_a_preference("SwapEffectUpgradeEnable=1;GpuPreference=1;"));
        assert!(!names_a_preference("GpuPreference=0;"));
        assert!(!names_a_preference(""));
    }

    #[test]
    fn picked_card_that_fails_falls_back_to_default() {
        let mut tried = Vec::new();
        let made = make_with_fallback(Some(picked("dGPU", false)), |card: Option<&&str>| {
            tried.push(card.copied());
            match card {
                Some(_) => Err("no enhanced barriers"),
                None => Ok("device on DXGI's first card"),
            }
        });
        assert_eq!(made, Ok(("device on DXGI's first card", true)));
        assert_eq!(tried, [Some("dGPU"), None]);
    }
}
