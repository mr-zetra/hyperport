//! NVIDIA NVAPI CPU-Visible VRAM (CVV) heaps for cards without native D3D12
//! `GPUUploadHeapSupported` (RTX 20 Turing and pre-WDDM 3.2 RTX 30 Ampere).
//!
//! When an expanded PCIe BAR1 / Resizable BAR aperture (> 256 MiB) is detected
//! via `NvAPI_D3D12_QueryCpuVisibleVidmem`, `NvAPI_D3D12_CreateHeap2` provides a
//! CPU-visible VRAM path for direct host-to-VRAM writes (`LARP_CVV`, auto-on
//! when NVIDIA lacks `GPUUploadHeapSupported` under Windows unless set to `0`).

use std::ffi::c_void;
use std::sync::OnceLock;

use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG};
use windows::Win32::Graphics::Direct3D12::{
    D3D12_CPU_PAGE_PROPERTY_WRITE_COMBINE, D3D12_DEFAULT_RESOURCE_PLACEMENT_ALIGNMENT,
    D3D12_HEAP_DESC, D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS, D3D12_HEAP_PROPERTIES,
    D3D12_HEAP_TYPE_CUSTOM, D3D12_MEMORY_POOL_L0, ID3D12Device, ID3D12Heap,
};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{GUID, Interface, PCSTR, w};

const ID_INITIALIZE: u32 = 0x0150_E828;
const ID_QUERY_CPU_VISIBLE_VIDMEM: u32 = 0x2632_2BC3;
const ID_CREATE_HEAP2: u32 = 0x924B_E9D6;
const NV_D3D12_HEAP_FLAG_CPUVISIBLE_VIDMEM: u32 = 1;
pub(crate) const MIN_EXPANDED_BAR_BYTES: u64 = 256 << 20;

#[repr(C)]
struct NvHeapParams {
    version: u32,
    nv_heap_flags: u32,
}

const NV_HEAP_PARAMS_VER1: u32 = (size_of::<NvHeapParams>() as u32) | (1 << 16);
const _: () = assert!(size_of::<NvHeapParams>() == 8);
const _: () = assert!(NV_HEAP_PARAMS_VER1 == 0x0001_0008);

type QueryInterfaceFn = unsafe extern "C" fn(u32) -> *mut c_void;
type InitializeFn = unsafe extern "C" fn() -> i32;
type QueryCvvFn = unsafe extern "C" fn(*mut c_void, *mut u64, *mut u64) -> i32;
type CreateHeap2Fn = unsafe extern "C" fn(
    *mut c_void,
    *const D3D12_HEAP_DESC,
    *const NvHeapParams,
    *const GUID,
    *mut *mut c_void,
) -> i32;

struct NvApi {
    query_cvv: QueryCvvFn,
    create_heap2: CreateHeap2Fn,
}

fn cvv_enabled() -> bool {
    if let Ok(v) = std::env::var("LARP_CVV") {
        let lower = v.trim().to_ascii_lowercase();
        if matches!(lower.as_str(), "0" | "off" | "false" | "no") {
            return false;
        }
        if matches!(lower.as_str(), "1" | "on" | "true" | "yes") {
            return !crate::vendor::runs_under_wine();
        }
    }
    !crate::vendor::runs_under_wine()
}

fn api() -> Option<&'static NvApi> {
    static API: OnceLock<Option<NvApi>> = OnceLock::new();
    API.get_or_init(|| {
        // SAFETY: loads nvapi64.dll from System32 and resolves verified NVAPI entrypoints.
        unsafe {
            let dll = LoadLibraryExW(w!("nvapi64.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let qi_raw = GetProcAddress(dll, PCSTR::from_raw(c"nvapi_QueryInterface".as_ptr().cast()))?;
            let qi = std::mem::transmute::<unsafe extern "system" fn() -> isize, QueryInterfaceFn>(qi_raw);

            let init_raw = qi(ID_INITIALIZE);
            let query_raw = qi(ID_QUERY_CPU_VISIBLE_VIDMEM);
            let heap2_raw = qi(ID_CREATE_HEAP2);
            if init_raw.is_null() || query_raw.is_null() || heap2_raw.is_null() {
                return None;
            }
            let init = std::mem::transmute::<*mut c_void, InitializeFn>(init_raw);
            if init() != 0 {
                return None;
            }
            Some(NvApi {
                query_cvv: std::mem::transmute::<*mut c_void, QueryCvvFn>(query_raw),
                create_heap2: std::mem::transmute::<*mut c_void, CreateHeap2Fn>(heap2_raw),
            })
        }
    })
    .as_ref()
}

fn heap_size_bytes(size: u64) -> Option<u64> {
    let align = u64::from(D3D12_DEFAULT_RESOURCE_PLACEMENT_ALIGNMENT);
    size.max(1).checked_next_multiple_of(align)
}

pub(crate) fn has_expanded_bar(total: u64) -> bool {
    total > MIN_EXPANDED_BAR_BYTES
}

pub(crate) fn cpu_visible_vidmem(device: &ID3D12Device) -> Option<u64> {
    static TOTAL: OnceLock<Option<u64>> = OnceLock::new();
    *TOTAL.get_or_init(|| {
        if !cvv_enabled() {
            return None;
        }
        let api = api()?;
        let mut total = 0u64;
        let mut free = 0u64;
        // SAFETY: live device handle and valid output pointers.
        let status = unsafe { (api.query_cvv)(device.as_raw(), &raw mut total, &raw mut free) };
        if status != 0 || total == 0 {
            return None;
        }
        tracing::info!(
            total_mib = total >> 20,
            free_mib = free >> 20,
            "NVAPI CPU-visible VRAM probed (LARP_CVV)"
        );
        Some(total)
    })
}

pub(crate) fn create_cpu_visible_heap(device: &ID3D12Device, size: u64) -> windows::core::Result<ID3D12Heap> {
    let api = api().ok_or_else(|| windows::core::Error::from(E_FAIL))?;
    let bytes = heap_size_bytes(size).ok_or_else(|| windows::core::Error::from(E_INVALIDARG))?;
    let desc = D3D12_HEAP_DESC {
        SizeInBytes: bytes,
        Properties: D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_CUSTOM,
            CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_WRITE_COMBINE,
            MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
            ..Default::default()
        },
        Alignment: u64::from(D3D12_DEFAULT_RESOURCE_PLACEMENT_ALIGNMENT),
        Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
    };
    let params = NvHeapParams {
        version: NV_HEAP_PARAMS_VER1,
        nv_heap_flags: NV_D3D12_HEAP_FLAG_CPUVISIBLE_VIDMEM,
    };
    let iid = ID3D12Heap::IID;
    let mut raw: *mut c_void = std::ptr::null_mut();
    // SAFETY: live device and initialized heap desc/params/iid.
    let status = unsafe {
        (api.create_heap2)(device.as_raw(), &raw const desc, &raw const params, &raw const iid, &raw mut raw)
    };
    if status != 0 || raw.is_null() {
        return Err(windows::core::Error::from(E_FAIL));
    }
    // SAFETY: owning ID3D12Heap COM pointer returned by NvAPI_D3D12_CreateHeap2.
    Ok(unsafe { ID3D12Heap::from_raw(raw) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expanded_bar_threshold_and_heap_alignment() {
        assert!(!has_expanded_bar(256 << 20));
        assert!(has_expanded_bar((256 << 20) + 1));
        let align = u64::from(D3D12_DEFAULT_RESOURCE_PLACEMENT_ALIGNMENT);
        assert_eq!(heap_size_bytes(1), Some(align));
        assert_eq!(heap_size_bytes(align + 1), Some(2 * align));
    }
}
