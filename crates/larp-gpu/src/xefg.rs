//! Intel XeSS frame generation (`LARP_XESS_FG=<2..4>`, the multiplier: 2x to 4x, within what the card offers) from
//! Intel's `libxess_fg.dll` and `libxell.dll` in `LARP_XESS_PATH`. Unlike [`crate::dlssfg`], whose own pacer shows
//! the frames it generates, XeSS FG is a swap chain: Intel's proxy is made in place of ours ([`swap_chain`]) and
//! generates and paces the frames itself at each present. It needs Intel's latency library (XeLL) beside it, whose
//! markers carry each frame's present id.
//!
//! Each frame's inputs are the ones the upscaler's dispatch gives frame generation ([`crate::dlssfg::dispatched`]:
//! our copies of its depth and motion vectors, its jitter and motion-vector scale, the camera), tagged on the list
//! that copies the frame into the back buffer ([`tag`]), with the picture before the title's interface planes as the
//! HUD-less picture: the interface is kept out of the generated frames. Works with any upscaler of the layer's (FSR,
//! XeSS, DLSS), not with the title's own (no dispatch of ours gives the inputs).
//!
//! Ported from MrEikka/jaxe (GPL-3.0, as larp), `crates/jaxe-gpu/src/xefg.rs`. While its swap chain presents,
//! FSR/DLSS frame generation ([`crate::dlssfg`]) and AMD's swap chain ([`crate::fsrfg`]) stay off: one generator.

use std::ffi::{CStr, c_char, c_void};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::{Acquire, Relaxed, Release}};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D12::{
    D3D12_COMMAND_LIST_TYPE_COMPUTE, D3D12_COMMAND_QUEUE_DESC, D3D12_COMMAND_QUEUE_PRIORITY_HIGH,
    D3D12_FENCE_FLAG_NONE, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATES,
    ID3D12CommandQueue, ID3D12Device, ID3D12Fence, ID3D12GraphicsCommandList, ID3D12Resource,
};
use windows::Win32::Graphics::Dxgi::{DXGI_SWAP_CHAIN_DESC1, IDXGIFactory2, IDXGISwapChain3, IDXGISwapChain4};
use windows::core::{GUID, Interface};

mod lists;

type Handle = *mut c_void;
type LogFn = unsafe extern "C" fn(*const c_char, u32, *mut c_void);

const SUCCESS: i32 = 0;
// xefg_swapchain.h, xefg_swapchain_d3d12.h, xell.h (XeSS SDK 3.0).
const INIT_INVERTED_DEPTH: u32 = 1 << 0;
const INIT_HIGH_RES_MV: u32 = 1 << 2;
const INIT_JITTERED_MV: u32 = 1 << 4;
const RES_HUDLESS_COLOR: u32 = 0;
const RES_DEPTH: u32 = 1;
const RES_MOTION_VECTOR: u32 = 2;
const RV_ONLY_NOW: u32 = 1;
const UI_MODE_BACKBUFFER_HUDLESS: u32 = 4;
const LOG_WARNING: u32 = 2;
const XELL_SIMULATION_START: u32 = 0;
const XELL_SIMULATION_END: u32 = 1;
const XELL_RENDERSUBMIT_START: u32 = 2;
const XELL_RENDERSUBMIT_END: u32 = 3;
const XELL_PRESENT_START: u32 = 4;
const XELL_PRESENT_END: u32 = 5;

#[repr(C)]
struct InitParams {
    application_swap_chain: *mut c_void,
    init_flags: u32,
    max_interpolated_frames: u32,
    creation_node_mask: u32,
    visible_node_mask: u32,
    temp_buffer_heap: *mut c_void,
    buffer_heap_offset: u64,
    temp_texture_heap: *mut c_void,
    texture_heap_offset: u64,
    pipeline_library: *mut c_void,
    ui_mode: u32,
}

#[repr(C)]
struct ResourceData {
    kind: u32,
    validity: u32,
    base: [u32; 2],
    size: [u32; 2],
    resource: *mut c_void,
    incoming_state: i32,
}

#[repr(C)]
struct FrameConstants {
    view: [f32; 16],
    projection: [f32; 16],
    jitter: [f32; 2],
    motion_scale: [f32; 2],
    reset_history: u32,
    frame_render_time: f32,
}

#[repr(C)]
#[derive(Default)]
struct PresentStatus {
    frames_presented: u32,
    frame_gen_result: i32,
    is_frame_gen_enabled: u32,
}

#[repr(C)]
#[derive(Default)]
struct Properties {
    required_descriptor_count: u32,
    temp_buffer_heap_size: u64,
    temp_texture_heap_size: u64,
    constant_buffer_size: u64,
    max_supported_interpolations: u32,
}

#[repr(C)]
#[derive(Default)]
struct Version {
    major: u16,
    minor: u16,
    patch: u16,
    reserved: u16,
}

#[repr(C)]
struct SleepParams {
    minimum_interval_us: u32,
    bits: u32,
}

const _: () = {
    assert!(size_of::<InitParams>() == 72);
    assert!(size_of::<ResourceData>() == 40);
    assert!(size_of::<FrameConstants>() == 152);
    assert!(size_of::<Properties>() == 40);
};

type Destroy = unsafe extern "C" fn(Handle) -> i32;

struct Owned(Handle, Destroy);

impl Owned {
    fn transfer(self) -> Handle {
        std::mem::ManuallyDrop::new(self).0
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: sole handle owner while Owned is alive.
        unsafe { (self.1)(self.0) };
    }
}

struct Api {
    create: unsafe extern "C" fn(*mut c_void, *mut Handle) -> i32,
    #[allow(dead_code)]
    destroy: unsafe extern "C" fn(Handle) -> i32,
    set_logging: unsafe extern "C" fn(Handle, u32, LogFn, *mut c_void) -> i32,
    set_latency: unsafe extern "C" fn(Handle, Handle) -> i32,
    init_from_desc: unsafe extern "C" fn(Handle, HWND, *const DXGI_SWAP_CHAIN_DESC1, *const c_void, *mut c_void, *mut c_void, *const InitParams) -> i32,
    swap_chain_ptr: unsafe extern "C" fn(Handle, *const GUID, *mut *mut c_void) -> i32,
    properties: unsafe extern "C" fn(Handle, *mut Properties) -> i32,
    set_interpolated: unsafe extern "C" fn(Handle, u32) -> i32,
    set_enabled: unsafe extern "C" fn(Handle, u32) -> i32,
    tag_resource: unsafe extern "C" fn(Handle, *mut c_void, u32, *const ResourceData) -> i32,
    tag_constants: unsafe extern "C" fn(Handle, u32, *const FrameConstants) -> i32,
    set_present_id: unsafe extern "C" fn(Handle, u32) -> i32,
    last_status: unsafe extern "C" fn(Handle, *mut PresentStatus) -> i32,
    xell_create: unsafe extern "C" fn(*mut c_void, *mut Handle) -> i32,
    xell_destroy: unsafe extern "C" fn(Handle) -> i32,
    xell_sleep_mode: unsafe extern "C" fn(Handle, *const SleepParams) -> i32,
    xell_sleep: unsafe extern "C" fn(Handle, u32) -> i32,
    xell_marker: unsafe extern "C" fn(Handle, u32, u32) -> i32,
}

static API: OnceLock<Result<Api, String>> = OnceLock::new();
static VERSION: OnceLock<String> = OnceLock::new();

/// Initial swap-chain flags; updated automatically if the title's first upscaler
/// dispatch reports jittered MVs, high-res MVs, or non-inverted depth.
static WANTED_INIT_FLAGS: AtomicU32 = AtomicU32::new(INIT_INVERTED_DEPTH);
static REBUILD_SWAPCHAIN: AtomicBool = AtomicBool::new(false);
static SWAPCHAIN_CREATE_FAILED: AtomicBool = AtomicBool::new(false);
static MOST: AtomicU32 = AtomicU32::new(0);

/// The startup multiplier from `LARP_XESS_FG` (used before `settings::load`),
/// clamping 5x/6x requests cleanly to XeSS FG's 4x maximum.
fn env_multiplier() -> u32 {
    static ENV_ASKED: OnceLock<u32> = OnceLock::new();
    *ENV_ASKED.get_or_init(|| match std::env::var("LARP_XESS_FG") {
        Ok(v) if !v.trim().is_empty() => v
            .trim()
            .trim_end_matches(['x', 'X'])
            .parse::<u32>()
            .ok()
            .filter(|n| (2..=6).contains(n))
            .map(|n| n.min(4))
            .unwrap_or(0),
        _ => 0,
    })
}

/// Live target multiplier (`2..=4` when active, `0` when off or when switched
/// away from XeSS). Before `settings::load` runs, honors `LARP_XESS_FG`.
fn asked() -> u32 {
    let mult = if crate::dlssfg::settings_seen() {
        crate::dlssfg::asked_xess_multiplier()
    } else {
        let env = env_multiplier();
        if env > 0 { env } else { crate::dlssfg::asked_xess_multiplier() }
    };
    if mult == 0 {
        SWAPCHAIN_CREATE_FAILED.store(false, Relaxed);
    }
    mult
}

/// XeSS frame generation is asked for in this run (the upscaler dispatch then gathers its inputs).
pub(crate) fn on() -> bool {
    asked() > 0
}

/// Intel's swap chain presents in this run (made at the swap chain's creation). Read without [`RUNNING`]'s lock: the
/// presenting thread holds it through XeLL's wait ([`sleep`]), and other threads ask this each frame.
pub(crate) fn presents() -> bool {
    PRESENTS.load(Acquire)
}

static PRESENTS: AtomicBool = AtomicBool::new(false);

/// The frames shown to each of the title's while XeSS FG generates now (0: not generating).
static SHOWN_EACH: AtomicU32 = AtomicU32::new(0);
/// If the user asked for a higher multiplier than Intel's SDK allows on this GPU
/// (e.g. 3x/4x on NVIDIA/AMD, where Intel caps `libxess_fg` to 2x), stores the
/// capped multiplier (`> 0`) so the overlay and logs can explain why.
static CAPPED_TO: AtomicU32 = AtomicU32::new(0);
static GENERATED: AtomicU64 = AtomicU64::new(0);

/// Intel's swap chain was asked for in this run and could not be made.
pub(crate) fn failed() -> bool {
    SWAPCHAIN_CREATE_FAILED.load(Relaxed)
}

pub(crate) fn reserves_latency() -> bool {
    presents() || (on() && installed() && !failed())
}

pub(crate) fn reserved_generated_each() -> u32 {
    if !presents() || failed() {
        return 0;
    }
    let cap = most();
    let offered = if cap > 0 { cap } else { 2 };
    asked().min(offered).saturating_sub(1)
}

/// Intel's two libraries are in the folder a start would load them from.
pub(crate) fn installed() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| resolve_xess_dir().is_ok())
}

/// The highest multiplier on this GPU while [`presents`], also where the one
/// asked for at startup is lower.
pub(crate) fn most() -> u32 {
    MOST.load(Relaxed)
}

/// For the overlay: XeSS FG's version and the multiplier while it generates.
pub(crate) fn status() -> Option<(String, u32)> {
    let each = SHOWN_EACH.load(Relaxed);
    (each > 1).then(|| (VERSION.get().cloned().unwrap_or_default(), each))
}

/// If XeSS FG was clamped below the requested multiplier (Intel caps non-Intel
/// GPUs at 2x), returns `(requested, active)`.
pub(crate) fn capped() -> Option<(u32, u32)> {
    let cap = CAPPED_TO.load(Relaxed);
    let req = asked();
    (cap > 0 && req > cap).then(|| (req, cap))
}

fn has_xefg_pair(dir: &std::path::Path) -> bool {
    dir.join("libxess_fg.dll").is_file() && dir.join("libxell.dll").is_file()
}

fn resolve_xess_dir() -> Result<std::path::PathBuf, String> {
    for var in ["LARP_XESS_FG_PATH", "LARP_XESS_PATH"] {
        if let Ok(p) = std::env::var(var) {
            let trimmed = p.trim();
            if !trimmed.is_empty() {
                let candidate = std::path::PathBuf::from(trimmed);
                if has_xefg_pair(&candidate) {
                    return Ok(candidate);
                }
            }
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
    {
        for candidate in [
            parent.join("xess"),
            parent.join("xess_fg"),
            parent.join("xefg"),
            parent.join("runtimes").join("xess"),
            parent.to_path_buf(),
        ] {
            if has_xefg_pair(&candidate) {
                return Ok(candidate);
            }
        }
    }
    Err("libxess_fg.dll/libxell.dll not found in LARP_XESS_PATH, xess\\, or beside exe".to_owned())
}

fn load() -> Result<Api, String> {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
    let dir = resolve_xess_dir()?;
    let dir = dir.to_string_lossy();
    let open = |name: &str| -> Result<_, String> {
        let path = format!(r"{}\{name}", dir.trim_end_matches(['\\', '/']));
        let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
        // SAFETY: a terminated path.
        let module = unsafe { LoadLibraryExW(wide.as_ptr(), null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
        if module.is_null() { Err(format!("no {path}")) } else { Ok(module) }
    };
    let xell = open("libxell.dll")?;
    let fg = open("libxess_fg.dll")?;
    if let Err(why) = crate::xefg_mfg::prepare(fg as usize) {
        tracing::warn!(why, "XeSS frame generation unlock refused; continuing as shipped");
    } else {
        crate::xepacing::install(fg);
    }
    let find = |m, name: &CStr| -> Result<usize, String> {
        // SAFETY: a loaded module and a terminated name.
        unsafe { GetProcAddress(m, name.as_ptr().cast()) }.map(|f| f as usize).ok_or_else(|| format!("no {}", name.to_string_lossy()))
    };
    macro_rules! f {
        ($m:expr, $n:literal) => {
            // SAFETY: the SDK's export of the field's signature.
            unsafe { std::mem::transmute::<usize, _>(find($m, $n)?) }
        };
    }
    let mut v = Version::default();
    let get_version: unsafe extern "C" fn(*mut Version) -> i32 = f!(fg, c"xefgSwapChainGetVersion");
    // SAFETY: room for the answer.
    if unsafe { get_version(&mut v) } == SUCCESS {
        let _ = VERSION.set(format!("{}.{}.{}", v.major, v.minor, v.patch));
    }
    Ok(Api {
        create: f!(fg, c"xefgSwapChainD3D12CreateContext"),
        destroy: f!(fg, c"xefgSwapChainDestroy"),
        set_logging: f!(fg, c"xefgSwapChainSetLoggingCallback"),
        set_latency: f!(fg, c"xefgSwapChainSetLatencyReduction"),
        init_from_desc: f!(fg, c"xefgSwapChainD3D12InitFromSwapChainDesc"),
        swap_chain_ptr: f!(fg, c"xefgSwapChainD3D12GetSwapChainPtr"),
        properties: f!(fg, c"xefgSwapChainGetProperties"),
        set_interpolated: f!(fg, c"xefgSwapChainSetNumInterpolatedFrames"),
        set_enabled: f!(fg, c"xefgSwapChainSetEnabled"),
        tag_resource: f!(fg, c"xefgSwapChainD3D12TagFrameResource"),
        tag_constants: f!(fg, c"xefgSwapChainTagFrameConstants"),
        set_present_id: f!(fg, c"xefgSwapChainSetPresentId"),
        last_status: f!(fg, c"xefgSwapChainGetLastPresentStatus"),
        xell_create: f!(xell, c"xellD3D12CreateContext"),
        xell_destroy: f!(xell, c"xellDestroyContext"),
        xell_sleep_mode: f!(xell, c"xellSetSleepMode"),
        xell_sleep: f!(xell, c"xellSleep"),
        xell_marker: f!(xell, c"xellAddMarkerData"),
    })
}

fn api() -> Option<&'static Api> {
    match API.get_or_init(load) {
        Ok(api) => Some(api),
        Err(why) => {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::warn!(why, "XeSS frame generation: not loaded; frames are presented as they are");
            }
            None
        }
    }
}

unsafe extern "C" fn log(message: *const c_char, level: u32, _: *mut c_void) {
    if message.is_null() {
        return;
    }
    // SAFETY: the SDK passes a terminated message for the call.
    let text = unsafe { CStr::from_ptr(message) }.to_string_lossy();
    if level >= 3 {
        tracing::warn!(%text, "XeSS frame generation");
    } else {
        tracing::info!(%text, "XeSS frame generation");
    }
}

fn on_compute_queue() -> bool {
    !std::env::var("LARP_XEFG_QUEUE").is_ok_and(|v| v.trim().eq_ignore_ascii_case("graphics"))
}

#[allow(dead_code)]
fn wait_for_fence(fence: &ID3D12Fence, value: u64, deadline: Instant) -> bool {
    loop {
        // SAFETY: live completion fence on the host device.
        match unsafe { fence.GetCompletedValue() } {
            u64::MAX => return false,
            done if done >= value => return true,
            _ if Instant::now() >= deadline => return false,
            _ => std::thread::sleep(Duration::from_micros(200)),
        }
    }
}

#[allow(dead_code)]
fn signal_and_wait(queue: &ID3D12CommandQueue, fence: &ID3D12Fence, value: &mut u64, timeout: Duration) -> bool {
    *value = value.saturating_add(1);
    // SAFETY: owned queue and completion fence on the same host D3D12 device.
    unsafe { queue.Signal(fence, *value) }.is_ok() && wait_for_fence(fence, *value, Instant::now() + timeout)
}

/// The running context: XeSS FG's and XeLL's, the queue/fences synchronizing it, the present id, and flags.
struct Running {
    fg: Handle,
    xell: Handle,
    queue: ID3D12CommandQueue,
    #[allow(dead_code)]
    fence: ID3D12Fence,
    #[allow(dead_code)]
    fence_value: u64,
    after_graphics: Option<(ID3D12CommandQueue, ID3D12Fence, u64)>,
    #[allow(dead_code)]
    compute_retyped: bool,
    id: u32,
    flags: u32,
    enabled: bool,
    tagged: bool,
    interpolated: u32,
    most_interpolated: u32,
    last_asked: u32,
    /// The frame id last given to `xellSleep`.
    slept: Option<u32>,
    meter: Meter,
}

/// What a log line every 5 s says of the presents through Intel's swap chain: the times between them, the pictures
/// shown, XeLL's waits, and the frames generation paused for (no inputs, or switched off and on again).
struct Meter {
    start: std::time::Instant,
    last: Option<std::time::Instant>,
    presents: u32,
    shown: u64,
    longest_ms: f32,
    over_50: u32,
    over_100: u32,
    untagged: u32,
    pauses: u32,
    sleep_ms: f64,
    sleep_longest_ms: f32,
}

impl Meter {
    fn new() -> Meter {
        Meter {
            start: std::time::Instant::now(),
            last: None,
            presents: 0,
            shown: 0,
            longest_ms: 0.0,
            over_50: 0,
            over_100: 0,
            untagged: 0,
            pauses: 0,
            sleep_ms: 0.0,
            sleep_longest_ms: 0.0,
        }
    }

    fn presented(&mut self, shown: u32) {
        let now = std::time::Instant::now();
        if let Some(last) = self.last {
            let ms = now.duration_since(last).as_secs_f32() * 1000.0;
            self.longest_ms = self.longest_ms.max(ms);
            self.over_50 += u32::from(ms > 50.0);
            self.over_100 += u32::from(ms > 100.0);
        }
        self.last = Some(now);
        self.presents += 1;
        self.shown += u64::from(shown.max(1));
        let secs = now.duration_since(self.start).as_secs_f64();
        if secs >= 5.0 {
            tracing::info!(
                "XeSS frame generation: {:.1} presents a second, {:.1} pictures shown; between presents longest {:.1} ms, {} over 50 ms, {} over 100 ms; {} without inputs, {} paused; XeLL waited {:.1} ms a present, longest {:.1}",
                f64::from(self.presents) / secs,
                self.shown as f64 / secs,
                self.longest_ms,
                self.over_50,
                self.over_100,
                self.untagged,
                self.pauses,
                self.sleep_ms / f64::from(self.presents.max(1)),
                self.sleep_longest_ms,
            );
            let last = self.last;
            *self = Meter::new();
            self.last = last;
        }
    }
}

// SAFETY: used under the presenter's lock, one thread at a time.
unsafe impl Send for Running {}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

fn held() -> std::sync::MutexGuard<'static, Option<Running>> {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Intel's proxy swap chain for `hwnd` in place of a plain one, when XeSS FG is asked for; `None` (asked for or
/// not) leaves the plain one to the caller. Depth inverted, motion vectors at render size without jitter: the
/// title's; a frame of another kind is presented without generation.
/// True when `Host::present` needs to recreate the swap chain: either because
/// XeSS FG detected a depth/motion-vector flag mismatch, or because the user
/// enabled XeSS Frame Generation for the first time in this session.
/// Toggling XeSS FG OFF keeps the Intel proxy swapchain alive in bypass mode
/// (`set_enabled(false)`) to avoid `libxell.dll` teardown crashes.
#[allow(dead_code)]
fn should_rebuild(
    streamline_active: bool,
    rebuild_flag: bool,
    active: bool,
    want: bool,
    create_failed: bool,
    has_api: bool,
    wants_fsr_handoff: bool,
) -> bool {
    if streamline_active {
        return false;
    }
    if rebuild_flag {
        return true;
    }
    (!active && want && !create_failed && has_api) || (active && wants_fsr_handoff)
}

#[allow(dead_code)]
pub(crate) fn needs_swapchain_rebuild() -> bool {
    let streamline_active = crate::streamline::active();
    let rebuild_flag = REBUILD_SWAPCHAIN.swap(false, Acquire);
    let want = on();
    let active = presents();
    should_rebuild(
        streamline_active,
        rebuild_flag,
        active,
        want,
        SWAPCHAIN_CREATE_FAILED.load(Relaxed),
        api().is_some(),
        crate::dlssfg::wants_fsr_after_xefg(),
    )
}

/// Non-destructive check for status UI without clearing `REBUILD_SWAPCHAIN`.
pub(crate) fn rebuild_pending() -> bool {
    should_rebuild(
        crate::streamline::active(),
        REBUILD_SWAPCHAIN.load(Acquire),
        presents(),
        on(),
        SWAPCHAIN_CREATE_FAILED.load(Relaxed),
        api().is_some(),
        crate::dlssfg::wants_fsr_after_xefg(),
    )
}

/// Guard holding torn-down Intel XeSS FG & XeLL handles until `Host::present`
/// drops the DXGI proxy swap chain (`*presenter = None`).
///
/// Intel requires the swap chain reference count to reach zero *before*
/// `xefgSwapChainDestroy`; calling destroy earlier trips a critical integration
/// error and dereferences freed state inside `libxell.dll`.
#[allow(dead_code)]
pub(crate) struct PendingShutdown(Option<Running>);

impl Drop for PendingShutdown {
    fn drop(&mut self) {
        if let Some(mut r) = self.0.take() {
            if let Some(api) = api() {
                signal_and_wait(&r.queue, &r.fence, &mut r.fence_value, Duration::from_secs(2));
                // SAFETY: presenter & proxy swap chain were already dropped and queue fence settled.
                let code = unsafe { (api.destroy)(r.fg) };
                if code == SUCCESS {
                    unsafe {
                        let _ = (api.xell_destroy)(r.xell);
                    }
                } else {
                    tracing::warn!(
                        code,
                        "XeSS frame generation: xefgSwapChainDestroy failed; keeping XeLL handle to avoid UAF"
                    );
                }
            }
            if r.compute_retyped {
                lists::stop();
            }
        }
    }
}

/// Disables and detaches the active XeSS FG state before `Host::present` drops
/// the old swap chain; dropping the returned guard waits for the queue fence,
/// destroys `fg` and `xell`, and stops compute-list retyping once refs are zero.
#[must_use]
#[allow(dead_code)]
pub(crate) fn begin_rebuild() -> PendingShutdown {
    PRESENTS.store(false, Release);
    SHOWN_EACH.store(0, Relaxed);
    CAPPED_TO.store(0, Relaxed);
    MOST.store(0, Relaxed);
    let old = held().take();
    if let (Some(r), Some(api)) = (old.as_ref(), api())
        && r.enabled
    {
        // SAFETY: live context disabled after GPU settle before swap-chain drop.
        unsafe {
            let _ = (api.set_enabled)(r.fg, 0);
        }
    }
    PendingShutdown(old)
}

#[allow(clippy::too_many_arguments)]
fn try_create_proxy(
    api: &Api,
    device: &ID3D12Device,
    factory: &IDXGIFactory2,
    queue: &ID3D12CommandQueue,
    hwnd: HWND,
    desc: &DXGI_SWAP_CHAIN_DESC1,
    flags: u32,
) -> Result<(Owned, Owned, *mut c_void), i32> {
    let mut xell = null_mut();
    // SAFETY: the host device and room for the handle.
    if unsafe { (api.xell_create)(device.as_raw(), &mut xell) } != SUCCESS || xell.is_null() {
        return Err(-1);
    }
    let latency = Owned(xell, api.xell_destroy);
    // SAFETY: a made XeLL context. Latency reduction on (`bLowLatencyMode`, bit 0) with VRR interval ceiling when active.
    unsafe { (api.xell_sleep_mode)(xell, &SleepParams { minimum_interval_us: crate::vrr::reflex_min_interval_us(), bits: 1 }) };
    let mut fg = null_mut();
    // SAFETY: the host device and room for the handle.
    let create_code = unsafe { (api.create)(device.as_raw(), &mut fg) };
    if create_code != SUCCESS || fg.is_null() {
        return Err(create_code);
    }
    let creation = Owned(fg, api.destroy);
    for max_interpolated_frames in [u32::MAX, 1] {
        let params = InitParams {
            application_swap_chain: null_mut(),
            init_flags: flags,
            max_interpolated_frames,
            creation_node_mask: 0,
            visible_node_mask: 0,
            temp_buffer_heap: null_mut(),
            buffer_heap_offset: 0,
            temp_texture_heap: null_mut(),
            texture_heap_offset: 0,
            pipeline_library: null_mut(),
            ui_mode: UI_MODE_BACKBUFFER_HUDLESS,
        };
        let mut chain = null_mut();
        // SAFETY: live handles; the description, factory and queue outlive the call.
        let code = unsafe {
            (api.set_logging)(fg, LOG_WARNING, log, null_mut());
            (api.set_latency)(fg, xell);
            let code = (api.init_from_desc)(fg, hwnd, desc, null(), queue.as_raw(), factory.as_raw(), &params);
            if code == SUCCESS {
                (api.swap_chain_ptr)(fg, &IDXGISwapChain4::IID, &mut chain)
            } else {
                code
            }
        };
        if code == SUCCESS && !chain.is_null() {
            return Ok((creation, latency, chain));
        }
    }
    Err(-1)
}

pub(crate) fn swap_chain(
    factory: &IDXGIFactory2,
    device: &ID3D12Device,
    queue: &ID3D12CommandQueue,
    hwnd: HWND,
    desc: &DXGI_SWAP_CHAIN_DESC1,
) -> Option<IDXGISwapChain3> {
    if !on() || crate::streamline::active() {
        return None;
    }
    let api = api()?;
    // SAFETY: live host D3D12 device.
    let completion_fence: ID3D12Fence = match unsafe { device.CreateFence(0, D3D12_FENCE_FLAG_NONE) } {
        Ok(f) => f,
        Err(error) => {
            tracing::warn!(%error, "XeSS frame generation: completion fence could not be made; presenting without it");
            return None;
        }
    };
    let flags = WANTED_INIT_FLAGS.load(Acquire);
    let mut chosen_queue = queue.clone();
    let mut after_graphics = None;
    let mut compute_retyped = false;
    let mut initialized = None;

    if on_compute_queue() {
        // SAFETY: live host D3D12 device.
        let compute_res = unsafe {
            device.CreateCommandQueue::<ID3D12CommandQueue>(&D3D12_COMMAND_QUEUE_DESC {
                Type: D3D12_COMMAND_LIST_TYPE_COMPUTE,
                Priority: D3D12_COMMAND_QUEUE_PRIORITY_HIGH.0,
                ..Default::default()
            })
        };
        match compute_res {
            Ok(compute) => {
                // SAFETY: live host D3D12 device.
                if let Ok(sync_fence) = unsafe { device.CreateFence::<ID3D12Fence>(0, D3D12_FENCE_FLAG_NONE) } {
                    let retyped = lists::start(device);
                    if retyped {
                        match try_create_proxy(api, device, factory, &compute, hwnd, desc, flags) {
                            Ok(res) => {
                                chosen_queue = compute;
                                after_graphics = Some((queue.clone(), sync_fence, 0));
                                compute_retyped = true;
                                initialized = Some(res);
                            }
                            Err(code) => {
                                lists::stop();
                                tracing::warn!(
                                    code,
                                    "XeSS frame generation: dedicated compute-queue init refused; falling back to graphics queue"
                                );
                            }
                        }
                    } else {
                        tracing::warn!("XeSS frame generation: compute-list retype hook inactive; falling back to graphics queue");
                    }
                }
            }
            Err(error) => {
                tracing::warn!(%error, "XeSS frame generation: no compute queue available; staying on graphics queue");
            }
        }
    }

    let (creation, latency, chain) = match initialized {
        Some(res) => res,
        None => match try_create_proxy(api, device, factory, &chosen_queue, hwnd, desc, flags) {
            Ok(res) => res,
            Err(code) => {
                SWAPCHAIN_CREATE_FAILED.store(true, Relaxed);
                tracing::warn!(code, "XeSS frame generation: its swap chain could not be made; presenting without it");
                return None;
            }
        },
    };
    let fg = creation.0;
    let mut props = Properties::default();
    // SAFETY: a made context and room for the answer.
    unsafe { (api.properties)(fg, &mut props) };
    let initial_asked = asked().max(2);
    let most_interpolated = props.max_supported_interpolations.max(1);
    let interpolated = (initial_asked - 1).min(most_interpolated);
    let most = props.max_supported_interpolations.saturating_add(1);
    let actual = interpolated.saturating_add(1);
    if initial_asked > most {
        CAPPED_TO.store(actual, Relaxed);
        tracing::warn!(
            asked = initial_asked,
            most,
            "XeSS frame generation: requested {}x, but Intel libxess_fg caps non-Intel GPUs at {}x (3x/4x require Intel Arc); running at {}x",
            initial_asked,
            most,
            actual,
        );
    } else {
        CAPPED_TO.store(0, Relaxed);
    }
    // SAFETY: as above.
    unsafe { (api.set_interpolated)(fg, interpolated) };
    // SAFETY: the SDK hands out an IDXGISwapChain4 with a reference for us.
    let sc4 = unsafe { IDXGISwapChain4::from_raw(chain) };
    let swap_chain: IDXGISwapChain3 = match sc4.cast() {
        Ok(sc) => sc,
        Err(e) => {
            drop(sc4);
            if compute_retyped {
                lists::stop();
            }
            SWAPCHAIN_CREATE_FAILED.store(true, Relaxed);
            tracing::warn!(error = %e, "XeSS frame generation: swap chain did not cast to IDXGISwapChain3; presenting without it");
            return None;
        }
    };
    tracing::info!(
        version = VERSION.get().map_or("?", String::as_str),
        asked = initial_asked,
        flags = format_args!("{flags:#x}"),
        most = props.max_supported_interpolations.saturating_add(1),
        multiplier = interpolated.saturating_add(1),
        compute_queue = compute_retyped,
        mfg_unlocked = crate::xefg_mfg::unlocked(),
        "XeSS frame generation: its swap chain presents"
    );
    *held() = Some(Running {
        fg: creation.transfer(),
        xell: latency.transfer(),
        queue: chosen_queue,
        fence: completion_fence,
        fence_value: 0,
        after_graphics,
        compute_retyped,
        id: 0,
        flags,
        enabled: false,
        tagged: false,
        interpolated,
        most_interpolated,
        last_asked: initial_asked,
        slept: None,
        meter: Meter::new(),
    });
    SHOWN_EACH.store(0, Relaxed);
    MOST.store(most, Relaxed);
    PRESENTS.store(true, Release);
    Some(swap_chain)
}

fn flat(m: [[f32; 4]; 4]) -> [f32; 16] {
    let mut out = [0.0; 16];
    for (i, row) in m.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(row);
    }
    out
}

const IDENTITY: [f32; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// Tags the frame about to be presented, on `list` (the one that copies it into the back buffer): its depth and
/// motion vectors, `hudless` (the picture before the interface planes, in `hudless_state`, `size`) and constants.
/// Without inputs (no dispatch of the layer's upscaler this frame) generation pauses.
///
/// Returns the depth and motion vector copies tagged: the caller holds them on the list until it has run. Intel's
/// swap chain records its reads of them into `list` (valid only now), and the copies' other holders (the layer's
/// slot, the title's list that wrote them) may let go of them before this list runs: a new pair is made when the
/// title's textures change size, and the title's list is reset once it has landed, while this one may still wait
/// on the card. Without this hold the card could read freed memory.
#[must_use]
pub(crate) fn tag(
    list: &ID3D12GraphicsCommandList,
    hudless: &ID3D12Resource,
    hudless_state: D3D12_RESOURCE_STATES,
    size: [u32; 2],
) -> Option<[ID3D12Resource; 2]> {
    let mut running = held();
    let r = running.as_mut()?;
    let api = api()?;
    r.tagged = false;
    let req_mult = asked();
    if req_mult == 0 {
        set_enabled(api, r, false);
        return None;
    }
    let id = r.id;
    sleep(api, r);
    // SAFETY: a live XeLL context; markers of the frame's id.
    unsafe {
        for marker in [XELL_SIMULATION_START, XELL_SIMULATION_END, XELL_RENDERSUBMIT_START] {
            (api.xell_marker)(r.xell, id, marker);
        }
    }
    let mut mult_changed = false;
    if req_mult != r.last_asked {
        r.last_asked = req_mult;
        let next_interp = (req_mult - 1).min(r.most_interpolated);
        let actual = next_interp.saturating_add(1);
        if req_mult > r.most_interpolated.saturating_add(1) {
            CAPPED_TO.store(actual, Relaxed);
        } else {
            CAPPED_TO.store(0, Relaxed);
        }
        if next_interp != r.interpolated {
            // SAFETY: live XeSS FG swap chain context.
            let code = unsafe { (api.set_interpolated)(r.fg, next_interp) };
            if code == SUCCESS {
                r.interpolated = next_interp;
                mult_changed = true;
                tracing::info!(requested = req_mult, active = actual, "XeSS frame generation: multiplier updated live");
            } else {
                tracing::warn!(
                    requested = req_mult,
                    code,
                    "XeSS frame generation: xefgSwapChainSetNumInterpolatedFrames rejected multiplier; falling back to 2x"
                );
                if next_interp > 1 && unsafe { (api.set_interpolated)(r.fg, 1) } == SUCCESS {
                    r.interpolated = 1;
                    r.most_interpolated = 1;
                    CAPPED_TO.store(2, Relaxed);
                    mult_changed = true;
                }
            }
        }
    }
    let Some(input) = crate::dlssfg::take_for_xefg() else {
        r.meter.untagged += 1;
        set_enabled(api, r, false);
        return None;
    };
    let want = (if input.depth_inverted { INIT_INVERTED_DEPTH } else { 0 })
        | (if input.vectors_jittered { INIT_JITTERED_MV } else { 0 })
        | (if input.vectors_at_output { INIT_HIGH_RES_MV } else { 0 });
    if want != r.flags {
        tracing::info!(
            made = format_args!("{:#x}", r.flags),
            frame = format_args!("{want:#x}"),
            "XeSS frame generation: rebuilding swap chain to match game motion vectors/depth flags"
        );
        WANTED_INIT_FLAGS.store(want, Release);
        REBUILD_SWAPCHAIN.store(true, Release);
        set_enabled(api, r, false);
        return None;
    }
    let tag = |kind: u32, res: &ID3D12Resource, size: [u32; 2], state: D3D12_RESOURCE_STATES| ResourceData {
        kind,
        validity: RV_ONLY_NOW,
        base: [0, 0],
        size,
        resource: res.as_raw(),
        incoming_state: state.0,
    };
    let rest = crate::dlssfg::XEFG_INPUT_STATE;
    let (view, projection) = input.camera.map_or((IDENTITY, IDENTITY), |(v, p)| (flat(v), flat(p)));
    static LAST_EPOCH: AtomicU64 = AtomicU64::new(u64::MAX);
    let upscaler_epoch = crate::dlss::upscaler_epoch();
    let epoch_changed = LAST_EPOCH.swap(upscaler_epoch, Relaxed) != upscaler_epoch;
    let raw_frame_ms = crate::xepacing::render_time_ms() as f32;
    let frame_render_time = if raw_frame_ms.is_finite() { raw_frame_ms.clamp(1.0, 150.0) } else { 16.667 };
    let bad_inputs = !input.jitter.iter().all(|c| c.is_finite())
        || !input.vectors_scale.iter().all(|c| c.is_finite() && *c != 0.0)
        || !raw_frame_ms.is_finite();
    let safe_jitter = input.jitter.map(|c| if c.is_finite() { c } else { 0.0 });
    let safe_scale = input.vectors_scale.map(|c| if !c.is_finite() || c == 0.0 { 1.0 } else { c });
    let hitch_reset = frame_render_time > crate::dlssfg::hitch_reset_ms();
    let constants = FrameConstants {
        view,
        projection,
        jitter: safe_jitter,
        motion_scale: safe_scale,
        reset_history: u32::from(input.reset || !r.enabled || mult_changed || epoch_changed || bad_inputs || hitch_reset),
        frame_render_time,
    };
    crate::xepacing::note_fed_frame_time(f64::from(constants.frame_render_time));
    // Run the shared GPU NaN/Inf/spike/letterbox motion-vector sanitizer before
    // tagging XeSS-FG so all three FG backends share anti-ghosting parity.
    if hudless_state != D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE {
        // SAFETY: live D3D12 resource and open graphics command list.
        let src_desc = unsafe { hudless.GetDesc() };
        let to_srv = crate::host::transition(hudless, hudless_state, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
        let back = crate::host::transition(hudless, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, hudless_state);
        unsafe { list.ResourceBarrier(&[to_srv]) };
        crate::dlssfg::sanitize_letterbox_vectors_for_fg(
            list,
            hudless,
            size,
            src_desc.Format,
            &input.vectors,
            rest,
            input.vectors_size,
        );
        unsafe { list.ResourceBarrier(&[back]) };
    } else {
        // SAFETY: live D3D12 resource.
        let src_desc = unsafe { hudless.GetDesc() };
        crate::dlssfg::sanitize_letterbox_vectors_for_fg(
            list,
            hudless,
            size,
            src_desc.Format,
            &input.vectors,
            rest,
            input.vectors_size,
        );
    }
    let raw = list.as_raw();
    // SAFETY: a live context and an open list; the resources live until the list has run (the frame's copies are
    // kept by the next frame's dispatch only after this present).
    let code = unsafe {
        let mut code = (api.tag_resource)(r.fg, raw, id, &tag(RES_DEPTH, &input.depth, input.render, rest));
        if code == SUCCESS {
            code = (api.tag_resource)(r.fg, raw, id, &tag(RES_MOTION_VECTOR, &input.vectors, input.vectors_size, rest));
        }
        if code == SUCCESS {
            code = (api.tag_resource)(r.fg, raw, id, &tag(RES_HUDLESS_COLOR, hudless, size, hudless_state));
        }
        if code == SUCCESS {
            code = (api.tag_constants)(r.fg, id, &constants);
        }
        code
    };
    if code != SUCCESS {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(code, "XeSS frame generation: a frame could not be tagged; presented as it is (said once)");
        }
        set_enabled(api, r, false);
        // Some may have been tagged (recorded into the list) before the failure.
        return Some([input.depth, input.vectors]);
    }
    r.tagged = true;
    set_enabled(api, r, true);
    Some([input.depth, input.vectors])
}

/// XeLL's wait before the frame of `r.id`, once per id: the first XeLL call with a new id while latency reduction is on.
fn sleep(api: &Api, r: &mut Running) {
    if r.slept != Some(r.id) {
        let started = std::time::Instant::now();
        // SAFETY: a live XeLL context.
        unsafe { (api.xell_sleep)(r.xell, r.id) };
        let ms = started.elapsed().as_secs_f32() * 1000.0;
        r.meter.sleep_ms += f64::from(ms);
        r.meter.sleep_longest_ms = r.meter.sleep_longest_ms.max(ms);
        r.slept = Some(r.id);
    }
}

fn set_enabled(api: &Api, r: &mut Running, on: bool) {
    if r.enabled != on {
        // SAFETY: a live context.
        unsafe { (api.set_enabled)(r.fg, u32::from(on)) };
        r.enabled = on;
        if !on {
            r.meter.pauses += 1;
            SHOWN_EACH.store(0, Relaxed);
            crate::dlssfg::OBSERVED.clear();
        }
    }
}

/// Right before the present call: orders the dedicated compute queue behind
/// graphics work and hands the frame's id to the swap chain.
pub(crate) fn before_present() {
    let mut running = held();
    // Always supply present ID + XeLL markers while Intel's proxy swap chain
    // presents, even when frame generation is paused in bypass mode, but skip
    // cross-queue compute Wait/Signal when generation is bypassed.
    let Some(r) = running.as_mut() else { return };
    if r.enabled
        && let Some((graphics, fence, value)) = r.after_graphics.as_mut()
    {
        *value = value.saturating_add(1);
        let fence: &ID3D12Fence = fence;
        // SAFETY: queues and fence belong to the same host D3D12 device.
        if let Err(error) = unsafe { graphics.Signal(fence, *value).and_then(|()| r.queue.Wait(fence, *value)) } {
            tracing::warn!(%error, "XeFG: failed to order compute queue after graphics queue");
        }
    }
    let Some(api) = api() else { return };
    // SAFETY: live contexts.
    unsafe {
        (api.xell_marker)(r.xell, r.id, XELL_RENDERSUBMIT_END);
        (api.set_present_id)(r.fg, r.id);
        (api.xell_marker)(r.xell, r.id, XELL_PRESENT_START);
    }
}

fn record_present(shown: &AtomicU32, generated: &AtomicU64, enabled: bool, code: i32, status: &PresentStatus) -> bool {
    let each = if enabled && code == SUCCESS && status.frame_gen_result >= 0 && status.frames_presented > 1 {
        status.frames_presented
    } else {
        0
    };
    shown.store(each, Relaxed);
    each > 1 && generated.fetch_add(u64::from(each - 1), Relaxed) == 0
}

/// Right after the present call: what the present showed.
pub(crate) fn after_present() {
    let mut running = held();
    let Some(r) = running.as_mut() else { return };
    let Some(api) = api() else { return };
    let mut status = PresentStatus::default();
    // SAFETY: live contexts and room for the answer.
    let status_code = unsafe {
        (api.xell_marker)(r.xell, r.id, XELL_PRESENT_END);
        (api.last_status)(r.fg, &mut status)
    };
    r.id = r.id.wrapping_add(1);
    let first_generated = record_present(&SHOWN_EACH, &GENERATED, r.enabled, status_code, &status);
    if status_code != SUCCESS {
        crate::dlssfg::OBSERVED.clear();
        sleep(api, r);
        return;
    }
    r.meter.presented(status.frames_presented);
    // The next frame starts here on the presenting thread: XeLL's wait for it.
    sleep(api, r);
    if r.enabled && status.frame_gen_result < 0 {
        // Said for the first few: generation is enabled again at the next tagged frame, so a lasting failure would
        // otherwise say it every other frame.
        static SAID: AtomicU32 = AtomicU32::new(0);
        if SAID.fetch_add(1, Relaxed) < 20 {
            tracing::warn!(result = status.frame_gen_result, "XeSS frame generation: generating failed; paused for this frame");
        }
        set_enabled(api, r, false);
        return;
    }
    crate::dlssfg::OBSERVED.shown(crate::dlssfg::Backend::Xess, if r.enabled { status.frames_presented } else { 0 });
    if first_generated {
        tracing::info!(shown = status.frames_presented, "XeSS frame generation: generating");
    }
}

#[cfg(test)]
mod tests {
    use super::should_rebuild;

    #[test]
    fn streamline_blocks_xefg_swapchain_rebuild_and_allows_xess_to_fsr_handoff() {
        assert!(!should_rebuild(true, true, false, true, false, true, false));
        assert!(!should_rebuild(true, false, false, true, false, true, false));
        assert!(should_rebuild(false, false, false, true, false, true, false));
        assert!(!should_rebuild(false, false, true, false, false, true, false));
        assert!(should_rebuild(false, false, true, false, false, true, true));
    }
}