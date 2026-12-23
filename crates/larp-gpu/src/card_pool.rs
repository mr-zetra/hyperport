//! Small device-local overwrite-before-read buffers suballocated from 4 MiB
//! heaps (`LARP_CARD_POOL`, default on; `0` disables).
//!
//! Avoids per-resource committed allocation overhead (e.g. 256 KiB alignment
//! on AMD and kernel paging calls on all GPUs) for tiny <= 256 KiB buffers.

use std::sync::Mutex;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::core::Interface;

const BLOCK: u64 = 4 << 20;
const SLOT: u64 = 64 << 10;
const SLOTS: u32 = (BLOCK / SLOT) as u32;
pub(crate) const MOST: u64 = 256 << 10;
const _: () = assert!(SLOTS == u64::BITS && MOST == 4 * SLOT);
const RECLAIM_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

struct Block {
    heap: ID3D12Heap,
    used: u64,
}
// SAFETY: D3D12 heaps are free-threaded.
unsafe impl Send for Block {}

#[derive(Default)]
struct Pool {
    blocks: Vec<Block>,
    live: Vec<(ID3D12Resource, usize, u64)>,
    reclaimed: Option<std::time::Instant>,
}
// SAFETY: D3D12 resources and heaps are free-threaded.
unsafe impl Send for Pool {}

static POOL: Mutex<Option<Pool>> = Mutex::new(None);

/// Whether small overwrite-before-read device-local buffers use the 4 MiB pool.
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        !std::env::var("LARP_CARD_POOL")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
    })
}

fn mask(first: u32, n: u32) -> u64 {
    (if n >= 64 { u64::MAX } else { (1u64 << n) - 1 }) << first
}

fn placement(used: u64, n: u32) -> Option<u32> {
    debug_assert!((1..=4).contains(&n));
    let free = !used;
    let pairs = free & (free >> 1);
    let starts = match n {
        1 => free,
        2 => pairs,
        3 => pairs & (free >> 2),
        _ => pairs & (pairs >> 2),
    };
    if starts == 0 {
        return None;
    }
    let exact = starts & !(free << 1) & !(free >> n);
    Some(if exact != 0 { exact } else { starts }.trailing_zeros())
}

impl Pool {
    fn reclaim(&mut self) {
        self.reclaimed = Some(std::time::Instant::now());
        let blocks = &mut self.blocks;
        self.live.retain(|(buffer, block, bits)| {
            if crate::host::references(buffer) <= 1 {
                blocks[*block].used &= !bits;
                false
            } else {
                true
            }
        });
    }

    fn room(&self, n: u32) -> Option<(usize, u32)> {
        self.blocks
            .iter()
            .enumerate()
            .filter_map(|(b, block)| {
                let first = placement(block.used, n)?;
                Some((block.used.count_ones(), b, first))
            })
            .max_by_key(|&(used, _, _)| used)
            .map(|(_, b, first)| (b, first))
    }

    fn trim_empty(&mut self, keep_empty: usize) -> Vec<ID3D12Heap> {
        self.reclaim();
        if self.blocks.iter().filter(|b| b.used == 0).nth(keep_empty).is_none() {
            return Vec::new();
        }
        let mut kept_empty = 0usize;
        let mut remap = vec![usize::MAX; self.blocks.len()];
        let mut new_blocks = Vec::with_capacity(self.blocks.len());
        let mut dropped = Vec::new();
        for (old_idx, block) in self.blocks.drain(..).enumerate() {
            if block.used == 0 {
                if kept_empty < keep_empty {
                    kept_empty += 1;
                    remap[old_idx] = new_blocks.len();
                    new_blocks.push(block);
                } else {
                    dropped.push(block.heap);
                }
            } else {
                remap[old_idx] = new_blocks.len();
                new_blocks.push(block);
            }
        }
        self.blocks = new_blocks;
        if !dropped.is_empty() {
            for (_, block_idx, _) in &mut self.live {
                *block_idx = remap[*block_idx];
            }
        }
        dropped
    }

    fn reserve_existing(&mut self, n: u32) -> Option<(ID3D12Heap, u32)> {
        let due = self.reclaimed.is_none_or(|t| t.elapsed() >= RECLAIM_EVERY);
        if due {
            self.reclaim();
        }
        if let Some(slot) = self.try_reserve(n) {
            return Some(slot);
        }
        if due || self.live.is_empty() {
            return None;
        }
        self.reclaim();
        self.try_reserve(n)
    }

    fn try_reserve(&mut self, n: u32) -> Option<(ID3D12Heap, u32)> {
        let (block, first) = self.room(n)?;
        self.blocks[block].used |= mask(first, n);
        Some((self.blocks[block].heap.clone(), first))
    }

    fn adopt_heap_and_reserve(&mut self, heap: ID3D12Heap, n: u32) -> ((ID3D12Heap, u32), Option<ID3D12Heap>) {
        if let Some(existing) = self.try_reserve(n) {
            return (existing, Some(heap));
        }
        crate::hostmem::heap_of_pieces(crate::hostmem::Place::Card, BLOCK);
        let reserved_heap = heap.clone();
        self.blocks.push(Block { heap, used: mask(0, n) });
        ((reserved_heap, 0), None)
    }

    fn find_block_by_raw(&self, heap_raw: usize) -> Option<usize> {
        self.blocks.iter().position(|b| b.heap.as_raw() as usize == heap_raw)
    }

    fn commit_reservation(&mut self, heap_raw: usize, first: u32, n: u32, buffer: ID3D12Resource) -> ID3D12Resource {
        if let Some(block) = self.find_block_by_raw(heap_raw) {
            self.live.push((buffer.clone(), block, mask(first, n)));
        }
        buffer
    }

    fn release_reservation(&mut self, heap_raw: usize, first: u32, n: u32) {
        if let Some(block) = self.find_block_by_raw(heap_raw) {
            self.blocks[block].used &= !mask(first, n);
        }
    }
}

fn create_pool_heap(device: &ID3D12Device) -> Option<ID3D12Heap> {
    let desc = D3D12_HEAP_DESC {
        SizeInBytes: BLOCK,
        Properties: D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            ..Default::default()
        },
        Alignment: D3D12_DEFAULT_RESOURCE_PLACEMENT_ALIGNMENT as u64,
        Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
    };
    let mut heap: Option<ID3D12Heap> = None;
    // SAFETY: device-local heap creation outside `POOL`.
    if let Err(e) = unsafe { device.CreateHeap(&desc, &mut heap) } {
        tracing::warn!(error = %e, "card_pool: failed to create heap; falling back to committed");
        return None;
    }
    let heap = heap?;
    crate::host::name(&heap, || "small device-local buffer pool".into());
    if let (Ok(d1), Ok(pageable)) = (device.cast::<ID3D12Device1>(), heap.cast::<ID3D12Pageable>()) {
        let prio = D3D12_RESIDENCY_PRIORITY_HIGH;
        let objects = [Some(pageable)];
        // SAFETY: one live pageable heap belonging to `device`.
        let _ = unsafe { d1.SetResidencyPriority(1, objects.as_ptr(), &prio) };
    }
    Some(heap)
}

/// Reclaims dropped buffers and retires empty 4 MiB heaps beyond `keep_empty`.
pub(crate) fn trim(keep_empty: usize) {
    let (dropped, remaining) = {
        let mut guard = POOL.lock().unwrap_or_else(|e| e.into_inner());
        let Some(pool) = guard.as_mut() else {
            return;
        };
        let dropped = pool.trim_empty(keep_empty);
        (dropped, pool.blocks.len())
    };
    if !dropped.is_empty() {
        let freed_mb = (dropped.len() as u64 * BLOCK) >> 20;
        tracing::debug!(
            freed_blocks = dropped.len(),
            freed_mb,
            remaining_blocks = remaining,
            remaining_mb = (remaining as u64 * BLOCK) >> 20,
            "small device-local buffers: empty heaps returned"
        );
        for heap in dropped {
            crate::hostmem::heap_of_pieces_gone(crate::hostmem::Place::Card, BLOCK);
            crate::host::retire(heap);
        }
    }
}

/// A device-local UAV buffer of `size` bytes placed in a shared 4 MiB heap.
pub(crate) fn buffer(device: &ID3D12Device, size: u64) -> Option<ID3D12Resource> {
    if !on() || size == 0 || size > MOST {
        return None;
    }
    let n = size.div_ceil(SLOT) as u32;
    let reserved = {
        let mut guard = POOL.lock().unwrap_or_else(|e| e.into_inner());
        guard.get_or_insert_with(Pool::default).reserve_existing(n)
    };
    let (heap, first) = match reserved {
        Some(slot) => slot,
        None => {
            let new_heap = create_pool_heap(device)?;
            let (slot, redundant) = {
                let mut guard = POOL.lock().unwrap_or_else(|e| e.into_inner());
                guard
                    .get_or_insert_with(Pool::default)
                    .adopt_heap_and_reserve(new_heap, n)
            };
            drop(redundant);
            slot
        }
    };
    let heap_raw = heap.as_raw() as usize;
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    let mut buffer: Option<ID3D12Resource> = None;
    // SAFETY: placed inside reserved 64 KiB-aligned slots while `POOL` is unlocked.
    let made = unsafe {
        device.CreatePlacedResource(
            &heap,
            u64::from(first) * SLOT,
            &desc,
            D3D12_RESOURCE_STATE_COMMON,
            None,
            &mut buffer,
        )
    };
    let mut guard = POOL.lock().unwrap_or_else(|e| e.into_inner());
    let pool = guard.get_or_insert_with(Pool::default);
    match made.as_ref().ok().and(buffer) {
        Some(buffer) => Some(pool.commit_reservation(heap_raw, first, n, buffer)),
        None => {
            if let Err(e) = made {
                tracing::warn!(error = %e, size, "card_pool: CreatePlacedResource failed; falling back to committed");
            }
            pool.release_reservation(heap_raw, first, n);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_cover_the_slots_asked() {
        assert_eq!(mask(0, 1), 1);
        assert_eq!(mask(3, 2), 0b11000);
        assert_eq!(mask(0, 64), u64::MAX);
        assert_eq!(mask(60, 4), 0xf << 60);
    }

    #[test]
    fn exact_holes_preserve_room_for_larger_bursts() {
        let mut used = !(mask(0, 4) | mask(12, 2) | mask(63, 1));
        for (n, expected) in [(1, 63), (2, 12), (4, 0)] {
            let first = placement(used, n).unwrap();
            assert_eq!(first, expected);
            used |= mask(first, n);
        }
        assert_eq!(used, u64::MAX);
        assert_eq!(placement(used, 1), None);
    }

    #[test]
    fn placement_matches_run_search_at_both_heap_edges() {
        for bits in 0..=255u64 {
            for used in [!bits, !(bits << 56), bits * 0x0101_0101_0101_0101] {
                for n in 1..=4 {
                    let mut fits = (0..=SLOTS - n).filter(|&i| used & mask(i, n) == 0);
                    let exact = fits.clone().find(|&i| {
                        (i == 0 || used & mask(i - 1, 1) != 0)
                            && (i + n == SLOTS || used & mask(i + n, 1) != 0)
                    });
                    assert_eq!(placement(used, n), exact.or_else(|| fits.next()));
                }
            }
        }
    }
}
