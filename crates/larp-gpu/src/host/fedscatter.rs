//! One compute dispatch for a prelude's fed snapshots ([`FedSnapshots`]) in place of
//! per-snapshot `CopyBufferRegion` calls (`LARP_SNAPSHOT_SCATTER=0` restores copies).
//!
//! Writing 16 bytes per snapshot into the list's scratch buffer lets the shader scatter
//! the payload and zero tail in a single pass ahead of the list's first draw.

use super::*;

const SCATTER_HLSL: &str = r#"
cbuffer Params : register(b0) { uint first; };
ByteAddressBuffer entries : register(t0);
ByteAddressBuffer src : register(t1);
RWByteAddressBuffer dst : register(u0);

[numthreads(64, 1, 1)]
void main(uint3 group : SV_GroupID, uint thread : SV_GroupIndex) {
    uint4 e = entries.Load4((first + group.x) * 16);
    for (uint i = thread; i < e.w; i += 64) {
        uint value = 0;
        [branch] if (i < e.z) {
            value = src.Load(e.x + i * 4);
        }
        dst.Store(e.y + i * 4, value);
    }
}
"#;

pub(super) const LEAST: usize = 8;
const MOST_RUNS: usize = 8;
const MOST_GROUPS: u32 = 65_535;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Run {
    src: Option<u32>,
    slab: u32,
    first: u32,
    count: u32,
}

type Runs = smallvec::SmallVec<[Run; 2]>;

pub(super) struct Table {
    gpu: u64,
    runs: Runs,
    shader: &'static Shader,
}

struct Shader {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
}

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("LARP_SNAPSHOT_SCATTER").is_ok_and(|v| v.trim() == "0"))
}

fn shader(host: &Host) -> Option<&'static Shader> {
    static SHADER: OnceLock<Option<Shader>> = OnceLock::new();
    if !on() {
        return None;
    }
    SHADER
        .get_or_init(|| match Shader::new(host) {
            Ok(shader) => {
                tracing::info!("fed snapshots: compute scatter dispatch active");
                Some(shader)
            }
            Err(e) => {
                tracing::warn!(error = %e, "fed snapshots: scatter shader unavailable, falling back to copies");
                None
            }
        })
        .as_ref()
}

pub(super) fn prewarm(host: &Host) {
    let _ = shader(host);
}

impl Shader {
    fn new(host: &Host) -> windows::core::Result<Self> {
        use windows::core::s;
        let code = compile(SCATTER_HLSL, s!("main"), s!("cs_5_1"))?;
        let root = root_signature_from_params(
            &host.device,
            &[
                root_param_constants(0, 1),
                root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_SRV, 0),
                root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_SRV, 1),
                root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_UAV, 0),
            ],
        )?;
        // SAFETY: bytecode and root signature remain valid across PSO creation.
        let pso = unsafe {
            host.device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            })?
        };
        Ok(Self { root, pso })
    }
}

fn entry(copy: &FedSnapshot) -> Option<[u32; 4]> {
    let src = if copy.copy_len == 0 { 0 } else { u32::try_from(copy.src_offset).ok()? };
    src.checked_add(copy.copy_len)?;
    let all = copy.copy_len.checked_add(copy.pad_len)?;
    copy.dst_offset.checked_add(all)?;
    ((src | copy.dst_offset | copy.copy_len | copy.pad_len) & 3 == 0)
        .then_some([src, copy.dst_offset, copy.copy_len / 4, all / 4])
}

fn plan(copies: &[FedSnapshot]) -> Option<Runs> {
    if copies.len() < LEAST {
        return None;
    }
    let mut runs = Runs::new();
    for (i, copy) in copies.iter().enumerate() {
        entry(copy)?;
        let src = (copy.copy_len != 0).then_some(copy.src_idx);
        if let Some(run) = runs.last_mut()
            && run.slab == copy.slab_idx
            && run.count < MOST_GROUPS
            && (src.is_none() || run.src.is_none() || run.src == src)
        {
            run.src = run.src.or(src);
            run.count += 1;
            continue;
        }
        if runs.len() == MOST_RUNS {
            return None;
        }
        runs.push(Run { src, slab: copy.slab_idx, first: u32::try_from(i).ok()?, count: 1 });
    }
    Some(runs)
}

pub(super) fn table(list: &HostList, copies: &[FedSnapshot]) -> Option<Table> {
    if !on() {
        return None;
    }
    let table = make(list, copies);
    count(table.is_some());
    table
}

fn count(dispatched: bool) {
    static BATCHES: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
    BATCHES[usize::from(dispatched)].fetch_add(1, Ordering::Relaxed);
    let [copied, dispatched] = BATCHES.each_ref().map(|n| n.load(Ordering::Relaxed));
    if (copied + dispatched).is_power_of_two() {
        tracing::info!(dispatched, copied, "fed snapshots: scatter vs copy batches");
    }
}

fn make(list: &HostList, copies: &[FedSnapshot]) -> Option<Table> {
    let runs = plan(copies)?;
    let shader = shader(host()?)?;
    let (gpu, data) = list.scratch(copies.len() as u64 * 16)?;
    let data = data.cast::<[u32; 4]>();
    for (i, copy) in copies.iter().enumerate() {
        let entry = entry(copy).expect("planned snapshot");
        // SAFETY: scratch buffer holds 16 bytes per snapshot, is 256-byte aligned,
        // exclusively owned by this call, and written once before submission.
        unsafe { data.add(i).write(entry) };
    }
    Some(Table { gpu, runs, shader })
}

impl Table {
    pub(super) fn record(&self, list: &ID3D12GraphicsCommandList7, batch: &FedSnapshots) {
        // SAFETY: open command list with validated scratch, slab, and source buffers.
        unsafe {
            list.SetComputeRootSignature(&self.shader.root);
            list.SetPipelineState(&self.shader.pso);
            list.SetComputeRootShaderResourceView(1, self.gpu);
            for run in &self.runs {
                let src = run.src.map_or(self.gpu, |i| batch.sources[i as usize].buffer.GetGPUVirtualAddress());
                list.SetComputeRootShaderResourceView(2, src);
                list.SetComputeRootUnorderedAccessView(3, batch.destinations[run.slab as usize].GetGPUVirtualAddress());
                list.SetComputeRoot32BitConstant(0, run.first, 0);
                list.Dispatch(run.count, 1, 1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(src_idx: u32, slab_idx: u32, src_offset: u64, copy_len: u32, pad_len: u32) -> FedSnapshot {
        FedSnapshot { src_offset, slab_idx, dst_offset: 256, src_idx, copy_len, pad_len }
    }

    #[test]
    fn only_whole_dwords_at_32_bit_offsets_go_to_the_shader() {
        assert_eq!(entry(&slot(0, 0, 20, 12, 244)), Some([20, 256, 3, 64]));
        assert_eq!(entry(&slot(0, 0, u64::MAX, 0, 256)), Some([0, 256, 0, 64]));
        for odd in [
            slot(0, 0, 21, 12, 244),
            slot(0, 0, 20, 13, 243),
            slot(0, 0, 1 << 32, 12, 244),
            slot(0, 0, u64::from(u32::MAX) - 3, 12, 244),
        ] {
            assert_eq!(entry(&odd), None);
            let mut copies = [slot(0, 0, 20, 12, 244); LEAST];
            assert!(plan(&copies).is_some());
            copies[3] = odd;
            assert_eq!(plan(&copies), None);
        }
        assert_eq!(plan(&[slot(0, 0, 20, 12, 244); LEAST - 1]), None);
    }

    #[test]
    fn a_run_has_one_source_and_one_slab_and_every_snapshot_is_in_one() {
        let zeros = |slab| slot(0, slab, 0, 0, 256);
        let read = |src, slab| slot(src, slab, 20, 12, 244);
        let copies = [zeros(0), read(1, 0), zeros(0), read(1, 0), read(2, 0), read(2, 1), zeros(1), read(2, 1)];
        let runs = plan(&copies).unwrap();
        assert_eq!(
            runs.as_slice(),
            &[
                Run { src: Some(1), slab: 0, first: 0, count: 4 },
                Run { src: Some(2), slab: 0, first: 4, count: 1 },
                Run { src: Some(2), slab: 1, first: 5, count: 3 },
            ]
        );
    }
}
