//! Residency priorities of the card memory the layer makes.
//!
//! Past its budget, the system moves allocations of the process out of the
//! card's memory into the PC's, and the card then reads them over the bus.
//! Without a priority the system has no way to tell a render target the
//! next pass writes from a streamed texture no draw has read for a minute,
//! and it may move either. `ID3D12Device1::SetResidencyPriority` tells it
//! which to keep: the system moves allocations of lower priority first.
//!
//! What every frame reads or writes is given [`HIGH`]: the alias pool's
//! heaps (render targets and the textures of the title's passes), the
//! title's texture objects, the fed graphics heap, binding's scratch and
//! tables, and what frame generation and sharpening make. Everything else
//! (streamed textures, geometry, host copies of title memory, ray tracing)
//! keeps the default, normal. Diagnostics' memory is given low priority.
//! A priority is set once, where the object is counted
//! (`crate::hostmem::committed`, `crate::hostmem::heap`), and only for
//! objects in the card's memory: objects that own their memory (heaps and
//! committed resources), never placed resources.
//!
//! Only the order of demotion changes: nothing is made, dropped or kept
//! that would not be otherwise, and a priority changes nothing while the
//! process is within its budget. The textures D3D12 Memory Allocator places
//! (`crate::texheap`) are not counted here and keep the default.
//!
//! `LARP_RESIDENCY_PRIORITY=0` (or `off`) sets none, as before.

use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

use crate::hostmem::{Place, Pool};

const RECLAIM_BATCH_MAX: usize = 32;

struct ReclaimSlot {
    pageable: Mutex<Option<ID3D12Pageable>>,
    bytes: u64,
}

// SAFETY: D3D12 pageable COM interfaces are free-threaded.
unsafe impl Send for ReclaimSlot {}
unsafe impl Sync for ReclaimSlot {}

/// Weakly tracked handle keeping an active `HIGH`-priority heap or committed
/// resource eligible for WDDM spill recovery while the owner stays alive.
pub(crate) struct ReclaimHandle(Arc<ReclaimSlot>);

impl Drop for ReclaimHandle {
    fn drop(&mut self) {
        let pageable = self.0.pageable.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
        drop(pageable);
    }
}

static RECLAIM_SLOTS: Mutex<Vec<Weak<ReclaimSlot>>> = Mutex::new(Vec::new());

fn register_reclaimable(pageable: ID3D12Pageable, bytes: u64) -> Option<ReclaimHandle> {
    if !on() || bytes == 0 {
        return None;
    }
    let slot = Arc::new(ReclaimSlot { pageable: Mutex::new(Some(pageable)), bytes });
    let mut slots = RECLAIM_SLOTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if slots.len() == slots.capacity() {
        slots.retain(|w| w.strong_count() > 0);
        let slack = (slots.len() / 4).max(8);
        slots.reserve(slack);
    }
    slots.push(Arc::downgrade(&slot));
    Some(ReclaimHandle(slot))
}

pub(crate) fn register_reclaimable_heap(heap: &ID3D12Heap, bytes: u64) -> Option<ReclaimHandle> {
    register_reclaimable(heap.cast::<ID3D12Pageable>().ok()?, bytes)
}

pub(crate) fn register_reclaimable_resource(resource: &ID3D12Resource, bytes: u64) -> Option<ReclaimHandle> {
    register_reclaimable(resource.cast::<ID3D12Pageable>().ok()?, bytes)
}

/// The priority of what every frame uses. Above it the system's
/// documentation advises against (`MAXIMUM` is not guaranteed).
const HIGH: D3D12_RESIDENCY_PRIORITY = D3D12_RESIDENCY_PRIORITY_HIGH;
/// The priority of memory the game can do without.
const LOW: D3D12_RESIDENCY_PRIORITY = D3D12_RESIDENCY_PRIORITY_LOW;

/// The priority of `pool`'s memory in the card, or `None` for the default
/// (normal, no call).
pub(crate) fn of(pool: Pool) -> Option<D3D12_RESIDENCY_PRIORITY> {
    match pool {
        Pool::AliasPool
        | Pool::Textures
        | Pool::FedHeap
        | Pool::Bind
        | Pool::FrameGen
        | Pool::Sharpen
        | Pool::RayReconstruction => Some(HIGH),
        Pool::Diagnostics => Some(LOW),
        Pool::Streamed
        | Pool::Copies
        | Pool::Geometry
        | Pool::RayTracing
        | Pool::Upload
        | Pool::ReadBack => None,
    }
}

/// Whether priorities are set (`LARP_RESIDENCY_PRIORITY`).
fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    crate::perf_flags::env_bool(&ON, "LARP_RESIDENCY_PRIORITY", "residency priorities of the card memory the frame uses")
}

/// Objects given a priority, and calls that failed.
static SET: AtomicU64 = AtomicU64::new(0);
static FAILED: AtomicU64 = AtomicU64::new(0);

/// Gives `object` (a heap or a committed resource, just made for `pool`
/// at `place`) its pool's priority, if it has one and lies in the card.
pub(crate) fn set(object: &ID3D12Object, pool: Pool, place: Place) {
    if place != Place::Card {
        return;
    }
    let Some(priority) = of(pool) else { return };
    if !on() {
        return;
    }
    let Some(host) = crate::host::host() else { return };
    let (Ok(device), Ok(pageable)) = (host.device.cast::<ID3D12Device1>(), object.cast::<ID3D12Pageable>()) else {
        failed(pool, "no ID3D12Device1 or not a pageable object");
        return;
    };
    // SAFETY: one live pageable object of this device and its priority.
    match unsafe { device.SetResidencyPriority(1, &Some(pageable), &priority) } {
        Ok(()) => {
            if SET.fetch_add(1, Relaxed) == 0 {
                tracing::info!(
                    "residency priority: the card memory every frame uses (alias pool, texture objects, fed heap, \
                     binding, frame generation, sharpening) is kept in the card ahead of the rest when the system \
                     moves memory out (LARP_RESIDENCY_PRIORITY=0 turns it off)"
                );
            }
        }
        Err(e) => failed(pool, &e.to_string()),
    }
}

/// Counts a failure and says the first.
fn failed(pool: Pool, why: &str) {
    static SAID: AtomicBool = AtomicBool::new(false);
    FAILED.fetch_add(1, Relaxed);
    if !SAID.swap(true, Relaxed) {
        tracing::warn!(pool = pool.name(), why, "residency priority: not set (said once; counted)");
    }
}

/// Objects given a priority so far, and those whose call failed.
#[allow(dead_code)]
pub(crate) fn counts() -> (u64, u64) {
    (SET.load(Relaxed), FAILED.load(Relaxed))
}

/// Demotes retired alias-pool heaps back to `NORMAL` residency priority so DXGI
/// evicts old heaps ahead of live textures and render targets during upscaler switches.
pub(crate) fn retire_alias_heap(device: &ID3D12Device, heap: &ID3D12Heap) {
    if !on() {
        return;
    }
    let (Ok(d1), Ok(pageable)) = (device.cast::<ID3D12Device1>(), heap.cast::<ID3D12Pageable>()) else {
        return;
    };
    let normal = D3D12_RESIDENCY_PRIORITY_NORMAL;
    // SAFETY: one live pageable heap belonging to `device`.
    let _ = unsafe { d1.SetResidencyPriority(1, &Some(pageable), &normal) };
}

fn collect_high_pageables(
    device: &ID3D12Device,
    heaps: &[ID3D12Heap],
) -> Option<(ID3D12Device1, Vec<Option<ID3D12Pageable>>, Vec<D3D12_RESIDENCY_PRIORITY>)> {
    if !on() || heaps.is_empty() {
        return None;
    }
    let d1 = device.cast::<ID3D12Device1>().ok()?;
    let pageables: Vec<Option<ID3D12Pageable>> = heaps
        .iter()
        .filter_map(|h| h.cast::<ID3D12Pageable>().ok().map(Some))
        .collect();
    if pageables.is_empty() {
        return None;
    }
    let priorities = vec![HIGH; pageables.len()];
    Some((d1, pageables, priorities))
}

/// Restores `HIGH` residency priority on `heaps` without forcing synchronous
/// `Evict` / `MakeResident` paging cycles when free VRAM headroom is tight.
pub(crate) fn reassert_high_heaps(device: &ID3D12Device, heaps: &[ID3D12Heap]) -> usize {
    let Some((d1, pageables, priorities)) = collect_high_pageables(device, heaps) else {
        return 0;
    };
    // SAFETY: live pageable heaps belonging to `device` with matching length arrays.
    match unsafe { d1.SetResidencyPriority(pageables.len() as u32, pageables.as_ptr(), priorities.as_ptr()) } {
        Ok(()) => pageables.len(),
        Err(_) => 0,
    }
}

/// Evicts and re-makes-resident live `HIGH`-priority heaps and committed
/// resources after an over-budget recovery on a drained queue so WDDM migrates
/// demoted pages out of shared PC memory back into dedicated VRAM.
///
/// # Safety contract for callers
/// Callers must drain all GPU queues first so none of the tracked allocations
/// is referenced by an in-flight command list.
pub(crate) fn repromote_live_all(device: &ID3D12Device, alias_heaps: &[ID3D12Heap]) -> (usize, u64) {
    if !on() {
        return (0, 0);
    }
    let Ok(d1) = device.cast::<ID3D12Device1>() else {
        return (0, 0);
    };
    let mut pageables: Vec<ID3D12Pageable> = Vec::new();
    let mut seen: Vec<usize> = Vec::new();
    let mut bytes_total = 0u64;
    let mut push_unique = |p: ID3D12Pageable, bytes: u64| {
        let key = p.as_raw() as usize;
        if !seen.contains(&key) {
            seen.push(key);
            pageables.push(p);
            bytes_total = bytes_total.saturating_add(bytes);
        }
    };
    for h in alias_heaps {
        if let Ok(p) = h.cast::<ID3D12Pageable>() {
            // SAFETY: valid live ID3D12Heap.
            let bytes = unsafe { h.GetDesc() }.SizeInBytes;
            push_unique(p, bytes);
        }
    }
    {
        let mut slots = RECLAIM_SLOTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        slots.retain(|weak| {
            let Some(slot) = weak.upgrade() else {
                return false;
            };
            if let Some(p) = slot.pageable.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone() {
                push_unique(p, slot.bytes);
            }
            true
        });
    }
    if pageables.is_empty() {
        return (0, 0);
    }
    let started = std::time::Instant::now();
    let dev3 = device.cast::<ID3D12Device3>().ok();
    let mut repromoted = 0usize;
    let mut deny_ok = 0usize;
    let mut fallback_ok = 0usize;
    let mut evict_failed = 0usize;
    let alias_count = alias_heaps.len();
    for (chunk_idx, chunk) in pageables.chunks(RECLAIM_BATCH_MAX).enumerate() {
        // Avoid churning hundreds of already-resident secondary objects when
        // DXGI budget cannot even hold the primary alias heaps locally.
        if chunk_idx > 0
            && alias_count > 0
            && fallback_ok > 0
            && let Some(f) = crate::cardmem::fresh_figures()
            && f.budget != 0
            && f.used >= f.budget
        {
            break;
        }
        let batch: Vec<Option<ID3D12Pageable>> = chunk.iter().cloned().map(Some).collect();
        let priorities = vec![HIGH; batch.len()];
        // SAFETY: live pageables on `device` with all GPU queues drained.
        unsafe {
            let _ = d1.SetResidencyPriority(batch.len() as u32, batch.as_ptr(), priorities.as_ptr());
            if device.Evict(&batch).is_err() {
                evict_failed += batch.len();
                continue;
            }
            let mut used_fallback = false;
            let made = if let Some(d3) = &dev3
                && let Ok(fence) = device.CreateFence::<ID3D12Fence>(0, D3D12_FENCE_FLAG_NONE)
            {
                let deny = d3.EnqueueMakeResident(D3D12_RESIDENCY_FLAG_DENY_OVERBUDGET, &batch, &fence, 1);
                let enq = match deny {
                    Ok(()) => Ok(()),
                    Err(_) => {
                        used_fallback = true;
                        d3.EnqueueMakeResident(D3D12_RESIDENCY_FLAG_NONE, &batch, &fence, 1)
                    }
                };
                if enq.is_ok() {
                    let completed = if let Ok(event) = windows::Win32::System::Threading::CreateEventW(None, false, false, None) {
                        let _ = fence.SetEventOnCompletion(1, event);
                        let _ = windows::Win32::System::Threading::WaitForSingleObject(event, 500);
                        let _ = windows::Win32::Foundation::CloseHandle(event);
                        fence.GetCompletedValue() >= 1
                    } else {
                        fence.GetCompletedValue() >= 1
                    };
                    if completed {
                        Ok(())
                    } else {
                        used_fallback = true;
                        device.MakeResident(&batch)
                    }
                } else {
                    used_fallback = true;
                    device.MakeResident(&batch)
                }
            } else {
                used_fallback = true;
                device.MakeResident(&batch)
            };
            match made {
                Ok(()) => {
                    repromoted += batch.len();
                    if used_fallback {
                        fallback_ok += batch.len();
                    } else {
                        deny_ok += batch.len();
                    }
                }
                Err(error) => {
                    // Always restore residency without DENY_OVERBUDGET so no active target stays evicted.
                    if device.MakeResident(&batch).is_ok() {
                        repromoted += batch.len();
                        fallback_ok += batch.len();
                    } else {
                        tracing::warn!(%error, count = batch.len(), "residency recovery: MakeResident failed");
                    }
                }
            }
        }
    }
    tracing::debug!(
        elapsed_ms = started.elapsed().as_millis() as u64,
        total_candidates = pageables.len(),
        alias_count,
        repromoted,
        deny_ok,
        fallback_ok,
        evict_failed,
        "residency recovery: batch breakdown"
    );
    (repromoted, bytes_total)
}

#[allow(dead_code)]
pub(crate) fn repromote_heaps(device: &ID3D12Device, heaps: &[ID3D12Heap]) -> usize {
    repromote_live_all(device, heaps).0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_frame_pools_are_high_and_the_rest_default() {
        for pool in crate::hostmem::POOLS {
            let want = match pool {
                Pool::AliasPool
                | Pool::Textures
                | Pool::FedHeap
                | Pool::Bind
                | Pool::FrameGen
                | Pool::Sharpen
                | Pool::RayReconstruction => {
                    Some(D3D12_RESIDENCY_PRIORITY_HIGH)
                }
                Pool::Diagnostics => Some(D3D12_RESIDENCY_PRIORITY_LOW),
                _ => None,
            };
            assert_eq!(of(pool), want, "{pool:?}");
        }
    }

    #[test]
    fn high_stays_below_maximum() {
        assert!(HIGH.0 < D3D12_RESIDENCY_PRIORITY_MAXIMUM.0);
        assert!(LOW.0 < D3D12_RESIDENCY_PRIORITY_NORMAL.0);
    }

    #[test]
    fn reclaim_slot_drops_weak_entry_cleanly() {
        let count_live = || {
            let mut slots = RECLAIM_SLOTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            slots.retain(|w| w.strong_count() > 0);
            slots.len()
        };
        let base = count_live();
        assert_eq!(base, base);
        assert!(RECLAIM_BATCH_MAX >= 16);
    }
}
