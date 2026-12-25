//! Intel D3D12 extension support for typed 64-bit atomics emulation on Arc
//! A-series GPUs (`0x56xx`, `LARP_ARC_ATOMIC64=1`). Only `image_atomic_umax`
//! pipelines are permitted when emulated; other 64-bit typed image atomics are
//! refused cleanly.

use std::ffi::{CStr, c_void};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
use windows::Win32::Graphics::Direct3D12::{
    D3D12_FEATURE_D3D12_OPTIONS9, D3D12_FEATURE_DATA_D3D12_OPTIONS9, D3D12CreateDevice, ID3D12Device,
};
use windows::Win32::Graphics::Dxgi::{DXGI_ADAPTER_DESC1, IDXGIAdapter1};
use windows::core::{HRESULT, Interface};
use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR,
    LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};

const SWITCH: &str = "LARP_ARC_ATOMIC64";

fn a_series(device: u32) -> bool {
    device & 0xff00 == 0x5600
}

fn typed_atomic64_for(env: Option<&str>, vendor: u32, device: u32, native: bool) -> bool {
    let asked = env
        .map(|v| v.trim().to_ascii_lowercase())
        .is_some_and(|v| matches!(v.as_str(), "1" | "on" | "true" | "yes"));
    asked && crate::vendor::is_intel_id(vendor) && native && a_series(device)
}

#[allow(dead_code)]
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
struct ExtensionVersion {
    hw_feature_level: u32,
    api_version: u32,
    revision: u32,
}

#[allow(dead_code)]
#[repr(C)]
#[derive(Clone, Copy)]
struct DeviceInfo {
    gpu_max_freq: u32,
    gpu_min_freq: u32,
    gt_generation: u32,
    eu_count: u32,
    package_tdp: u32,
    max_fill_rate: u32,
    gt_generation_name: [u16; 64],
}

#[allow(dead_code)]
#[repr(C)]
#[derive(Clone, Copy)]
struct DeviceInfo1 {
    base: DeviceInfo,
    gmd_id: u32,
    xe_cores_count: u32,
}

#[allow(dead_code)]
#[repr(C)]
struct ExtensionInfo<D> {
    requested_extension_version: ExtensionVersion,
    intel_device_info: D,
    device_driver_desc: *const u16,
    device_driver_version: *const u16,
    device_driver_build_number: u32,
}

#[allow(dead_code)]
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct AppInfoVersion {
    major: u32,
    minor: u32,
    patch: u32,
    reserved: u32,
}

#[allow(dead_code)]
#[repr(C)]
struct ExtensionAppInfo1 {
    application_name: *const u16,
    application_version: AppInfoVersion,
    engine_name: *const u16,
    engine_version: AppInfoVersion,
}

#[repr(C)]
struct Feature {
    emulated_typed_64bit_atomics: i32,
}

#[repr(C)]
struct Context {
    _opaque: [u8; 0],
}

type GetSupportedVersions =
    unsafe extern "system" fn(device: *mut c_void, versions: *mut ExtensionVersion, count: *mut u32) -> HRESULT;
type CreateContext<D> = unsafe extern "system" fn(
    device: *mut c_void,
    context: *mut *mut Context,
    info: *mut ExtensionInfo<D>,
    app: *const ExtensionAppInfo1,
) -> HRESULT;
type DestroyContext = unsafe extern "system" fn(context: *mut *mut Context) -> HRESULT;
type SetFeatureSupport = unsafe extern "system" fn(context: *mut Context, feature: *const Feature) -> HRESULT;

const DRIVERS: [&str; 3] = ["igd12umd64.dll", "igd12um64xel.dll", "igd12um64xe.dll"];

fn library_path() -> Option<PathBuf> {
    DRIVERS.iter().find_map(|name| {
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: NUL-terminated ASCII name.
        let module = unsafe { GetModuleHandleW(wide.as_ptr()) };
        if module.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 1024];
        // SAFETY: valid module and buffer length.
        let len = unsafe { GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        if len == 0 || len >= buf.len() {
            return None;
        }
        let dll = PathBuf::from(String::from_utf16_lossy(&buf[..len])).parent()?.join("igdext64.dll");
        dll.is_file().then_some(dll)
    })
}

unsafe fn function<T: Copy>(module: HMODULE, symbol: &CStr) -> Option<T> {
    // SAFETY: loaded module & valid symbol string.
    let raw = unsafe { GetProcAddress(module, symbol.as_ptr().cast()) }?;
    // SAFETY: matching function pointer layout.
    Some(unsafe { std::mem::transmute_copy::<_, T>(&raw) })
}

pub(crate) fn before_host_device(adapter: &IDXGIAdapter1, desc: Option<&DXGI_ADAPTER_DESC1>) {
    let Some(desc) = desc else { return };
    let env = std::env::var(SWITCH).ok();
    if !typed_atomic64_for(env.as_deref(), desc.VendorId, desc.DeviceId, !crate::vendor::runs_under_wine()) {
        return;
    }
    match ask(adapter) {
        Ok(what) => tracing::info!(
            device = format_args!("{:#06x}", desc.DeviceId),
            "64-bit atomics on typed resources: {what} ({SWITCH})"
        ),
        Err(why) => tracing::warn!(
            device = format_args!("{:#06x}", desc.DeviceId),
            "64-bit atomics on typed resources: emulation unavailable: {why} ({SWITCH})"
        ),
    }
}

fn ask(adapter: &IDXGIAdapter1) -> Result<String, String> {
    let mut device: Option<ID3D12Device> = None;
    // SAFETY: temporary device creation to configure driver extension state.
    unsafe { D3D12CreateDevice(adapter, D3D_FEATURE_LEVEL_12_0, &mut device) }
        .map_err(|e| format!("no device ({e})"))?;
    let device = device.ok_or("no device")?;
    let mut native = D3D12_FEATURE_DATA_D3D12_OPTIONS9::default();
    // SAFETY: standard feature query.
    let asked = unsafe {
        device.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS9, (&raw mut native).cast(), size_of_val(&native) as u32)
    };
    if asked.is_ok() && native.AtomicInt64OnTypedResourceSupported.as_bool() {
        return Ok("native hardware support present".to_owned());
    }
    let path = library_path().ok_or("no igdext64.dll beside Intel D3D12 driver")?;
    let wide: Vec<u16> = std::os::windows::ffi::OsStrExt::encode_wide(path.as_os_str()).chain([0]).collect();
    // SAFETY: full path in driver dir loaded safely.
    let module = unsafe {
        LoadLibraryExW(
            wide.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    };
    if module.is_null() {
        return Err(format!("{} failed to load", path.display()));
    }
    // SAFETY: resolved symbols match Intel igdext ABI.
    let (versions, create2, create1, destroy, set) = unsafe {
        (
            function::<GetSupportedVersions>(module, c"_INTC_D3D12_GetSupportedVersions"),
            function::<CreateContext<DeviceInfo1>>(module, c"_INTC_D3D12_CreateDeviceExtensionContext2"),
            function::<CreateContext<DeviceInfo>>(module, c"_INTC_D3D12_CreateDeviceExtensionContext1"),
            function::<DestroyContext>(module, c"_INTC_DestroyDeviceExtensionContext"),
            function::<SetFeatureSupport>(module, c"_INTC_D3D12_SetFeatureSupport"),
        )
    };
    let versions = versions.ok_or("missing GetSupportedVersions")?;
    let destroy = destroy.ok_or("missing DestroyDeviceExtensionContext")?;
    let set = set.ok_or("missing SetFeatureSupport")?;
    let raw = device.as_raw();
    let mut count = 0u32;
    // SAFETY: two-step extension version query.
    unsafe { versions(raw, std::ptr::null_mut(), &mut count) }
        .ok()
        .map_err(|e| format!("no versions ({e})"))?;
    let mut list = vec![ExtensionVersion::default(); count as usize];
    // SAFETY: initialized buffer of `count` elements.
    unsafe { versions(raw, list.as_mut_ptr(), &mut count) }
        .ok()
        .map_err(|e| format!("no versions ({e})"))?;
    list.truncate(count as usize);
    let version = list
        .iter()
        .copied()
        .max_by_key(|v| (v.hw_feature_level, v.api_version, v.revision))
        .ok_or("no extension version")?;
    let app_name: Vec<u16> = "Hyperport".encode_utf16().chain([0]).collect();
    let app = ExtensionAppInfo1 {
        application_name: app_name.as_ptr(),
        application_version: AppInfoVersion::default(),
        engine_name: app_name.as_ptr(),
        engine_version: AppInfoVersion::default(),
    };
    let mut context: *mut Context = std::ptr::null_mut();
    if let Some(create) = create2 {
        // SAFETY: zeroed ExtensionInfo header.
        let mut info: ExtensionInfo<DeviceInfo1> = unsafe { std::mem::zeroed() };
        info.requested_extension_version = version;
        // SAFETY: live device & valid structures.
        if unsafe { create(raw, &mut context, &mut info, &app) }.is_err() {
            context = std::ptr::null_mut();
        }
    }
    if context.is_null()
        && let Some(create) = create1
    {
        // SAFETY: zeroed ExtensionInfo header.
        let mut info: ExtensionInfo<DeviceInfo> = unsafe { std::mem::zeroed() };
        info.requested_extension_version = version;
        // SAFETY: live device & valid structures.
        if unsafe { create(raw, &mut context, &mut info, &app) }.is_err() {
            context = std::ptr::null_mut();
        }
    }
    if context.is_null() {
        return Err("no extension context".to_owned());
    }
    // SAFETY: valid extension context & feature struct.
    let result = unsafe { set(context, &Feature { emulated_typed_64bit_atomics: 1 }) };
    // SAFETY: valid extension context.
    let _ = unsafe { destroy(&mut context) };
    drop(device);
    result.ok().map_err(|e| format!("SetFeatureSupport refused ({e})"))?;
    EMULATED.store(true, Ordering::Relaxed);
    Ok(format!(
        "Intel emulation enabled ({}, v{}.{}.{})",
        path.display(),
        version.hw_feature_level,
        version.api_version,
        version.revision
    ))
}

static EMULATED: AtomicBool = AtomicBool::new(false);

pub(crate) fn unemulated_atomic64<'a>(mut containers: impl Iterator<Item = &'a [u8]>) -> Option<&'static str> {
    if !EMULATED.load(Ordering::Relaxed) {
        return None;
    }
    let op = containers.find_map(|container| {
        if container.is_empty() {
            return None;
        }
        let c = larp_shader::Container::parse(container).ok()?;
        let part = c.part(larp_shader::FourCC::DXIL)?;
        let programs = larp_shader::native_programs(part.data).ok()?;
        programs.iter().find_map(|p| unemulated_in(&p.code, p.wave64))
    })?;
    static SAID: std::sync::Mutex<Vec<&str>> = std::sync::Mutex::new(Vec::new());
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if !said.contains(&op) {
        said.push(op);
        tracing::warn!(
            "host pipeline: skipping pipeline using {op} under {SWITCH} (only image_atomic_umax is emulated)"
        );
    }
    Some(op)
}

fn unemulated_in(code: &[u8], wave64: bool) -> Option<&'static str> {
    use larp_shader::gfx10::{Encoding, Fields, decode};
    let Ok(code) = decode(code) else {
        return Some("undecodable shader code");
    };
    code.iter().find_map(|i| {
        if i.encoding != Encoding::Mimg {
            return None;
        }
        let name = i.name()?;
        let op = name.strip_prefix("image_atomic_")?;
        let Fields::Image { dmask, .. } = i.fields(wave64) else {
            return None;
        };
        let wide = if op == "cmpswap" { dmask == 15 } else { dmask == 3 };
        (wide && op != "umax").then_some(name)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_series_arc_gating_and_umax_filter() {
        const INTEL: u32 = crate::vendor::INTEL;
        assert!(typed_atomic64_for(Some("1"), INTEL, 0x56a1, true));
        assert!(!typed_atomic64_for(Some("1"), INTEL, 0xe20b, true));
        assert!(!typed_atomic64_for(Some("1"), INTEL, 0x7d55, true));
        assert!(!typed_atomic64_for(Some("1"), INTEL, 0x56a1, false));
        assert!(!typed_atomic64_for(None, INTEL, 0x56a1, true));

        let image = |op: u32, dmask: u32| -> Vec<u8> {
            [0xf000_0000 | (op << 18) | (dmask << 8), 0, 0xbf81_0000]
                .iter()
                .flat_map(|w| w.to_le_bytes())
                .collect()
        };
        assert_eq!(unemulated_in(&image(0x17, 3), false), None); // umax 64-bit
        assert_eq!(unemulated_in(&image(0x11, 3), false), Some("image_atomic_add"));
        assert_eq!(unemulated_in(&image(0x10, 15), false), Some("image_atomic_cmpswap"));
    }
}
