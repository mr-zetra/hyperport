//! Pre-allocates NVIDIA driver backing memory for newly created depth textures
//! on a low-priority background thread (`LARP_DEPTH_MEMORY_AHEAD`, default on
//! NVIDIA). Eliminates multi-millisecond kernel allocation stalls on the draw
//! recording thread during gameplay transitions.

use std::sync::{Arc, OnceLock, Weak, mpsc};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;

use crate::cardmem::Figures;
use crate::resource::HostTexture;

struct Made {
    copy: Weak<HostTexture>,
    depth: f32,
    stencil: u8,
}

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        crate::perf_flags::env_default_on("LARP_DEPTH_MEMORY_AHEAD", "background NVIDIA depth allocation warming")
    })
}

pub(crate) fn made(copy: &Arc<HostTexture>, clear: Option<[u32; 5]>) {
    static WORKER: OnceLock<Option<mpsc::Sender<Made>>> = OnceLock::new();
    let worker = WORKER.get_or_init(|| {
        if !enabled() || crate::vendor::runs_under_wine() || !crate::vendor::nvidia() {
            return None;
        }
        let host = crate::host::host()?;
        let (tx, rx) = mpsc::channel();
        let work = move || {
            if let Err(error) = work(&host.device, &rx) {
                tracing::warn!(%error, "depth textures: pre-warm stopped");
            }
        };
        std::thread::Builder::new().name("larp-depth-memory".into()).spawn(work).ok().map(|_| tx)
    });
    if let Some(worker) = worker {
        let [_, depth, stencil, ..] = clear.unwrap_or_default();
        let _ = worker.send(Made { copy: Arc::downgrade(copy), depth: f32::from_bits(depth), stencil: stencil as u8 });
    }
}

const QUIET: Duration = Duration::from_millis(250);
const LONGEST: Duration = Duration::from_secs(5);
const PAUSE: Duration = Duration::from_millis(4);
const ROOM: u64 = 1 << 30;

fn work(device: &ID3D12Device, made: &mpsc::Receiver<Made>) -> windows::core::Result<()> {
    let scratch = Scratch::new(device)?;
    while let Some(textures) = batch(made, QUIET, LONGEST) {
        let (mut cleared, mut all, mut longest) = (0u32, Duration::ZERO, Duration::ZERO);
        for made in &textures {
            if !room_soon() {
                break;
            }
            let Some(copy) = made.copy.upgrade() else { continue };
            let from = Instant::now();
            scratch.clear(&copy.texture, made.depth, made.stencil)?;
            let took = from.elapsed();
            drop(copy);
            (cleared, all, longest) = (cleared + 1, all + took, longest.max(took));
            std::thread::sleep(PAUSE);
        }
        if cleared != 0 {
            tracing::debug!(
                textures = textures.len(),
                cleared,
                ms = all.as_secs_f64() * 1e3,
                longest_ms = longest.as_secs_f64() * 1e3,
                "depth textures: background driver pre-warm complete"
            );
        }
    }
    Ok(())
}

fn batch<T>(sent: &mpsc::Receiver<T>, quiet: Duration, longest: Duration) -> Option<Vec<T>> {
    let mut all = vec![sent.recv().ok()?];
    let end = Instant::now() + longest;
    while Instant::now() < end
        && let Ok(one) = sent.recv_timeout(quiet)
    {
        all.push(one);
    }
    Some(all)
}

fn room_soon() -> bool {
    const LOOKS: u32 = 40;
    (0..LOOKS).any(|look| {
        if look != 0 {
            std::thread::sleep(QUIET);
        }
        room(crate::cardmem::fresh_figures())
    })
}

fn room(figures: Option<Figures>) -> bool {
    figures.is_some_and(|f| f.budget.saturating_sub(f.used) >= ROOM)
}

struct Scratch {
    device: ID3D12Device,
    list: ID3D12GraphicsCommandList,
    allocator: ID3D12CommandAllocator,
    view: ID3D12DescriptorHeap,
}

impl Scratch {
    fn new(device: &ID3D12Device) -> windows::core::Result<Self> {
        let kind = D3D12_COMMAND_LIST_TYPE_DIRECT;
        let one = D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_DSV, NumDescriptors: 1, ..Default::default() };
        // SAFETY: plain object creation on live D3D12 device.
        unsafe {
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(kind)?;
            let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, kind, &allocator, None)?;
            list.Close()?;
            Ok(Self { device: device.clone(), list, allocator, view: device.CreateDescriptorHeap(&one)? })
        }
    }

    fn clear(&self, texture: &ID3D12Resource, depth: f32, stencil: u8) -> windows::core::Result<()> {
        let _zone = larp_tracy::zone!("depth memory: background pre-warm clear");
        // SAFETY: private closed unsubmitted list and exclusive DSV slot.
        unsafe {
            let slot = self.view.GetCPUDescriptorHandleForHeapStart();
            self.list.Reset(&self.allocator, None)?;
            for (view, planes) in views(&texture.GetDesc()) {
                self.device.CreateDepthStencilView(texture, Some(&view), slot);
                self.list.ClearDepthStencilView(slot, planes, depth, stencil, None);
            }
            self.list.Close()?;
            self.allocator.Reset()
        }
    }
}

fn views(desc: &D3D12_RESOURCE_DESC) -> Vec<(D3D12_DEPTH_STENCIL_VIEW_DESC, D3D12_CLEAR_FLAGS)> {
    const WITH_STENCIL: [u32; 2] = [20, 45];
    let own = desc.Format.0 as u32;
    let format = crate::resource::DEPTH_FORMATS.iter().find(|&&(typed, typeless)| own == typed || own == typeless);
    let Some(&(format, _)) = format else { return Vec::new() };
    if desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D || desc.SampleDesc.Count > 1 {
        return Vec::new();
    }
    let planes =
        if WITH_STENCIL.contains(&format) { D3D12_CLEAR_FLAG_DEPTH | D3D12_CLEAR_FLAG_STENCIL } else { D3D12_CLEAR_FLAG_DEPTH };
    let layers = u32::from(desc.DepthOrArraySize);
    let view = |level| {
        let (dimension, which) = if layers > 1 {
            let all = D3D12_TEX2D_ARRAY_DSV { MipSlice: level, FirstArraySlice: 0, ArraySize: layers };
            (D3D12_DSV_DIMENSION_TEXTURE2DARRAY, D3D12_DEPTH_STENCIL_VIEW_DESC_0 { Texture2DArray: all })
        } else {
            (D3D12_DSV_DIMENSION_TEXTURE2D, D3D12_DEPTH_STENCIL_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_DSV { MipSlice: level } })
        };
        let desc = D3D12_DEPTH_STENCIL_VIEW_DESC {
            Format: DXGI_FORMAT(format as i32),
            ViewDimension: dimension,
            Flags: D3D12_DSV_FLAG_NONE,
            Anonymous: which,
        };
        (desc, planes)
    };
    (0..u32::from(desc.MipLevels)).map(view).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_requires_one_gib_margin() {
        let figures = |budget, used| Some(Figures { budget, system: budget, used });
        let budget = 14 << 30;
        assert!(room(figures(budget, budget - ROOM)));
        assert!(!room(figures(budget, budget - ROOM + 1)));
        assert!(!room(figures(0, 0)));
    }
}
