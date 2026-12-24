//! Sub-allocated heaps for small and medium read-only title textures
//! (`LARP_TEXTURE_SLAB`, default on): eliminates kernel paging calls and
//! per-resource alignment overhead for small tables and textures (`<= 1 MiB`
//! in 4 MiB bitmask slabs; `4..8 MiB` textures in pre-allocated 8 MiB single-use
//! heaps during steady gameplay).

use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
use windows::core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface};

const PIECE: u64 = 64 << 10;
const HEAP: u64 = 64 * PIECE;
const MOST: u32 = 16;

const WHOLE: u64 = 8 << 20;
const READY: usize = 2;
const WHOLES: u64 = 16;
const SETTLED: Duration = Duration::from_secs(20);

fn bits(piece: u32, count: u32) -> u64 {
    debug_assert!((1..=MOST).contains(&count) && piece + count <= 64);
    ((1 << count) - 1) << piece
}

fn run(free: u64, count: u32) -> Option<u32> {
    let starts = (1..count).fold(free, |starts, by| starts & (free >> by));
    (starts != 0).then(|| starts.trailing_zeros())
}

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| crate::perf_flags::env_default_on("LARP_TEXTURE_SLAB", "sub-allocated slabs for small read-only textures"))
}

struct Slab<H> {
    heap: H,
    free: AtomicU64,
}

struct Lease<H> {
    slab: Arc<Slab<H>>,
    piece: u32,
    count: u32,
}

impl<H> Lease<H> {
    fn offset(&self) -> u64 {
        u64::from(self.piece) * PIECE
    }
}

impl<H> Drop for Lease<H> {
    fn drop(&mut self) {
        let bits = bits(self.piece, self.count);
        let was = self.slab.free.fetch_or(bits, Ordering::Release);
        debug_assert!(was & bits == 0, "texslab piece freed twice");
    }
}

struct Slabs<H>(Vec<Arc<Slab<H>>>);

impl<H> Slabs<H> {
    fn take(&self, count: u32) -> Option<Lease<H>> {
        self.0.iter().find_map(|slab| {
            let piece = run(slab.free.load(Ordering::Acquire), count)?;
            slab.free.fetch_and(!bits(piece, count), Ordering::Acquire);
            Some(Lease { slab: slab.clone(), piece, count })
        })
    }

    fn short(&self) -> bool {
        !self.0.iter().any(|slab| run(slab.free.load(Relaxed), MOST).is_some())
    }

    fn spare(&mut self) -> Vec<Arc<Slab<H>>> {
        let mut kept = false;
        let (gone, stay) = self.0.drain(..).partition(|slab| {
            let empty = slab.free.load(Ordering::Acquire) == u64::MAX && Arc::strong_count(slab) == 1;
            empty && std::mem::replace(&mut kept, true)
        });
        self.0 = stay;
        gone
    }
}

static SLABS: Mutex<Slabs<ID3D12Heap>> = Mutex::new(Slabs(Vec::new()));
static COUNTS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static GROWING: Mutex<()> = Mutex::new(());
static AHEAD: AtomicBool = AtomicBool::new(false);
static ALIVE: AtomicU64 = AtomicU64::new(0);
static STANDING: Mutex<Vec<Whole>> = Mutex::new(Vec::new());
static ASKED: AtomicBool = AtomicBool::new(false);
static ASK_FROM: AtomicU64 = AtomicU64::new(0);

pub(crate) fn summary() -> [u64; 7] {
    let slabs = SLABS.lock().unwrap_or_else(|e| e.into_inner());
    let live = slabs.0.iter().map(|s| u64::from(s.free.load(Relaxed).count_zeros())).sum();
    let [placed, made, larger, missed] = COUNTS.each_ref().map(|c| c.load(Relaxed));
    [placed, made, slabs.0.len() as u64, live, larger, missed, ALIVE.load(Relaxed)]
}

fn slabs() -> std::sync::MutexGuard<'static, Slabs<ID3D12Heap>> {
    SLABS.lock().unwrap_or_else(|e| e.into_inner())
}

fn pieces(count: u32) -> Option<Lease<ID3D12Heap>> {
    let there = || {
        let slabs = slabs();
        let lease = slabs.take(count)?;
        Some((lease, slabs.short()))
    };
    let (lease, short) = match there() {
        Some(found) => found,
        None => {
            let _growing = GROWING.lock().unwrap_or_else(|e| e.into_inner());
            match there() {
                Some(found) => found,
                None => (grow(count)?, false),
            }
        }
    };
    if short && !AHEAD.swap(true, Relaxed) && !crate::heaps::ahead(grow_ahead) {
        AHEAD.store(false, Relaxed);
    }
    Some(lease)
}

fn grow_ahead() {
    {
        let _growing = GROWING.lock().unwrap_or_else(|e| e.into_inner());
        if slabs().short() {
            drop(grow(1));
        }
    }
    AHEAD.store(false, Relaxed);
}

fn grow(count: u32) -> Option<Lease<ID3D12Heap>> {
    let _zone = larp_tracy::zone!("small textures: heap allocation");
    let heap = heap_of(&crate::host::host()?.device, HEAP)?;
    COUNTS[1].fetch_add(1, Relaxed);
    let slab = Arc::new(Slab { heap, free: AtomicU64::new(!bits(0, count)) });
    let mut slabs = slabs();
    let gone = slabs.spare();
    slabs.0.push(slab.clone());
    drop(slabs);
    drop(gone);
    Some(Lease { slab, piece: 0, count })
}

fn heap_of(device: &ID3D12Device, bytes: u64) -> Option<ID3D12Heap> {
    let desc = D3D12_HEAP_DESC {
        SizeInBytes: bytes,
        Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
        Alignment: 0,
        Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES,
    };
    let mut heap: Option<ID3D12Heap> = None;
    let _driver = larp_tracy::zone!("driver: texture slab heap");
    // SAFETY: plain heap creation on live device.
    let made = unsafe { device.CreateHeap(&desc, &mut heap) };
    let Some(heap) = made.as_ref().ok().and(heap) else {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| tracing::warn!(error = ?made.err(), "small textures: slab heap creation refused; falling back to committed"));
        return None;
    };
    crate::host::name(&heap, || "small title texture slab".into());
    crate::hostmem::heap(crate::hostmem::Pool::Textures, &heap);
    Some(heap)
}

fn ready_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    crate::perf_flags::env_bool(&ON, "LARP_TEXTURE_READY", "standing 8 MiB heaps for mid-size gameplay textures")
}

struct Whole(ManuallyDrop<ID3D12Heap>);

impl Whole {
    fn new(device: &ID3D12Device) -> Option<Self> {
        let _zone = larp_tracy::zone!("larger textures: standing heap");
        let heap = heap_of(device, WHOLE)?;
        ALIVE.fetch_add(1, Relaxed);
        Some(Self(ManuallyDrop::new(heap)))
    }

    fn take() -> Option<Self> {
        let heap = standing().pop();
        if heap.is_some() || settled(crate::draw::world_drawn_for()) {
            COUNTS[if heap.is_some() { 2 } else { 3 }].fetch_add(1, Relaxed);
        }
        keep_ready();
        heap
    }
}

impl Drop for Whole {
    fn drop(&mut self) {
        ALIVE.fetch_sub(1, Relaxed);
        // SAFETY: extracted once in Drop.
        crate::host::release_later(vec![unsafe { ManuallyDrop::take(&mut self.0) }], WHOLE);
    }
}

fn standing() -> std::sync::MutexGuard<'static, Vec<Whole>> {
    STANDING.lock().unwrap_or_else(|e| e.into_inner())
}

fn settled(drawn: Option<Duration>) -> bool {
    drawn.is_some_and(|drawn| drawn >= SETTLED)
}

fn wanted(ready: usize, alive: u64, drawn: Option<Duration>) -> bool {
    ready < READY && alive < WHOLES && settled(drawn)
}

fn wanted_now() -> bool {
    wanted(standing().len(), ALIVE.load(Relaxed), crate::draw::world_drawn_for())
}

fn takes_whole(bytes: u64) -> bool {
    bytes > WHOLE / 2 && bytes <= WHOLE
}

fn keep_ready() {
    if ready_on()
        && wanted_now()
        && crate::host::now_ms() >= ASK_FROM.load(Relaxed)
        && !ASKED.swap(true, Relaxed)
        && !crate::heaps::ahead(make_ready)
    {
        ASKED.store(false, Relaxed);
    }
}

fn make_ready() {
    if wanted_now() {
        match room().then(crate::host::host).flatten().and_then(|host| Whole::new(&host.device)) {
            Some(heap) => standing().push(heap),
            None => ASK_FROM.store(crate::host::now_ms() + 1_000, Relaxed),
        }
    }
    ASKED.store(false, Relaxed);
}

fn room() -> bool {
    !crate::cardmem::tight_budget()
        && crate::cardmem::pressure_level() == 0
        && crate::cardmem::fresh_figures().is_some_and(|f| f.budget != 0 && f.used.saturating_add(WHOLE) <= f.target())
}

enum Held {
    Pieces(Lease<ID3D12Heap>),
    Whole(Whole),
}

impl Held {
    fn place(&self) -> (&ID3D12Heap, u64) {
        match self {
            Held::Pieces(lease) => (&lease.slab.heap, lease.offset()),
            Held::Whole(whole) => (&*whole.0, 0),
        }
    }
}

fn may_place(desc: &D3D12_RESOURCE_DESC1) -> bool {
    let texels = desc.Width.saturating_mul(u64::from(desc.Height)).saturating_mul(u64::from(desc.DepthOrArraySize));
    desc.Flags == D3D12_RESOURCE_FLAG_NONE
        && desc.Dimension != D3D12_RESOURCE_DIMENSION_BUFFER
        && desc.Layout == D3D12_TEXTURE_LAYOUT_UNKNOWN
        && desc.SampleDesc.Count <= 1
        && desc.Alignment <= PIECE
        && texels <= WHOLE * 2
}

pub(crate) fn texture(
    device: &ID3D12Device10,
    desc: &D3D12_RESOURCE_DESC1,
    layout: D3D12_BARRIER_LAYOUT,
    casts: &[DXGI_FORMAT],
) -> Option<ID3D12Resource> {
    if !may_place(desc) || !on() {
        return None;
    }
    static DEVICE12: OnceLock<Option<ID3D12Device12>> = OnceLock::new();
    let device12 = DEVICE12.get_or_init(|| device.cast().ok()).as_ref()?;
    let (count, formats) = (casts.len() as u32, casts.as_ptr());
    let some = !casts.is_empty();
    // SAFETY: valid device12 query on one D3D12_RESOURCE_DESC1.
    let info = unsafe {
        device12.GetResourceAllocationInfo3(
            0,
            1,
            desc,
            some.then_some(&raw const count),
            some.then_some(&raw const formats),
            None,
        )
    };
    if info.SizeInBytes == 0 || info.Alignment > PIECE {
        return None;
    }
    let small = info.SizeInBytes <= PIECE * u64::from(MOST);
    let held = if small {
        Held::Pieces(pieces(info.SizeInBytes.div_ceil(PIECE) as u32)?)
    } else if takes_whole(info.SizeInBytes) && ready_on() {
        Held::Whole(Whole::take()?)
    } else {
        return None;
    };
    let (heap, at) = held.place();
    let mut texture: Option<ID3D12Resource> = None;
    // SAFETY: unique sub-allocation within live heap.
    let made = unsafe {
        device.CreatePlacedResource2(
            heap,
            at,
            desc,
            layout,
            None,
            some.then_some(casts),
            &mut texture,
        )
    };
    let Some(texture) = made.as_ref().ok().and(texture) else {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| tracing::warn!(error = ?made.err(), "small textures: placement failed; committed fallback"));
        return None;
    };
    if !give_back_with(&texture, held) {
        return None;
    }
    if small {
        COUNTS[0].fetch_add(1, Relaxed);
        keep_ready();
    }
    Some(texture)
}

const TRACKER_KEY: GUID = GUID::from_u128(0xc2b1d7f4_3a86_4e0b_9d52_6f1e8a7b3c90);

fn give_back_with(texture: &ID3D12Resource, held: Held) -> bool {
    let tracker = Box::into_raw(Box::new(Tracker { vtable: &TRACKER_VTABLE, refs: AtomicU32::new(1), held: Some(held) }));
    // SAFETY: valid freshly boxed COM object with refcount 1.
    let unknown = unsafe { IUnknown::from_raw(tracker.cast()) };
    // SAFETY: binds tracker lifetime to resource destruction.
    match unsafe { texture.SetPrivateDataInterface(&TRACKER_KEY, &unknown) } {
        Ok(()) => true,
        Err(e) => {
            // SAFETY: single owner on failure.
            std::mem::forget(unsafe { (*tracker).held.take() });
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| tracing::warn!(error = %e, "small textures: tracker attachment failed"));
            false
        }
    }
}

#[repr(C)]
struct Tracker {
    vtable: &'static IUnknown_Vtbl,
    refs: AtomicU32,
    held: Option<Held>,
}

static TRACKER_VTABLE: IUnknown_Vtbl =
    IUnknown_Vtbl { QueryInterface: tracker_query, AddRef: tracker_add, Release: tracker_release };

unsafe extern "system" fn tracker_query(this: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    use windows::Win32::Foundation::{E_NOINTERFACE, E_POINTER, S_OK};
    if out.is_null() {
        return E_POINTER;
    }
    // SAFETY: caller provides output pointer.
    unsafe {
        if !iid.is_null() && *iid == IUnknown::IID {
            tracker_add(this);
            out.write(this);
            S_OK
        } else {
            out.write(std::ptr::null_mut());
            E_NOINTERFACE
        }
    }
}

unsafe extern "system" fn tracker_add(this: *mut c_void) -> u32 {
    // SAFETY: live tracker instance.
    unsafe { &*this.cast::<Tracker>() }.refs.fetch_add(1, Relaxed) + 1
}

unsafe extern "system" fn tracker_release(this: *mut c_void) -> u32 {
    // SAFETY: live tracker instance.
    let left = unsafe { &*this.cast::<Tracker>() }.refs.fetch_sub(1, Ordering::Release) - 1;
    if left == 0 {
        std::sync::atomic::fence(Ordering::Acquire);
        // SAFETY: last reference released.
        let tracker = unsafe { Box::from_raw(this.cast::<Tracker>()) };
        if let Some(held) = tracker.held {
            crate::host::retire(held);
        }
    }
    left
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slab(heap: u32) -> Arc<Slab<u32>> {
        Arc::new(Slab { heap, free: AtomicU64::new(u64::MAX) })
    }

    #[test]
    fn suballocated_pieces_do_not_overlap_and_recycle_on_drop() {
        let slabs = Slabs(vec![slab(0), slab(1)]);
        let taken: Vec<_> = (0..128).map(|_| slabs.take(1).expect("piece")).collect();
        let places: std::collections::BTreeSet<_> = taken.iter().map(|l| (l.slab.heap, l.offset())).collect();
        assert_eq!(places.len(), 128);
        assert!(slabs.take(1).is_none());
        let mut taken = taken;
        let back = taken.swap_remove(70);
        let place = (back.slab.heap, back.offset());
        drop(back);
        let again = slabs.take(1).expect("recycled piece");
        assert_eq!((again.slab.heap, again.offset()), place);
    }

    #[test]
    fn multi_piece_runs_coalesce_and_respect_contig_boundaries() {
        let slabs = Slabs(vec![slab(0)]);
        let one = slabs.take(1).expect("piece");
        let two = slabs.take(2).expect("2 pieces");
        assert_eq!((one.offset(), two.offset()), (0, PIECE));
        drop(one);
        let more = slabs.take(2).expect("skips 1-piece hole");
        assert_eq!(more.offset(), 3 * PIECE);
        assert_eq!(slabs.take(1).expect("fills 1-piece hole").offset(), 0);
    }
}
