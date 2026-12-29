// SPDX-License-Identifier: GPL-3.0-or-later
// HYPERPORT (Powered by Zetra) — Unified Windows x64 compatibility runtime.

mod advisor;
mod agility;
mod census;
mod copyback;
mod first_person_fov;
mod hair;
mod hardware;
mod heap_events;
mod batch_contexts;
mod hooks;
mod inspect;
mod mips;
mod mods;
mod nvprofile;
mod phase_room;
mod pieces;
mod rain;
mod record_room;
mod run;
mod safe_mode;
mod shader;
mod subrender;
mod title_opt;
mod translate;
mod tree_keys;
mod tree_quality;
mod validate_game;
mod vehfree;
mod vehlock;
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
    fn mi_is_in_heap_region(p: *const std::ffi::c_void) -> bool;
}

#[cfg(windows)]
fn in_our_heap(p: *const std::ffi::c_void) -> bool {
    // SAFETY: mimalloc v3 O(1) page-map query on any virtual address.
    unsafe { mi_is_in_heap_region(p) }
}

#[cfg(windows)]
fn physical_ram_gib() -> u64 {
    #[repr(C)]
    struct MemoryStatusEx {
        dw_length: u32,
        dw_memory_load: u32,
        ull_total_phys: u64,
        ull_avail_phys: u64,
        ull_total_page_file: u64,
        ull_avail_page_file: u64,
        ull_total_virtual: u64,
        ull_avail_virtual: u64,
        ull_avail_extended_virtual: u64,
    }
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
    }
    let mut st = MemoryStatusEx {
        dw_length: std::mem::size_of::<MemoryStatusEx>() as u32,
        dw_memory_load: 0,
        ull_total_phys: 0,
        ull_avail_phys: 0,
        ull_total_page_file: 0,
        ull_avail_page_file: 0,
        ull_total_virtual: 0,
        ull_avail_virtual: 0,
        ull_avail_extended_virtual: 0,
    };
    // SAFETY: properly sized MEMORYSTATUSEX struct.
    if unsafe { GlobalMemoryStatusEx(&mut st) } != 0 {
        st.ull_total_phys >> 30
    } else {
        16
    }
}

#[cfg(windows)]
fn tune_allocator() {
    let ram_gib = physical_ram_gib();
    let purge_delay = match std::env::var("HYPERPORT_VIRTUAL_MEMORY")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "balanced" | "low" => 20,
        "high" | "allot" => if ram_gib <= 16 { 90 } else { 260 },
        _ => if ram_gib <= 16 { 10 } else { 150 },
    };
    // SAFETY: writes mimalloc's option table for valid v3 option ids only.
    unsafe {
        mi_option_set_default(MI_OPTION_PURGE_DELAY, purge_delay);
        mi_option_set_default(MI_OPTION_PAGE_COMMIT_ON_DEMAND, 1);
    }
}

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
        #[arg(long, conflicts_with = "prepare_mode")]
        pipelines: bool,
        #[arg(long, visible_alias = "mode", value_enum)]
        prepare_mode: Option<translate::PrepareMode>,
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
    /// Validate a user-selected console game directory strictly read-only.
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

unsafe extern "C" {
    fn mi_collect(force: bool);
}

fn post_warmup_mimalloc_collect() {
    // SAFETY: `mi_collect(true)` reclaims freed mimalloc segments after warmup off-thread.
    unsafe { mi_collect(true) };
    tracing::info!("mimalloc: post-warmup mi_collect(true)");
}

fn main() -> Result<()> {
    #[cfg(windows)]
    {
        tune_allocator();
        larp_hle::hostheap::set_check(in_our_heap);
        larp_core::ram_hooks::register_post_warmup(post_warmup_mimalloc_collect);
        let _ = larp_core::large_pages::init();
    }
    larp_core::logging::init();
    struct LogFlushGuard;
    impl Drop for LogFlushGuard {
        fn drop(&mut self) {
            larp_core::logging::flush();
        }
    }
    let _log_flush = LogFlushGuard;
    tracing::info!(build = std::hint::black_box(BUILD_ID), "hyperport build");
    larp_tracy::thread_name("hyperport-main");
    larp_tracy::wait_for_profiler();
    let cli = Cli::try_parse().unwrap_or_else(|error| {
        larp_core::logging::flush();
        error.exit()
    });
    let result = match cli.command {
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
            prepare_mode,
            jobs,
        } => {
            let mode = prepare_mode.unwrap_or(if pipelines {
                translate::PrepareMode::Full
            } else {
                translate::PrepareMode::Balanced
            });
            translate::prepare_shaders(paths, mode, jobs)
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
        Command::Gpu => match larp_gpu::adapter::select_best_gpu() {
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
                anyhow::bail!("No hardware Direct3D 12 GPU adapter detected.");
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
        Command::Nvprofile => {
            let status = crate::nvprofile::command();
            larp_core::logging::flush();
            std::process::exit(status)
        }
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
    };
    larp_core::logging::flush();
    result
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
