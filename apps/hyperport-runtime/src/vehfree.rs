// SPDX-License-Identifier: GPL-3.0-or-later
//! Guarded walks for the vehicle two-layer GPU buffer pool (`sub_142626830`
//! first fit, `sub_142626930` last fit, `sub_140AD5100` free) so free-list or
//! address-list loops and linked double-allocs never spin into watchdog timeouts.

use larp_game::hooks::Function;
use std::fmt::Write as _;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

mod image {
    use larp_game::hooks::Function;
    use std::ffi::c_void;

    pub const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn ReadProcessMemory(
            process: *mut c_void,
            src: *const c_void,
            dst: *mut c_void,
            len: usize,
            copied: *mut usize,
        ) -> i32;
    }

    pub fn read(address: usize, bytes: &mut [u8]) -> bool {
        if address == 0 || address.checked_add(bytes.len()).is_none() {
            return false;
        }
        let mut copied = 0;
        // SAFETY: `bytes` is writable for its length.
        let ok = unsafe {
            ReadProcessMemory(
                GetCurrentProcess(),
                address as *const _,
                bytes.as_mut_ptr().cast(),
                bytes.len(),
                &mut copied,
            )
        };
        ok != 0 && copied == bytes.len()
    }

    fn matches(base: usize, rva: usize, expected: &[u8]) -> bool {
        let Some(addr) = base.checked_add(rva) else {
            return false;
        };
        let mut got = vec![0; expected.len()];
        base != 0 && !expected.is_empty() && read(addr, &mut got) && got == expected
    }

    pub fn verify_entries(base: usize, entries: &[Function]) -> bool {
        for f in entries {
            if !matches(base, f.rva, f.entry) {
                tracing::warn!(
                    "veh pool: unexpected bytes at title+{:#x}, skipping hook group",
                    f.rva
                );
                return false;
            }
        }
        true
    }
}

#[derive(Clone, Copy)]
struct VehFreeList {
    first_fit: Function,
    last_fit: Function,
    free: Function,
    count: usize,
    table: usize,
    first_free: usize,
    head: usize,
    sentinel: usize,
    header: usize,
    header_len: usize,
    records: usize,
    record_count: usize,
}

const TABLE: VehFreeList = VehFreeList {
    first_fit: Function {
        rva: 0x262_6830,
        entry: &[0x56, 0x48, 0x83, 0xEC, 0x20],
        rip_relative: &[],
    },
    last_fit: Function {
        rva: 0x262_6930,
        entry: &[0x56, 0x48, 0x83, 0xEC, 0x20],
        rip_relative: &[],
    },
    free: Function {
        rva: 0xAD_5100,
        entry: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55],
        rip_relative: &[],
    },
    count: 0x908_F01C,
    table: 0x908_F020,
    first_free: 0x908_F02E,
    head: 0x908_F030,
    sentinel: 0x908_F032,
    header: 0x908_F018,
    header_len: 0x30,
    records: 0x908_EFF0,
    record_count: 0x908_F040,
};

const NODE: usize = 20;
const NONE: u16 = 0xFFFF;
const NAMED: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Node {
    addr_next: u16,
    addr_prev: u16,
    free_next: u16,
    free_prev: u16,
    offset: u32,
    size: u32,
    tail: u32,
}

impl Node {
    fn read(bytes: &[u8]) -> Self {
        let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        Self {
            addr_next: u16_at(0),
            addr_prev: u16_at(2),
            free_next: u16_at(4),
            free_prev: u16_at(6),
            offset: u32_at(8),
            size: u32_at(12),
            tail: u32_at(16),
        }
    }

    fn unlinked(&self) -> bool {
        self.size == 0
            && [
                self.addr_next,
                self.addr_prev,
                self.free_next,
                self.free_prev,
            ] == [NONE; 4]
    }

    fn text(&self, index: u16) -> String {
        format!(
            "{index}: offset={} size={} addr={}<>{} free={}<>{}",
            self.offset,
            self.size,
            link(self.addr_prev),
            link(self.addr_next),
            link(self.free_prev),
            link(self.free_next)
        )
    }
}

fn link(at: u16) -> String {
    if at == NONE {
        "-".to_owned()
    } else {
        at.to_string()
    }
}

#[derive(Debug, Clone, Copy)]
struct Pool<'a> {
    nodes: &'a [u8],
    first_free: u16,
    head: u16,
    sentinel: u16,
}

impl Pool<'_> {
    fn count(&self) -> usize {
        self.nodes.len() / NODE
    }

    fn node(&self, at: u16) -> Option<Node> {
        let at = usize::from(at);
        (at < self.count()).then(|| Node::read(&self.nodes[at * NODE..(at + 1) * NODE]))
    }

    fn owner(&self, at: u16) -> Option<Node> {
        self.node(at)
            .filter(|_| at < self.first_free && at != self.head && at != self.sentinel)
    }

    fn is_free(&self, at: u16) -> bool {
        at >= self.first_free && at != self.head && at != self.sentinel
    }
}

enum Step {
    Stop,
    Next(u16),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Walk {
    Ends,
    Loops { path: Vec<u16>, from: usize },
    Off { index: u16, after: Option<u16> },
    NoSpare { at: u16 },
}

fn walk(pool: &Pool, start: u16, step: impl Fn(&Node) -> Step) -> Result<(u16, Node), Walk> {
    let mut at = start;
    let mut prev = None;
    for _ in 0..=pool.count() {
        let Some(node) = pool.node(at) else {
            return Err(Walk::Off {
                index: at,
                after: prev,
            });
        };
        match step(&node) {
            Step::Stop => return Ok((at, node)),
            Step::Next(next) => {
                prev = Some(at);
                at = next;
            }
        }
    }
    let mut seen = vec![usize::MAX; pool.count()];
    let mut path = Vec::new();
    let mut at = start;
    loop {
        let i = usize::from(at);
        if seen[i] != usize::MAX {
            return Err(Walk::Loops {
                from: seen[i],
                path,
            });
        }
        seen[i] = path.len();
        path.push(at);
        match pool.node(at).map(|n| step(&n)) {
            Some(Step::Next(next)) if usize::from(next) < pool.count() => at = next,
            _ => return Err(Walk::Ends),
        }
    }
}

fn links_in(pool: &Pool, at: u16, links: &[u16]) -> Walk {
    match links.iter().find(|&&l| pool.node(l).is_none()) {
        Some(&index) => Walk::Off {
            index,
            after: Some(at),
        },
        None => Walk::Ends,
    }
}

fn first_fit(pool: &Pool, size: u32) -> Walk {
    let Some(head) = pool.node(pool.head) else {
        return Walk::Off {
            index: pool.head,
            after: None,
        };
    };
    if head.free_next == pool.sentinel {
        return Walk::Ends;
    }
    let sentinel = u32::from(pool.sentinel);
    let found = walk(pool, head.free_next, |n| {
        if n.size >= size || n.free_next as i16 as i32 as u32 == sentinel {
            Step::Stop
        } else {
            Step::Next(n.free_next)
        }
    });
    match found {
        Ok((at, n)) if n.size == size => links_in(
            pool,
            at,
            &[n.addr_prev, n.addr_next, n.free_prev, n.free_next],
        ),
        Ok((at, n)) if n.size > size => links_in(pool, at, &[n.addr_prev]),
        Ok(_) => Walk::Ends,
        Err(w) => w,
    }
}

fn last_fit(pool: &Pool, size: u32) -> Walk {
    let Some(sentinel) = pool.node(pool.sentinel) else {
        return Walk::Off {
            index: pool.sentinel,
            after: None,
        };
    };
    if sentinel.free_prev == pool.head {
        return Walk::Ends;
    }
    let head = u32::from(pool.head);
    let found = walk(pool, sentinel.free_prev, |n| {
        if n.size >= size || n.free_prev as i16 as i32 as u32 == head {
            Step::Stop
        } else {
            Step::Next(n.free_prev)
        }
    });
    match found {
        Ok((at, n)) if n.size == size => links_in(
            pool,
            at,
            &[n.addr_next, n.addr_prev, n.free_prev, n.free_next],
        ),
        Ok((at, n)) if n.size > size => links_in(pool, at, &[n.addr_next]),
        Ok(_) => Walk::Ends,
        Err(w) => w,
    }
}

fn spare(pool: &Pool) -> u16 {
    let first = usize::from(pool.first_free);
    (first..pool.count())
        .find(|&i| pool.node(i as u16).is_some_and(|n| n.size == 0))
        .unwrap_or(pool.count().max(first)) as u16
}

fn free_walk(pool: &Pool, owner: u16) -> Walk {
    let Some(node) = pool.owner(owner) else {
        return Walk::Off {
            index: owner,
            after: None,
        };
    };
    if node.unlinked() {
        return Walk::Ends;
    }
    for neighbour in [node.addr_prev, node.addr_next] {
        if pool.node(neighbour).is_none() {
            return Walk::Off {
                index: neighbour,
                after: Some(owner),
            };
        }
    }
    match (pool.is_free(node.addr_prev), pool.is_free(node.addr_next)) {
        (true, true) => {
            let next = pool.node(node.addr_next).expect("checked above");
            return links_in(pool, node.addr_next, &[next.addr_next, next.free_next]);
        }
        (true, false) | (false, true) => return Walk::Ends,
        (false, false) => {}
    }
    let at = spare(pool);
    if pool.node(at).is_none() || at == pool.head || at == pool.sentinel {
        return Walk::NoSpare { at };
    }
    let mut end = (node.addr_prev, owner);
    if node.addr_prev < pool.first_free {
        let first_free = pool.first_free;
        let found = walk(pool, node.addr_prev, |n| {
            if n.addr_prev >= first_free {
                Step::Stop
            } else {
                Step::Next(n.addr_prev)
            }
        });
        match found {
            Ok((at, n)) => end = (n.addr_prev, at),
            Err(w) => return w,
        }
    }
    let (at, after) = end;
    match pool.node(at) {
        Some(n) if at != pool.sentinel && pool.node(n.free_next).is_some() => Walk::Ends,
        _ => Walk::Off {
            index: at,
            after: Some(after),
        },
    }
}

fn named_twice(pool: &Pool, next: impl Fn(&Node) -> u16) -> Vec<(u16, Vec<u16>)> {
    let mut by: Vec<Vec<u16>> = vec![Vec::new(); pool.count()];
    for i in 0..pool.count() {
        let n = pool.node(i as u16).unwrap();
        let to = next(&n);
        if !n.unlinked() && usize::from(to) < pool.count() {
            by[usize::from(to)].push(i as u16);
        }
    }
    by.into_iter()
        .enumerate()
        .filter(|(_, by)| by.len() > 1)
        .map(|(i, by)| (i as u16, by))
        .take(NAMED)
        .collect()
}

fn describe(pool: &Pool, found: &Walk) -> String {
    match found {
        Walk::Ends => "it ends".to_owned(),
        Walk::Loops { path, from } => {
            let cycle = &path[*from..];
            let named: Vec<String> = cycle
                .iter()
                .take(NAMED)
                .map(|&i| pool.node(i).unwrap().text(i))
                .collect();
            format!(
                "loop after {} steps ({} nodes): [{}]",
                path.len(),
                cycle.len(),
                named.join("; ")
            )
        }
        Walk::Off { index, after } => match after {
            Some(a) => format!("OOB node {} after {}", link(*index), a),
            None => format!("OOB start node {}", link(*index)),
        },
        Walk::NoSpare { at } => format!("no spare free-block node (stopped at {})", link(*at)),
    }
}

fn dump_text(why: &str, header_rva: usize, header: &[u8], pool: &Pool) -> String {
    let mut text = format!(
        "veh pool dump (LARP_VEH_FREELIST_GUARD): {why}\n  globals at title+{header_rva:#x}: {}\n  \
         nodes={} first_free={} head={} sentinel={}\n",
        header.iter().map(|b| format!("{b:02x}")).collect::<String>(),
        pool.count(),
        pool.first_free,
        pool.head,
        pool.sentinel
    );
    for (what, list) in [
        ("addr_next", named_twice(pool, |n| n.addr_next)),
        ("free_next", named_twice(pool, |n| n.free_next)),
    ] {
        for (node, by) in list {
            let _ = writeln!(text, "  node {node} is the {what} of {by:?}");
        }
    }
    text
}

pub(crate) fn on(value: Option<&str>, default: bool) -> bool {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("1" | "on" | "true" | "yes") => true,
        Some("" | "0" | "off" | "false" | "no") => false,
        _ => default,
    }
}

fn switches(guard: Option<&str>, realloc_free: Option<&str>) -> (bool, bool) {
    let guard = on(guard, true);
    (guard, on(realloc_free, guard))
}

fn say(count: u64) -> bool {
    count.is_power_of_two()
}

const LINKED_FULL: u64 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    Full,
    Count,
    Quiet,
}

fn linked_line(count: u64) -> Line {
    if (1..=LINKED_FULL).contains(&count) {
        Line::Full
    } else if say(count) {
        Line::Count
    } else {
        Line::Quiet
    }
}

fn record_of(owner: u16, records: u32) -> Option<(u32, bool)> {
    let owner = u32::from(owner);
    if owner < records {
        Some((owner, false))
    } else if owner < records.saturating_mul(2) {
        Some((owner - records, true))
    } else {
        None
    }
}

const RECORD: usize = 48;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Record {
    nodes: [u16; 2],
    sizes: [u16; 2],
    refs: u8,
    handles: u32,
}

impl Record {
    fn read(b: &[u8; RECORD]) -> Self {
        let u16_at = |at: usize| u16::from_le_bytes([b[at], b[at + 1]]);
        Self {
            nodes: [u16_at(0), u16_at(2)],
            sizes: [u16_at(12), u16_at(14)],
            refs: b[24],
            handles: u32::from_le_bytes(b[36..40].try_into().unwrap()),
        }
    }

    fn text(&self, index: u32, second: bool) -> String {
        format!(
            "record {index} ({} buffer): nodes {}/{} sizes {}/{} refs {} handles {}",
            if second { "second" } else { "first" },
            self.nodes[0],
            self.nodes[1],
            self.sizes[0],
            self.sizes[1],
            self.refs,
            self.handles
        )
    }
}

struct Places {
    base: usize,
    layout: VehFreeList,
    realloc_free: bool,
}

static PLACES: OnceLock<Places> = OnceLock::new();
static FIRST_FIT: AtomicUsize = AtomicUsize::new(0);
static LAST_FIT: AtomicUsize = AtomicUsize::new(0);
static FREE: AtomicUsize = AtomicUsize::new(0);
static REFUSED: AtomicU64 = AtomicU64::new(0);
static LINKED: AtomicU64 = AtomicU64::new(0);
static DUMPED_LOOP: AtomicBool = AtomicBool::new(false);
static DUMPED_LINKED: AtomicBool = AtomicBool::new(false);

unsafe fn with_pool<T>(p: &Places, f: impl FnOnce(&Pool, &[u8]) -> T) -> Option<T> {
    // SAFETY: called under the title pool lock by callers of the three detours.
    unsafe {
        let v = &p.layout;
        let count = ((p.base + v.count) as *const u32).read() as usize;
        let table = ((p.base + v.table) as *const usize).read();
        if table == 0
            || count == 0
            || count > i16::MAX as usize + 1
            || table.checked_add(count * NODE).is_none()
        {
            return None;
        }
        let pool = Pool {
            nodes: std::slice::from_raw_parts(table as *const u8, count * NODE),
            first_free: ((p.base + v.first_free) as *const u16).read(),
            head: ((p.base + v.head) as *const u16).read(),
            sentinel: ((p.base + v.sentinel) as *const u16).read(),
        };
        let header = std::slice::from_raw_parts((p.base + v.header) as *const u8, v.header_len);
        Some(f(&pool, header))
    }
}

unsafe fn record(p: &Places, owner: u16) -> Option<(u32, bool, Record)> {
    // SAFETY: reads title pool record metadata under the pool lock.
    unsafe {
        let records = ((p.base + p.layout.record_count) as *const u32).read();
        let (index, second) = record_of(owner, records)?;
        let table = ((p.base + p.layout.records) as *const usize).read();
        if table == 0 {
            return None;
        }
        let mut bytes = [0; RECORD];
        image::read(table.checked_add(RECORD * index as usize)?, &mut bytes)
            .then(|| (index, second, Record::read(&bytes)))
    }
}

fn to_stalls_log(text: &str) {
    use std::io::Write;
    let Some(dir) = std::env::var_os("LARP_DATA_DIR") else {
        return;
    };
    let path = std::path::Path::new(&dir).join("stalls.log");
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = file.write_all(text.as_bytes());
    }
}

fn refused(what: &str, pool: &Pool, header: &[u8], p: &Places, found: &Walk) {
    let count = REFUSED.fetch_add(1, Ordering::Relaxed) + 1;
    let account = describe(pool, found);
    if say(count) {
        tracing::warn!(
            "veh pool: {what}: {account}; skipping corrupt walk (LARP_VEH_FREELIST_GUARD; {count} refused)"
        );
    }
    if !DUMPED_LOOP.swap(true, Ordering::Relaxed) {
        to_stalls_log(&dump_text(&format!("{what}: {account}"), p.layout.header, header, pool));
    }
}

unsafe fn free_checked(p: &Places, owner: u64) -> Result<u64, ()> {
    // SAFETY: caller holds the pool lock.
    let refuse = unsafe {
        with_pool(p, |pool, header| {
            let found = free_walk(pool, owner as u16);
            let refuse = found != Walk::Ends;
            if refuse {
                refused(
                    &format!("free of owner {} (sub_140AD5100)", owner as u16),
                    pool,
                    header,
                    p,
                    &found,
                );
            }
            refuse
        })
    };
    if refuse != Some(false) {
        return Err(());
    }
    // SAFETY: verified original entry.
    let original: extern "system" fn(u64) -> u64 =
        unsafe { std::mem::transmute(FREE.load(Ordering::Acquire)) };
    Ok(original(owner))
}

extern "system" fn freed(owner: u64) -> u64 {
    let p = PLACES.get().expect("placed after setup");
    // SAFETY: title callers hold the pool lock.
    crate::vehlock::held(|| unsafe { free_checked(p, owner) }.unwrap_or(0))
}

fn alloc(
    original: &AtomicUsize,
    which: &str,
    owner: u64,
    size: u64,
    walk_of: fn(&Pool, u32) -> Walk,
) -> u64 {
    let p = PLACES.get().expect("placed after setup");
    let index = owner as u16;
    // SAFETY: title callers hold the pool lock.
    let Some(node) = (unsafe {
        with_pool(p, |pool, header| {
            let Some(node) = pool.owner(index) else {
                refused(
                    "invalid allocation owner",
                    pool,
                    header,
                    p,
                    &Walk::Off { index, after: None },
                );
                return None;
            };
            Some(node)
        })
    })
    .flatten() else {
        return 0;
    };
    if !node.unlinked() {
        let count = LINKED.fetch_add(1, Ordering::Relaxed) + 1;
        let line = linked_line(count);
        let probe = if line == Line::Full {
            // SAFETY: pool lock held.
            unsafe { record(p, index) }.map_or_else(String::new, |(i, second, r)| format!("; {}", r.text(i, second)))
        } else {
            String::new()
        };
        let what = format!("alloc ({which}) for linked owner {} ({count}{probe})", node.text(index));
        match line {
            Line::Full => tracing::warn!("veh pool: {what}"),
            Line::Count => tracing::warn!("veh pool: {count} allocs for linked owner nodes"),
            Line::Quiet => {}
        }
        if !DUMPED_LINKED.swap(true, Ordering::Relaxed) {
            // SAFETY: pool lock held.
            unsafe {
                with_pool(p, |pool, header| {
                    to_stalls_log(&dump_text(&what, p.layout.header, header, pool))
                })
            };
        }
        if p.realloc_free {
            // SAFETY: pool lock held.
            if unsafe { free_checked(p, owner) }.is_err() {
                return 0;
            }
        }
    }
    // SAFETY: pool lock held.
    let refuse = unsafe {
        with_pool(p, |pool, header| {
            let found = walk_of(pool, size as u32);
            let refuse = found != Walk::Ends;
            if refuse {
                refused(
                    &format!("alloc ({which}) of {} for owner {index}", size as u32),
                    pool,
                    header,
                    p,
                    &found,
                );
            }
            refuse
        })
    };
    if refuse != Some(false) {
        return 0;
    }
    // SAFETY: verified original entry.
    let original: extern "system" fn(u64, u64) -> u64 =
        unsafe { std::mem::transmute(original.load(Ordering::Acquire)) };
    original(owner, size)
}

extern "system" fn first_fit_alloc(owner: u64, size: u64) -> u64 {
    crate::vehlock::held(|| alloc(&FIRST_FIT, "first fit, sub_142626830", owner, size, first_fit))
}

extern "system" fn last_fit_alloc(owner: u64, size: u64) -> u64 {
    crate::vehlock::held(|| alloc(&LAST_FIT, "last fit, sub_142626930", owner, size, last_fit))
}

fn verified(base: usize, image_size: usize, v: &VehFreeList) -> bool {
    let entries = [v.free, v.first_fit, v.last_fit];
    let fits = |rva: usize, len: usize| rva.checked_add(len).is_some_and(|end| end <= image_size);
    if base.checked_add(image_size).is_none()
        || !fits(v.header, v.header_len)
        || !fits(v.records, size_of::<usize>())
        || entries.iter().any(|f| !fits(f.rva, f.entry.len()))
    {
        tracing::warn!("veh pool: title image does not contain required sites");
        return false;
    }
    image::verify_entries(base, &entries)
}

pub fn install(blake3_hex: &str, base: usize, image_size: usize) {
    let (guard, realloc_free) = switches(
        std::env::var("LARP_VEH_FREELIST_GUARD").ok().as_deref(),
        std::env::var("LARP_VEH_REALLOC_FREE").ok().as_deref(),
    );
    if !guard && !realloc_free {
        tracing::info!("veh pool: LARP_VEH_FREELIST_GUARD=0 (unguarded)");
        return;
    }
    if !blake3_hex.eq_ignore_ascii_case(image::BUILD) {
        return;
    }
    let v = TABLE;
    if !verified(base, image_size, &v) {
        return;
    }
    if PLACES.set(Places { base, layout: v, realloc_free }).is_err() {
        return;
    }
    for (f, hook, original, name) in [
        (&v.free, freed as *const () as usize, &FREE, "free sub_140AD5100"),
        (&v.first_fit, first_fit_alloc as *const () as usize, &FIRST_FIT, "first fit sub_142626830"),
        (&v.last_fit, last_fit_alloc as *const () as usize, &LAST_FIT, "last fit sub_142626930"),
    ] {
        // SAFETY: verified entry bytes and matching C ABI before title threads start.
        if let Err(e) = unsafe { larp_loader::detour(base + f.rva, f.entry, f.rip_relative, hook, original) } {
            tracing::warn!("veh pool: {name} not placed: {e}");
            return;
        }
    }
    tracing::info!(
        realloc_free,
        "veh pool: free-list walk guard active (LARP_VEH_FREELIST_GUARD)"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_three_vehicle_entries_must_match_and_fit_the_image() {
        let mut v = TABLE;
        let mut bytes = Vec::new();
        for f in [&mut v.free, &mut v.first_fit, &mut v.last_fit] {
            f.rva = bytes.len();
            bytes.extend_from_slice(f.entry);
        }
        v.header = bytes.len();
        v.records = v.header;
        bytes.resize(v.header + v.header_len, 0);
        let base = bytes.as_ptr() as usize;
        assert!(verified(base, bytes.len(), &v));
        assert!(!verified(base, bytes.len() - 1, &v));
        assert!(!verified(usize::MAX, bytes.len(), &v));
    }
}
