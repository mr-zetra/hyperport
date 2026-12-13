use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tempfile::NamedTempFile;
use zip::ZipArchive;

const MOD_VERSION_STATE_FILE: &str = ".hyperport-mod-versions.json";
const MAX_MOD_DOWNLOAD: u64 = 512 * 1024 * 1024;
const MAX_MOD_MEMBER: u64 = 192 * 1024 * 1024;

#[derive(Clone, Copy)]
enum RepoHost {
    GitHub { repo: &'static str },
    GitLab { api_url: &'static str, web_base: &'static str },
    #[allow(dead_code)]
    Gitea { api_base: &'static str, web_base: &'static str },
}

#[derive(Clone, Copy)]
enum InstallKind {
    /// Direct DLL binary saved into `mods/<primary_file>` (or inside zip fallback).
    DirectDll,
    /// Menyoo DX12 clean `mods\` mode: `dxgi.dll` -> `MenyooDX12.dll` + `menyooStuff/`.
    MenyooZip,
    /// Kerosene `mods/` subtree (`ViceHook.dll`, `Kerosene.asi`, `Kerosene/`).
    KeroseneZip,
    /// VISE plugin archive (`plugins/gta6-custom-radio.asi` + `plugins/gta6-custom-radio/`).
    CustomRadioZip,
}

struct ModCatalogEntry {
    id: &'static str,
    title: &'static str,
    detail: &'static str,
    repo_url: &'static str,
    primary_rel: &'static str,
    host: RepoHost,
    install_kind: InstallKind,
}

const MOD_CATALOG: &[ModCatalogEntry] = &[
    ModCatalogEntry {
        id: "worldsmith",
        title: "WorldSmith Trainer VI",
        detail: "Full native C++ story-mode trainer (worldsmith.dll) with teleport, spawn, time/weather & character controls.",
        repo_url: "https://gitlab.com/WorldSmithVI/WorldSmithTrainerVI",
        primary_rel: "worldsmith.dll",
        host: RepoHost::GitLab {
            api_url: "https://gitlab.com/api/v4/projects/WorldSmithVI%2FWorldSmithTrainerVI/releases?per_page=1",
            web_base: "https://gitlab.com/WorldSmithVI/WorldSmithTrainerVI",
        },
        install_kind: InstallKind::DirectDll,
    },
    ModCatalogEntry {
        id: "achievements",
        title: "SumoNoir Achievements",
        detail: "Unlockable native achievements tracker & overlay plugin (Achievements.dll) built cleanly for Hyperport.",
        repo_url: "https://github.com/Sumo1433/SumoNoir-Achievements",
        primary_rel: "Achievements.dll",
        host: RepoHost::GitHub {
            repo: "Sumo1433/SumoNoir-Achievements",
        },
        install_kind: InstallKind::DirectDll,
    },
    ModCatalogEntry {
        id: "menyoo",
        title: "Menyoo DX12",
        detail: "Modular DirectX 12 trainer, overlay & co-op mod installed cleanly in mods\\ mode as MenyooDX12.dll (keeps DXGI safe).",
        repo_url: "https://github.com/joeplenty/menyoo-dx12",
        primary_rel: "MenyooDX12.dll",
        host: RepoHost::GitHub {
            repo: "joeplenty/menyoo-dx12",
        },
        install_kind: InstallKind::MenyooZip,
    },
    ModCatalogEntry {
        id: "kerosene",
        title: "Kerosene",
        detail: "Story-mode ViceHook trainer (ViceHook.dll + Kerosene.asi) with full Vehicle Mod Shop, spawner, outfits & physics tools.",
        repo_url: "https://github.com/ACDevkit/Kerosene",
        primary_rel: "Kerosene.asi",
        host: RepoHost::GitHub {
            repo: "ACDevkit/Kerosene",
        },
        install_kind: InstallKind::KeroseneZip,
    },
    ModCatalogEntry {
        id: "custom-radio",
        title: "GTA 6 Custom Radio Station",
        detail: "Custom radio wheel station (VISE .asi plugin) supporting local music, YouTube playlists, and Plex streams.",
        repo_url: "https://github.com/kunaiss/GTA-6-Custom-Radio-Station",
        primary_rel: "plugins/gta6-custom-radio.asi",
        host: RepoHost::GitHub {
            repo: "kunaiss/GTA-6-Custom-Radio-Station",
        },
        install_kind: InstallKind::CustomRadioZip,
    },
];

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModProgress {
    pub id: String,
    pub message: String,
    pub bytes: u64,
    pub total: Option<u64>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModRepoStatus {
    pub id: String,
    pub title: String,
    pub detail: String,
    pub repo_url: String,
    pub primary_file: String,
    pub installed: bool,
    pub enabled: bool,
    pub installed_version: String,
    pub latest_version: Option<String>,
    pub has_update: bool,
    pub release_url: String,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub error: Option<String>,
}

#[derive(Default, Deserialize, Serialize)]
struct ModVersionState {
    versions: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct ApiReleaseResp {
    tag_name: Option<String>,
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<ApiAssetResp>,
}

#[derive(Deserialize)]
struct ApiAssetResp {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct GitLabReleaseResp {
    tag_name: Option<String>,
    #[serde(rename = "_links")]
    links: Option<GitLabReleaseLinks>,
    assets: Option<GitLabAssets>,
}

#[derive(Deserialize)]
struct GitLabReleaseLinks {
    #[serde(rename = "self")]
    self_url: Option<String>,
}

#[derive(Deserialize)]
struct GitLabAssets {
    #[serde(default)]
    links: Vec<GitLabAssetLink>,
}

#[derive(Deserialize)]
struct GitLabAssetLink {
    name: String,
    url: Option<String>,
    direct_asset_url: Option<String>,
}

fn parse_release_for_host(host: RepoHost, resp_text: &str) -> Result<ApiReleaseResp> {
    match host {
        RepoHost::GitHub { .. } | RepoHost::Gitea { .. } => Ok(serde_json::from_str(resp_text)?),
        RepoHost::GitLab { .. } => {
            let releases: Vec<GitLabReleaseResp> = serde_json::from_str(resp_text)?;
            let first = releases
                .into_iter()
                .next()
                .context("No GitLab release published")?;
            let assets = first
                .assets
                .map(|a| {
                    a.links
                        .into_iter()
                        .filter_map(|link| {
                            let url = link.direct_asset_url.or(link.url)?;
                            Some(ApiAssetResp {
                                name: link.name,
                                browser_download_url: url,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(ApiReleaseResp {
                tag_name: first.tag_name,
                html_url: first.links.and_then(|l| l.self_url),
                assets,
            })
        }
    }
}

fn load_mod_versions(mods_dir: &Path) -> ModVersionState {
    let path = mods_dir.join(MOD_VERSION_STATE_FILE);
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_mod_versions(mods_dir: &Path, state: &ModVersionState) -> Result<()> {
    fs::create_dir_all(mods_dir)?;
    let path = mods_dir.join(MOD_VERSION_STATE_FILE);
    let mut temp = NamedTempFile::new_in(mods_dir)?;
    temp.write_all(serde_json::to_string_pretty(state)?.as_bytes())?;
    temp.as_file().sync_all()?;
    let _ = temp.persist(&path).map_err(|e| anyhow::anyhow!("Saving mod version state: {}", e.error))?;
    Ok(())
}

fn mod_http_client(timeout_secs: u64) -> Result<Client> {
    Ok(Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(timeout_secs))
        .tcp_keepalive(Some(Duration::from_secs(30)))
        .user_agent(concat!("HyperportLauncher/", env!("CARGO_PKG_VERSION")))
        .build()?)
}

fn normalize_version(raw: &str) -> String {
    raw.trim()
        .trim_start_matches("release-")
        .trim_start_matches(['v', 'V'])
        .to_owned()
}

fn version_parts(raw: &str) -> (Vec<u64>, bool) {
    let lower = raw.to_ascii_lowercase();
    let is_pre = lower.contains("-alpha")
        || lower.contains("-beta")
        || lower.contains("-rc")
        || lower.contains(".rc");
    let nums = raw
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<u64>().ok())
        .collect();
    (nums, is_pre)
}

fn is_newer_mod_version(latest: &str, installed: &str) -> bool {
    if installed.is_empty() || installed.eq_ignore_ascii_case("installed") {
        return true;
    }
    let (l_nums, l_pre) = version_parts(latest);
    let (i_nums, i_pre) = version_parts(installed);
    if l_nums.is_empty() || i_nums.is_empty() {
        return normalize_version(latest) != normalize_version(installed);
    }
    match l_nums.cmp(&i_nums) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => !l_pre && i_pre,
    }
}

pub fn is_trusted_mod_url(url: &str) -> bool {
    url.starts_with("https://github.com/")
        || url.starts_with("https://objects.githubusercontent.com/")
        || url.starts_with("https://release-assets.githubusercontent.com/")
        || url.starts_with("https://raw.githubusercontent.com/")
        || url.starts_with("https://gitlab.com/")
        || url.starts_with("https://git.gtahub.st/")
}

fn installed_state(mods_dir: &Path, entry: &ModCatalogEntry, saved: &ModVersionState) -> (bool, bool, String) {
    let active = mods_dir.join(entry.primary_rel);
    let disabled = mods_dir.join(format!("{}.disabled", entry.primary_rel));
    let (installed, enabled) = if active.is_file() {
        (true, true)
    } else if disabled.is_file() {
        (true, false)
    } else {
        (false, true)
    };
    let ver = if installed {
        saved
            .versions
            .get(entry.id)
            .cloned()
            .unwrap_or_else(|| "installed".to_owned())
    } else {
        String::new()
    };
    (installed, enabled, ver)
}

fn status_from_local(mods_dir: &Path, entry: &ModCatalogEntry, saved: &ModVersionState) -> ModRepoStatus {
    let (installed, enabled, installed_version) = installed_state(mods_dir, entry, saved);
    ModRepoStatus {
        id: entry.id.to_owned(),
        title: entry.title.to_owned(),
        detail: entry.detail.to_owned(),
        repo_url: entry.repo_url.to_owned(),
        primary_file: entry.primary_rel.to_owned(),
        installed,
        enabled,
        installed_version,
        latest_version: None,
        has_update: false,
        release_url: format!("{}/releases", entry.repo_url),
        download_url: None,
        asset_name: None,
        error: None,
    }
}

pub fn list_catalog_local(mods_dir: &Path) -> Vec<ModRepoStatus> {
    let saved = load_mod_versions(mods_dir);
    MOD_CATALOG
        .iter()
        .map(|entry| status_from_local(mods_dir, entry, &saved))
        .collect()
}

fn pick_mod_asset<'a>(entry: &ModCatalogEntry, assets: &'a [ApiAssetResp]) -> Option<&'a ApiAssetResp> {
    match entry.id {
        "worldsmith" => assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case("worldsmith.dll"))
            .or_else(|| {
                assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().starts_with("worldsmith-") && a.name.to_ascii_lowercase().ends_with(".zip"))
            }),
        "achievements" => assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case("Achievements.dll"))
            .or_else(|| {
                assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with(".zip"))
            }),
        "menyoo" => assets
            .iter()
            .find(|a| {
                let l = a.name.to_ascii_lowercase();
                l.starts_with("menyoo-dx12-") && l.ends_with(".zip")
            })
            .or_else(|| {
                assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with(".zip") && !a.name.to_ascii_lowercase().contains("online"))
            }),
        "kerosene" => assets
            .iter()
            .find(|a| {
                let l = a.name.to_ascii_lowercase();
                l.starts_with("kerosene-") && l.ends_with("-victory-darner.zip")
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    let l = a.name.to_ascii_lowercase();
                    l.starts_with("kerosene-") && l.ends_with("-larp.zip")
                })
            }),
        "custom-radio" => assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case("GTA6-Custom-Radio.zip"))
            .or_else(|| {
                assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with(".zip"))
            }),
        _ => None,
    }
}

fn check_single_mod(client: &Client, mods_dir: &Path, entry: &ModCatalogEntry, saved: &ModVersionState) -> ModRepoStatus {
    let mut row = status_from_local(mods_dir, entry, saved);
    let (api_url, fallback_release_url) = match entry.host {
        RepoHost::GitHub { repo } => (
            format!("https://api.github.com/repos/{repo}/releases/latest"),
            format!("https://github.com/{repo}/releases"),
        ),
        RepoHost::GitLab { api_url, web_base } => (api_url.to_owned(), format!("{web_base}/-/releases")),
        RepoHost::Gitea { api_base, web_base } => (format!("{api_base}/releases/latest"), format!("{web_base}/releases")),
    };
    let resp_text = match client.get(&api_url).send().and_then(|r| r.error_for_status()).and_then(|r| r.text()) {
        Ok(text) => text,
        Err(err) => {
            row.error = Some(format!("Update check failed: {err}"));
            return row;
        }
    };
    let rel = match parse_release_for_host(entry.host, &resp_text) {
        Ok(parsed) => parsed,
        Err(err) => {
            row.error = Some(format!("Release metadata parse error: {err}"));
            return row;
        }
    };
    let tag = rel.tag_name.unwrap_or_default();
    let latest = normalize_version(&tag);
    if latest.is_empty() {
        row.error = Some("No tagged release found".to_owned());
        return row;
    }
    let asset = pick_mod_asset(entry, &rel.assets);
    row.latest_version = Some(latest.clone());
    row.has_update = row.installed && is_newer_mod_version(&latest, &row.installed_version);
    row.release_url = rel.html_url.unwrap_or(fallback_release_url);
    row.download_url = asset.map(|a| a.browser_download_url.clone());
    row.asset_name = asset.map(|a| a.name.clone());
    if asset.is_none() {
        row.error = Some("No matching Windows x64 package in latest release".to_owned());
    }
    row
}

pub fn check_updates(mods_dir: &Path) -> Result<Vec<ModRepoStatus>> {
    let client = mod_http_client(30)?;
    let saved = load_mod_versions(mods_dir);
    let statuses = std::thread::scope(|scope| {
        let handles: Vec<_> = MOD_CATALOG
            .iter()
            .map(|entry| scope.spawn(|| check_single_mod(&client, mods_dir, entry, &saved)))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|_| ModRepoStatus {
                id: String::new(),
                title: String::new(),
                detail: String::new(),
                repo_url: String::new(),
                primary_file: String::new(),
                installed: false,
                enabled: true,
                installed_version: String::new(),
                latest_version: None,
                has_update: false,
                release_url: String::new(),
                download_url: None,
                asset_name: None,
                error: Some("Mod update check worker panicked".to_owned()),
            }))
            .collect()
    });
    Ok(statuses)
}

fn emit_progress(app: &AppHandle, id: &str, message: &str, bytes: u64, total: Option<u64>) {
    let _ = app.emit(
        "mod-progress",
        ModProgress {
            id: id.to_owned(),
            message: message.to_owned(),
            bytes,
            total,
        },
    );
}

fn download_to_temp(app: &AppHandle, client: &Client, id: &str, mods_dir: &Path, url: &str, label: &str) -> Result<NamedTempFile> {
    emit_progress(app, id, label, 0, None);
    let mut response = client.get(url).send()?.error_for_status()?;
    ensure!(
        is_trusted_mod_url(response.url().as_str()),
        "Mod download redirected to untrusted host: {}",
        response.url()
    );
    let total = response.content_length().filter(|&n| n > 0 && n <= MAX_MOD_DOWNLOAD);
    let mut file = NamedTempFile::new_in(mods_dir)?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut downloaded = 0u64;
    let mut last_emit = Instant::now();
    loop {
        let n = response.read(&mut buf)?;
        if n == 0 {
            break;
        }
        downloaded += n as u64;
        ensure!(downloaded <= MAX_MOD_DOWNLOAD, "Mod download exceeded 512 MiB limit");
        file.write_all(&buf[..n])?;
        if last_emit.elapsed() >= Duration::from_millis(80) {
            emit_progress(app, id, label, downloaded, total);
            last_emit = Instant::now();
        }
    }
    file.as_file().sync_all()?;
    emit_progress(app, id, label, downloaded, total.or(Some(downloaded)));
    Ok(file)
}

fn sanitize_rel_path(raw: &str) -> Result<PathBuf> {
    let normalized = raw.replace('\\', "/");
    ensure!(!normalized.is_empty() && !normalized.contains('\0'), "Invalid archive member path");
    let mut out = PathBuf::new();
    for part in Path::new(&normalized).components() {
        match part {
            Component::Normal(seg) => out.push(seg),
            Component::CurDir => {}
            _ => bail!("Unsafe archive entry path: {raw}"),
        }
    }
    ensure!(!out.as_os_str().is_empty(), "Empty relative path");
    Ok(out)
}

fn write_atomic_reader<R: Read>(dest: &Path, reader: R, preserve_if_exists: bool) -> Result<()> {
    if preserve_if_exists && dest.exists() {
        return Ok(());
    }
    let parent = dest.parent().context("Destination needs parent folder")?;
    fs::create_dir_all(parent)?;
    let mut tmp = NamedTempFile::new_in(parent)?;
    let copied = std::io::copy(&mut reader.take(MAX_MOD_MEMBER + 1), &mut tmp)?;
    ensure!(copied <= MAX_MOD_MEMBER, "Archive member exceeds size limit");
    tmp.as_file().sync_all()?;
    let _ = tmp
        .persist(dest)
        .map_err(|e| anyhow::anyhow!("Writing {}: {}", dest.display(), e.error))?;
    Ok(())
}

fn primary_target_path(mods_dir: &Path, rel: &str) -> PathBuf {
    let disabled = mods_dir.join(format!("{rel}.disabled"));
    let active = mods_dir.join(rel);
    if !active.is_file() && disabled.is_file() {
        disabled
    } else {
        active
    }
}

fn extract_menyoo_archive<R: Read + Seek>(reader: R, mods_dir: &Path) -> Result<()> {
    let mut archive = ZipArchive::new(reader).context("Opening Menyoo DX12 archive")?;
    let mut wrote_dll = false;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let clean = sanitize_rel_path(entry.name())?;
        let norm = clean.to_string_lossy().replace('\\', "/");
        let lower = norm.to_ascii_lowercase();
        if lower == "dxgi.dll" || lower.ends_with("/dxgi.dll") {
            let dest = primary_target_path(mods_dir, "MenyooDX12.dll");
            write_atomic_reader(&dest, &mut entry, false)?;
            wrote_dll = true;
        } else if let Some(pos) = lower.find("menyoostuff/") {
            let sub_rel = &norm[pos..];
            let dest = mods_dir.join(sub_rel);
            let preserve = sub_rel.eq_ignore_ascii_case("menyooStuff/menyooConfig.ini");
            write_atomic_reader(&dest, &mut entry, preserve)?;
        }
    }
    ensure!(wrote_dll, "Menyoo DX12 archive did not contain dxgi.dll");
    Ok(())
}

fn extract_kerosene_archive<R: Read + Seek>(reader: R, mods_dir: &Path) -> Result<()> {
    let mut archive = ZipArchive::new(reader).context("Opening Kerosene archive")?;
    let mut wrote_asi = false;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let clean = sanitize_rel_path(entry.name())?;
        let norm = clean.to_string_lossy().replace('\\', "/");
        let lower = norm.to_ascii_lowercase();
        let Some(pos) = lower.find("mods/") else {
            continue;
        };
        let sub_rel = &norm[pos + "mods/".len()..];
        if sub_rel.is_empty() {
            continue;
        }
        let sub_lower = sub_rel.to_ascii_lowercase();
        let dest = if sub_lower == "kerosene.asi" {
            wrote_asi = true;
            primary_target_path(mods_dir, "Kerosene.asi")
        } else {
            mods_dir.join(sub_rel)
        };
        let preserve = sub_lower.ends_with(".ini");
        write_atomic_reader(&dest, &mut entry, preserve)?;
    }
    ensure!(wrote_asi, "Kerosene archive did not contain mods/Kerosene.asi");
    Ok(())
}

fn extract_custom_radio_archive<R: Read + Seek>(reader: R, mods_dir: &Path) -> Result<()> {
    let mut archive = ZipArchive::new(reader).context("Opening GTA 6 Custom Radio archive")?;
    let mut wrote_asi = false;
    let plugins_dir = mods_dir.join("plugins");
    let data_dir = plugins_dir.join("gta6-custom-radio");
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let clean = sanitize_rel_path(entry.name())?;
        let norm = clean.to_string_lossy().replace('\\', "/");
        let lower = norm.to_ascii_lowercase();
        if let Some(pos) = lower.find("plugins/gta6-custom-radio.asi")
            && pos + "plugins/gta6-custom-radio.asi".len() == lower.len()
        {
            let dest = primary_target_path(mods_dir, "plugins/gta6-custom-radio.asi");
            write_atomic_reader(&dest, &mut entry, false)?;
            wrote_asi = true;
        } else if let Some(pos) = lower.find("plugins/gta6-custom-radio/") {
            let sub_rel = &norm[pos + "plugins/".len()..];
            let sub_lower = sub_rel.to_ascii_lowercase();
            let dest = plugins_dir.join(sub_rel);
            let preserve = sub_lower.ends_with("/radio.ini")
                || sub_lower.ends_with("/youtube.txt")
                || sub_lower.contains("/music/")
                || sub_lower.contains("/radio-menu-theme/");
            write_atomic_reader(&dest, &mut entry, preserve)?;
        } else {
            let tail = norm.rsplit('/').next().unwrap_or(&norm);
            if matches!(
                tail.to_ascii_lowercase().as_str(),
                "readme.txt" | "license-nativeui.txt" | "license-minhook.txt" | "source.txt"
            ) {
                write_atomic_reader(&data_dir.join(tail), &mut entry, false)?;
            }
        }
    }
    ensure!(wrote_asi, "Custom Radio archive did not contain plugins/gta6-custom-radio.asi");
    Ok(())
}

fn extract_direct_dll<R: Read + Seek>(mut file: R, is_zip: bool, mods_dir: &Path, target_rel: &str) -> Result<()> {
    let dest = primary_target_path(mods_dir, target_rel);
    if is_zip {
        let mut archive = ZipArchive::new(file).context("Opening mod ZIP archive")?;
        let wanted_name = Path::new(target_rel)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(target_rel);
        let mut found = None;
        for i in 0..archive.len() {
            if let Ok(entry) = archive.by_index(i)
                && !entry.is_dir()
            {
                let tail = entry.name().replace('\\', "/");
                let tail_name = tail.rsplit('/').next().unwrap_or(&tail);
                if tail_name.eq_ignore_ascii_case(wanted_name) {
                    found = Some(i);
                    break;
                }
            }
        }
        let idx = found.with_context(|| format!("Archive missing {wanted_name}"))?;
        let mut entry = archive.by_index(idx)?;
        write_atomic_reader(&dest, &mut entry, false)
    } else {
        file.seek(SeekFrom::Start(0))?;
        write_atomic_reader(&dest, file, false)
    }
}

pub fn install_or_update(
    app: &AppHandle,
    mods_dir: &Path,
    id: &str,
    version: &str,
    download_url: &str,
) -> Result<()> {
    let entry = MOD_CATALOG
        .iter()
        .find(|e| e.id == id)
        .with_context(|| format!("Unknown mod repository entry: {id}"))?;
    ensure!(
        is_trusted_mod_url(download_url),
        "Refused untrusted mod download URL: {download_url}"
    );
    fs::create_dir_all(mods_dir)?;
    let client = mod_http_client(600)?;
    let label = format!("Downloading {} v{}", entry.title, normalize_version(version));
    let mut temp = download_to_temp(app, &client, id, mods_dir, download_url, &label)?;
    emit_progress(app, id, "Installing verified mod files...", 0, None);

    let lower_url = download_url.to_ascii_lowercase();
    let is_zip = lower_url.split('?').next().unwrap_or("").ends_with(".zip");
    match entry.install_kind {
        InstallKind::DirectDll => extract_direct_dll(temp.as_file_mut(), is_zip, mods_dir, entry.primary_rel)?,
        InstallKind::MenyooZip => {
            temp.as_file().seek(SeekFrom::Start(0))?;
            extract_menyoo_archive(temp.as_file_mut(), mods_dir)?;
        }
        InstallKind::KeroseneZip => {
            temp.as_file().seek(SeekFrom::Start(0))?;
            extract_kerosene_archive(temp.as_file_mut(), mods_dir)?;
        }
        InstallKind::CustomRadioZip => {
            temp.as_file().seek(SeekFrom::Start(0))?;
            extract_custom_radio_archive(temp.as_file_mut(), mods_dir)?;
        }
    }

    let mut state = load_mod_versions(mods_dir);
    state.versions.insert(id.to_owned(), normalize_version(version));
    save_mod_versions(mods_dir, &state)?;
    emit_progress(app, id, "Installed", 1, Some(1));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn make_zip(entries: &[(&str, &[u8])]) -> Cursor<Vec<u8>> {
        let buf = Vec::new();
        let mut zw = ZipWriter::new(Cursor::new(buf));
        let opts = SimpleFileOptions::default();
        for (name, data) in entries {
            zw.start_file(*name, opts).unwrap();
            zw.write_all(data).unwrap();
        }
        let cursor = zw.finish().unwrap();
        Cursor::new(cursor.into_inner())
    }

    #[test]
    fn trusted_mod_hosts_allow_only_expected_domains() {
        assert!(is_trusted_mod_url("https://github.com/ACDevkit/Kerosene/releases/download/v0.11.1/a.zip"));
        assert!(is_trusted_mod_url("https://release-assets.githubusercontent.com/some/file.zip"));
        assert!(is_trusted_mod_url("https://git.gtahub.st/WorldSmith/WorldSmithTrainerVI/releases/download/v1/worldsmith.dll"));
        assert!(!is_trusted_mod_url("http://github.com/evil/mod.dll"));
        assert!(!is_trusted_mod_url("https://example.com/mod.zip"));
    }

    #[test]
    fn menyoo_installs_cleanly_as_menyoodx12_and_preserves_ini() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("menyooStuff")).unwrap();
        fs::write(dir.path().join("menyooStuff/menyooConfig.ini"), b"user=1").unwrap();

        let z = make_zip(&[
            ("dxgi.dll", b"MENYOO-BIN"),
            ("menyooStuff/menyooConfig.ini", b"default=0"),
            ("menyooStuff/Cards/car.png", b"PNG"),
        ]);
        extract_menyoo_archive(z, dir.path()).unwrap();

        assert_eq!(fs::read(dir.path().join("MenyooDX12.dll")).unwrap(), b"MENYOO-BIN");
        assert!(!dir.path().join("dxgi.dll").exists());
        assert_eq!(fs::read(dir.path().join("menyooStuff/menyooConfig.ini")).unwrap(), b"user=1");
        assert_eq!(fs::read(dir.path().join("menyooStuff/Cards/car.png")).unwrap(), b"PNG");
    }

    #[test]
    fn kerosene_extracts_mods_tree_without_runtime_proxies_and_preserves_ini() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("Kerosene")).unwrap();
        fs::write(dir.path().join("Kerosene/kerosene.ini"), b"keep=1").unwrap();

        let z = make_zip(&[
            ("bin/xinput1_4.dll", b"SKIP-ME"),
            ("mods/ViceHook.dll", b"VH"),
            ("mods/Kerosene.asi", b"KERO"),
            ("mods/Kerosene/kerosene.ini", b"overwrite=0"),
            ("mods/Kerosene/vehicles.dat", b"VEH"),
        ]);
        extract_kerosene_archive(z, dir.path()).unwrap();

        assert!(!dir.path().join("bin").exists());
        assert_eq!(fs::read(dir.path().join("ViceHook.dll")).unwrap(), b"VH");
        assert_eq!(fs::read(dir.path().join("Kerosene.asi")).unwrap(), b"KERO");
        assert_eq!(fs::read(dir.path().join("Kerosene/kerosene.ini")).unwrap(), b"keep=1");
        assert_eq!(fs::read(dir.path().join("Kerosene/vehicles.dat")).unwrap(), b"VEH");
    }

    #[test]
    fn custom_radio_extracts_plugins_and_preserves_user_playlists() {
        let dir = tempfile::tempdir().unwrap();
        let user_data = dir.path().join("plugins/gta6-custom-radio");
        fs::create_dir_all(&user_data).unwrap();
        fs::write(user_data.join("radio.ini"), b"station=ZetraFM").unwrap();
        fs::write(user_data.join("youtube.txt"), b"https://example.invalid").unwrap();

        let z = make_zip(&[
            ("plugins/gta6-custom-radio.asi", b"RADIO-ASI"),
            ("plugins/gta6-custom-radio/radio.ini", b"default"),
            ("plugins/gta6-custom-radio/youtube.txt", b"default"),
            ("plugins/gta6-custom-radio/fonts/Barlow-SemiBold.ttf", b"FONT"),
            ("README.txt", b"DOCS"),
        ]);
        extract_custom_radio_archive(z, dir.path()).unwrap();

        assert_eq!(fs::read(dir.path().join("plugins/gta6-custom-radio.asi")).unwrap(), b"RADIO-ASI");
        assert_eq!(fs::read(user_data.join("radio.ini")).unwrap(), b"station=ZetraFM");
        assert_eq!(fs::read(user_data.join("youtube.txt")).unwrap(), b"https://example.invalid");
        assert_eq!(fs::read(user_data.join("fonts/Barlow-SemiBold.ttf")).unwrap(), b"FONT");
        assert_eq!(fs::read(user_data.join("README.txt")).unwrap(), b"DOCS");
    }

    #[test]
    fn gitlab_worldsmith_release_parses_and_trusts_gitlab_urls() {
        assert!(is_trusted_mod_url("https://gitlab.com/WorldSmithVI/WorldSmithTrainerVI/-/releases/v2026.12.11/downloads/worldsmith.dll"));
        assert!(is_trusted_mod_url("https://gitlab.com/-/project/90143174/uploads/e9bff3d63ecaec2eba5f00f9616af955/worldsmith.dll"));
        assert!(!is_trusted_mod_url("https://gitlab.com.evil.example/worldsmith.dll"));

        let sample = r#"[{
            "tag_name": "v2026.12.11",
            "_links": { "self": "https://gitlab.com/WorldSmithVI/WorldSmithTrainerVI/-/releases/v2026.12.11" },
            "assets": {
                "links": [
                    {
                        "name": "worldsmith.dll",
                        "url": "https://gitlab.com/-/project/90143174/uploads/e9bff3d63ecaec2eba5f00f9616af955/worldsmith.dll",
                        "direct_asset_url": "https://gitlab.com/WorldSmithVI/WorldSmithTrainerVI/-/releases/v2026.12.11/downloads/worldsmith.dll"
                    }
                ]
            }
        }]"#;
        let worldsmith = MOD_CATALOG.iter().find(|m| m.id == "worldsmith").unwrap();
        let parsed = parse_release_for_host(worldsmith.host, sample).unwrap();
        assert_eq!(parsed.tag_name.as_deref(), Some("v2026.12.11"));
        assert_eq!(parsed.html_url.as_deref(), Some("https://gitlab.com/WorldSmithVI/WorldSmithTrainerVI/-/releases/v2026.12.11"));
        let picked = pick_mod_asset(worldsmith, &parsed.assets).unwrap();
        assert_eq!(picked.name, "worldsmith.dll");
        assert!(is_trusted_mod_url(&picked.browser_download_url));
    }
}
