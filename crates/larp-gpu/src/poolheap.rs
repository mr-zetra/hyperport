//! The title's alias pool on the host: its resources' host copies share
//! memory where the title has them share physical pages.
//!
//! The title's render targets, the other textures its passes write and its
//! pass-lifetime buffers lie in one reservation, the alias pool, whose
//! address pages show few physical pages: resources whose passes do not
//! overlap are given the same pages.
//!
//! Here the pool's resources are placed in one heap, and two of them
//! overlap in it only if the title has them share a physical page. That
//! restriction is what makes the title's own records enough: the title
//! takes a resource into use by a barrier from the undefined layout, with
//! the discard flag or a clear behind it for a texture, and at that barrier
//! puts every resource that shares a page with it back to undefined
//! (`crate::barriers` passes them unchanged), which is what D3D12 asks of
//! resources that share memory.
//!
//! **Tiled.** Where the host has one heap for any resource and tiled
//! resources of the second tier, copies are reserved instead and their
//! 64 KiB tiles mapped to the heap's tiles as the title maps its pages
//! ([`tile_layout`], [`map`]). The mappings go to the graphics queue ahead
//! of the next submission's lists ([`send`]).
//!
//! **The members** are the title's objects at addresses in the pool
//! ([`member`], at `crate::resource` `create_at_address`; [`gone`] at their
//! end).
//!
//! **The layout** of a reservation is made at the first host copy asked
//! for in it ([`texture`], [`buffer_where`]): superseded layouts and heaps
//! drop immediately outside `STATE`, while live placed/tiled resources keep
//! COM heap references only while needed, eliminating AliasPool VRAM bloat
//! across consecutive upscaler or resolution switches.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{
    AtomicBool, AtomicU64,
    Ordering::{Acquire, Relaxed, Release},
};
use std::sync::{Arc, Mutex};

use windows::Win32::Graphics::Direct3D12::{
    D3D12_FEATURE_D3D12_OPTIONS, D3D12_FEATURE_DATA_D3D12_OPTIONS, D3D12_HEAP_DESC, D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
    D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES, D3D12_HEAP_FLAG_ALLOW_ONLY_RT_DS_TEXTURES, D3D12_HEAP_FLAG_NONE,
    D3D12_HEAP_FLAGS, D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESIDENCY_PRIORITY_HIGH, D3D12_RESOURCE_DESC,
    D3D12_RESOURCE_DIMENSION_BUFFER, D3D12_RESOURCE_DIMENSION_TEXTURE3D, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
    D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, D3D12_RESOURCE_HEAP_TIER_2, D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE,
    D3D12_TILE_MAPPING_FLAG_NONE, D3D12_TILE_REGION_SIZE, D3D12_TILED_RESOURCE_COORDINATE,
    D3D12_TILED_RESOURCES_TIER_2, D3D12_TILED_RESOURCES_TIER_3, ID3D12Device1, ID3D12Heap, ID3D12Pageable, ID3D12Resource,
};
use windows::core::Interface;

const PAGE: usize = 64 << 10;

/// A title object at an address of the pool.
struct Member {
    object: usize,
    placement: u64,
    layout: Option<u64>,
    end: usize,
    desc: D3D12_RESOURCE_DESC,
    casts: Box<[u32]>,
}

impl Member {
    fn fits(&self, placement: u64, end: usize) -> bool {
        self.placement == placement && self.end <= end
    }
}

/// Where a member's host copy lies.
struct Place {
    heap: usize,
    offset: u64,
    desc: D3D12_RESOURCE_DESC,
    tiles: Option<Arc<[u32]>>,
}

/// Where a host copy goes ([`texture`], [`buffer_where`]): placed in a heap at an
/// offset, or reserved with its tiles mapped to the heap's tiles ([`map`]).
pub(crate) enum Where {
    Placed(ID3D12Heap, u64),
    Tiled(ID3D12Heap, Arc<[u32]>),
}

/// A reservation's layout.
struct Layout {
    id: u64,
    range: (usize, usize),
    placement: u64,
    heaps: Vec<ID3D12Heap>,
    places: HashMap<usize, Place>,
    /// Object-view keys (index and generation), never host pointers or COM
    /// references so superseded heaps drop immediately.
    released: HashSet<u64>,
}

#[derive(Default)]
struct State {
    members: BTreeMap<usize, Member>,
    layouts: Vec<Layout>,
    /// Displaced objects still awaiting Drop. Holds no heap, view, or resource.
    late: HashMap<(usize, usize), u64>,
    /// Member addresses already reported ended, cleared if re-registered in `member()`.
    ended_addresses: HashSet<usize>,
    /// Reservations (with their placement) where no heap could be made.
    refused: Vec<(usize, usize, u64)>,
    reset: ResetViews,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for State {}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn state() -> std::sync::MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn let_go() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::enabled_by_default("LARP_ALIAS_LET_GO"))
}

impl State {
    fn add_member(&mut self, address: usize, member: Member, track: bool) {
        self.ended_addresses.remove(&address);
        if let Some(old) = self.members.insert(address, member)
            && track
            && let Some(id) = old.layout
        {
            self.late.insert((old.object, address), id);
        }
    }

    fn publish(&mut self, layout: Layout) {
        for address in layout.places.keys() {
            let member = self.members.get_mut(address).expect("laid out under STATE");
            debug_assert!(member.layout.is_none());
            member.layout = Some(layout.id);
        }
        self.layouts.push(layout);
    }

    fn remove_member(&mut self, object: usize, address: usize) -> Option<u64> {
        self.ended_addresses.insert(address);
        if let Some(id) = self.late.remove(&(object, address)) {
            return Some(id);
        }
        self.members.get(&address).filter(|m| m.object == object)?;
        self.members.remove(&address)?.layout
    }

    fn release_views(&mut self, id: u64, keys: Vec<u64>, frame: u64) {
        if let Some(layout) = self.layouts.iter_mut().find(|l| l.id == id) {
            layout.released.extend(keys);
        } else {
            self.reset.enqueue(keys, frame);
        }
    }

    fn prune(
        &mut self,
        placement: u64,
        ranges: &[(usize, usize)],
        frame: u64,
        track: bool,
        retired: &mut Vec<Layout>,
    ) {
        self.refused.retain(|r| r.2 == placement && ranges.contains(&(r.0, r.1)));
        for i in (0..self.layouts.len()).rev() {
            let layout = &self.layouts[i];
            if layout.placement == placement && ranges.contains(&layout.range) {
                continue;
            }
            let mut layout = self.layouts.swap_remove(i);
            for &address in layout.places.keys() {
                if self.members.get(&address).is_some_and(|m| m.layout == Some(layout.id)) {
                    let old = self.members.remove(&address).unwrap();
                    self.ended_addresses.insert(address);
                    if track {
                        self.late.insert((old.object, address), layout.id);
                    }
                }
            }
            self.reset.enqueue(layout.released.drain(), frame);
            if !layout.places.is_empty() {
                self.reset.enqueue_ended(frame);
            }
            retired.push(layout);
        }
    }
}

/// Keys from retired layouts only. Allows 3 submit frames plus completed
/// GPU queues before clearing shader-visible descriptor slots.
#[derive(Default)]
struct ResetViews {
    after: u64,
    keys: HashSet<u64>,
    ended_placed: bool,
}

impl ResetViews {
    fn enqueue(&mut self, keys: impl IntoIterator<Item = u64>, frame: u64) {
        let mut keys = keys.into_iter();
        if let Some(first) = keys.next() {
            self.keys.insert(first);
            self.keys.extend(keys);
            self.after = self.after.max(frame.saturating_add(3));
        }
    }

    fn enqueue_ended(&mut self, frame: u64) {
        self.ended_placed = true;
        self.after = self.after.max(frame.saturating_add(3));
    }

    #[cfg_attr(not(test), allow(dead_code))]
    fn take(&mut self, frame: u64, submissions: (u64, u64)) -> Option<HashSet<u64>> {
        self.take_with_placed(frame, submissions).map(|(keys, _)| keys)
    }

    fn take_with_placed(&mut self, frame: u64, (started, finished): (u64, u64)) -> Option<(HashSet<u64>, bool)> {
        if (self.keys.is_empty() && !self.ended_placed) || frame < self.after || started != finished {
            return None;
        }
        let took = std::mem::take(self);
        Some((took.keys, took.ended_placed))
    }
}

static RESET_AFTER: AtomicU64 = AtomicU64::new(0);

pub(crate) fn reset_due() -> bool {
    let after = RESET_AFTER.load(Acquire);
    after != 0 && crate::frame::current() >= after
}

pub(crate) fn reset_views() -> Option<(HashSet<u64>, bool)> {
    let mut g = state();
    let res = g.as_mut()?.reset.take_with_placed(crate::frame::current(), crate::host::submissions())?;
    RESET_AFTER.store(0, Release);
    Some(res)
}

pub(crate) fn retry_views(keys: HashSet<u64>) {
    if keys.is_empty() {
        return;
    }
    let mut g = state();
    let s = g.get_or_insert_with(State::default);
    s.reset.enqueue(keys, crate::frame::current());
    RESET_AFTER.store(s.reset.after, Release);
}

/// Drops superseded layouts immediately outside `STATE` so upscaler and
/// resolution switches never stack old alias heaps in VRAM.
pub(crate) fn trim_layouts() {
    let mut retired = Vec::new();
    let mut g = state();
    let Some(s) = g.as_mut() else { return };
    if s.layouts.is_empty() && s.refused.is_empty() {
        return;
    }
    let (placement, ranges) = crate::regions::pool_snapshot();
    s.prune(placement, &ranges, crate::frame::current(), let_go(), &mut retired);
    RESET_AFTER.store(s.reset.after, Release);
    drop(g);
    drop(retired);
}

/// Returns `true` when `address` belonged to a pool member that already ended.
pub(crate) fn is_ended_address(address: usize) -> bool {
    let Ok(g) = STATE.try_lock() else { return false };
    g.as_ref().is_some_and(|s| s.ended_addresses.contains(&address))
}

const LAID_OUT: usize = 0;
const PLACED_TEXTURES: usize = 1;
const PLACED_BUFFERS: usize = 2;
const LATE: usize = 3;
const UNLIKE: usize = 4;
const BUSY: usize = 5;
const NO_HEAP: usize = 6;
const REFUSED: usize = 7;
const MORE_TILES: usize = 8;
const COUNTS: usize = 9;
static COUNT: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];
static LAST: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

pub(crate) fn member(object: usize, address: usize, end: usize, desc: D3D12_RESOURCE_DESC, casts: Box<[u32]>) {
    let Some((placement, range)) = crate::regions::pool_at(address) else { return };
    let mut g = state();
    if end > range.1 || crate::regions::pool_at(address) != Some((placement, range)) {
        return;
    }
    let member = Member { object, placement, layout: None, end, desc, casts };
    g.get_or_insert_with(State::default).add_member(address, member, let_go());
}

pub(crate) fn gone(object: usize, address: usize) {
    let id = state().as_mut().and_then(|s| s.remove_member(object, address));
    let Some(id) = id.filter(|_| let_go()) else { return };
    let keys = crate::descriptor::pool_view_keys(object);
    if !keys.is_empty()
        && let Some(s) = state().as_mut()
    {
        s.release_views(id, keys, crate::frame::current());
        RESET_AFTER.store(s.reset.after, Release);
    }
}

pub(crate) fn texture(address: usize, desc: &D3D12_RESOURCE_DESC) -> Option<Where> {
    let found = place(address, desc);
    if found.is_some() {
        COUNT[PLACED_TEXTURES].fetch_add(1, Relaxed);
    }
    found
}

pub(crate) fn buffer_where(address: usize, size: u64) -> Option<Where> {
    let found = place(address, &buffer_desc(size));
    if found.is_some() {
        COUNT[PLACED_BUFFERS].fetch_add(1, Relaxed);
    }
    found
}

pub(crate) fn refused() {
    COUNT[REFUSED].fetch_add(1, Relaxed);
}

pub(crate) fn hold(resource: &ID3D12Resource, heap: &ID3D12Heap) -> bool {
    const KEY: windows::core::GUID = windows::core::GUID::from_u128(0x8e0b2f64_6c1d_4e57_9a33_51d0c7a4e2b9);
    // SAFETY: live D3D12 resource and heap; private interface ref is released when the resource drops.
    match unsafe { resource.SetPrivateDataInterface(&KEY, heap) } {
        Ok(()) => true,
        Err(e) => {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| tracing::warn!(error = %e, "alias pool: a resource placed in its heap could not hold the heap (said once)"));
            false
        }
    }
}

pub(crate) fn buffer_desc(size: u64) -> D3D12_RESOURCE_DESC {
    use windows::Win32::Graphics::Direct3D12::{D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_TEXTURE_LAYOUT_ROW_MAJOR};
    use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size.max(1),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    }
}

fn same(a: &D3D12_RESOURCE_DESC, b: &D3D12_RESOURCE_DESC) -> bool {
    (a.Dimension, a.Width, a.Height, a.DepthOrArraySize, a.MipLevels, a.Format, a.SampleDesc.Count, a.SampleDesc.Quality, a.Flags)
        == (b.Dimension, b.Width, b.Height, b.DepthOrArraySize, b.MipLevels, b.Format, b.SampleDesc.Count, b.SampleDesc.Quality, b.Flags)
}

fn place(address: usize, desc: &D3D12_RESOURCE_DESC) -> Option<Where> {
    let (placement, range) = crate::regions::pool_at(address)?;
    if !crate::cardmem::share_pool() {
        return None;
    }
    let mut retired = Vec::new();
    let mut g = state();
    let object = g.as_ref()?.members.get(&address)?.object;
    let s = loop {
        let s = g.as_mut()?;
        let member = s.members.get(&address)?;
        if member.object != object
            || !member.fits(placement, range.1)
            || crate::regions::pool_at(address) != Some((placement, range))
        {
            return None;
        }
        if !same(&member.desc, desc) {
            COUNT[UNLIKE].fetch_add(1, Relaxed);
            return None;
        }
        if s.layouts.iter().any(|l| l.range == range && l.placement == placement) {
            break s;
        }
        let (now, live) = crate::regions::pool_snapshot();
        if now != placement || !live.contains(&range) {
            return None;
        }
        s.prune(placement, &live, crate::frame::current(), let_go(), &mut retired);
        RESET_AFTER.store(s.reset.after, Release);
        if !retired.is_empty() {
            drop(g);
            retired.clear();
            g = state();
            continue;
        }
        if s.refused.contains(&(range.0, range.1, placement)) {
            return None;
        }
        let result = lay_out(&s.members, range, placement);
        if crate::regions::pool_at(address) != Some((placement, range)) {
            retired.extend(result);
            return None;
        }
        match result {
            Ok(layout) => s.publish(layout),
            Err(Why::Busy) => {
                COUNT[BUSY].fetch_add(1, Relaxed);
                return None;
            }
            Err(Why::NoHeap) => {
                COUNT[NO_HEAP].fetch_add(1, Relaxed);
                s.refused.push((range.0, range.1, placement));
                return None;
            }
        }
        break s;
    };
    let layout = s.layouts.iter().find(|l| l.range == range && l.placement == placement)?;
    let Some(place) = layout.places.get(&address) else {
        COUNT[LATE].fetch_add(1, Relaxed);
        return None;
    };
    if !same(&place.desc, desc) {
        COUNT[UNLIKE].fetch_add(1, Relaxed);
        return None;
    }
    let member = s.members.get_mut(&address)?;
    if member.layout.is_some_and(|id| id != layout.id) {
        return None;
    }
    member.layout = Some(layout.id);
    let heap = layout.heaps[place.heap].clone();
    Some(match &place.tiles {
        Some(tiles) => Where::Tiled(heap, tiles.clone()),
        None => Where::Placed(heap, place.offset),
    })
}

fn tiled_size(host: &crate::host::Host, desc: &D3D12_RESOURCE_DESC) -> Option<u64> {
    let desc = reserved_desc(desc);
    // SAFETY: plain device query.
    let info = unsafe { host.device.GetResourceAllocationInfo(0, &[desc]) };
    (info.SizeInBytes != u64::MAX && info.Alignment != 0).then_some(info.SizeInBytes)
}

pub(crate) fn reserved_desc(desc: &D3D12_RESOURCE_DESC) -> D3D12_RESOURCE_DESC {
    let mut desc = *desc;
    if desc.Dimension != D3D12_RESOURCE_DIMENSION_BUFFER {
        desc.Layout = D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE;
    }
    desc.Alignment = 0;
    desc
}

struct Mapping {
    resource: ID3D12Resource,
    heap: ID3D12Heap,
    ranges: Vec<(u32, u32)>,
    tiles: u32,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Mapping {}

static MAPPINGS: Mutex<Vec<Mapping>> = Mutex::new(Vec::new());
static MAPPINGS_DUE: AtomicBool = AtomicBool::new(false);

fn ranges(tiles: &[u32]) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    for &t in tiles {
        match out.last_mut() {
            Some((first, count)) if *first + *count == t => *count += 1,
            _ => out.push((t, 1)),
        }
    }
    out
}

pub(crate) fn map(resource: &ID3D12Resource, heap: &ID3D12Heap, tiles: &[u32]) -> bool {
    let Some(host) = crate::host::host() else { return false };
    let mut count = 0u32;
    // SAFETY: live reserved resource; querying tile count only.
    unsafe { host.device.GetResourceTiling(resource, Some(&mut count), None, None, None, 0, std::ptr::null_mut()) };
    if count == 0 || count as usize > tiles.len() || !hold(resource, heap) {
        COUNT[MORE_TILES].fetch_add(1, Relaxed);
        return false;
    }
    let mapping = Mapping {
        resource: resource.clone(),
        heap: heap.clone(),
        ranges: ranges(&tiles[..count as usize]),
        tiles: count,
    };
    MAPPINGS.lock().unwrap_or_else(|e| e.into_inner()).push(mapping);
    MAPPINGS_DUE.store(true, Release);
    true
}

pub(crate) fn send(host: &crate::host::Host) {
    if !MAPPINGS_DUE.swap(false, Acquire) {
        return;
    }
    let mappings = std::mem::take(&mut *MAPPINGS.lock().unwrap_or_else(|e| e.into_inner()));
    if mappings.is_empty() {
        return;
    }
    host.tiles_send(false, |queue| {
        for m in &mappings {
            let first = [D3D12_TILED_RESOURCE_COORDINATE::default()];
            let size = [D3D12_TILE_REGION_SIZE { NumTiles: m.tiles, UseBox: false.into(), ..Default::default() }];
            let starts: Vec<u32> = m.ranges.iter().map(|r| r.0).collect();
            let counts: Vec<u32> = m.ranges.iter().map(|r| r.1).collect();
            // SAFETY: live queue, reserved resource, and heap within bounds.
            unsafe {
                queue.UpdateTileMappings(
                    &m.resource,
                    1,
                    Some(first.as_ptr()),
                    Some(size.as_ptr()),
                    &m.heap,
                    starts.len() as u32,
                    None,
                    Some(starts.as_ptr()),
                    Some(counts.as_ptr()),
                    D3D12_TILE_MAPPING_FLAG_NONE,
                );
            }
        }
    });
    host.geometry_tiles_sent();
}

enum Why {
    Busy,
    NoHeap,
}

#[derive(Clone, Debug)]
struct AliasPolicy {
    own: Vec<i32>,
    whole: Vec<i32>,
    min: f64,
    automatic: bool,
}

impl AliasPolicy {
    fn new(own: Option<&str>, whole: Option<&str>, min: Option<&str>) -> Self {
        let formats = |text: &str| {
            text.split(|c: char| c == ',' || c.is_whitespace()).filter_map(|v| v.parse::<i32>().ok()).collect()
        };
        Self {
            own: own.map_or_else(
                || vec![windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R11G11B10_FLOAT.0],
                formats,
            ),
            whole: whole.map_or_else(Vec::new, formats),
            min: min.and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, 1.0),
            automatic: own.is_none(),
        }
    }

    fn current() -> &'static Self {
        static POLICY: std::sync::LazyLock<AliasPolicy> = std::sync::LazyLock::new(|| {
            AliasPolicy::new(
                std::env::var("LARP_ALIAS_OWN").ok().as_deref(),
                std::env::var("LARP_ALIAS_WHOLE").ok().as_deref(),
                std::env::var("LARP_ALIAS_SHARE_MIN").ok().as_deref(),
            )
        });
        &POLICY
    }

    fn sharing(
        &self,
        formats: &[i32],
        pages: &mut [Vec<[usize; 2]>],
        by_page: &HashMap<[usize; 2], Vec<usize>>,
        tiled: bool,
    ) -> Vec<Vec<bool>> {
        let n = pages.len();
        let mut shares = vec![vec![false; n]; n];
        let own: Vec<_> = formats.iter().map(|f| self.own.contains(f)).collect();
        if self.min == 0.0 && self.whole.is_empty() {
            for there in by_page.values() {
                for &i in there {
                    if own[i] {
                        if tiled {
                            pages[i].clear();
                        }
                    } else {
                        for &j in there {
                            shares[i][j] = i != j && !own[j];
                        }
                    }
                }
            }
            return shares;
        }
        let whole: Vec<_> = formats.iter().map(|f| self.whole.contains(f)).collect();
        let mut detach = own.clone();
        let mut counts = vec![0usize; n];
        for i in 0..n {
            if own[i] {
                continue;
            }
            counts.fill(0);
            for page in &pages[i] {
                for &j in &by_page[page] {
                    counts[j] += 1;
                }
            }
            for j in i + 1..n {
                if own[j] || counts[j] == 0 {
                    continue;
                }
                let smaller = if pages[i].len() <= pages[j].len() { i } else { j };
                let fraction = counts[j] as f64 / pages[smaller].len() as f64;
                let min = if whole[i] || whole[j] { 1.0 } else { self.min };
                if fraction >= min {
                    shares[i][j] = true;
                    shares[j][i] = true;
                } else {
                    detach[smaller] = true;
                }
            }
        }
        if tiled {
            for (indices, detach) in pages.iter_mut().zip(detach) {
                if detach {
                    indices.clear();
                }
            }
        }
        shares
    }

    fn fits(&self, memory: Option<crate::cardmem::Figures>, bytes: u64) -> bool {
        !self.automatic
            || memory.is_some_and(|f| bytes <= f.target().saturating_sub(f.used).saturating_sub(f.reserve()))
    }
}

fn kind(desc: &D3D12_RESOURCE_DESC) -> usize {
    if desc.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER {
        2
    } else if (desc.Flags & (D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL)).0 != 0 {
        0
    } else {
        1
    }
}

fn lay_out(members: &BTreeMap<usize, Member>, range: (usize, usize), placement: u64) -> Result<Layout, Why> {
    let policy = AliasPolicy::current();
    match try_layout(members, range, placement, policy) {
        Err(Why::NoHeap)
            if policy.automatic
                && !policy.own.is_empty()
                && members
                    .range(range.0..range.1)
                    .any(|(_, m)| m.fits(placement, range.1) && policy.own.contains(&m.desc.Format.0)) =>
        {
            tracing::info!("alias pool: retrying without automatic isolated format list");
            let fallback = AliasPolicy { own: Vec::new(), automatic: false, ..policy.clone() };
            try_layout(members, range, placement, &fallback)
        }
        result => result,
    }
}

fn try_layout(
    members: &BTreeMap<usize, Member>,
    range: (usize, usize),
    placement: u64,
    policy: &AliasPolicy,
) -> Result<Layout, Why> {
    let host = crate::host::host().ok_or(Why::NoHeap)?;
    let pages = crate::regions::pool_pages(range.0, range.1).ok_or(Why::Busy)?;
    let under = |from: usize, to: usize| {
        let first = pages.partition_point(|p| p.0 < from & !(PAGE - 1));
        pages[first..].iter().take_while(move |p| p.0 < to).map(|p| p.1)
    };
    struct One {
        address: usize,
        desc: D3D12_RESOURCE_DESC,
        size: u64,
        alignment: u64,
        heap: usize,
        bytes: u64,
        spans: Vec<([usize; 2], usize, usize)>,
    }
    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
    // SAFETY: plain device options query.
    let one_heap = unsafe {
        host.device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS,
            (&raw mut options).cast(),
            size_of::<D3D12_FEATURE_DATA_D3D12_OPTIONS>() as u32,
        )
    }
    .is_ok()
        && options.ResourceHeapTier.0 >= D3D12_RESOURCE_HEAP_TIER_2.0;
    let tier = options.TiledResourcesTier.0;
    let allowed = alias_tiled_env() && !host.is_amd() && !crate::host::on_wine();
    let tiled = alias_tiled(allowed, one_heap, tier);
    let mut ones: Vec<One> = Vec::new();
    let mut by_page: HashMap<[usize; 2], Vec<usize>> = HashMap::new();
    let mut pages_of: Vec<Vec<[usize; 2]>> = Vec::new();
    for (&address, m) in members.range(range.0..range.1) {
        if !m.fits(placement, range.1) {
            continue;
        }
        let mut its: Vec<[usize; 2]> = Vec::new();
        for page in under(address, m.end) {
            if !its.contains(&page) {
                its.push(page);
            }
        }
        if its.is_empty() {
            continue;
        }
        let (size, alignment) = if m.desc.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER {
            (m.desc.Width.next_multiple_of(PAGE as u64), PAGE as u64)
        } else {
            // SAFETY: plain device allocation query.
            let info = unsafe { host.device.GetResourceAllocationInfo(0, &[m.desc]) };
            if info.SizeInBytes == u64::MAX || info.Alignment == 0 {
                continue;
            }
            let castable = castable_info(host, &m.desc, &m.casts);
            let in_tiles = tiled.then(|| tiled_size(host, &m.desc)).flatten();
            (
                info.SizeInBytes.max(castable.map_or(0, |c| c.0)).max(in_tiles.unwrap_or(0)),
                info.Alignment.max(castable.map_or(0, |c| c.1)).max(PAGE as u64),
            )
        };
        for &page in &its {
            by_page.entry(page).or_default().push(ones.len());
        }
        pages_of.push(its);
        let first = pages.partition_point(|p| p.0 < address & !(PAGE - 1));
        let spans = pages[first..]
            .iter()
            .take_while(|p| p.0 < m.end)
            .map(|p| (p.1, address.max(p.0) - p.0, m.end.min(p.0 + PAGE) - p.0))
            .collect();
        ones.push(One {
            address,
            desc: m.desc,
            size,
            alignment,
            heap: if one_heap { 0 } else { kind(&m.desc) },
            bytes: (m.end - address) as u64,
            spans,
        });
    }
    let formats: Vec<_> = ones.iter().map(|o| o.desc.Format.0).collect();
    let mut shares = policy.sharing(&formats, &mut pages_of, &by_page, tiled);
    let limit_overlap = !tiled && alias_overlap_limit();
    let common_bytes = |a: &One, b: &One| -> u64 {
        let mut total = 0u64;
        for &(pa, a0, a1) in &a.spans {
            for &(pb, b0, b1) in &b.spans {
                if pa == pb && a1.min(b1) > a0.max(b0) {
                    total += (a1.min(b1) - a0.max(b0)) as u64;
                }
            }
        }
        total
    };
    let mut isolated = 0usize;
    for i in 0..ones.len() {
        for j in (i + 1)..ones.len() {
            if !shares[i][j] {
                continue;
            }
            let (a, b) = (&ones[i], &ones[j]);
            let conflict = if tiled {
                incompatible_tiled_2d_pair((&a.desc, a.bytes), (&b.desc, b.bytes), || common_bytes(a, b))
            } else {
                is_shoreline_float_pair(&a.desc, &b.desc)
                    && incompatible_float_alias((&a.desc, a.bytes), (&b.desc, b.bytes), common_bytes(a, b))
            };
            if !conflict {
                continue;
            }
            shares[i][j] = false;
            shares[j][i] = false;
            if tiled {
                let smaller = if a.size <= b.size { i } else { j };
                if !pages_of[smaller].is_empty() {
                    pages_of[smaller].clear();
                    isolated += 1;
                }
            }
        }
    }
    if isolated != 0 {
        tracing::info!(isolated, "alias pool: separated partially overlapping cross-format HDR textures in tiled heap");
    }
    let common: Vec<Vec<u64>> = if limit_overlap {
        let mut on_page: HashMap<[usize; 2], Vec<(usize, usize, usize)>> = HashMap::new();
        for (i, one) in ones.iter().enumerate() {
            for &(page, lo, hi) in &one.spans {
                on_page.entry(page).or_default().push((i, lo, hi));
            }
        }
        let mut c = vec![vec![0u64; ones.len()]; ones.len()];
        for there in on_page.values() {
            for &(i, a0, a1) in there {
                for &(j, b0, b1) in there {
                    if i != j && a1.min(b1) > a0.max(b0) {
                        c[i][j] += (a1.min(b1) - a0.max(b0)) as u64;
                    }
                }
            }
        }
        c
    } else {
        Vec::new()
    };
    let heaps_n = if one_heap { 1 } else { 3 };
    let mut tile_maps: Vec<Option<Arc<[u32]>>> = vec![None; ones.len()];
    let (offsets, placed) = if tiled {
        let whole: Vec<bool> = ones
            .iter()
            .map(|o| {
                (o.desc.Flags & D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL).0 != 0
                    || (o.desc.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE3D && tier < D3D12_TILED_RESOURCES_TIER_3.0)
            })
            .collect();
        let sizes: Vec<(u64, u64)> = ones.iter().map(|o| (o.size, o.alignment)).collect();
        let (offsets, maps, top) = tile_layout(&sizes, &whole, &pages_of, &shares);
        let mut placed: Vec<(u64, u64, usize)> =
            (0..ones.len()).filter(|&i| whole[i]).map(|i| (offsets[i], offsets[i] + ones[i].size, i)).collect();
        for (i, map) in maps.into_iter().enumerate() {
            tile_maps[i] = map.map(Into::into);
        }
        placed.push((0, top * PAGE as u64, usize::MAX));
        (offsets, vec![placed])
    } else if limit_overlap {
        let allow = |i: usize, j: usize| -> u64 {
            let (a, b) = (&ones[i], &ones[j]);
            let common = common[i][j];
            if incompatible_float_alias((&a.desc, a.bytes), (&b.desc, b.bytes), common) {
                return 0;
            }
            allowed_overlap(common, a.bytes, a.size, b.bytes, b.size)
        };
        let mut order: Vec<usize> = (0..ones.len()).collect();
        order.sort_by_key(|&i| (std::cmp::Reverse(ones[i].size), ones[i].address));
        let mut placed: Vec<Vec<(u64, u64, usize)>> = vec![Vec::new(); heaps_n];
        let mut ends: Vec<Vec<u64>> = vec![vec![0]; heaps_n];
        let mut offsets = vec![0u64; ones.len()];
        for &i in &order {
            let one = &ones[i];
            let there = &mut placed[one.heap];
            let at = ends[one.heap]
                .iter()
                .map(|&end| end.next_multiple_of(one.alignment))
                .find(|&at| {
                    there.iter().all(|&(from, to, j)| {
                        to <= at
                            || from >= at + one.size
                            || (shares[i][j] && to.min(at + one.size) - from.max(at) <= allow(i, j))
                    })
                })
                .unwrap_or(0);
            offsets[i] = at;
            there.push((at, at + one.size, i));
            let end = at + one.size;
            let ends = &mut ends[one.heap];
            if let Err(spot) = ends.binary_search(&end) {
                ends.insert(spot, end);
            }
        }
        (offsets, placed)
    } else {
        let packed: Vec<Packed> =
            ones.iter().map(|o| Packed { size: o.size, alignment: o.alignment, heap: o.heap, address: o.address }).collect();
        pack(&packed, &shares, heaps_n)
    };
    let flags: [D3D12_HEAP_FLAGS; 3] = if one_heap {
        [D3D12_HEAP_FLAG_NONE; 3]
    } else {
        [D3D12_HEAP_FLAG_ALLOW_ONLY_RT_DS_TEXTURES, D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES, D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS]
    };
    let heap_size = |there: &[(u64, u64, usize)]| {
        let top = there.iter().map(|p| p.1).max().unwrap_or(0).max(PAGE as u64).next_multiple_of(PAGE as u64);
        let alignment =
            there.iter().map(|p| ones.get(p.2).map_or(PAGE as u64, |o| o.alignment)).max().unwrap_or(PAGE as u64);
        (top.next_multiple_of(alignment), alignment)
    };
    let protected_bytes = ones.iter().filter(|o| policy.own.contains(&o.desc.Format.0)).map(|o| o.size).sum::<u64>();
    if protected_bytes != 0 && policy.automatic {
        let bytes = placed.iter().map(|there| heap_size(there).0).sum::<u64>();
        let memory = crate::cardmem::fresh_figures();
        if !policy.fits(memory, bytes) {
            tracing::info!(bytes, ?memory, "alias pool: isolated layout cannot confirm streaming headroom");
            return Err(Why::NoHeap);
        }
    }
    let mut heaps: Vec<ID3D12Heap> = Vec::new();
    let mut held = 0u64;
    for (n, there) in placed.iter().enumerate() {
        let (size, alignment) = heap_size(there);
        let desc = D3D12_HEAP_DESC {
            SizeInBytes: size,
            Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
            Alignment: alignment,
            Flags: flags[n],
        };
        let mut heap: Option<ID3D12Heap> = None;
        // SAFETY: plain heap creation.
        let made = unsafe { host.device.CreateHeap(&desc, &mut heap) };
        let Some(heap) = made.as_ref().ok().and(heap) else {
            tracing::warn!(error = ?made.err(), bytes = desc.SizeInBytes, "alias pool: could not allocate shared heap");
            return Err(Why::NoHeap);
        };
        crate::hostmem::heap(crate::hostmem::Pool::AliasPool, &heap);
        crate::host::name(&heap, || format!("the alias pool {:#x}+{:#x}, heap {n}", range.0, range.1 - range.0));
        if alias_pool_high()
            && let Ok(dev1) = host.device.cast::<ID3D12Device1>()
            && let Ok(pageable) = heap.cast::<ID3D12Pageable>()
        {
            let objects = [Some(pageable)];
            let priorities = [D3D12_RESIDENCY_PRIORITY_HIGH];
            // SAFETY: valid heap pageable and priority array of length 1.
            let _ = unsafe { dev1.SetResidencyPriority(1, objects.as_ptr(), priorities.as_ptr()) };
        }
        held += desc.SizeInBytes;
        heaps.push(heap);
    }
    let own: u64 = ones.iter().map(|o| o.size).sum();
    COUNT[LAID_OUT].fetch_add(1, Relaxed);
    LAST[0].store(ones.len() as u64, Relaxed);
    LAST[1].store(own, Relaxed);
    LAST[2].store(held, Relaxed);
    tracing::info!(
        own_formats = ?policy.own, whole_formats = ?policy.whole, minimum = policy.min, protected_bytes,
        "alias pool: {:#x}+{:#x} laid out on the host: {} members of {} with pages under them, {} MB with own memory each, \
         {} MB in {} heap(s) of {} (title pages: {} MB)",
        range.0,
        range.1 - range.0,
        ones.len(),
        members.range(range.0..range.1).count(),
        own >> 20,
        held >> 20,
        heaps.len(),
        if tiled { "tiles" } else { "placed resources" },
        (by_page.len() * PAGE) >> 20,
    );
    let places = ones
        .iter()
        .zip(tile_maps)
        .enumerate()
        .map(|(i, (o, tiles))| (o.address, Place { heap: o.heap, offset: offsets[i], desc: o.desc, tiles }))
        .collect();
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);
    let id = NEXT_ID.fetch_update(Relaxed, Relaxed, |n| n.checked_add(1)).expect("layout IDs exhausted");
    Ok(Layout { id, range, placement, heaps, places, released: HashSet::new() })
}

fn tile_layout(
    sizes: &[(u64, u64)],
    whole: &[bool],
    pages_of: &[Vec<[usize; 2]>],
    shares: &[Vec<bool>],
) -> (Vec<u64>, Vec<Option<Vec<u32>>>, u64) {
    let tile = PAGE as u64;
    let n = sizes.len();
    let tiles_of = |i: usize| sizes[i].0.div_ceil(tile) as usize;
    let mut over: HashMap<[usize; 2], Vec<usize>> = HashMap::new();
    for i in (0..n).filter(|&i| !whole[i]) {
        for &page in pages_of[i].iter().take(tiles_of(i)) {
            over.entry(page).or_default().push(i);
        }
    }
    let mut index: HashMap<[usize; 2], u32> = HashMap::new();
    let mut on: Vec<Vec<usize>> = Vec::new();
    let fits = |there: &[usize], i: usize| there.iter().all(|&j| j == i || shares[i][j]);
    let mut offsets = vec![0u64; n];
    let mut wholes: Vec<usize> = (0..n).filter(|&i| whole[i]).collect();
    wholes.sort_by_key(|&i| (std::cmp::Reverse(sizes[i].0), i));
    let empty = Vec::new();
    for i in wholes {
        let (count, step) = (tiles_of(i), (sizes[i].1 / tile).max(1) as usize);
        let pages = &pages_of[i];
        let takes = |at: usize| {
            (0..count).all(|k| {
                let there = on.get(at + k).unwrap_or(&empty);
                let fresh = pages.get(k).filter(|p| !index.contains_key(*p));
                fits(there, i)
                    && fresh.is_none_or(|p| {
                        over.get(p).unwrap_or(&empty).iter().all(|&m| !there.contains(&m) && fits(there, m))
                    })
            })
        };
        let mut at = 0;
        while !takes(at) {
            at += step;
        }
        if on.len() < at + count {
            on.resize(at + count, Vec::new());
        }
        for k in 0..count {
            on[at + k].push(i);
            if let Some(&page) = pages.get(k)
                && !index.contains_key(&page)
            {
                index.insert(page, (at + k) as u32);
                on[at + k].extend(over.get(&page).unwrap_or(&empty));
            }
        }
        offsets[i] = at as u64 * tile;
    }
    let mut rest: Vec<[usize; 2]> = over.keys().filter(|p| !index.contains_key(*p)).copied().collect();
    rest.sort_unstable();
    let whole_tiles = on.len();
    for page in rest {
        let members = &over[&page];
        let at = (0..whole_tiles).find(|&t| members.iter().all(|&m| !on[t].contains(&m) && fits(&on[t], m)));
        let at = at.unwrap_or_else(|| {
            on.push(Vec::new());
            on.len() - 1
        });
        index.insert(page, at as u32);
        on[at].extend(members);
    }
    let mut maps: Vec<Option<Vec<u32>>> = vec![None; n];
    for i in (0..n).filter(|&i| !whole[i]) {
        maps[i] = Some(pages_of[i].iter().take(tiles_of(i)).map(|p| index[p]).collect());
    }
    let takes = |on: &[Vec<usize>], t: usize, i: usize| on.get(t).is_none_or(|there| fits(there, i));
    for i in 0..n {
        let Some(map) = maps[i].as_mut() else { continue };
        let mut t = 0;
        while map.len() < tiles_of(i) {
            if t == on.len() {
                on.push(Vec::new());
            }
            if !on[t].contains(&i) && takes(&on, t, i) {
                on[t].push(i);
                map.push(t as u32);
            }
            t += 1;
        }
    }
    (offsets, maps, on.len() as u64)
}

struct Packed {
    size: u64,
    alignment: u64,
    heap: usize,
    address: usize,
}

fn pack(ones: &[Packed], shares: &[Vec<bool>], heaps_n: usize) -> (Vec<u64>, Vec<Vec<(u64, u64, usize)>>) {
    let mut order: Vec<usize> = (0..ones.len()).filter(|&i| ones[i].size > 0).collect();
    order.sort_by_key(|&i| (std::cmp::Reverse(ones[i].size), ones[i].address));
    let mut placed: Vec<Vec<(u64, u64, usize)>> = vec![Vec::new(); heaps_n];
    let mut ends: Vec<Vec<u64>> = vec![vec![0]; heaps_n];
    let mut offsets = vec![0u64; ones.len()];
    for &i in &order {
        let one = &ones[i];
        let there = &mut placed[one.heap];
        let at = ends[one.heap]
            .iter()
            .map(|&end| end.next_multiple_of(one.alignment))
            .find(|&at| there.iter().all(|&(from, to, j)| to <= at || from >= at + one.size || shares[i][j]))
            .unwrap_or(0);
        offsets[i] = at;
        there.push((at, at + one.size, i));
        let end = at + one.size;
        let ends = &mut ends[one.heap];
        if let Err(spot) = ends.binary_search(&end) {
            ends.insert(spot, end);
        }
    }
    (offsets, placed)
}

fn castable_info(host: &crate::host::Host, desc: &D3D12_RESOURCE_DESC, casts: &[u32]) -> Option<(u64, u64)> {
    use windows::Win32::Graphics::Direct3D12::{D3D12_MIP_REGION, D3D12_RESOURCE_DESC1, ID3D12Device12};
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
    use windows::core::Interface;
    if casts.is_empty() {
        return None;
    }
    let device: ID3D12Device12 = host.device.cast().ok()?;
    let desc1 = D3D12_RESOURCE_DESC1 {
        Dimension: desc.Dimension,
        Alignment: desc.Alignment,
        Width: desc.Width,
        Height: desc.Height,
        DepthOrArraySize: desc.DepthOrArraySize,
        MipLevels: desc.MipLevels,
        Format: desc.Format,
        SampleDesc: desc.SampleDesc,
        Layout: desc.Layout,
        Flags: desc.Flags,
        SamplerFeedbackMipRegion: D3D12_MIP_REGION::default(),
    };
    let formats: Vec<DXGI_FORMAT> = casts.iter().map(|&f| DXGI_FORMAT(f as i32)).collect();
    let (count, list) = (formats.len() as u32, formats.as_ptr());
    // SAFETY: single description and format list of `count`.
    let info = unsafe { device.GetResourceAllocationInfo3(0, 1, &desc1, Some(&count), Some(&list), None) };
    (info.SizeInBytes != u64::MAX && info.Alignment != 0).then_some((info.SizeInBytes, info.Alignment))
}

#[cfg(feature = "diagnostics")]
pub(crate) fn report() {
    let c: [u64; COUNTS] = std::array::from_fn(|i| COUNT[i].load(Relaxed));
    let members = state().as_ref().map_or(0, |s| s.members.len());
    tracing::debug!(
        "alias pool (on: {}): {members} members; layouts {}, last {} members, {} MB own vs {} MB shared; \
         placed {} textures, {} buffers; fallback {} late, {} unlike, {} refused, {} more_tiles; busy {}, no_heap {}",
        u8::from(crate::cardmem::share_pool()),
        c[LAID_OUT],
        LAST[0].load(Relaxed),
        LAST[1].load(Relaxed) >> 20,
        LAST[2].load(Relaxed) >> 20,
        c[PLACED_TEXTURES],
        c[PLACED_BUFFERS],
        c[LATE],
        c[UNLIKE],
        c[REFUSED],
        c[MORE_TILES],
        c[BUSY],
        c[NO_HEAP],
    );
}

fn alias_tiled_env() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("LARP_ALIAS_TILED")
            .is_none_or(|v| v.to_str().map(str::trim) != Some("0"));
        tracing::info!(on, "alias pool: tiled heap reservation (LARP_ALIAS_TILED)");
        on
    })
}

fn alias_tiled(allowed: bool, one_heap: bool, tier: i32) -> bool {
    allowed && one_heap && tier >= D3D12_TILED_RESOURCES_TIER_2.0
}

fn alias_pool_high() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("LARP_RESIDENCY_ALIAS_POOL")
            .is_none_or(|v| v.to_str().map(str::trim) != Some("0"));
        tracing::info!(on, "alias pool: heaps at HIGH residency priority (LARP_RESIDENCY_ALIAS_POOL)");
        on
    })
}

fn alias_overlap_limit() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("LARP_ALIAS_OVERLAP_LIMIT")
            .is_none_or(|v| v.to_str().map(str::trim) != Some("0"));
        tracing::info!(on, "alias pool: common-byte overlap limit (LARP_ALIAS_OVERLAP_LIMIT)");
        on
    })
}

fn is_shoreline_float_pair(a: &D3D12_RESOURCE_DESC, b: &D3D12_RESOURCE_DESC) -> bool {
    use windows::Win32::Graphics::Direct3D12::{
        D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
    };
    use windows::Win32::Graphics::Dxgi::Common::{
        DXGI_FORMAT_R11G11B10_FLOAT, DXGI_FORMAT_R32G32B32A32_FLOAT,
    };
    let (storage, target) = match (a.Format, b.Format) {
        (DXGI_FORMAT_R32G32B32A32_FLOAT, DXGI_FORMAT_R11G11B10_FLOAT) => (a, b),
        (DXGI_FORMAT_R11G11B10_FLOAT, DXGI_FORMAT_R32G32B32A32_FLOAT) => (b, a),
        _ => return false,
    };
    storage.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && target.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && storage.Flags == D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS
        && target.Flags == (D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS)
}

fn incompatible_float_alias(
    (a, bytes_a): (&D3D12_RESOURCE_DESC, u64),
    (b, bytes_b): (&D3D12_RESOURCE_DESC, u64),
    common: u64,
) -> bool {
    if common >= bytes_a && common >= bytes_b {
        return false;
    }
    is_shoreline_float_pair(a, b)
}

fn incompatible_tiled_2d_pair(
    (a, bytes_a): (&D3D12_RESOURCE_DESC, u64),
    (b, bytes_b): (&D3D12_RESOURCE_DESC, u64),
    common: impl FnOnce() -> u64,
) -> bool {
    use windows::Win32::Graphics::Direct3D12::{
        D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
        D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
    };
    use windows::Win32::Graphics::Dxgi::Common::{
        DXGI_FORMAT_R11G11B10_FLOAT, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R32G32B32A32_FLOAT,
    };
    if a.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D || b.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D {
        return false;
    }
    let rw = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
    if (a.Flags & rw).0 == 0 || (b.Flags & rw).0 == 0 {
        return false;
    }
    if a.Format == b.Format {
        return false;
    }
    let is_hdr_float_rw = |d: &D3D12_RESOURCE_DESC| {
        matches!(
            d.Format,
            DXGI_FORMAT_R11G11B10_FLOAT | DXGI_FORMAT_R16G16B16A16_FLOAT | DXGI_FORMAT_R32G32B32A32_FLOAT
        )
    };
    if is_hdr_float_rw(a) && is_hdr_float_rw(b) {
        // Different 2D dimensions or mip chains change the 64 KiB undefined-swizzle tile
        // row stride across cross-format HDR RT/UAV aliases. Keep non-HDR formats unisolated
        // so 8 GB cards avoid bloated automatic alias heaps (~850 MB regression).
        if a.Width != b.Width || a.Height != b.Height || a.MipLevels != b.MipLevels {
            return true;
        }
        return bytes_a != bytes_b || common() < bytes_a;
    }
    false
}

fn allowed_overlap(common: u64, bytes_a: u64, size_a: u64, bytes_b: u64, size_b: u64) -> u64 {
    let scaled = |bytes: u64, size: u64| (common.min(bytes) as u128 * size as u128 / bytes.max(1) as u128) as u64;
    scaled(bytes_a, size_a).min(scaled(bytes_b, size_b))
}

#[cfg(test)]
mod alias_policy_tests {
    use super::*;
    use crate::cardmem::Figures;

    fn fixture(policy: AliasPolicy, tiled: bool) -> (Vec<Vec<[usize; 2]>>, Vec<Vec<bool>>) {
        let mut pages = vec![
            vec![[0, 1], [0, 2]],
            vec![[0, 1], [0, 2]],
            vec![[0, 2], [0, 3]],
            vec![[1, 2]],
        ];
        let mut by_page = HashMap::new();
        for (i, here) in pages.iter().enumerate() {
            for &page in here {
                by_page.entry(page).or_insert_with(Vec::new).push(i);
            }
        }
        let shares = policy.sharing(&[26, 10, 28, 28], &mut pages, &by_page, tiled);
        (pages, shares)
    }

    #[test]
    fn tiled_opt_in_never_bypasses_hardware_requirements() {
        let tier = D3D12_TILED_RESOURCES_TIER_2.0;
        assert!(!alias_tiled(false, true, tier));
        assert!(!alias_tiled(true, false, tier));
        assert!(!alias_tiled(true, true, tier - 1));
        assert!(alias_tiled(true, true, tier));
        assert!(alias_tiled(true, true, D3D12_TILED_RESOURCES_TIER_3.0));
    }

    #[test]
    fn water_copy_is_disjoint_in_placed_and_tiled_layouts_and_empty_own_restores_sharing() {
        let empty_policy = AliasPolicy::new(Some(""), None, None);
        assert!(empty_policy.own.is_empty());
        assert!(!empty_policy.automatic);
        let (pages, baseline) = fixture(empty_policy, true);
        assert!(pages.iter().all(|p| !p.is_empty()));
        assert!(baseline[0][1] && baseline[0][2] && baseline[1][2]);
        assert!(baseline[3].iter().all(|&v| !v));

        let isolated = AliasPolicy::new(None, None, None);
        assert_eq!(isolated.own, [26]);
        assert!(isolated.automatic);
        let p = PAGE as u64;
        let (_, placed) = fixture(isolated.clone(), false);
        assert!(placed[0].iter().all(|&v| !v));
        assert!(placed.iter().all(|row| !row[0]));
        assert!(placed[1][2] && placed[2][1]);
        let sizes = [(2 * p, p), (2 * p, p), (2 * p, p), (p, p)];
        let packed: Vec<_> =
            sizes.iter().enumerate().map(|(address, &(size, alignment))| Packed { size, alignment, heap: 0, address }).collect();
        let (offsets, _) = pack(&packed, &placed, 1);
        assert_eq!(offsets, [0, 2 * p, 2 * p, 4 * p]);
        let (pages, tiled) = fixture(isolated, true);
        assert_eq!(tiled, placed);
        for whole in [[false; 4], [false, true, false, false], [true, false, false, false]] {
            let (offsets, maps, _) = tile_layout(&sizes, &whole, &pages, &tiled);
            let tiles = |i: usize| {
                maps[i].clone().unwrap_or_else(|| {
                    let from = (offsets[i] / p) as u32;
                    (from..from + (sizes[i].0 / p) as u32).collect()
                })
            };
            let water = tiles(0);
            for i in 1..4 {
                assert!(tiles(i).iter().all(|t| !water.contains(t)));
            }
        }
    }

    #[test]
    fn explicit_lists_override_defaults() {
        let policy = AliasPolicy::new(Some("10, 28  invalid"), Some("26"), None);
        assert_eq!(policy.own, [10, 28]);
        let (_, shares) = fixture(policy, true);
        assert!(shares.iter().flatten().all(|&v| !v));
        let (_, forced) = fixture(AliasPolicy::new(Some("26"), Some("26"), Some("0")), true);
        assert!(!forced[0][1] && forced[1][2]);
    }

    #[test]
    fn whole_and_fraction_thresholds_use_original_guest_page_counts() {
        let (pages, shares) = fixture(AliasPolicy::new(Some(""), Some("26"), None), true);
        assert!(shares[0][1] && !shares[0][2] && shares[1][2]);
        assert!(pages[0].is_empty() || pages[2].is_empty());
        for (setting, partial) in [("0.5", true), ("0.51", false), ("2", false), ("-1", true), ("NaN", true)] {
            let (_, shares) = fixture(AliasPolicy::new(Some(""), None, Some(setting)), true);
            assert!(shares[0][1]);
            assert_eq!(shares[0][2], partial);
            assert_eq!(shares[1][2], partial);
            assert!(shares[3].iter().all(|&v| !v));
        }
    }

    #[test]
    fn automatic_isolation_keeps_streaming_reserve_on_eight_gib_card() {
        let auto = AliasPolicy::new(None, None, None);
        let memory = Figures { system: 8 << 30, budget: 7 << 30, used: 5 << 30 };
        let room = memory.target() - memory.used - memory.reserve();
        assert!(auto.fits(Some(memory), room));
        assert!(!auto.fits(Some(memory), room + 1));
        assert!(!auto.fits(Some(Figures { used: 8 << 30, ..memory }), 1));
        assert!(!auto.fits(None, 1));
        let forced = AliasPolicy::new(Some("26"), None, None);
        assert!(forced.fits(None, 1));
    }
}

#[cfg(test)]
mod reset_tests {
    use super::*;

    fn layout(id: u64, placement: u64) -> Layout {
        let place = Place { heap: 0, offset: 0, desc: buffer_desc(PAGE as u64), tiles: None };
        Layout {
            id,
            placement,
            range: (0, PAGE),
            heaps: Vec::new(),
            places: HashMap::from([(0, place)]),
            released: HashSet::new(),
        }
    }

    fn member_of(object: usize, id: u64) -> Member {
        Member {
            object,
            placement: 1,
            layout: Some(id),
            end: PAGE,
            desc: buffer_desc(PAGE as u64),
            casts: Box::default(),
        }
    }

    #[test]
    fn reset_views_require_both_recording_grace_and_completed_submissions() {
        let mut reset = ResetViews::default();
        reset.enqueue([42], 10);
        assert!(reset.take(12, (50, 50)).is_none());
        assert!(reset.take(13, (60, 59)).is_none());
        assert_eq!(reset.take(14, (60, 60)), Some(HashSet::from([42])));
        assert!(reset.take(15, (61, 61)).is_none());
    }

    #[test]
    fn pruned_layout_with_only_placed_resources_arms_reset_views() {
        let mut s = State::default();
        let mut retired = Vec::new();
        let mut member = member_of(77, 9);
        member.layout = None;
        s.add_member(0, member, true);
        s.publish(layout(9, 1));
        assert!(s.layouts[0].released.is_empty());
        s.prune(2, &[(0, PAGE)], 20, true, &mut retired);
        assert_eq!(retired.len(), 1);
        assert!(s.ended_addresses.contains(&0));
        assert!(s.reset.take_with_placed(22, (10, 10)).is_none());
        assert!(s.reset.take_with_placed(23, (11, 10)).is_none());
        assert_eq!(s.reset.take_with_placed(23, (11, 11)), Some((HashSet::new(), true)));
        assert!(s.reset.take_with_placed(24, (12, 12)).is_none());
    }

    #[test]
    fn rapid_resets_and_retries_extend_grace_even_for_duplicate_keys() {
        let mut reset = ResetViews::default();
        let next = (1 << 32) | 11;
        reset.enqueue([11, next], 10);
        reset.enqueue([11, 11], 12);
        reset.enqueue([next], 11);
        assert!(reset.take(14, (60, 60)).is_none());
        assert_eq!(reset.take(15, (60, 60)), Some(HashSet::from([11, next])));
        reset.enqueue([11], u64::MAX - 1);
        assert!(reset.take(u64::MAX - 1, (61, 61)).is_none());
        assert_eq!(reset.take(u64::MAX, (61, 61)), Some(HashSet::from([11])));
    }

    #[test]
    fn a_cut_retires_without_another_placement_and_late_drop_starts_new_grace() {
        let mut s = State::default();
        let mut retired = Vec::new();
        let mut member = member_of(17, 7);
        member.layout = None;
        assert!(!member.fits(2, PAGE));
        assert!(!member.fits(1, PAGE - 1));
        s.add_member(0, member, true);
        s.publish(layout(7, 1));
        assert_eq!(s.members[&0].layout, Some(7));
        s.release_views(7, vec![42, 42], 9);
        s.prune(1, &[(0, PAGE)], 10, true, &mut retired);
        assert!(retired.is_empty() && s.reset.keys.is_empty());
        s.prune(1, &[(0, PAGE - 1)], 11, true, &mut retired);
        assert_eq!(retired.len(), 1);
        assert!(s.layouts.is_empty());
        assert_eq!(s.reset.take(14, (30, 30)), Some(HashSet::from([42])));
        let id = s.remove_member(17, 0).unwrap();
        assert!(s.remove_member(17, 0).is_none());
        s.release_views(id, vec![43], 15);
        assert!(s.reset.take(17, (35, 35)).is_none());
        assert_eq!(s.reset.take(18, (35, 35)), Some(HashSet::from([43])));
    }

    #[test]
    fn replacement_and_eviction_during_lookup_cannot_capture_the_new_layout() {
        let mut s = State::default();
        s.layouts.push(layout(1, 1));
        s.add_member(0, member_of(10, 1), true);
        s.add_member(0, member_of(11, 1), true);
        let id = s.remove_member(10, 0).unwrap();
        assert_eq!(s.members[&0].object, 11);
        s.prune(1, &[], 7, true, &mut Vec::new());
        s.layouts.push(layout(2, 1));
        s.add_member(0, member_of(12, 2), true);
        s.release_views(id, vec![100], 8);
        assert_eq!(s.remove_member(11, 0), Some(1));
        assert!(s.remove_member(11, 0).is_none());
        assert_eq!(s.remove_member(12, 0), Some(2));
        s.release_views(2, vec![200], 9);
        assert_eq!(s.layouts[0].released, HashSet::from([200]));
        assert_eq!(s.reset.keys, HashSet::from([100]));
        assert!(s.late.is_empty());
    }

    #[test]
    fn tracking_is_bounded_by_outstanding_objects_and_optional() {
        for track in [false, true] {
            let mut s = State::default();
            for i in 1..=128 {
                s.layouts.push(layout(i, 1));
                s.add_member(0, member_of(1, i), track);
                s.add_member(0, member_of(2, i), track);
                s.prune(2, &[(0, PAGE)], i, track, &mut Vec::new());
                assert_eq!(s.late.len(), if track { 2 } else { 0 });
                for object in [1, 2] {
                    assert_eq!(s.remove_member(object, 0), track.then_some(i));
                }
                assert!(s.members.is_empty() && s.late.is_empty());
            }
            s.add_member(0, member_of(3, 1), track);
            s.remove_member(3, 0);
            assert!(s.members.is_empty());
        }
    }
}

#[cfg(test)]
mod overlap_tests {
    use super::{allowed_overlap, incompatible_float_alias, incompatible_tiled_2d_pair, tile_layout, PAGE};

    #[test]
    fn shoreline_float_views_cannot_share_partial_allocation() {
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::*;
        let storage = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let target = D3D12_RESOURCE_DESC {
            Format: DXGI_FORMAT_R11G11B10_FLOAT,
            Flags: storage.Flags | D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            ..storage
        };
        let full = 4 << 20;
        let part = 960 << 10;
        assert!(incompatible_float_alias((&storage, full), (&target, part), part));
        assert!(incompatible_float_alias((&target, part), (&storage, full), part));
        assert!(!incompatible_float_alias((&storage, full), (&target, full), full));
        assert!(incompatible_tiled_2d_pair((&storage, full), (&target, part), || part));
        assert!(!incompatible_tiled_2d_pair((&storage, full), (&target, full), || full));
        let mask = D3D12_RESOURCE_DESC { Format: DXGI_FORMAT_R8_UNORM, ..target };
        assert!(!incompatible_float_alias((&storage, full), (&mask, part), part));
        let sampled = D3D12_RESOURCE_DESC { Flags: D3D12_RESOURCE_FLAG_NONE, ..target };
        assert!(!incompatible_float_alias((&storage, full), (&sampled, part), part));
    }

    #[test]
    fn tiled_hdr_float_cross_format_pairs_cannot_partially_alias() {
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::*;
        let hdr16 = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            ..Default::default()
        };
        let hdr11 = D3D12_RESOURCE_DESC {
            Format: DXGI_FORMAT_R11G11B10_FLOAT,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..hdr16
        };
        let hdr32 = D3D12_RESOURCE_DESC {
            Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..hdr16
        };
        let full = 4 << 20;
        let part = 1 << 20;
        assert!(incompatible_tiled_2d_pair((&hdr16, full), (&hdr11, part), || panic!("unequal sizes")));
        assert!(incompatible_tiled_2d_pair((&hdr11, part), (&hdr16, full), || part));
        assert!(incompatible_tiled_2d_pair((&hdr32, full), (&hdr16, part), || part));
        assert!(incompatible_tiled_2d_pair((&hdr32, full), (&hdr11, full), || part));
        assert!(!incompatible_tiled_2d_pair((&hdr16, full), (&hdr11, full), || full));
        assert!(!incompatible_tiled_2d_pair((&hdr16, full), (&hdr16, part), || part));
        let narrow = D3D12_RESOURCE_DESC { Width: 1920, Height: 1080, MipLevels: 1, ..hdr16 };
        let sub = D3D12_RESOURCE_DESC { Width: 768, Height: 256, MipLevels: 1, ..hdr11 };
        assert!(incompatible_tiled_2d_pair((&narrow, full), (&sub, part), || panic!("mismatched dims")));
        let r8 = D3D12_RESOURCE_DESC { Format: DXGI_FORMAT_R8G8B8A8_UNORM, ..hdr11 };
        let sampled = D3D12_RESOURCE_DESC { Flags: D3D12_RESOURCE_FLAG_NONE, ..hdr11 };
        let volume = D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE3D, ..hdr11 };
        for other in [r8, sampled, volume] {
            assert!(!incompatible_tiled_2d_pair((&hdr16, full), (&other, full), || panic!("unneeded page scan")));
        }
        assert!(!incompatible_float_alias((&hdr16, full), (&hdr11, part), part));
    }

    #[test]
    fn detached_tiled_partner_gets_disjoint_tiles_when_shares_cleared() {
        let p = PAGE as u64;
        let sizes = [(4 * p, p), (2 * p, p)];
        let whole = [false, false];
        let pages_of = vec![vec![[0, 0], [0, 1], [0, 2], [0, 3]], Vec::new()];
        let shares = vec![vec![false; 2]; 2];
        let (_offsets, maps, top) = tile_layout(&sizes, &whole, &pages_of, &shares);
        let a = maps[0].as_ref().unwrap();
        let b = maps[1].as_ref().unwrap();
        assert_eq!(a.len(), 4);
        assert_eq!(b.len(), 2);
        assert!(b.iter().all(|t| !a.contains(t)), "incompatible pair must not share tiles: {a:?} vs {b:?}");
        assert_eq!(top, 6);
    }

    #[test]
    fn allowed_overlap_scales_common_console_bytes_to_host_size() {
        assert_eq!(allowed_overlap(1 << 20, 4 << 20, 4 << 20, 2 << 20, 3 << 20), 1 << 20);
        assert_eq!(allowed_overlap(0, 4 << 20, 4 << 20, 2 << 20, 2 << 20), 0);
        assert_eq!(allowed_overlap(2 << 20, 4 << 20, 4 << 20, 2 << 20, 2 << 20), 2 << 20);
    }
}

#[cfg(test)]
mod tiled_layout_tests {
    use super::*;

    #[test]
    fn a_resources_tiles_go_to_the_heap_in_runs() {
        assert_eq!(ranges(&[4, 5, 6, 0, 1, 9]), vec![(4, 3), (0, 2), (9, 1)]);
        assert_eq!(ranges(&[]), vec![]);
        assert_eq!(ranges(&[7, 7]), vec![(7, 1), (7, 1)]);
    }

    #[test]
    fn members_overlap_only_where_they_share_a_page() {
        let one = |size: u64, address: usize| Packed { size, alignment: 1, heap: 0, address };
        let ones = [one(8, 0), one(6, 1), one(4, 2), one(0, 3)];
        let mut shares = vec![vec![false; 4]; 4];
        shares[0][2] = true;
        shares[2][0] = true;
        let (offsets, placed) = pack(&ones, &shares, 1);
        assert_eq!(offsets[..3], [0, 8, 0]);
        assert_eq!(placed[0].iter().map(|p| p.1).max(), Some(14));
        assert_eq!(placed[0].len(), 3);
    }

    #[test]
    fn a_heap_tile_holds_only_members_that_share_a_page() {
        const T: u64 = PAGE as u64;
        let page = |n: usize| [1, n];
        let sizes = [(2 * T, T), (3 * T, T), (T, T)];
        let whole = [true, false, false];
        let pages_of = vec![vec![page(1), page(2)], vec![page(1)], vec![page(3)]];
        let mut shares = vec![vec![false; 3]; 3];
        shares[0][1] = true;
        shares[1][0] = true;
        let (offsets, maps, top) = tile_layout(&sizes, &whole, &pages_of, &shares);
        assert_eq!(offsets[0], 0);
        assert!(maps[0].is_none());
        assert_eq!(maps[1].as_deref(), Some(&[0, 1, 3][..]));
        assert_eq!(maps[2].as_deref(), Some(&[2][..]));
        assert_eq!(top, 4);
        let mut on = vec![Vec::new(); top as usize];
        for t in 0..2 {
            on[t].push(0);
        }
        for (i, map) in maps.iter().enumerate() {
            for &t in map.iter().flatten() {
                on[t as usize].push(i);
            }
        }
        assert!(on.iter().all(|there| there.iter().all(|&i| there.iter().all(|&j| i == j || shares[i][j]))));
    }

    #[test]
    fn random_pools_never_put_members_that_share_nothing_on_one_tile() {
        const T: u64 = PAGE as u64;
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut rnd = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        for _ in 0..200 {
            let n = 2 + rnd(30) as usize;
            let pool = 4 + rnd(60) as usize;
            let mut sizes = Vec::new();
            let mut whole = Vec::new();
            let mut pages_of: Vec<Vec<[usize; 2]>> = Vec::new();
            for _ in 0..n {
                let count = 1 + rnd(8) as usize;
                let mut its: Vec<[usize; 2]> = Vec::new();
                for _ in 0..count {
                    let page = [0, rnd(pool as u64) as usize];
                    if !its.contains(&page) {
                        its.push(page);
                    }
                }
                let tiles = (its.len() as u64 + rnd(4)).saturating_sub(1).max(1);
                sizes.push((tiles * T, T << rnd(2)));
                whole.push(rnd(4) == 0);
                pages_of.push(its);
            }
            let mut shares = vec![vec![false; n]; n];
            for i in 0..n {
                for j in 0..n {
                    shares[i][j] = i != j && pages_of[i].iter().any(|p| pages_of[j].contains(p));
                }
            }
            let (offsets, maps, top) = tile_layout(&sizes, &whole, &pages_of, &shares);
            let mut on: Vec<Vec<usize>> = vec![Vec::new(); top as usize];
            for i in 0..n {
                if whole[i] {
                    assert!(maps[i].is_none());
                    assert_eq!(offsets[i] % sizes[i].1, 0, "a whole one keeps its alignment");
                    for t in offsets[i] / T..(offsets[i] + sizes[i].0).div_ceil(T) {
                        on[t as usize].push(i);
                    }
                } else {
                    let map = maps[i].as_ref().unwrap();
                    assert_eq!(map.len() as u64, sizes[i].0 / T, "every tile mapped");
                    let mut seen = map.clone();
                    seen.sort_unstable();
                    seen.dedup();
                    assert_eq!(seen.len(), map.len(), "no two of a member's tiles on one heap tile");
                    for &t in map {
                        on[t as usize].push(i);
                    }
                }
            }
            for there in &on {
                for &i in there {
                    for &j in there {
                        assert!(i == j || shares[i][j], "members {i} and {j} share no page but a tile");
                    }
                }
            }
        }
    }

    #[test]
    fn a_reserved_texture_is_made_in_tiles_and_a_buffer_as_it_is() {
        let texture = D3D12_RESOURCE_DESC {
            Dimension: windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Alignment: 65536,
            ..Default::default()
        };
        assert_eq!(reserved_desc(&texture).Layout, D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE);
        assert_eq!(reserved_desc(&texture).Alignment, 0);
        let buffer = buffer_desc(1 << 16);
        assert_eq!(reserved_desc(&buffer).Layout, buffer.Layout);
    }
}
