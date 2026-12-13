// SPDX-License-Identifier: GPL-3.0-or-later
// HYPERPORT (Powered by Zetra) — Unified Windows x64 compatibility runtime.
// Built from VODKA (primary baseline), MiniXS, and LarpCity sources.

mod advisor;
mod agility;
mod census;
mod copyback;
mod hardware;
mod heap_events;
mod hooks;
mod inspect;
mod mips;
mod mods;
mod pieces;
mod run;
mod safe_mode;
mod shader;
mod subrender;
mod translate;
mod validate_game;
mod vodka_import;
mod weather;
mod ziplogs;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};

#[cfg(not(feature = "diagnostics"))]
#[global_allocator]
static HEAP: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[cfg(feature = "diagnostics")]
#[global_allocator]
static HEAP: larp_gpu::Counting<mimalloc::MiMalloc> = larp_gpu::Counting(mimalloc::MiMalloc);

#[cfg(windows)]
const MI_OPTION_PURGE_DELAY: i32 = 15;
#[cfg(windows)]
const MI_OPTION_PAGE_COMMIT_ON_DEMAND: i32 = 40;

#[cfg(windows)]
unsafe extern "C" {
    fn mi_option_set_default(option: i32, value: std::ffi::c_long);
}

#[cfg(windows)]
fn tune_allocator() {
    let purge_delay = match std::env::var("HYPERPORT_VIRTUAL_MEMORY")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "balanced" | "low" => 120,
        "high" | "allot" => 320,
        _ => 200,
    };
    // SAFETY: writes mimalloc's option table for valid v3 option ids only.
    unsafe {
        mi_option_set_default(MI_OPTION_PURGE_DELAY, purge_delay);
        mi_option_set_default(MI_OPTION_PAGE_COMMIT_ON_DEMAND, 1);
    }
}

#[cfg(windows)]
fn activate_graphics_api() {
    let api_pref = std::env::var("HYPERPORT_GRAPHICS_API")
        .or_else(|_| std::env::var("LARP_GRAPHICS_API"))
        .unwrap_or_else(|_| "dx12".into());
    if !api_pref.eq_ignore_ascii_case("vulkan") {
        // SAFETY: setting our own process env before any GPU worker starts.
        unsafe { std::env::set_var("HYPERPORT_GRAPHICS_BACKEND", "dx12") };
        return;
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::var_os("HYPERPORT_VKD3D_PATH")
        .or_else(|| std::env::var_os("LARP_VKD3D_PATH"))
        .filter(|v| !v.is_empty())
    {
        candidates.push(PathBuf::from(dir));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("vkd3d-proton"));
    }

    let Some(vkd3d_dir) = candidates.into_iter().find(|d| d.join("d3d12.dll").is_file()) else {
        // SAFETY: setting our own process env before any GPU worker starts.
        unsafe { std::env::set_var("HYPERPORT_GRAPHICS_BACKEND", "dx12-fallback") };
        return;
    };

    if std::env::var_os("VKD3D_SHADER_CACHE_PATH").is_none()
        && let Ok(cfg) = larp_core::Config::load()
        && let Ok(vk_cache) = cfg.cache_subdir("vkd3d")
    {
        // SAFETY: setting our own process env before vkd3d-proton initializes.
        unsafe { std::env::set_var("VKD3D_SHADER_CACHE_PATH", &vk_cache) };
    }

    // Enable Vulkan ray-tracing extension support on RTX GPUs unless overridden.
    let existing_cfg = std::env::var("VKD3D_CONFIG").unwrap_or_default();
    if !existing_cfg
        .split([',', ';'])
        .any(|o| matches!(o.trim(), "dxr" | "dxr11" | "nodxr"))
    {
        let next_cfg = if existing_cfg.trim().is_empty() {
            "dxr11".to_owned()
        } else {
            format!("{existing_cfg},dxr11")
        };
        // SAFETY: read once by vkd3d-proton when D3D12CreateDevice runs.
        unsafe { std::env::set_var("VKD3D_CONFIG", next_cfg) };
    }

    use std::os::windows::ffi::OsStrExt;
    const LOAD_LIBRARY_SEARCH_DEFAULT_DIRS: u32 = 0x0000_1000;
    const LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR: u32 = 0x0000_0100;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(
            lp_lib_file_name: *const u16,
            h_file: *mut std::ffi::c_void,
            dw_flags: u32,
        ) -> *mut std::ffi::c_void;
        fn SetDllDirectoryW(lp_path_name: *const u16) -> i32;
    }
    #[cfg(target_env = "msvc")]
    unsafe extern "C" {
        fn __HrLoadAllImportsForDll(sz_dll: *const std::ffi::c_char) -> i32;
    }

    let wide = |p: &std::path::Path| -> Vec<u16> {
        p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
    };
    let dir_w = wide(&vkd3d_dir);
    let core_path = vkd3d_dir.join("d3d12core.dll");
    let d3d12_path = vkd3d_dir.join("d3d12.dll");
    let d3d12_w = wide(&d3d12_path);

    // SAFETY: preloads vkd3d-proton's d3d12core/d3d12 while d3d12.dll is delay-loaded,
    // binds all d3d12 imports immediately to vkd3d-proton, then restores default search order.
    unsafe {
        SetDllDirectoryW(dir_w.as_ptr());
        if core_path.is_file() {
            let core_w = wide(&core_path);
            let _ = LoadLibraryExW(
                core_w.as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
            );
        }
        let hmod = LoadLibraryExW(
            d3d12_w.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
        );
        #[cfg(target_env = "msvc")]
        if !hmod.is_null() {
            let _ = __HrLoadAllImportsForDll(c"d3d12.dll".as_ptr());
        }
        SetDllDirectoryW(std::ptr::null());
        if !hmod.is_null() {
            std::env::set_var("HYPERPORT_GRAPHICS_BACKEND", "vkd3d-proton");
            std::env::set_var("HYPERPORT_LOADED_D3D12", d3d12_path.as_os_str());
        } else {
            std::env::set_var("HYPERPORT_GRAPHICS_BACKEND", "dx12-load-error");
        }
    }
}

#[cfg(not(windows))]
fn activate_graphics_api() {}

#[used]
static BUILD_ID: &str = concat!("HYPERPORT-BUILD-ID:", env!("HYPERPORT_BUILD_ID"), ";");

#[derive(Parser)]
#[command(
    name = "Hyperport",
    version,
    about = "HYPERPORT (Powered by Zetra) — Windows x64 Xbox Series compatibility runtime"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Summarise one PE image: headers, sections, imports, TLS, build id.
    Inspect {
        file: PathBuf,
        #[arg(long)]
        imports: bool,
        #[arg(long)]
        exports: bool,
    },
    /// Aggregate the imports of every PE image under the given paths and show runtime coverage.
    Census {
        paths: Vec<PathBuf>,
        #[arg(long)]
        strict: bool,
        #[arg(long)]
        missing: bool,
    },
    /// List the `dll!export` pairs an import library describes.
    LibExports {
        lib: PathBuf,
        #[arg(long)]
        list: bool,
    },
    /// Find shader containers in files or directories and report their layout.
    ShaderInfo {
        paths: Vec<PathBuf>,
        #[arg(long)]
        verbose: bool,
        #[arg(long)]
        disasm: bool,
    },
    /// Run every shader found through the translator and report translation results.
    Translate {
        paths: Vec<PathBuf>,
        #[arg(long)]
        validate: bool,
        #[arg(long)]
        pipelines: bool,
        #[arg(long)]
        list: bool,
        #[arg(long)]
        jobs: Option<usize>,
    },
    /// Pre-warm the gameplay disk shader cache (`%APPDATA%\Zetra\Launcher\cache\shaders`).
    PrepareShaders {
        paths: Vec<PathBuf>,
        #[arg(long)]
        pipelines: bool,
        #[arg(long, value_enum, default_value_t = PrepareMode::Balanced)]
        mode: PrepareMode,
        #[arg(long)]
        jobs: Option<usize>,
    },
    /// Prepare, map and bind a title executable; with --execute, run it.
    Run {
        exe: PathBuf,
        #[arg(long, value_enum, default_value_t = Unimplemented::Trap)]
        unimplemented: Unimplemented,
        #[arg(long)]
        strict: bool,
        #[arg(long)]
        execute: bool,
        #[arg(long, value_enum, default_value_t = Console::SeriesX)]
        console: Console,
        #[arg(long, value_name = "MB")]
        stream_budget: Option<u64>,
        #[arg(long, value_name = "MB")]
        card_budget: Option<u64>,
        /// Safe Mode: disables mods, frame gen, MFG unlocker, and isolates pipelines.
        #[arg(long)]
        safe: bool,
        /// Strict Safe Mode: also disables upscalers and replacement shaders.
        #[arg(long)]
        safe_strict: bool,
        #[arg(last = true)]
        title_args: Vec<String>,
    },
    /// Show configured Hyperport paths (`%APPDATA%\Zetra\Launcher\`) and policy checks.
    Config,
    /// Initialize the `%APPDATA%\Zetra\Launcher\` directory structure.
    InitLayout,
    /// Print Intel CPU, RAM, NVIDIA GeForce DXGI, and D3D12 capability diagnostics.
    HardwareReport {
        #[arg(long)]
        json: bool,
    },
    /// Print quick Intel CPU ISA summary.
    Cpu,
    /// Print selected NVIDIA GeForce GPU summary.
    Gpu,
    /// Validate a user-selected GTA VI game directory strictly read-only.
    ValidateGame {
        path: PathBuf,
    },
    /// Bundle sanitized logs and hardware report into a ZIP under reports/.
    ZipLogs {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Safely import VODKA cache, pipelines, saves, and shaders into `%APPDATA%\Zetra\Launcher\`.
    ImportVodka {
        source: PathBuf,
        #[arg(long)]
        overwrite: bool,
    },
    /// Configure NVIDIA driver shader heap profile (`nvprofile`).
    Nvprofile,
    /// Print client runtime version and build metadata.
    Version {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, ValueEnum)]
pub enum PrepareMode {
    /// Translate all shaders and compile all compute, graphics, and mesh pipelines up front.
    Full,
    /// Translate all shaders and compile compute shaders plus previously used graphics shaders.
    Balanced,
    /// Translate shaders only; reuse compatible driver pipelines.
    Fast,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Unimplemented {
    Trap,
    Zero,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Console {
    SeriesX,
    SeriesS,
}

fn main() -> Result<()> {
    #[cfg(windows)]
    tune_allocator();
    larp_core::logging::init();
    tracing::info!(build = std::hint::black_box(BUILD_ID), "hyperport build");
    larp_tracy::thread_name("hyperport-main");
    larp_tracy::wait_for_profiler();
    let cli = Cli::parse();
    match cli.command {
        Command::Inspect {
            file,
            imports,
            exports,
        } => inspect::run(&file, imports, exports),
        Command::Census {
            paths,
            strict,
            missing,
        } => census::run(paths, strict, missing),
        Command::LibExports { lib, list } => inspect::lib_exports(&lib, list),
        Command::ShaderInfo {
            paths,
            verbose,
            disasm,
        } => shader::run(paths, verbose || disasm, disasm),
        Command::Translate {
            paths,
            validate,
            pipelines,
            list,
            jobs,
        } => {
            if let Some(n) = std::env::var("LARP_VIEW_LIMIT").ok().and_then(|v| v.parse().ok()) {
                larp_hle::translate_as_host(n);
            }
            translate::run(paths, validate, pipelines, list, jobs)
        }
        Command::PrepareShaders {
            paths,
            pipelines,
            mode,
            jobs,
        } => {
            activate_graphics_api();
            translate::prepare_shaders(paths, pipelines, mode, jobs)
        }
        Command::Run {
            exe,
            unimplemented,
            strict,
            execute,
            console,
            stream_budget,
            card_budget,
            safe,
            safe_strict,
            title_args,
        } => {
            if execute {
                activate_graphics_api();
            }
            let (env_safe, env_strict) = safe_mode::from_env();
            let is_safe = safe || safe_strict || env_safe || env_strict;
            if execute && !is_safe {
                mods::start_ultrawide(exe.parent());
                mods::load_mods();
            }
            run::run(
                &exe,
                unimplemented,
                strict,
                execute,
                console,
                stream_budget,
                card_budget,
                safe,
                safe_strict,
                &title_args,
            )
        }
        Command::Config => show_config(),
        Command::InitLayout => {
            let cfg = larp_core::Config::load()?;
            cfg.ensure_zetra_layout()?;
            println!("Initialized Zetra Launcher directory layout at:");
            println!("  config : {}", cfg.config_dir.display());
            println!("  data   : {}", cfg.data_dir.display());
            println!("  cache  : {}", cfg.cache_dir.display());
            println!("  logs   : {}", cfg.logs_dir.display());
            println!("  mods   : {}", cfg.mods_dir.display());
            println!("  dlls   : {}", cfg.dlls_dir.display());
            Ok(())
        }
        Command::HardwareReport { json } => {
            let report = hardware::collect_system_report();
            if json {
                println!("{}", hardware::format_json_report(&report));
            } else {
                print!("{}", hardware::format_text_report(&report));
            }
            Ok(())
        }
        Command::Cpu => {
            let cpu = hardware::detect_cpu();
            println!(
                "CPU vendor: {}\nCPU model: {}\nLogical processors: {}\nAVX2: {} (SSE4.2={}, AVX={}, FMA={}, BMI2={}, HybridPE={})",
                cpu.vendor, cpu.brand, cpu.logical_cores, cpu.avx2, cpu.sse42, cpu.avx, cpu.fma, cpu.bmi2, cpu.hybrid_pe
            );
            Ok(())
        }
        Command::Gpu => match larp_gpu::adapter::select_geforce() {
            Some(adapter) => {
                println!(
                    "{}\nPCI vendor: {:#06x}\nPCI device: {:#06x}\nDedicated VRAM: {} bytes ({} MiB)\nLUID: {:#010x}:{:#010x}",
                    adapter.name,
                    adapter.vendor,
                    adapter.device_id,
                    adapter.dedicated,
                    adapter.dedicated >> 20,
                    adapter.luid_high as u32,
                    adapter.luid_low
                );
                Ok(())
            }
            None => {
                anyhow::bail!("No discrete NVIDIA GeForce adapter detected.");
            }
        },
        Command::ValidateGame { path } => {
            let v = validate_game::validate_read_only(&path)?;
            validate_game::print_validation(&v);
            Ok(())
        }
        Command::ZipLogs { out } => {
            ziplogs::run(out.as_deref())?;
            Ok(())
        }
        Command::ImportVodka { source, overwrite } => {
            let summary = vodka_import::import_vodka_data(&source, overwrite)?;
            println!(
                "VODKA import complete: {} files copied ({} bytes), {} existing skipped.",
                summary.copied_files, summary.total_bytes, summary.skipped_existing
            );
            Ok(())
        }
        Command::Nvprofile => std::process::exit(larp_hle::nvprofile::command()),
        Command::Version { json } => {
            let ver = env!("CARGO_PKG_VERSION");
            let build = env!("HYPERPORT_BUILD_ID");
            if json {
                println!("{{\"version\":\"{ver}\",\"build\":\"{build}\"}}");
            } else {
                println!("Hyperport client runtime v{ver} ({build})");
            }
            Ok(())
        }
    }
}

fn show_config() -> Result<()> {
    let cfg = larp_core::Config::load()?;
    let game = match &cfg.game_dir {
        Some(p) if p.exists() => format!("{}", p.display()),
        Some(p) => format!("{}  (does not exist)", p.display()),
        None => "(not set)".to_owned(),
    };
    println!("game_dir    : {game}");
    println!("config_dir  : {}", cfg.config_dir.display());
    println!("cache_dir   : {}", cfg.cache_dir.display());
    println!("data_dir    : {}", cfg.data_dir.display());
    println!("logs_dir    : {}", cfg.logs_dir.display());
    println!("mods_dir    : {}", cfg.mods_dir.display());
    println!("dlls_dir    : {}", cfg.dlls_dir.display());
    println!("reports_dir : {}", cfg.reports_dir.display());
    for p in cfg.game_dir.iter().chain([&cfg.cache_dir, &cfg.data_dir]) {
        if let Err(e) = larp_core::ensure_outside_repo(p) {
            println!("POLICY VIOLATION: {e}");
        }
    }
    Ok(())
}

pub(crate) fn default_paths(paths: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
    if !paths.is_empty() {
        return Ok(paths);
    }
    let cfg = larp_core::Config::load()?;
    let game = cfg.game_dir;
    anyhow::ensure!(game.is_some(), "no paths given and HYPERPORT_GAME_DIR / LARP_GAME_DIR is not set");
    Ok(game.into_iter().collect())
}
