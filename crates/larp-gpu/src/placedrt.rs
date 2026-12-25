//! Placed render targets in dedicated standalone heaps instead of committed
//! allocations (`LARP_PLACED_RT` / `LARP_COMMITTED_RT_PLACED_TEST`).
//!
//! Automatically enabled across NVIDIA (GTX/RTX), AMD Radeon, and Intel
//! (Arc/Xe/UHD) D3D12 adapters unless explicitly turned off (`0`), or enabled
//! manually anywhere via `=1`. Avoids multi-fold driver commit bloat on
//! single-sample color render targets by creating a standalone 64 KiB-aligned
//! DEFAULT heap and initializing via discard + RTV clear before returning, with
//! automatic fallback to committed allocations if a layout is refused.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, HANDLE};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, DXGI_FORMAT_R10G10B10A2_UNORM,
};
use windows::Win32::Graphics::Dxgi::DXGI_ERROR_DEVICE_REMOVED;
use windows::core::Interface;

fn enabled_for(explicit: Option<&str>, vendor: Option<u32>) -> bool {
    if let Some(val) = explicit {
        return matches!(val.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes");
    }
    vendor.is_some_and(|v| crate::vendor::is_nvidia_id(v) || crate::vendor::is_amd_or_intel_id(v))
}

/// Whether standalone placed render targets are active.
pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let explicit = std::env::var("LARP_PLACED_RT")
            .ok()
            .or_else(|| std::env::var("LARP_COMMITTED_RT_PLACED_TEST").ok());
        let vendor = crate::cardmem::observed_vendor();
        let on = enabled_for(explicit.as_deref(), vendor);
        tracing::info!(
            on,
            vendor = ?vendor.map(crate::vendor::family_label),
            "committed render targets placed in standalone heaps (LARP_PLACED_RT)"
        );
        on
    })
}

const FORMATS: [DXGI_FORMAT; 4] = [
    DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
    DXGI_FORMAT_B8G8R8A8_UNORM,
    DXGI_FORMAT_R10G10B10A2_UNORM,
];

pub(crate) fn eligible(d: &D3D12_RESOURCE_DESC) -> bool {
    d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && d.SampleDesc.Count == 1
        && d.Flags.0 & D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET.0 != 0
        && FORMATS.contains(&d.Format)
}

fn heap_size(plain: (u64, u64), castable: Option<(u64, u64)>) -> (u64, u64) {
    let (size, alignment) = castable.map_or(plain, |c| (plain.0.max(c.0), plain.1.max(c.1)));
    let alignment = alignment.max(64 << 10);
    (size.next_multiple_of(alignment), alignment)
}

fn direct_layout(layout: u32) -> bool {
    matches!(layout, 0..=11 | 18..=23)
}

fn mips(d: &D3D12_RESOURCE_DESC) -> u32 {
    match d.MipLevels {
        0 => 64 - d.Width.max(u64::from(d.Height)).max(1).leading_zeros(),
        n => u32::from(n),
    }
}

static COUNTS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
const PLACED: usize = 0;
const BYTES: usize = 1;
const REFUSED: usize = 2;
const INIT_US: usize = 3;
const INIT_US_MAX: usize = 4;

pub(crate) struct Placed {
    pub(crate) texture: ID3D12Resource,
    pub(crate) heap: ID3D12Heap,
    pub(crate) bytes: u64,
}

pub(crate) fn make(
    host: &crate::host::Host,
    device: &ID3D12Device10,
    plain: &D3D12_RESOURCE_DESC,
    desc1: &D3D12_RESOURCE_DESC1,
    layout: u32,
    clear: Option<*const D3D12_CLEAR_VALUE>,
    casts: &[u32],
) -> Option<Placed> {
    let made = if ready(&host.device) {
        let castable = crate::poolheap::castable_info(host, plain, casts);
        place(device, plain, desc1, layout, clear, casts, castable)
            .and_then(|p| init(&host.device, &p.texture, layout).map(|()| p))
    } else {
        Err(("Init", E_FAIL.into()))
    };
    match made {
        Ok(p) => {
            COUNTS[PLACED].fetch_add(1, Relaxed);
            // SAFETY: valid live heap.
            let bytes = unsafe { p.heap.GetDesc() }.SizeInBytes;
            COUNTS[BYTES].fetch_add(bytes, Relaxed);
            crate::hostmem::heap(crate::hostmem::Pool::Textures, &p.heap);
            crate::host::name(&p.heap, || {
                let (w, h, f) = (plain.Width, plain.Height, plain.Format.0);
                format!("standalone RT heap {w}x{h} f{f} flags {:#x}", plain.Flags.0)
            });
            Some(p)
        }
        Err((step, error)) => {
            COUNTS[REFUSED].fetch_add(1, Relaxed);
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| {
                tracing::warn!(
                    step, %error, desc = ?plain, layout,
                    "standalone RT placement refused; falling back to committed"
                );
            });
            None
        }
    }
}

type Refused = (&'static str, windows::core::Error);

fn place(
    device: &ID3D12Device10,
    plain: &D3D12_RESOURCE_DESC,
    desc1: &D3D12_RESOURCE_DESC1,
    layout: u32,
    clear: Option<*const D3D12_CLEAR_VALUE>,
    casts: &[u32],
    castable: Option<(u64, u64)>,
) -> Result<Placed, Refused> {
    let refused = |step| move |e| (step, e);
    if !direct_layout(layout) {
        return Err(("layout", E_INVALIDARG.into()));
    }
    // SAFETY: valid device query.
    let info = unsafe { device.GetResourceAllocationInfo(0, &[*plain]) };
    if info.SizeInBytes == u64::MAX || info.Alignment == 0 {
        return Err(("GetResourceAllocationInfo", E_INVALIDARG.into()));
    }
    let (size, alignment) = heap_size((info.SizeInBytes, info.Alignment), castable);
    let heap_desc = D3D12_HEAP_DESC {
        SizeInBytes: size,
        Properties: D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            ..Default::default()
        },
        Alignment: alignment,
        Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_RT_DS_TEXTURES,
    };
    let mut heap: Option<ID3D12Heap> = None;
    // SAFETY: valid heap creation.
    unsafe { device.CreateHeap(&heap_desc, &mut heap) }.map_err(refused("CreateHeap"))?;
    let heap = heap.ok_or(("CreateHeap", E_FAIL.into()))?;
    let formats: Vec<DXGI_FORMAT> = casts.iter().map(|&f| DXGI_FORMAT(f as i32)).collect();
    let mut texture: Option<ID3D12Resource> = None;
    // SAFETY: placed at offset 0 of a dedicated matching heap.
    unsafe {
        device.CreatePlacedResource2(
            &heap,
            0,
            desc1,
            D3D12_BARRIER_LAYOUT(layout as i32),
            clear,
            (!formats.is_empty()).then_some(formats.as_slice()),
            &mut texture,
        )
    }
    .map_err(refused("CreatePlacedResource2"))?;
    let texture = texture.ok_or(("CreatePlacedResource2", E_FAIL.into()))?;
    const HOLD: windows::core::GUID =
        windows::core::GUID::from_u128(0x8156_9552_310b_41d2_8548_0cd5_b621_8052);
    // SAFETY: attach heap lifetime to texture COM object.
    unsafe { texture.SetPrivateDataInterface(&HOLD, &heap) }
        .map_err(refused("SetPrivateDataInterface"))?;
    let bytes = unsafe { heap.GetDesc() }.SizeInBytes;
    Ok(Placed { texture, heap, bytes })
}

const RTV_SLOTS: u32 = 16;

struct Init {
    queue: ID3D12CommandQueue,
    allocator: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList7,
    fence: ID3D12Fence,
    value: u64,
    rtv: ID3D12DescriptorHeap,
    step: usize,
    broken: bool,
    in_flight: bool,
}

unsafe impl Send for Init {}

impl Init {
    fn new(device: &ID3D12Device) -> windows::core::Result<Init> {
        let direct = D3D12_COMMAND_LIST_TYPE_DIRECT;
        let rtv = D3D12_DESCRIPTOR_HEAP_TYPE_RTV;
        // SAFETY: valid D3D12 device setup calls.
        let mut init = unsafe {
            let queue_desc = D3D12_COMMAND_QUEUE_DESC {
                Type: direct,
                ..Default::default()
            };
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(direct)?;
            let list: ID3D12GraphicsCommandList7 =
                device.CreateCommandList(0, direct, &allocator, None::<&ID3D12PipelineState>)?;
            list.Close()?;
            let rtv_desc = D3D12_DESCRIPTOR_HEAP_DESC {
                Type: rtv,
                NumDescriptors: RTV_SLOTS,
                ..Default::default()
            };
            Init {
                queue: device.CreateCommandQueue(&queue_desc)?,
                allocator,
                list,
                fence: device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?,
                value: 0,
                rtv: device.CreateDescriptorHeap(&rtv_desc)?,
                step: device.GetDescriptorHandleIncrementSize(rtv) as usize,
                broken: false,
                in_flight: false,
            }
        };
        if let Err(e) = init.submit(|_| ()) {
            if init.in_flight {
                std::mem::forget(init);
            }
            return Err(e);
        }
        Ok(init)
    }

    fn submit(&mut self, record: impl FnOnce(&ID3D12GraphicsCommandList7)) -> windows::core::Result<()> {
        if self.broken {
            return Err(E_FAIL.into());
        }
        if let Err(e) = self.finished() {
            self.broken = true;
            self.in_flight = true;
            return Err(e);
        }
        // SAFETY: last list completed on `finished()` check above.
        unsafe {
            let recorded = (|| -> windows::core::Result<ID3D12CommandList> {
                self.allocator.Reset()?;
                self.list.Reset(&self.allocator, None::<&ID3D12PipelineState>)?;
                record(&self.list);
                self.list.Close()?;
                self.list.cast()
            })();
            let list = match recorded {
                Ok(list) => list,
                Err(e) => {
                    self.broken = true;
                    return Err(e);
                }
            };
            self.queue.ExecuteCommandLists(&[Some(list)]);
            self.value += 1;
            let waited = self
                .queue
                .Signal(&self.fence, self.value)
                .and_then(|()| self.fence.SetEventOnCompletion(self.value, HANDLE::default()))
                .and_then(|()| self.finished());
            if waited.is_err() {
                self.broken = true;
                self.in_flight = true;
            }
            waited
        }
    }

    fn finished(&self) -> windows::core::Result<()> {
        // SAFETY: plain fence query.
        match unsafe { self.fence.GetCompletedValue() } {
            u64::MAX => Err(DXGI_ERROR_DEVICE_REMOVED.into()),
            v if v < self.value => Err(E_FAIL.into()),
            _ => Ok(()),
        }
    }

    fn run(&mut self, device: &ID3D12Device, texture: &ID3D12Resource, layout: u32) -> windows::core::Result<()> {
        if self.broken {
            return Err(E_FAIL.into());
        }
        // SAFETY: valid live texture.
        let d = unsafe { texture.GetDesc() };
        let mips = mips(&d);
        if mips > RTV_SLOTS {
            return Err(E_INVALIDARG.into());
        }
        // SAFETY: valid RTV descriptor heap.
        let start = unsafe { self.rtv.GetCPUDescriptorHandleForHeapStart() }.ptr;
        let step = self.step;
        let slot = |m: u32| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: start + m as usize * step };
        for m in 0..mips {
            let view = D3D12_RENDER_TARGET_VIEW_DESC {
                Format: d.Format,
                ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2DARRAY,
                Anonymous: D3D12_RENDER_TARGET_VIEW_DESC_0 {
                    Texture2DArray: D3D12_TEX2D_ARRAY_RTV {
                        MipSlice: m,
                        ArraySize: u32::from(d.DepthOrArraySize),
                        ..Default::default()
                    },
                },
            };
            // SAFETY: valid texture and CPU RTV slot.
            unsafe { device.CreateRenderTargetView(texture, Some(&view), slot(m)) };
        }
        let target = D3D12_BARRIER_LAYOUT_RENDER_TARGET;
        let (none, rt) = (
            (D3D12_BARRIER_SYNC_NONE, D3D12_BARRIER_ACCESS_NO_ACCESS),
            (D3D12_BARRIER_SYNC_RENDER_TARGET, D3D12_BARRIER_ACCESS_RENDER_TARGET),
        );
        let barrier = |before: (_, _, _), after: (_, _, _), flags| D3D12_TEXTURE_BARRIER {
            SyncBefore: before.0,
            SyncAfter: after.0,
            AccessBefore: before.1,
            AccessAfter: after.1,
            LayoutBefore: before.2,
            LayoutAfter: after.2,
            // SAFETY: `texture` outlives command recording and wait.
            pResource: unsafe { std::mem::transmute_copy(texture) },
            Subresources: D3D12_BARRIER_SUBRESOURCE_RANGE { IndexOrFirstMipLevel: u32::MAX, ..Default::default() },
            Flags: flags,
        };
        let barriers = [
            barrier(
                (none.0, none.1, D3D12_BARRIER_LAYOUT_UNDEFINED),
                (rt.0, rt.1, target),
                D3D12_TEXTURE_BARRIER_FLAG_DISCARD,
            ),
            barrier(
                (rt.0, rt.1, target),
                (none.0, none.1, D3D12_BARRIER_LAYOUT(layout as i32)),
                Default::default(),
            ),
        ];
        let group = |b: &D3D12_TEXTURE_BARRIER| D3D12_BARRIER_GROUP {
            Type: D3D12_BARRIER_TYPE_TEXTURE,
            NumBarriers: 1,
            Anonymous: D3D12_BARRIER_GROUP_0 { pTextureBarriers: b },
        };
        let done = self.submit(|list| {
            // SAFETY: valid texture barriers and RTVs.
            unsafe {
                list.Barrier(&[group(&barriers[0])]);
                for m in 0..mips {
                    list.ClearRenderTargetView(slot(m), &[0.0; 4], None);
                }
                if layout != target.0 as u32 {
                    list.Barrier(&[group(&barriers[1])]);
                }
            }
        });
        if done.is_err() && self.in_flight {
            std::mem::forget(texture.clone());
        }
        done
    }
}

static INIT: Mutex<Option<Result<Init, ()>>> = Mutex::new(None);

fn ready(device: &ID3D12Device) -> bool {
    let mut g = INIT.lock().unwrap_or_else(|e| e.into_inner());
    let init = g.get_or_insert_with(|| {
        Init::new(device).map_err(|e| tracing::warn!(error = %e, "no queue for standalone RT init"))
    });
    init.as_ref().is_ok_and(|i| !i.broken)
}

fn init(device: &ID3D12Device, texture: &ID3D12Resource, layout: u32) -> Result<(), Refused> {
    let began = Instant::now();
    let mut g = INIT.lock().unwrap_or_else(|e| e.into_inner());
    let Some(Ok(init)) = g.as_mut() else {
        return Err(("Init", E_FAIL.into()));
    };
    let done = init.run(device, texture, layout).map_err(|e| ("initialisation", e));
    drop(g);
    let us = began.elapsed().as_micros() as u64;
    COUNTS[INIT_US].fetch_add(us, Relaxed);
    COUNTS[INIT_US_MAX].fetch_max(us, Relaxed);
    done
}

pub(crate) fn second() {
    static SAID: Mutex<Option<(Instant, u64)>> = Mutex::new(None);
    if !enabled() {
        return;
    }
    let [placed, bytes, refused, us, us_max] = COUNTS.each_ref().map(|c| c.load(Relaxed));
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    let seen = placed + refused;
    if seen == 0 || said.is_some_and(|(at, n)| n == seen || at.elapsed().as_secs() < 60) {
        return;
    }
    *said = Some((Instant::now(), seen));
    tracing::info!(
        placed,
        mb = bytes >> 20,
        refused,
        init_ms = us / 1000,
        max_ms = us_max / 1000,
        "standalone RT placement statistics"
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Dxgi::Common::{
        DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_SAMPLE_DESC,
    };

    fn target(format: DXGI_FORMAT, flags: D3D12_RESOURCE_FLAGS, w: u64, h: u32) -> D3D12_RESOURCE_DESC {
        D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: w,
            Height: h,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Flags: flags,
            ..Default::default()
        }
    }

    #[test]
    fn eligible_only_matches_single_sample_rt_formats() {
        let rt = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET;
        let uav = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        for format in FORMATS {
            assert!(eligible(&target(format, rt, 1920, 1080)));
            assert!(eligible(&target(format, rt | uav, 1920, 1080)));
            assert!(!eligible(&target(format, uav, 1920, 1080)));
        }
        assert!(!eligible(&target(DXGI_FORMAT_R16G16B16A16_FLOAT, rt, 1920, 1080)));
    }

    #[test]
    fn enabled_covers_nvidia_amd_and_intel_unless_disabled() {
        for vendor in [
            crate::vendor::NVIDIA,
            crate::vendor::AMD,
            crate::vendor::INTEL,
        ] {
            assert!(enabled_for(None, Some(vendor)));
            assert!(!enabled_for(Some("0"), Some(vendor)));
        }
        assert!(!enabled_for(None, None));
        assert!(enabled_for(Some("1"), None));
    }
}
