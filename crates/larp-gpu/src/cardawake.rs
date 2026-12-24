//! Keeps GPU core and memory clocks awake across pause menus, loading screens,
//! and black fade transitions (`LARP_CARD_AWAKE`, default on) so frames returning
//! to gameplay do not suffer 200-300 ms GPU clock ramp-up hitches.

use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::{
    D3D12_COMMAND_LIST_TYPE_COMPUTE, D3D12_COMMAND_QUEUE_DESC, D3D12_COMPUTE_PIPELINE_STATE_DESC,
    D3D12_FENCE_FLAG_NONE, D3D12_HEAP_FLAG_NONE, D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_DESC,
    D3D12_RESOURCE_DIMENSION_BUFFER, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
    D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_ROOT_PARAMETER_TYPE_UAV, D3D12_SHADER_BYTECODE,
    D3D12_TEXTURE_LAYOUT_ROW_MAJOR, ID3D12CommandAllocator, ID3D12CommandList, ID3D12CommandQueue, ID3D12Device,
    ID3D12Fence, ID3D12GraphicsCommandList, ID3D12PipelineState, ID3D12Resource, ID3D12RootSignature,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::core::Interface;

const LIGHT: u64 = 500;
const BEGINS: u32 = 4;
const ENDS: Duration = Duration::from_millis(1500);
const MOST: Duration = Duration::from_secs(180);
const DARK: u64 = 30;
const MOST_DARK: Duration = Duration::from_secs(60);

struct Watch {
    light: u32,
    since: Option<Instant>,
    heavy: Option<Instant>,
    awake: bool,
}

impl Watch {
    const fn new() -> Self {
        Self { light: 0, since: None, heavy: None, awake: false }
    }

    fn frame(&mut self, draws: u64, now: Instant) -> bool {
        if draws < LIGHT {
            self.heavy = None;
            self.light = self.light.saturating_add(1);
            let since = *self.since.get_or_insert(now);
            self.awake = (self.awake || self.light >= BEGINS) && now.duration_since(since) < MOST;
        } else {
            self.light = 0;
            if now.duration_since(*self.heavy.get_or_insert(now)) >= ENDS {
                (self.awake, self.since) = (false, None);
            }
        }
        self.awake
    }

    fn dark(&self, draws: u64, now: Instant) -> bool {
        self.awake && draws < DARK && self.since.is_some_and(|since| now.duration_since(since) < MOST_DARK)
    }
}

#[allow(dead_code)]
const ROUNDS: u32 = 4_000_000;
const KERNEL_HLSL: &str = "
RWByteAddressBuffer sums : register(u0);
[numthreads(64, 1, 1)]
void main(uint id : SV_DispatchThreadID) {
    uint x = id;
    for (uint i = 0; i < 4000000u; i++) {
        x = (x ^ i) * 1664525u + 1013904223u;
    }
    if (x == 0xFFFFFFFFu) {
        sums.Store(id * 4u, x);
    }
}
";
const _ROUNDS_MATCHES: u32 = ROUNDS;

struct Load {
    queue: ID3D12CommandQueue,
    list: ID3D12CommandList,
    fence: ID3D12Fence,
    sent: u64,
    _kept: (ID3D12CommandAllocator, ID3D12RootSignature, ID3D12PipelineState, ID3D12Resource),
}

unsafe impl Send for Load {}

impl Load {
    fn new(device: &ID3D12Device) -> anyhow::Result<Self> {
        let mut root_param = windows::Win32::Graphics::Direct3D12::D3D12_ROOT_PARAMETER::default();
        root_param.ParameterType = D3D12_ROOT_PARAMETER_TYPE_UAV;
        let root_desc = windows::Win32::Graphics::Direct3D12::D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: 1,
            pParameters: &root_param,
            ..Default::default()
        };
        let mut blob = None;
        let mut err = None;
        // SAFETY: valid root signature serialization.
        unsafe {
            windows::Win32::Graphics::Direct3D12::D3D12SerializeRootSignature(
                &root_desc,
                windows::Win32::Graphics::Direct3D12::D3D_ROOT_SIGNATURE_VERSION_1_0,
                &mut blob,
                Some(&mut err),
            )?;
        }
        let blob = blob.ok_or_else(|| anyhow::anyhow!("root signature blob missing"))?;
        // SAFETY: valid serialized root signature bytes.
        let root: ID3D12RootSignature = unsafe {
            let ptr = blob.GetBufferPointer();
            let len = blob.GetBufferSize();
            device.CreateRootSignature(0, std::slice::from_raw_parts(ptr.cast(), len))?
        };
        let dxil = crate::host::compile(
            KERNEL_HLSL,
            windows::core::s!("main"),
            windows::core::s!("cs_5_0"),
        )?;
        let pso_desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::ManuallyDrop::new(Some(root.clone())),
            CS: D3D12_SHADER_BYTECODE {
                pShaderBytecode: dxil.as_ptr().cast(),
                BytecodeLength: dxil.len(),
            },
            ..Default::default()
        };
        // SAFETY: valid compute pipeline description.
        let pso: ID3D12PipelineState = unsafe { device.CreateComputePipelineState(&pso_desc)? };
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let buf_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: 256,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let mut sums: Option<ID3D12Resource> = None;
        // SAFETY: valid UAV buffer creation.
        unsafe {
            device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &buf_desc,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                None,
                &mut sums,
            )?;
        }
        let sums = sums.ok_or_else(|| anyhow::anyhow!("UAV buffer missing"))?;
        let queue_desc = D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_COMPUTE, ..Default::default() };
        // SAFETY: valid compute queue, allocator, list, and fence setup.
        unsafe {
            let queue: ID3D12CommandQueue = device.CreateCommandQueue(&queue_desc)?;
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_COMPUTE)?;
            let list: ID3D12GraphicsCommandList =
                device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_COMPUTE, &allocator, Some(&pso))?;
            list.SetComputeRootSignature(&root);
            list.SetComputeRootUnorderedAccessView(0, sums.GetGPUVirtualAddress());
            list.Dispatch(1, 1, 1);
            list.Close()?;
            Ok(Self {
                queue,
                list: list.cast()?,
                fence: device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?,
                sent: 0,
                _kept: (allocator, root, pso, sums),
            })
        }
    }

    fn send(&mut self) -> windows::core::Result<bool> {
        // SAFETY: closed compute list re-executed only after prior fence signal completes.
        unsafe {
            if self.fence.GetCompletedValue() < self.sent {
                return Ok(false);
            }
            self.queue.ExecuteCommandLists(&[Some(self.list.clone())]);
            self.sent += 1;
            self.queue.Signal(&self.fence, self.sent)?;
        }
        Ok(true)
    }
}

fn count() {
    static LOAD: Mutex<Option<Option<Load>>> = Mutex::new(None);
    let mut load = LOAD.lock().unwrap_or_else(PoisonError::into_inner);
    let kept = load.get_or_insert_with(|| {
        let host = crate::host::host()?;
        Load::new(&host.device)
            .inspect_err(|e| tracing::warn!(error = %e, "card awake compute load disabled"))
            .ok()
    });
    if let Some(Err(e)) = kept.as_mut().map(Load::send) {
        tracing::warn!(error = %e, "card awake compute load failed");
        *kept = None;
    }
}

fn parts() -> (bool, bool) {
    static PARTS: OnceLock<(bool, bool)> = OnceLock::new();
    *PARTS.get_or_init(|| {
        let raw = std::env::var("LARP_CARD_AWAKE").unwrap_or_default();
        let (boost, load) = match raw.trim().to_ascii_lowercase().as_str() {
            "0" | "off" | "false" | "no" => (false, false),
            "boost" => (true, false),
            "load" => (false, true),
            _ => (true, true),
        };
        tracing::info!(boost, load, "GPU clock keep-awake across light scenes (LARP_CARD_AWAKE)");
        (boost, load)
    })
}

pub(crate) fn frame(draws: u64) {
    static WATCH: Mutex<Watch> = Mutex::new(Watch::new());
    let (boost, load) = parts();
    if !boost && !load {
        return;
    }
    let now = Instant::now();
    let (awake, dark) = {
        let mut watch = WATCH.lock().unwrap_or_else(PoisonError::into_inner);
        (watch.frame(draws, now), watch.dark(draws, now))
    };
    if boost {
        crate::reflex::lift(awake);
    }
    if load && dark {
        count();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(w: &mut Watch, at: &mut Instant, draws: u64, ms: u64) -> bool {
        let end = *at + Duration::from_millis(ms);
        let mut awake = w.awake;
        while *at < end {
            awake = w.frame(draws, *at);
            *at += Duration::from_micros(16_667);
        }
        awake
    }

    #[test]
    fn menu_and_dark_frames_keep_card_awake_and_world_releases() {
        let (mut w, mut at) = (Watch::new(), Instant::now());
        assert!(!play(&mut w, &mut at, 6000, 5000));
        assert!(play(&mut w, &mut at, 77, 100));
        assert!(play(&mut w, &mut at, 77, 5000));
        assert!(play(&mut w, &mut at, 6000, 1000));
        assert!(!play(&mut w, &mut at, 6000, 1000));
    }
}
