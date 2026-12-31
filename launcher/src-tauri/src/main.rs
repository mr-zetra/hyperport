#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bindings;
mod budget;
mod config;
mod discord;
mod dll_search;
mod hardware;
mod mods_repo;
mod pcsetup;
mod process;
mod runtimes;
mod save_import;
mod server_sync;
mod settings;
mod updater;
mod window_state;

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};
use config::{Config, LaunchOptions, validate_path};
use serde::{Deserialize, Serialize};
use settings::Values;
use tauri::{AppHandle, Manager, State, WindowEvent, async_runtime};

#[derive(Clone)]
struct Launcher {
    base: PathBuf,
    operations: Arc<Mutex<()>>,
    settings_io: Arc<Mutex<()>>,
    runner: process::Runner,
}

type Reply<T> = std::result::Result<T, String>;

fn reply<T>(result: Result<T>) -> Reply<T> {
    result.map_err(|error| format!("{error:#}"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Bootstrap {
    app_version: String,
    client_version: Option<String>,
    runtime_stamp: String,
    system_language: Option<String>,
    config: Config,
    config_path: PathBuf,
    default_launch: LaunchOptions,
    definitions: Vec<settings::Definition>,
    notice: Option<String>,
}

fn query_client_version(larp_exe: &Path) -> Option<String> {
    if !larp_exe.is_file() {
        return None;
    }
    if let Ok(out) = process::command(larp_exe).args(["version", "--json"]).output()
        && out.status.success()
    {
        if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout)
            && let Some(ver) = val
                .get("version")
                .or_else(|| val.get("clientVersion"))
                .and_then(|v| v.as_str())
        {
            let trimmed = ver.trim().trim_start_matches(['v', 'V']);
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
    }
    if let Ok(out) = process::command(larp_exe).arg("--version").output()
        && out.status.success()
    {
        let stdout = String::from_utf8_lossy(&out.stdout);
        if let Some(tok) = stdout.split_whitespace().last() {
            let trimmed = tok.trim().trim_start_matches(['v', 'V']);
            if trimmed.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                return Some(trimmed.to_owned());
            }
        }
    }
    None
}

fn windows_boot_bucket() -> u64 {
    #[cfg(windows)]
    {
        // SAFETY: side-effect-free system uptime query.
        let uptime_secs = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } / 1000;
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        return now_secs.saturating_sub(uptime_secs) / 60;
    }
    #[cfg(not(windows))]
    {
        0
    }
}

fn compute_runtime_stamp(larp_exe: &Path) -> Option<String> {
    let meta = fs::metadata(larp_exe).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mtime_secs = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let ver = query_client_version(larp_exe).unwrap_or_else(|| "unknown".into());
    let boot = windows_boot_bucket();
    Some(format!("{ver}|{}|{mtime_secs}|boot:{boot}", meta.len()))
}

#[tauri::command]
fn runtime_stamp(larp_exe: PathBuf) -> String {
    compute_runtime_stamp(&larp_exe).unwrap_or_default()
}

#[tauri::command]
fn bootstrap(state: State<'_, Launcher>) -> Bootstrap {
    let (config, notice) = match Config::load(&state.base) {
        Ok(config) => (config, None),
        Err(error) => (Config::initial(&state.base), Some(format!("{error:#}"))),
    };
    let client_version = query_client_version(&config.paths.larp_exe);
    let runtime_stamp = compute_runtime_stamp(&config.paths.larp_exe).unwrap_or_default();
    Bootstrap {
        app_version: updater::CURRENT_VERSION.to_owned(),
        client_version,
        runtime_stamp,
        system_language: config::system_language(),
        config,
        config_path: state.base.join("launcher-config.json"),
        default_launch: LaunchOptions::default(),
        definitions: settings::definitions(),
        notice,
    }
}

#[tauri::command]
fn hardware_info() -> hardware::Hardware {
    hardware::detect()
}

#[tauri::command]
fn check_path(key: String, path: PathBuf) -> Reply<()> {
    reply(validate_path(&key, &path))
}

#[tauri::command]
fn save_config(state: State<'_, Launcher>, config: Config) -> Reply<()> {
    let _lock = state.settings_io.lock().unwrap();
    reply(config.save(&state.base))
}

#[tauri::command]
fn load_settings(state: State<'_, Launcher>, data_dir: PathBuf) -> Reply<Values> {
    let _lock = state.settings_io.lock().unwrap();
    reply(config::data_dir(&data_dir).and_then(|dir| settings::load(&dir)))
}

#[tauri::command]
fn save_settings(state: State<'_, Launcher>, data_dir: PathBuf, changes: Values) -> Reply<Values> {
    let _lock = state.settings_io.lock().unwrap();
    reply(config::data_dir(&data_dir).and_then(|dir| settings::save(&dir, &changes)))
}

#[tauri::command]
fn load_bindings(
    state: State<'_, Launcher>,
    bindings_path: PathBuf,
    game_dir: PathBuf,
) -> Reply<bindings::BindingsPayload> {
    let _lock = state.settings_io.lock().unwrap();
    let target = bindings::resolve_path(&bindings_path, &game_dir, &state.base);
    reply(bindings::load(&target))
}

#[tauri::command]
fn save_bindings(
    state: State<'_, Launcher>,
    bindings_path: PathBuf,
    game_dir: PathBuf,
    bindings: bindings::Bindings,
) -> Reply<bindings::BindingsPayload> {
    let _lock = state.settings_io.lock().unwrap();
    let target = bindings::resolve_path(&bindings_path, &game_dir, &state.base);
    reply(bindings::save(&target, bindings))
}

#[tauri::command]
fn reset_bindings(
    state: State<'_, Launcher>,
    bindings_path: PathBuf,
    game_dir: PathBuf,
) -> Reply<bindings::BindingsPayload> {
    let _lock = state.settings_io.lock().unwrap();
    let target = bindings::resolve_path(&bindings_path, &game_dir, &state.base);
    reply(bindings::reset(&target))
}

#[tauri::command]
fn start_process(
    app: AppHandle,
    state: State<'_, Launcher>,
    config: Config,
    kind: process::Kind,
    changes: Values,
) -> Reply<()> {
    let _operation = state
        .operations
        .try_lock()
        .map_err(|_| "Runtime installation is in progress".to_owned())?;
    let _settings = state.settings_io.lock().unwrap();
    reply(state.runner.start(app, &state.base, config, kind, changes))
}

#[tauri::command]
fn stop_process(state: State<'_, Launcher>) -> Reply<()> {
    reply(state.runner.stop())
}

#[tauri::command]
async fn runtime_status(larp_exe: PathBuf) -> Reply<Vec<runtimes::Status>> {
    async_runtime::spawn_blocking(move || {
        let root = process::runtime_dir(&larp_exe).ok();
        runtimes::list(root.as_deref())
    })
    .await
    .map_err(|error| error.to_string())
}

fn runtime_operation(
    state: &Launcher,
    exe: &Path,
    action: impl FnOnce(&Path) -> Result<()>,
) -> Result<Vec<runtimes::Status>> {
    let _operation = state
        .operations
        .try_lock()
        .map_err(|_| anyhow::anyhow!("An installation is already in progress"))?;
    ensure!(
        !state.runner.busy(),
        "Stop the current Hyperport operation before installing runtimes"
    );
    let root = process::runtime_dir(exe)?;
    action(&root)?;
    Ok(runtimes::list(Some(&root)))
}

#[tauri::command]
async fn install_runtimes(
    app: AppHandle,
    state: State<'_, Launcher>,
    larp_exe: PathBuf,
    id: Option<String>,
) -> Reply<Vec<runtimes::Status>> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        reply(runtime_operation(&state, &larp_exe, |root| {
            runtimes::install(&app, root, id.as_deref())
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn import_runtime(
    app: AppHandle,
    state: State<'_, Launcher>,
    larp_exe: PathBuf,
    id: String,
    files: Vec<PathBuf>,
) -> Reply<Vec<runtimes::Status>> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        reply(runtime_operation(&state, &larp_exe, |root| {
            runtimes::import(&app, root, &id, &files)
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn check_runtime_updates(larp_exe: PathBuf) -> Reply<Vec<runtimes::RuntimeUpdateStatus>> {
    async_runtime::spawn_blocking(move || {
        let root = process::runtime_dir(&larp_exe).ok();
        reply(runtimes::check_updates(root.as_deref()))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn update_runtime_latest(
    app: AppHandle,
    state: State<'_, Launcher>,
    larp_exe: PathBuf,
    id: String,
    version: String,
    download_url: String,
) -> Reply<Vec<runtimes::Status>> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        reply(runtime_operation(&state, &larp_exe, |root| {
            runtimes::update_latest(&app, root, &id, &version, &download_url)
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn discord_status() -> discord::DiscordStatus {
    discord::status()
}

#[tauri::command]
fn sync_discord_presence(enabled: bool, app_id: String, playing: bool) -> discord::DiscordStatus {
    discord::sync(enabled, &app_id, playing);
    discord::status()
}

#[tauri::command]
async fn check_update(
    state: State<'_, Launcher>,
    channel: Option<String>,
    larp_exe: Option<PathBuf>,
    server_env: Option<String>,
    server_url: Option<String>,
) -> Reply<updater::UpdateInfo> {
    let cfg = Config::load(&state.base).unwrap_or_else(|_| Config::initial(&state.base));
    let env_name = server_env.unwrap_or(cfg.server_env);
    let url = server_url.unwrap_or(cfg.server_url);
    async_runtime::spawn_blocking(move || {
        let ch = channel.unwrap_or_else(|| "stable".into());
        let client_ver = larp_exe.as_deref().and_then(query_client_version);
        reply(updater::check_with_server(&ch, client_ver.as_deref(), &env_name, &url))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn install_update(
    app: AppHandle,
    state: State<'_, Launcher>,
    larp_exe: PathBuf,
    channel: Option<String>,
    server_env: Option<String>,
    server_url: Option<String>,
) -> Reply<updater::UpdateInfo> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        reply((|| {
            let _operation = state
                .operations
                .try_lock()
                .map_err(|_| anyhow::anyhow!("Another installation or update is already in progress"))?;
            ensure!(
                !state.runner.busy(),
                "Stop HYPERPORT before installing an update"
            );
            let cfg = Config::load(&state.base).unwrap_or_else(|_| Config::initial(&state.base));
            let env_name = server_env.unwrap_or(cfg.server_env);
            let url = server_url.unwrap_or(cfg.server_url);
            let ch = channel.unwrap_or_else(|| "stable".into());
            let client_ver = query_client_version(&larp_exe);
            updater::install_and_restart_with_server(
                &app,
                &state.base,
                &larp_exe,
                &ch,
                client_ver.as_deref(),
                &env_name,
                &url,
            )
        })())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn evaluate_budget(config: Config, values: Values) -> budget::ConfigFit {
    let hw = hardware::detect();
    budget::evaluate_config_fit(&hw, &config, &values)
}

#[tauri::command]
fn load_vram_observed(data_dir: PathBuf) -> Option<settings::VramObserved> {
    config::data_dir(&data_dir)
        .ok()
        .and_then(|dir| settings::load_vram_observed(&dir))
}

#[tauri::command]
async fn server_overview(state: State<'_, Launcher>, config: Config) -> Reply<server_sync::ServerOverview> {
    let base = state.base.clone();
    let playing = state.runner.busy();
    async_runtime::spawn_blocking(move || {
        let hw = hardware::detect();
        let client_ver = query_client_version(&config.paths.larp_exe);
        Ok(server_sync::fetch_overview_and_heartbeat(
            &base,
            &config,
            &hw,
            client_ver.as_deref(),
            playing,
        ))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn submit_bug_report(
    state: State<'_, Launcher>,
    config: Config,
    title: String,
    description: String,
    console_text: String,
    crash_summary: Option<String>,
    automatic: Option<bool>,
    event_type: Option<String>,
    fps_avg: Option<f64>,
    one_percent_low: Option<f64>,
    shader_count: Option<u64>,
    error_count: Option<u32>,
) -> Reply<server_sync::ReportReceipt> {
    let base = state.base.clone();
    async_runtime::spawn_blocking(move || {
        let hw = hardware::detect();
        let client_ver = query_client_version(&config.paths.larp_exe);
        reply(server_sync::submit_bug_report(
            &base,
            &config,
            &hw,
            client_ver.as_deref(),
            &title,
            &description,
            &console_text,
            crash_summary.as_deref(),
            automatic.unwrap_or(false),
            event_type.as_deref(),
            fps_avg,
            one_percent_low,
            shader_count,
            error_count,
        ))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn install_previous_release(
    app: AppHandle,
    state: State<'_, Launcher>,
    larp_exe: PathBuf,
    tag: String,
) -> Reply<updater::UpdateInfo> {
    let state = state.inner().clone();
    async_runtime::spawn_blocking(move || {
        reply((|| {
            let _operation = state
                .operations
                .try_lock()
                .map_err(|_| anyhow::anyhow!("Another installation or update is already in progress"))?;
            ensure!(
                !state.runner.busy(),
                "Stop HYPERPORT before installing a previous release"
            );
            let client_ver = query_client_version(&larp_exe);
            updater::install_tag_and_restart(&app, &state.base, &larp_exe, &tag, client_ver.as_deref())
        })())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn export_diagnostics(state: State<'_, Launcher>, larp_exe: PathBuf) -> Reply<String> {
    let base = state.base.clone();
    async_runtime::spawn_blocking(move || {
        reply((|| {
            config::validate_path("larpExe", &larp_exe)?;
            let out_dir = base.join("reports");
            fs::create_dir_all(&out_dir)?;
            let output = process::command(&larp_exe)
                .env("HYPERPORT_HOME", &base)
                .arg("zip-logs")
                .arg("--out")
                .arg(&out_dir)
                .output()
                .context("Running Hyperport.exe zip-logs")?;
            ensure!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr).trim()
            );
            Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
        })())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn validate_game(larp_exe: PathBuf, game_dir: PathBuf) -> Reply<String> {
    async_runtime::spawn_blocking(move || {
        reply((|| {
            config::validate_path("larpExe", &larp_exe)?;
            let output = process::command(&larp_exe)
                .arg("validate-game")
                .arg(&game_dir)
                .output()
                .context("Running Hyperport.exe validate-game")?;
            ensure!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr).trim()
            );
            Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
        })())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn import_vodka_data(
    state: State<'_, Launcher>,
    larp_exe: PathBuf,
    source_dir: PathBuf,
    overwrite: bool,
) -> Reply<String> {
    let base = state.base.clone();
    async_runtime::spawn_blocking(move || {
        reply((|| {
            config::validate_path("larpExe", &larp_exe)?;
            let mut cmd = process::command(&larp_exe);
            cmd.env("HYPERPORT_HOME", &base)
                .arg("import-vodka")
                .arg(&source_dir);
            if overwrite {
                cmd.arg("--overwrite");
            }
            let output = cmd.output().context("Running Hyperport.exe import-vodka")?;
            ensure!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr).trim()
            );
            Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
        })())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Community links the launcher may open. Only these fixed URLs are accepted.
const COMMUNITY_LINKS: &[(&str, &str)] = &[
    ("gtahub-repo", "https://git.gtahub.st/zetra_x/hyperport"),
    ("hyperport-website", "https://hyperport-server.zetrax472.workers.dev"),
    ("support-zetra", "upi://pay?pa=mushi@junio&pn=Zetra&cu=INR"),
    ("github", "https://github.com/mr-zetra/hyperport"),
    ("github-releases", "https://github.com/mr-zetra/hyperport/releases"),
    ("github-issues", "https://github.com/mr-zetra/hyperport/issues/new"),
    ("youtube", "https://www.youtube.com/@Zetra-PlaYZ"),
    ("discord", "https://discord.gg/sxa6xceAxS"),
    ("fluxer", "https://fluxer.gg/VX93DdcY"),
    ("nvidia-driver", "https://www.nvidia.com/en-us/geforce/drivers/"),
    ("vcredist-x64", "https://aka.ms/vs/17/release/vc_redist.x64.exe"),
    ("larp-repo", "https://github.com/larpcity/larp"),
    ("minixs-repo", "https://github.com/Androtim/MiniXS"),
    ("minixs-launcher-repo", "https://github.com/Androtim/MiniXS-Launcher"),
    ("tech-dlss", "https://www.nvidia.com/en-in/geforce/technologies/dlss/"),
    ("tech-fsr", "https://www.amd.com/en/products/graphics/technologies/fidelityfx/super-resolution.html"),
    ("tech-xess", "https://www.corsair.com/us/en/explorer/gamer/gaming-pcs/what-is-intel-xess/"),
    ("mod-worldsmith", "https://gitlab.com/WorldSmithVI/WorldSmithTrainerVI"),
    ("mod-achievements", "https://github.com/Sumo1433/SumoNoir-Achievements"),
    ("mod-menyoo", "https://github.com/joeplenty/menyoo-dx12"),
    ("mod-kerosene", "https://github.com/ACDevkit/Kerosene"),
    ("mod-custom-radio", "https://github.com/kunaiss/GTA-6-Custom-Radio-Station"),
];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ExtractedErrors {
    scanned_files: usize,
    error_count: usize,
    lines: Vec<String>,
    saved_path: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ModEntry {
    name: String,
    path: String,
    kind: String,
    enabled: bool,
    source: String,
    read_only: bool,
    order_index: usize,
    conflict: Option<String>,
}

fn unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn sanitize_user_paths(line: &str) -> String {
    let mut out = line.to_owned();
    for var in ["USERPROFILE", "USERNAME"] {
        if let Ok(val) = std::env::var(var)
            && val.len() > 2
        {
            let tag = if var == "USERPROFILE" { "<USER_DIR>" } else { "<USER>" };
            out = out.replace(&val, tag);
        }
    }
    out
}

fn looks_like_error(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    if lower.contains("larp_weather_fix=1 ignored") {
        return false;
    }
    // Skip informational telemetry lines unless they actually report an exception or failure.
    let sanitized = lower
        .replace("write_failed=0", "")
        .replace("shader_store_failures=0", "")
        .replace("failures=0", "")
        .replace("failed=0", "")
        .replace("errors=0", "")
        .replace("error=0", "");
    let is_info_only = sanitized.contains(" info ")
        && !sanitized.contains("exception")
        && !sanitized.contains("panic")
        && !sanitized.contains("crash")
        && !sanitized.contains("fatal")
        && !sanitized.contains("device removed");
    let has_ntstatus = !is_info_only
        && sanitized
            .match_indices("0xc000")
            .any(|(idx, _)| {
                sanitized[idx + 6..]
                    .chars()
                    .take(4)
                    .filter(|c| c.is_ascii_hexdigit())
                    .count()
                    == 4
            });
    sanitized.contains("error")
        || sanitized.contains("[err]")
        || sanitized.contains("panic")
        || sanitized.contains("unhandled exception")
        || sanitized.contains("failed")
        || sanitized.contains("0x887a")
        || has_ntstatus
        || sanitized.contains("fatal")
        || sanitized.contains("device removed")
}

fn collect_log_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_log_files(&p, out);
        } else if p.is_file() {
            out.push(p);
        }
    }
}

fn collect_error_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let name = p
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        if p.is_dir() {
            if name != "archive" {
                collect_error_files(&p, out);
            }
        } else if p.is_file() && name != "launcher.prev.log" && !name.contains(".prev.") && !name.contains("-prev.") {
            out.push(p);
        }
    }
}

fn current_session_slice(text: &str) -> &str {
    const MARKER: &str = "=== Hyperport ";
    if let Some(pos) = text.rfind(MARKER) {
        &text[pos..]
    } else {
        text
    }
}

fn collect_extracted_error_lines(files: &[PathBuf], extra_lines: &[String]) -> Vec<String> {
    let mut extracted: Vec<String> = Vec::new();
    let mut seen_body = std::collections::HashSet::new();
    for file in files {
        if let Ok(text) = fs::read_to_string(file) {
            let tag = file.file_name().unwrap_or_default().to_string_lossy();
            let scoped = if tag.eq_ignore_ascii_case("launcher.log") {
                current_session_slice(&text)
            } else {
                &text
            };
            for raw in scoped.lines() {
                if looks_like_error(raw) {
                    let clean = sanitize_user_paths(raw.trim());
                    if seen_body.insert(clean.clone()) {
                        extracted.push(format!("[{tag}] {clean}"));
                    }
                }
            }
        }
    }
    for raw in extra_lines {
        if looks_like_error(raw) {
            let clean = sanitize_user_paths(raw.trim());
            if seen_body.insert(clean.clone()) {
                extracted.push(format!("[console] {clean}"));
            }
        }
    }
    if extracted.len() > 400 {
        let start = extracted.len() - 400;
        extracted = extracted.split_off(start);
    }
    extracted
}

#[tauri::command]
fn extract_error_logs(state: State<'_, Launcher>, extra_lines: Vec<String>) -> Reply<ExtractedErrors> {
    reply((|| {
        let logs_dir = state.base.join("logs");
        let reports_dir = state.base.join("reports");
        fs::create_dir_all(&logs_dir)?;
        fs::create_dir_all(&reports_dir)?;

        let mut files = Vec::new();
        collect_error_files(&logs_dir, &mut files);
        files.sort();

        let extracted = collect_extracted_error_lines(&files, &extra_lines);

        let report_path = reports_dir.join(format!("hyperport-errors-{}.txt", unix_secs()));
        let body = if extracted.is_empty() {
            "No errors detected across launcher/runtime logs or active console output.\r\n".to_owned()
        } else {
            extracted.join("\r\n") + "\r\n"
        };
        fs::write(&report_path, body)?;

        Ok(ExtractedErrors {
            scanned_files: files.len(),
            error_count: extracted.len(),
            lines: extracted,
            saved_path: report_path.to_string_lossy().into_owned(),
        })
    })())
}

#[tauri::command]
fn download_logs_bundle(state: State<'_, Launcher>, console_text: String) -> Reply<String> {
    reply((|| {
        let logs_dir = state.base.join("logs");
        let reports_dir = state.base.join("reports");
        fs::create_dir_all(&logs_dir)?;
        fs::create_dir_all(&reports_dir)?;

        let mut files = Vec::new();
        collect_log_files(&logs_dir, &mut files);
        files.sort();

        let mut bundle = String::new();
        bundle.push_str("=== HYPERPORT LAUNCHER & RUNTIME LOGS ===\r\n");
        let has_current_log = files.iter().any(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("launcher.log"))
        });
        if !has_current_log && !console_text.trim().is_empty() {
            bundle.push_str("\r\n--- Active Console Output ---\r\n");
            for line in console_text.lines() {
                bundle.push_str(&sanitize_user_paths(line));
                bundle.push_str("\r\n");
            }
        }
        for file in files {
            if let Ok(text) = fs::read_to_string(&file) {
                bundle.push_str(&format!("\r\n--- {} ---\r\n", file.file_name().unwrap_or_default().to_string_lossy()));
                for line in text.lines() {
                    bundle.push_str(&sanitize_user_paths(line));
                    bundle.push_str("\r\n");
                }
            }
        }

        let out_path = reports_dir.join(format!("hyperport-logs-{}.log", unix_secs()));
        fs::write(&out_path, bundle)?;
        Ok(out_path.to_string_lossy().into_owned())
    })())
}

fn read_mod_order(dir: &Path) -> Vec<String> {
    let path = dir.join(".hyperport-mod-order.json");
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<String>>(&text)
        .unwrap_or_default()
        .into_iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

fn scan_mods_dir(dir: &Path, source: &str, read_only: bool, out: &mut Vec<ModEntry>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let order = read_mod_order(dir);
    let mut paths: Vec<(PathBuf, Option<String>)> = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() {
            paths.push((p, None));
        } else if p.is_dir()
            && let Ok(sub) = fs::read_dir(&p)
        {
            let folder = p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase());
            for child in sub.flatten() {
                if child.path().is_file() {
                    paths.push((child.path(), folder.clone()));
                }
            }
        }
    }
    paths.sort_by(|a, b| {
        let rank = |p: &Path| -> usize {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            let base = name.strip_suffix(".disabled").unwrap_or(&name);
            order.iter().position(|o| o == base).unwrap_or(usize::MAX)
        };
        rank(&a.0).cmp(&rank(&b.0)).then_with(|| a.0.cmp(&b.0))
    });
    let mut collected = Vec::new();
    for (p, parent) in paths {
        let fname = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if fname.eq_ignore_ascii_case(".hyperport-mod-order.json") {
            continue;
        }
        let lower = fname.to_ascii_lowercase();
        let disabled = lower.ends_with(".disabled");
        let base_lower = lower.strip_suffix(".disabled").unwrap_or(&lower);
        let in_scripts = parent.as_deref() == Some("scripts");
        let in_plugins = parent.as_deref() == Some("plugins");
        let in_audio = parent.as_deref() == Some("audio");
        let in_presets = parent.as_deref() == Some("presets");
        let kind = if in_audio
            || base_lower.ends_with(".mp3")
            || base_lower.ends_with(".ogg")
            || base_lower.ends_with(".wav")
            || base_lower.ends_with(".flac")
            || base_lower.ends_with(".m3u")
        {
            "Audio / Radio"
        } else if in_presets
            || base_lower.ends_with(".ini")
            || base_lower.ends_with(".json")
            || base_lower.ends_with(".toml")
        {
            "Config / Preset"
        } else if base_lower.ends_with(".vise")
            || (in_plugins && (base_lower.ends_with(".dll") || base_lower.ends_with(".asi")))
        {
            "VISE Plugin"
        } else if in_scripts
            && [".lua", ".cs", ".py", ".js", ".asi", ".dll", ".vise"]
                .iter()
                .any(|ext| base_lower.ends_with(ext))
        {
            "VISE Script"
        } else if base_lower.ends_with(".lua")
            || base_lower.ends_with(".cs")
            || base_lower.ends_with(".py")
            || base_lower.ends_with(".js")
        {
            "VISE Script"
        } else if base_lower.ends_with(".asi") {
            "ASI Plugin"
        } else if base_lower.ends_with(".dll") {
            "Native DLL"
        } else {
            continue;
        };
        let clean_name = fname.strip_suffix(".disabled").unwrap_or(&fname).to_owned();
        let order_index = collected.len();
        collected.push(ModEntry {
            name: clean_name,
            path: p.to_string_lossy().into_owned(),
            kind: kind.to_owned(),
            enabled: !disabled,
            source: source.to_owned(),
            read_only,
            order_index,
            conflict: None,
        });
    }
    out.extend(collected);
}

#[tauri::command]
fn list_mods(
    state: State<'_, Launcher>,
    larp_exe: PathBuf,
    game_dir: Option<PathBuf>,
) -> Reply<Vec<ModEntry>> {
    reply((|| {
        let zetra_mods = state.base.join("mods");
        fs::create_dir_all(&zetra_mods)?;
        let mut entries = Vec::new();
        scan_mods_dir(&zetra_mods, "Zetra Mods", false, &mut entries);
        if let Ok(runtime_dir) = process::runtime_dir(&larp_exe) {
            let rt_mods = runtime_dir.join("mods");
            if rt_mods != zetra_mods && rt_mods.is_dir() {
                scan_mods_dir(&rt_mods, "Runtime Mods", false, &mut entries);
            }
        }
        if let Some(gdir) = game_dir.filter(|p| !p.as_os_str().is_empty() && p.is_dir()) {
            for (sub, label) in [
                ("mods", "Game Mods (Read-Only)"),
                ("plugins", "Game VISE Plugins (Read-Only)"),
                ("scripts", "Game VISE Scripts (Read-Only)"),
            ] {
                let target = gdir.join(sub);
                if target.is_dir() {
                    scan_mods_dir(&target, label, true, &mut entries);
                }
            }
        }
        // Detect duplicate filenames, proxy DLL collisions, and multiple enabled ASI hosts.
        const HOSTS: &[&str] = &[
            "vicehook.dll",
            "scripthookv.dll",
            "scripthookvi.dll",
            "asiloader.dll",
            "vise.dll",
            "viseloader.dll",
            "visehost.dll",
        ];
        let mut name_counts = std::collections::HashMap::<String, usize>::new();
        let mut enabled_hosts = Vec::<String>::new();
        for e in &entries {
            let lower = e.name.to_ascii_lowercase();
            *name_counts.entry(lower.clone()).or_insert(0) += 1;
            if e.enabled && HOSTS.contains(&lower.as_str()) {
                enabled_hosts.push(e.name.clone());
            }
        }
        for e in &mut entries {
            let lower = e.name.to_ascii_lowercase();
            if lower == "dxgi.dll" && e.enabled {
                e.conflict = Some("Proxy dxgi.dll may clash with DX12 swapchain; rename to MenyooDX12.dll.".into());
            } else if name_counts.get(&lower).copied().unwrap_or(0) > 1 {
                e.conflict = Some(format!("Duplicate mod name detected ({}); disable or remove extra copy.", e.name));
            } else if e.enabled && HOSTS.contains(&lower.as_str()) && enabled_hosts.len() > 1 {
                e.conflict = Some(format!("Multiple ASI hosts enabled ({}); keep only one active host.", enabled_hosts.join(", ")));
            }
        }
        Ok(entries)
    })())
}

#[tauri::command]
fn toggle_mod(state: State<'_, Launcher>, larp_exe: PathBuf, path: PathBuf, enable: bool) -> Reply<()> {
    reply((|| {
        let canon = fs::canonicalize(&path).context("Locating mod file")?;
        let mut allowed_roots = vec![fs::canonicalize(state.base.join("mods"))?];
        if let Ok(rt) = process::runtime_dir(&larp_exe)
            && rt.join("mods").is_dir()
        {
            allowed_roots.push(fs::canonicalize(rt.join("mods"))?);
        }
        ensure!(
            allowed_roots.iter().any(|root| canon.starts_with(root)),
            "Refusing to modify files outside Hyperport mods folders"
        );
        let name = canon
            .file_name()
            .context("Invalid mod file name")?
            .to_string_lossy()
            .into_owned();
        let new_name = if enable {
            name.strip_suffix(".disabled").unwrap_or(&name).to_owned()
        } else if !name.ends_with(".disabled") {
            format!("{name}.disabled")
        } else {
            name
        };
        let target = canon.with_file_name(new_name);
        if target != canon {
            fs::rename(&canon, &target).context("Updating mod enabled state")?;
        }
        Ok(())
    })())
}

#[tauri::command]
fn install_mod_file(state: State<'_, Launcher>, source_file: PathBuf) -> Reply<String> {
    reply((|| {
        ensure!(source_file.is_file(), "Select a valid mod, plugin, script, preset, or audio file");
        let ext = source_file
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        ensure!(
            matches!(
                ext.as_str(),
                "dll" | "asi" | "vise" | "lua" | "cs" | "py" | "js" | "ini" | "json" | "toml" | "mp3" | "ogg" | "wav" | "flac" | "m3u"
            ),
            "Supported mod formats: .dll, .asi, .vise, .lua, .cs, .py, .js, .ini, .json, .toml, .mp3, .ogg, .wav, .flac, .m3u (or .zip archives)"
        );
        let mods_dir = state.base.join("mods");
        let dest_dir = match ext.as_str() {
            "vise" => mods_dir.join("plugins"),
            "lua" | "cs" | "py" | "js" => mods_dir.join("scripts"),
            "mp3" | "ogg" | "wav" | "flac" | "m3u" => mods_dir.join("audio"),
            "ini" | "json" | "toml" => mods_dir.join("presets"),
            _ => mods_dir,
        };
        fs::create_dir_all(&dest_dir)?;
        let fname = source_file.file_name().context("Mod file needs a name")?;
        let fname_str = fname.to_string_lossy();
        let target_name = if fname_str.eq_ignore_ascii_case("dxgi.dll") {
            "MenyooDX12.dll"
        } else {
            &fname_str
        };
        let dest = dest_dir.join(target_name);
        fs::copy(&source_file, &dest).context("Copying mod file into Hyperport mods folder")?;
        Ok(dest.to_string_lossy().into_owned())
    })())
}

#[tauri::command]
fn install_mod_archive(state: State<'_, Launcher>, source_archive: PathBuf) -> Reply<String> {
    reply((|| {
        ensure!(source_archive.is_file(), "Select a valid .zip mod archive");
        let ext = source_archive
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        ensure!(ext == "zip", "Mod archive installer supports .zip packages");

        let file = fs::File::open(&source_archive).context("Opening mod zip archive")?;
        let mut archive = zip::ZipArchive::new(file).context("Reading mod zip archive")?;
        let mods_dir = state.base.join("mods");
        fs::create_dir_all(&mods_dir)?;

        let mut installed = 0usize;
        for idx in 0..archive.len() {
            let mut entry = archive.by_index(idx).context("Reading archive entry")?;
            if entry.is_dir() {
                continue;
            }
            let Some(enclosed) = entry.enclosed_name().map(PathBuf::from) else {
                continue;
            };
            let Some(fname) = enclosed.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            let lower = fname.to_ascii_lowercase();
            let entry_ext = enclosed
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(entry_ext.as_str(), "exe" | "rpf" | "xvd" | "bat" | "cmd" | "ps1") {
                continue;
            }
            if !matches!(
                entry_ext.as_str(),
                "dll" | "asi" | "vise" | "lua" | "cs" | "py" | "js" | "ini" | "json" | "toml" | "mp3" | "ogg" | "wav" | "flac" | "m3u"
            ) {
                continue;
            }
            let sub = match entry_ext.as_str() {
                "vise" => "plugins",
                "lua" | "cs" | "py" | "js" => "scripts",
                "mp3" | "ogg" | "wav" | "flac" | "m3u" => "audio",
                "ini" | "json" | "toml" => "presets",
                _ => {
                    let norm = enclosed.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
                    if norm.contains("plugins/") {
                        "plugins"
                    } else if norm.contains("scripts/") {
                        "scripts"
                    } else {
                        ""
                    }
                }
            };
            let target_dir = if sub.is_empty() { mods_dir.clone() } else { mods_dir.join(sub) };
            fs::create_dir_all(&target_dir)?;
            let target_name = if lower == "dxgi.dll" { "MenyooDX12.dll".to_owned() } else { fname };
            let dest = target_dir.join(target_name);
            let mut out = fs::File::create(&dest).context("Extracting mod file")?;
            std::io::copy(&mut entry, &mut out).context("Writing extracted mod file")?;
            installed += 1;
        }
        ensure!(installed > 0, "No compatible mod, plugin, script, preset, or audio files were found in the .zip archive.");
        Ok(format!("Installed {installed} file(s) from archive into Hyperport mods"))
    })())
}

#[tauri::command]
fn reorder_mod(state: State<'_, Launcher>, mod_name: String, delta: i32) -> Reply<Vec<String>> {
    reply((|| {
        let zetra_mods = state.base.join("mods");
        fs::create_dir_all(&zetra_mods)?;
        let mut entries = Vec::new();
        scan_mods_dir(&zetra_mods, "Zetra Mods", false, &mut entries);
        let mut order: Vec<String> = entries
            .into_iter()
            .filter(|e| matches!(e.kind.as_str(), "Native DLL" | "ASI Plugin" | "VISE Plugin" | "VISE Script"))
            .map(|e| e.name.to_ascii_lowercase())
            .collect();
        order.dedup();
        let needle = mod_name.trim().to_ascii_lowercase();
        if let Some(pos) = order.iter().position(|n| n == &needle) {
            let next = if delta < 0 {
                pos.saturating_sub(1)
            } else {
                (pos + 1).min(order.len().saturating_sub(1))
            };
            order.swap(pos, next);
        }
        let json = serde_json::to_vec_pretty(&order)?;
        fs::write(zetra_mods.join(".hyperport-mod-order.json"), &json)?;
        Ok(order)
    })())
}

#[tauri::command]
fn list_mod_catalog(state: State<'_, Launcher>) -> Reply<Vec<mods_repo::ModRepoStatus>> {
    reply((|| {
        let zetra_mods = state.base.join("mods");
        fs::create_dir_all(&zetra_mods)?;
        Ok(mods_repo::list_catalog_local(&zetra_mods))
    })())
}

#[tauri::command]
async fn check_mod_repo_updates(state: State<'_, Launcher>) -> Reply<Vec<mods_repo::ModRepoStatus>> {
    let zetra_mods = state.base.join("mods");
    async_runtime::spawn_blocking(move || {
        fs::create_dir_all(&zetra_mods)?;
        mods_repo::check_updates(&zetra_mods)
    })
    .await
    .map_err(|error| error.to_string())
    .and_then(|res| res.map_err(|e| format!("{e:#}")))
}

#[tauri::command]
async fn install_mod_repo(
    app: AppHandle,
    state: State<'_, Launcher>,
    id: String,
    version: String,
    download_url: String,
) -> Reply<Vec<mods_repo::ModRepoStatus>> {
    let zetra_mods = state.base.join("mods");
    let ops = state.operations.clone();
    async_runtime::spawn_blocking(move || {
        let _guard = ops.lock().unwrap_or_else(|e| e.into_inner());
        mods_repo::install_or_update(&app, &zetra_mods, &id, &version, &download_url)?;
        mods_repo::check_updates(&zetra_mods).or_else(|_| Ok::<_, anyhow::Error>(mods_repo::list_catalog_local(&zetra_mods)))
    })
    .await
    .map_err(|error| error.to_string())
    .and_then(|res| res.map_err(|e| format!("{e:#}")))
}

#[tauri::command]
fn uninstall_mod(state: State<'_, Launcher>, larp_exe: PathBuf, path: PathBuf) -> Reply<()> {
    reply((|| {
        let canon = fs::canonicalize(&path).context("Locating mod file")?;
        let mut allowed_roots = vec![fs::canonicalize(state.base.join("mods"))?];
        if let Ok(rt) = process::runtime_dir(&larp_exe)
            && rt.join("mods").is_dir()
        {
            allowed_roots.push(fs::canonicalize(rt.join("mods"))?);
        }
        ensure!(
            allowed_roots.iter().any(|root| canon.starts_with(root)),
            "Refusing to remove files outside Hyperport mods folders"
        );
        ensure!(canon.is_file(), "Selected mod path is not a file");
        fs::remove_file(&canon).context("Removing mod file")?;
        Ok(())
    })())
}

#[tauri::command]
fn open_mods_folder(state: State<'_, Launcher>) -> Reply<()> {
    reply((|| {
        let mods = state.base.join("mods");
        fs::create_dir_all(&mods).context("Creating the mods folder")?;
        let explorer = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .context("The Windows folder could not be located")?
            .join("explorer.exe");
        process::command(explorer)
            .arg(mods)
            .spawn()
            .context("Opening the mods folder")?;
        Ok(())
    })())
}

/// The folder `Hyperport.exe` runs from (its runtimes, the MFG ini), or the
/// launcher's own folder when Hyperport.exe is not chosen yet.
fn runtime_root(state: &Launcher, config: &Config) -> PathBuf {
    process::runtime_dir(&config.paths.larp_exe).unwrap_or_else(|_| state.base.clone())
}

#[tauri::command]
async fn pc_checks(state: State<'_, Launcher>, config: Config, console: String, texture: String) -> Reply<Vec<pcsetup::Check>> {
    let root = runtime_root(&state, &config);
    async_runtime::spawn_blocking(move || pcsetup::run_checks(&config, &root, &console, &texture))
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn pc_fix(state: State<'_, Launcher>, config: Config, id: String) -> Reply<String> {
    let root = runtime_root(&state, &config);
    let result = async_runtime::spawn_blocking(move || pcsetup::apply(&id, &config, &root))
        .await
        .map_err(|error| error.to_string())?;
    reply(result)
}

#[tauri::command]
fn find_saves(data_dir: PathBuf, extra: Option<PathBuf>) -> Vec<pcsetup::SaveSource> {
    pcsetup::find_saves(&data_dir, extra.as_deref())
}

#[tauri::command]
fn import_saves(state: State<'_, Launcher>, source: PathBuf, data_dir: PathBuf) -> Reply<String> {
    // Match start_process's lock order and hold both locks through the swap.
    let _operation = state
        .operations
        .try_lock()
        .map_err(|_| "Another launcher operation is in progress".to_owned())?;
    let _settings = state.settings_io.lock().unwrap();
    if state.runner.busy() {
        return Err("Stop the current operation before importing saves.".into());
    }
    reply(save_import::import_saves(&source, &data_dir))
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GithubCommunityStats {
    stargazers_count: u64,
    forks_count: u64,
    total_downloads: u64,
    release_count: u64,
    latest_tag: Option<String>,
    fetched_at_epoch: u64,
    online: bool,
}

#[derive(Deserialize)]
struct GhRepoStats {
    #[serde(default)]
    stargazers_count: u64,
    #[serde(default)]
    forks_count: u64,
}

#[derive(Deserialize)]
struct GhReleaseStatsAsset {
    #[serde(default)]
    download_count: u64,
}

#[derive(Deserialize)]
struct GhReleaseStats {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<GhReleaseStatsAsset>,
}

static GITHUB_STATS_CACHE: OnceLock<Mutex<Option<(Instant, GithubCommunityStats)>>> = OnceLock::new();

fn fetch_github_community_stats_blocking() -> GithubCommunityStats {
    let cache = GITHUB_STATS_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock()
        && let Some((at, ref cached)) = *guard
        && cached.online
        && at.elapsed() < Duration::from_secs(300)
    {
        return cached.clone();
    }

    let now_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let mut stats = GithubCommunityStats {
        stargazers_count: 0,
        forks_count: 0,
        total_downloads: 0,
        release_count: 0,
        latest_tag: None,
        fetched_at_epoch: now_epoch,
        online: false,
    };

    let Ok(client) = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(concat!("HyperportLauncher/", env!("CARGO_PKG_VERSION")))
        .build()
    else {
        return stats;
    };

    if let Ok(resp) = client
        .get(format!("https://api.github.com/repos/{}", updater::REPO))
        .header("Accept", "application/vnd.github+json")
        .send()
        && resp.status().is_success()
        && let Ok(repo) = serde_json::from_reader::<_, GhRepoStats>(resp)
    {
        stats.stargazers_count = repo.stargazers_count;
        stats.forks_count = repo.forks_count;
        stats.online = true;
    }

    if let Ok(resp) = client
        .get(format!("https://api.github.com/repos/{}/releases?per_page=50", updater::REPO))
        .header("Accept", "application/vnd.github+json")
        .send()
        && resp.status().is_success()
        && let Ok(releases) = serde_json::from_reader::<_, Vec<GhReleaseStats>>(resp)
    {
        stats.online = true;
        for release in releases.into_iter().filter(|r| !r.draft) {
            stats.release_count += 1;
            if stats.latest_tag.is_none() && !release.tag_name.is_empty() {
                stats.latest_tag = Some(release.tag_name);
            }
            for asset in release.assets {
                stats.total_downloads += asset.download_count;
            }
        }
    }

    if let Ok(mut guard) = cache.lock() {
        *guard = Some((Instant::now(), stats.clone()));
    }
    stats
}

#[tauri::command]
async fn get_github_community_stats() -> Reply<GithubCommunityStats> {
    async_runtime::spawn_blocking(fetch_github_community_stats_blocking)
        .await
        .map_err(|error| error.to_string())
}

fn clear_dir_tree(dir: &Path) -> Result<usize> {
    if !dir.exists() {
        return Ok(0);
    }
    let mut removed = 0usize;
    for entry in fs::read_dir(dir).with_context(|| format!("Reading {}", dir.display()))? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            fs::remove_dir_all(&path).with_context(|| format!("Removing {}", path.display()))?;
        } else {
            fs::remove_file(&path).with_context(|| format!("Removing {}", path.display()))?;
        }
        removed += 1;
    }
    Ok(removed)
}

#[tauri::command]
fn clear_shader_cache(state: State<'_, Launcher>, config: Config) -> Reply<String> {
    let _operation = state
        .operations
        .try_lock()
        .map_err(|_| "Another launcher operation is in progress".to_owned())?;
    if state.runner.busy() {
        return Err("Stop the current process before clearing shader caches.".into());
    }
    reply((|| {
        config.validate()?;
        let cache_dir = &config.paths.cache_dir;
        ensure!(!cache_dir.as_os_str().is_empty(), "Cache directory is not set");
        let mut cleared = 0usize;
        for sub in ["shaders", "dxil"] {
            cleared += clear_dir_tree(&cache_dir.join(sub))?;
        }
        if cache_dir.is_dir() {
            for entry in fs::read_dir(cache_dir)? {
                let entry = entry?;
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if path.is_file()
                    && (name.contains("shader") || name.ends_with(".dxil") || name.ends_with(".bin") || name.ends_with(".cache"))
                {
                    fs::remove_file(&path)?;
                    cleared += 1;
                }
            }
        }
        ensure_launcher_dirs(&state.base)?;
        for sub in ["shaders/translated", "shaders/replacement", "shaders/compiled"] {
            let _ = fs::create_dir_all(cache_dir.join(sub));
        }
        let mut rotated_nvph = 0usize;
        if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA") {
            let dxcache = PathBuf::from(local_appdata).join("NVIDIA").join("DXCache");
            if dxcache.is_dir() {
                if let Ok(entries) = fs::read_dir(&dxcache) {
                    for entry in entries.flatten() {
                        let p = entry.path();
                        if p.is_file()
                            && p.extension()
                                .and_then(|e| e.to_str())
                                .is_some_and(|e| e.eq_ignore_ascii_case("nvph") || e.eq_ignore_ascii_case("bin"))
                            && fs::remove_file(&p).is_ok()
                        {
                            rotated_nvph += 1;
                        }
                    }
                }
            }
        }
        let nvph_note = if rotated_nvph > 0 {
            format!(" Rotated {rotated_nvph} unlocked NVIDIA DXCache file(s).")
        } else {
            String::new()
        };
        Ok(format!(
            "Cleared {cleared} shader cache item(s).{nvph_note} Saves, mods, and title files remain untouched; shaders will re-prepare cleanly on next launch."
        ))
    })())
}

#[tauri::command]
fn clear_all_cache(state: State<'_, Launcher>, config: Config) -> Reply<String> {
    let _operation = state
        .operations
        .try_lock()
        .map_err(|_| "Another launcher operation is in progress".to_owned())?;
    if state.runner.busy() {
        return Err("Stop the current process before clearing caches.".into());
    }
    reply((|| {
        config.validate()?;
        let cache_dir = &config.paths.cache_dir;
        ensure!(!cache_dir.as_os_str().is_empty(), "Cache directory is not set");
        let mut cleared = clear_dir_tree(cache_dir)?;
        let prev_log = state.base.join("logs").join("launcher.prev.log");
        if prev_log.is_file() && fs::remove_file(&prev_log).is_ok() {
            cleared += 1;
        }
        ensure_launcher_dirs(&state.base)?;
        for sub in [
            "shaders/translated",
            "shaders/replacement",
            "shaders/compiled",
            "pipelines/graphics",
            "pipelines/compute",
            "directstorage",
        ] {
            let _ = fs::create_dir_all(cache_dir.join(sub));
        }
        let _ = fs::write(cache_dir.join(".hyperport-cache-v1"), b"hyperport-cache-v1\n");
        Ok(format!(
            "Cleared {cleared} cache & pipeline item(s). Saves, bindings, mods, and title files remain untouched."
        ))
    })())
}

#[tauri::command]
fn open_link(name: String, state: State<'_, Launcher>) -> Reply<()> {
    reply((|| {
        let custom_web;
        let url: &str = if name == "hyperport-website" {
            let cfg = config::Config::load(&state.base).ok();
            let custom = cfg
                .map(|c| c.server_url)
                .filter(|u| {
                    !u.trim().is_empty()
                        && !u.contains("plugged.host")
                        && !u.contains("51.159.118.250")
                        && !u.contains("hyperport-server.zetra.workers.dev")
                })
                .unwrap_or_else(|| "https://hyperport-server.zetrax472.workers.dev".to_owned());
            custom_web = custom;
            &custom_web
        } else {
            COMMUNITY_LINKS
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, url)| *url)
                .context("Unknown link")?
        };
        let explorer = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .context("The Windows folder could not be located")?
            .join("explorer.exe");
        process::command(explorer)
            .arg(url)
            .spawn()
            .context("Opening the link in your browser")?;
        Ok(())
    })())
}

#[tauri::command]
fn open_logs(state: State<'_, Launcher>) -> Reply<()> {
    reply((|| {
        let logs = state.base.join("logs");
        fs::create_dir_all(&logs).context("Creating the logs folder")?;
        let explorer = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .context("The Windows folder could not be located")?
            .join("explorer.exe");
        process::command(explorer)
            .arg(logs)
            .spawn()
            .context("Opening the logs folder")?;
        Ok(())
    })())
}

#[tauri::command]
fn open_screenshots(state: State<'_, Launcher>) -> Reply<()> {
    reply((|| {
        let cfg = Config::load(&state.base).unwrap_or_else(|_| Config::initial(&state.base));
        let data = config::data_dir(&cfg.paths.data_dir)?;
        let screenshots = data.join("screenshots");
        fs::create_dir_all(&screenshots).context("Creating the screenshots folder")?;
        let explorer = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .context("The Windows folder could not be located")?
            .join("explorer.exe");
        process::command(explorer)
            .arg(screenshots)
            .spawn()
            .context("Opening the screenshots folder")?;
        Ok(())
    })())
}

#[used]
static BUILD_ID: &str = concat!("HYPERPORT-BUILD-ID:", env!("HYPERPORT_BUILD_ID"), ";");

fn zetra_appdata_root(app: &tauri::App) -> Result<PathBuf> {
    if let Some(appdata) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(appdata).join("Zetra").join("Launcher"));
    }
    Ok(app.path().app_config_dir()?)
}

fn ensure_launcher_dirs(base: &Path) -> Result<()> {
    for rel in [
        "config",
        "profiles/auto",
        "profiles/low-memory",
        "profiles/balanced",
        "profiles/quality",
        "profiles/custom",
        "data",
        "cache/shaders/translated",
        "cache/shaders/replacement",
        "cache/shaders/compiled",
        "cache/pipelines/graphics",
        "cache/pipelines/compute",
        "cache/pipelines/raytracing",
        "cache/pipelines/warmup",
        "cache/graphics/textures",
        "cache/graphics/geometry",
        "cache/graphics/metadata",
        "cache/assets/indexes",
        "cache/assets/manifests",
        "cache/runtime",
        "cache/launcher",
        "cache/downloads",
        "logs/launcher",
        "logs/runtime",
        "logs/shader",
        "logs/gpu",
        "logs/crash",
        "mods",
        "dlls",
        "reports",
        "temp",
        "backups",
        "webview",
    ] {
        fs::create_dir_all(base.join(rel))?;
    }
    Ok(())
}

fn main() {
    #[cfg(windows)]
    dll_search::restrict();
    std::hint::black_box(BUILD_ID);
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            updater::cleanup_old_launcher();
            let portable = std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(Path::to_owned))
                .filter(|dir| portable_directory(dir));
            let base = if let Some(dir) = portable {
                dir
            } else {
                zetra_appdata_root(app)?
            };
            ensure_launcher_dirs(&base)?;
            let cfg_snap = Config::load(&base).unwrap_or_else(|_| Config::initial(&base));
            discord::sync(cfg_snap.launch.discord_rpc, &cfg_snap.launch.discord_app_id, false);
            let webview_data = base.join("webview");
            app.manage(Launcher {
                base,
                operations: Arc::default(),
                settings_io: Arc::default(),
                runner: process::Runner::default(),
            });
            window_state::open(app.handle(), webview_data)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            window_state::event(window, event);
            if matches!(event, WindowEvent::CloseRequested { .. }) {
                let _ = window.state::<Launcher>().runner.stop();
            }
        })
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            runtime_stamp,
            hardware_info,
            check_path,
            save_config,
            load_settings,
            save_settings,
            load_bindings,
            save_bindings,
            reset_bindings,
            start_process,
            stop_process,
            runtime_status,
            install_runtimes,
            import_runtime,
            check_runtime_updates,
            update_runtime_latest,
            discord_status,
            sync_discord_presence,
            check_update,
            install_update,
            install_previous_release,
            export_diagnostics,
            extract_error_logs,
            download_logs_bundle,
            list_mods,
            toggle_mod,
            install_mod_file,
            install_mod_archive,
            reorder_mod,
            list_mod_catalog,
            check_mod_repo_updates,
            install_mod_repo,
            uninstall_mod,
            open_mods_folder,
            validate_game,
            import_vodka_data,
            open_logs,
            open_screenshots,
            open_link,
            get_github_community_stats,
            clear_shader_cache,
            clear_all_cache,
            pc_checks,
            pc_fix,
            find_saves,
            import_saves,
            evaluate_budget,
            load_vram_observed,
            server_overview,
            submit_bug_report,
        ])
        .run(tauri::generate_context!());
    if let Err(error) = result {
        show_startup_error(&format!("{error:#}"));
        std::process::exit(1);
    }
}

#[cfg(windows)]
fn show_startup_error(detail: &str) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(hwnd: *mut std::ffi::c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }
    const MB_OK: u32 = 0x0000_0000;
    const MB_ICONERROR: u32 = 0x0000_0010;

    let lower = detail.to_ascii_lowercase();
    let hint = if lower.contains("webview2") || lower.contains("edge") || lower.contains("0x80070002") {
        "\n\nMicrosoft Edge WebView2 Runtime appears missing or blocked.\nInstall the Evergreen WebView2 Runtime from https://developer.microsoft.com/en-us/microsoft-edge/webview2/ and try again."
    } else {
        "\n\nMake sure you extracted the entire Hyperport ZIP into a writable folder and have Microsoft Edge WebView2 Runtime installed."
    };
    let message = format!("Hyperport Launcher could not start.\n\nDetails: {detail}{hint}\0")
        .encode_utf16()
        .collect::<Vec<u16>>();
    let title: Vec<u16> = "Hyperport Launcher — Startup Error\0".encode_utf16().collect();
    // SAFETY: both pointers are null-terminated UTF-16 buffers valid for the duration of the call.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            message.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[cfg(not(windows))]
fn show_startup_error(detail: &str) {
    eprintln!("Hyperport Launcher could not start: {detail}");
}

fn portable_directory(dir: &Path) -> bool {
    dir.join("launcher-config.json").is_file()
        || dir.join("hyperport-portable.txt").is_file()
        || dir.join("vodka-portable.txt").is_file()
}

#[test]
fn portable_mode_accepts_a_marker_or_an_existing_configuration() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    assert!(!portable_directory(dir));
    let marker = dir.join("hyperport-portable.txt");
    fs::write(&marker, b"").unwrap();
    assert!(portable_directory(dir));
    assert!(!dir.join("launcher-config.json").exists());
    fs::remove_file(&marker).unwrap();
    fs::create_dir(&marker).unwrap();
    assert!(!portable_directory(dir));
    fs::write(dir.join("launcher-config.json"), b"{}").unwrap();
    assert!(portable_directory(dir));
}

#[test]
fn error_extraction_ignores_rotated_previous_logs() {
    let temp = tempfile::tempdir().unwrap();
    let logs = temp.path().join("logs");
    fs::create_dir_all(&logs).unwrap();
    fs::write(logs.join("launcher.prev.log"), "ERROR old fixed run\n").unwrap();
    fs::write(logs.join("launcher.log"), "INFO clean run\n").unwrap();
    let mut files = Vec::new();
    collect_error_files(&logs, &mut files);
    assert_eq!(files, vec![logs.join("launcher.log")]);
    assert!(collect_extracted_error_lines(&files, &[]).is_empty());
}
