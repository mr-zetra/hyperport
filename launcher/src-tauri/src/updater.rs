use std::{
    cmp::Ordering,
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use reqwest::blocking::Client;
use serde::{Deserialize, Deserializer, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};
use tempfile::NamedTempFile;
use zip::ZipArchive;

use crate::{config::Config, process};

pub const REPO: &str = "mr-zetra/hyperport";
pub const GTAHUB_REPO: &str = "zetra_x/hyperport";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    GitHub,
    Gtahub,
    Server { base: String, env: String },
}

impl Source {
    fn name(&self) -> String {
        match self {
            Self::GitHub => "GitHub".to_owned(),
            Self::Gtahub => "GTAHub Mirror".to_owned(),
            Self::Server { env, .. } => format!("Hyperport Server ({env})"),
        }
    }

    fn releases_api(&self) -> String {
        match self {
            Self::GitHub => format!("https://api.github.com/repos/{REPO}/releases?per_page=25"),
            Self::Gtahub => format!("https://git.gtahub.st/api/v1/repos/{GTAHUB_REPO}/releases?limit=25"),
            Self::Server { base, env } => {
                format!("{}/api/v1/{}/releases", base.trim_end_matches('/'), env)
            }
        }
    }

    fn latest_page(&self) -> String {
        match self {
            Self::GitHub => format!("https://github.com/{REPO}/releases/latest"),
            Self::Gtahub => format!("https://git.gtahub.st/{GTAHUB_REPO}/releases"),
            Self::Server { base, .. } => format!("{}/#downloads", base.trim_end_matches('/')),
        }
    }

    fn releases_page(&self) -> String {
        match self {
            Self::GitHub => format!("https://github.com/{REPO}/releases"),
            Self::Gtahub => format!("https://git.gtahub.st/{GTAHUB_REPO}/releases"),
            Self::Server { base, .. } => format!("{}/#downloads", base.trim_end_matches('/')),
        }
    }
}
pub const ASSET_NAME: &str = "Hyperport-win64.zip";
pub const CHECKSUMS_NAME: &str = "SHA256SUMS.txt";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

const MAX_RELEASE_ZIP: u64 = 256 * 1024 * 1024;
const MAX_RELEASE_MEMBER: u64 = 128 * 1024 * 1024;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviousRelease {
    pub version: String,
    pub tag: String,
    pub name: String,
    pub release_url: String,
    pub asset_url: String,
    pub asset_size: u64,
    pub checksums_url: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseTrack {
    pub version: String,
    pub tag: String,
    pub release_name: String,
    pub release_url: String,
    pub update_available: bool,
    pub is_tester: bool,
    pub notes: String,
    pub launcher_notes: Vec<String>,
    pub client_notes: Vec<String>,
    pub fixes: Vec<String>,
    pub contributors: Vec<String>,
    pub asset_url: Option<String>,
    pub asset_size: Option<u64>,
    pub checksums_url: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub client_version: Option<String>,
    pub latest_version: String,
    pub latest_stable_version: Option<String>,
    pub latest_stable_url: Option<String>,
    pub latest_rc_version: Option<String>,
    pub latest_rc_url: Option<String>,
    pub channel: String,
    pub update_available: bool,
    pub is_tester: bool,
    pub release_name: String,
    pub release_url: String,
    pub notes: String,
    pub launcher_notes: Vec<String>,
    pub client_notes: Vec<String>,
    pub fixes: Vec<String>,
    pub contributors: Vec<String>,
    pub stable_release: Option<ReleaseTrack>,
    pub rc_release: Option<ReleaseTrack>,
    pub asset_url: Option<String>,
    pub asset_size: Option<u64>,
    pub checksums_url: Option<String>,
    /// Eligible older stable releases users can roll back to from Game & Paths -> Previous versions.
    pub previous_releases: Vec<PreviousRelease>,
    /// Which release host this came from ("GitHub").
    pub source: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub stage: String,
    pub message: String,
    pub bytes: u64,
    pub total: Option<u64>,
}

fn null_to_default<'de, D, T>(deserializer: D) -> std::result::Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Clone, Deserialize)]
struct GitHubRelease {
    #[serde(default, deserialize_with = "null_to_default")]
    tag_name: String,
    #[serde(default, deserialize_with = "null_to_default")]
    name: String,
    #[serde(default, deserialize_with = "null_to_default")]
    body: String,
    #[serde(default, deserialize_with = "null_to_default")]
    html_url: String,
    #[serde(default, deserialize_with = "null_to_default")]
    prerelease: bool,
    #[serde(default, deserialize_with = "null_to_default")]
    draft: bool,
    #[serde(default, deserialize_with = "null_to_default")]
    assets: Vec<GitHubAsset>,
}

#[derive(Clone, Deserialize)]
struct GitHubAsset {
    #[serde(default, deserialize_with = "null_to_default")]
    name: String,
    #[serde(default, deserialize_with = "null_to_default")]
    browser_download_url: String,
    #[serde(default, deserialize_with = "null_to_default")]
    size: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct SemVer {
    major: u64,
    minor: u64,
    patch: u64,
    pre: String,
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => compare_prerelease(&self.pre, &other.pre),
            })
    }
}

/// Orders two non-empty pre-release strings by SemVer 2.0.0 rule 11.4:
/// dot-separated identifiers are compared left to right, numeric identifiers
/// compare by value (so `beta.2 < beta.10`), numeric identifiers sort below
/// alphanumeric ones, alphanumeric identifiers compare in ASCII order, and
/// when one list is a prefix of the other the shorter list sorts first
/// (`alpha < alpha.1`).
fn compare_prerelease(a: &str, b: &str) -> Ordering {
    let mut left = a.split('.');
    let mut right = b.split('.');
    loop {
        match (left.next(), right.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let ord = compare_identifier(x, y);
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

fn compare_identifier(a: &str, b: &str) -> Ordering {
    let numeric = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    match (numeric(a), numeric(b)) {
        (true, true) => {
            // Compare by value without parsing, so arbitrarily long numbers
            // cannot overflow. Leading zeros are not valid SemVer, but if a
            // tag has them they are ignored for the value and only break ties,
            // which keeps `Ord` consistent with the derived `Eq`.
            let x = a.trim_start_matches('0');
            let y = b.trim_start_matches('0');
            x.len()
                .cmp(&y.len())
                .then_with(|| x.cmp(y))
                .then_with(|| a.cmp(b))
        }
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => a.cmp(b),
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn parse_semver(raw: &str) -> Option<SemVer> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    // Build metadata (`+...`) carries no precedence in SemVer, so drop it.
    let stripped = stripped.split_once('+').map_or(stripped, |(v, _)| v);
    let (core, pre) = match stripped.split_once('-') {
        Some((c, p)) => {
            let lower = p.to_ascii_lowercase();
            let normalized = if let Some(digits) = lower
                .strip_prefix("rc")
                .filter(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()))
            {
                format!("rc.{digits}")
            } else {
                p.to_owned()
            };
            (c, normalized)
        }
        None => (stripped, String::new()),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(SemVer {
        major,
        minor,
        patch,
        pre,
    })
}

pub fn is_newer(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

fn parse_checksum(contents: &str, filename: &str) -> Option<String> {
    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next().unwrap_or("").trim_start_matches('*');
        if hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
            && (name.eq_ignore_ascii_case(filename)
                || Path::new(name)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(filename)))
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn url_host(url: &str) -> Option<&str> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    rest.split('/').next().filter(|h| !h.is_empty())
}

fn allowed_update_url(url: &str) -> bool {
    if let Some(rest) = url.strip_prefix("https://") {
        let host = rest.split('/').next().unwrap_or("");
        return matches!(
            host,
            "api.github.com"
                | "github.com"
                | "objects.githubusercontent.com"
                | "release-assets.githubusercontent.com"
                | "uploads.github.com"
                | "git.gtahub.st"
                | "fr3.plugged.host"
                | "fr3.plugged.host:43840"
                | "51.159.118.250"
                | "51.159.118.250:43840"
        );
    }
    if let Some(host) = url.strip_prefix("http://").and_then(|r| r.split('/').next()) {
        return matches!(
            host,
            "fr3.plugged.host:43840" | "51.159.118.250:43840" | "127.0.0.1:43840" | "localhost:43840"
        );
    }
    false
}

fn allowed_update_url_with_server(url: &str, custom_server: Option<&str>) -> bool {
    if allowed_update_url(url) {
        return true;
    }
    if let (Some(u_host), Some(srv)) = (url_host(url), custom_server.and_then(url_host)) {
        return u_host.eq_ignore_ascii_case(srv);
    }
    false
}

fn http_client(timeout: Duration) -> Result<Client> {
    Client::builder()
        .connect_timeout(Duration::from_secs(12))
        .timeout(timeout)
        .tcp_keepalive(Some(Duration::from_secs(30)))
        .pool_idle_timeout(Some(Duration::from_secs(30)))
        .user_agent(format!("HyperportLauncher/{CURRENT_VERSION}"))
        .build()
        .context("Creating HTTP client for updater")
}

fn send_with_retry(build: impl Fn() -> reqwest::blocking::RequestBuilder) -> Result<reqwest::blocking::Response> {
    match build().send() {
        Ok(resp) => Ok(resp),
        Err(_first) => {
            std::thread::sleep(Duration::from_millis(350));
            build().send().context("Network request failed after retry")
        }
    }
}

/// Remove any `.old` / `.new` launcher artifact left behind by a previous self-update.
pub fn cleanup_old_launcher() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let old = append_suffix(&exe, ".old");
    if old.is_file() {
        let _ = fs::remove_file(&old);
    }
    let staged = append_suffix(&exe, ".new");
    if staged.is_file() {
        let _ = fs::remove_file(&staged);
    }
}

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

#[derive(Default)]
struct ParsedNotes {
    launcher_notes: Vec<String>,
    client_notes: Vec<String>,
    fixes: Vec<String>,
    contributors: Vec<String>,
}

fn parse_release_notes(body: &str) -> ParsedNotes {
    #[derive(Clone, Copy)]
    enum Section {
        None,
        Launcher,
        Client,
        Fixes,
        Contributors,
    }
    let mut parsed = ParsedNotes::default();
    let mut section = Section::None;
    for raw_line in body.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(heading) = trimmed.strip_prefix('#') {
            let clean = heading.trim_start_matches('#').trim().to_ascii_lowercase();
            section = if clean.contains("launcher") {
                Section::Launcher
            } else if clean.contains("client") || clean.contains("runtime") || clean.contains("engine") {
                Section::Client
            } else if clean.contains("fix") || clean.contains("bug") || clean.contains("optimi") {
                Section::Fixes
            } else if clean.contains("contributor") || clean.contains("credit") || clean.contains("author") {
                Section::Contributors
            } else {
                Section::None
            };
            continue;
        }
        let item = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("• "))
            .map(str::trim);
        let Some(text) = item.filter(|s| !s.is_empty()) else {
            continue;
        };
        match section {
            Section::Launcher => parsed.launcher_notes.push(text.to_owned()),
            Section::Client => parsed.client_notes.push(text.to_owned()),
            Section::Fixes => parsed.fixes.push(text.to_owned()),
            Section::Contributors => parsed.contributors.push(text.to_owned()),
            Section::None => {}
        }
    }
    parsed
}

fn normalize_channel(channel: &str) -> &'static str {
    if channel.trim().eq_ignore_ascii_case("rc") {
        "rc"
    } else {
        "stable"
    }
}

fn pick_stable_release(releases: &[GitHubRelease]) -> Option<&GitHubRelease> {
    releases
        .iter()
        .filter(|r| !r.draft && !r.prerelease && parse_semver(&r.tag_name).is_some())
        .max_by(|a, b| parse_semver(&a.tag_name).cmp(&parse_semver(&b.tag_name)))
}

fn pick_rc_prerelease(releases: &[GitHubRelease]) -> Option<&GitHubRelease> {
    releases
        .iter()
        .filter(|r| !r.draft && r.prerelease)
        .filter(|r| {
            let Some(ver) = parse_semver(&r.tag_name) else {
                return false;
            };
            let pre = ver.pre.to_ascii_lowercase();
            pre.starts_with("rc.") || pre == "rc" || pre.starts_with("rc")
        })
        .max_by(|a, b| parse_semver(&a.tag_name).cmp(&parse_semver(&b.tag_name)))
}

fn pick_rc_release(releases: Vec<GitHubRelease>) -> Option<GitHubRelease> {
    releases
        .into_iter()
        .filter(|r| !r.draft && parse_semver(&r.tag_name).is_some())
        .filter(|r| {
            let Some(ver) = parse_semver(&r.tag_name) else {
                return false;
            };
            if !r.prerelease || ver.pre.is_empty() {
                return true;
            }
            let pre = ver.pre.to_ascii_lowercase();
            pre.starts_with("rc.") || pre == "rc" || pre.starts_with("rc")
        })
        .max_by(|a, b| parse_semver(&a.tag_name).cmp(&parse_semver(&b.tag_name)))
}

fn strip_v_tag(tag: &str) -> String {
    tag.trim().trim_start_matches(['v', 'V']).to_owned()
}

/// Check Hyperport Server, GitHub (`mr-zetra/hyperport`), and GTAHub Mirror (`zetra_x/hyperport`).
pub fn check(channel: &str, client_version: Option<&str>) -> Result<UpdateInfo> {
    check_with_server(channel, client_version, "main", "")
}

pub fn check_with_server(
    channel: &str,
    client_version: Option<&str>,
    server_env: &str,
    custom_server_url: &str,
) -> Result<UpdateInfo> {
    let channel = normalize_channel(channel);
    let env_name = crate::server_sync::normalize_server_env(server_env).to_owned();
    let bases = crate::server_sync::resolve_server_bases(custom_server_url);

    let mut errors = Vec::new();
    for base in &bases {
        let src = Source::Server {
            base: base.clone(),
            env: env_name.clone(),
        };
        match check_source(&src, channel, client_version, Some(base.as_str())) {
            Ok(info) if !info.latest_version.is_empty() || info.stable_release.is_some() || info.rc_release.is_some() => {
                return Ok(info);
            }
            Ok(_) => {}
            Err(err) => errors.push(format!("Server ({base}): {err:#}")),
        }
    }

    let custom_ref = (!custom_server_url.trim().is_empty()).then_some(custom_server_url.trim());
    match check_source(&Source::GitHub, channel, client_version, custom_ref) {
        Ok(mut info) => {
            if !errors.is_empty() {
                // Server might simply not mirror releases yet; GitHub succeeded cleanly.
                let _ = errors;
            }
            if info.source == "GitHub" {
                info.source = "GitHub + Server".to_owned();
            }
            return Ok(info);
        }
        Err(err) => errors.push(format!("GitHub: {err:#}")),
    }

    match check_source(&Source::Gtahub, channel, client_version, custom_ref) {
        Ok(info) => return Ok(info),
        Err(err) => errors.push(format!("GTAHub Mirror: {err:#}")),
    }

    Err(anyhow!(
        "Could not check Hyperport Server, GitHub ({REPO}), or GTAHub ({GTAHUB_REPO}) for updates: {}",
        errors.join(" | ")
    ))
}

fn collect_previous_releases(list: &[GitHubRelease], current_ver: &str, latest_stable: Option<&str>) -> Vec<PreviousRelease> {
    let cur_sem = parse_semver(current_ver);
    let latest_sem = latest_stable.and_then(parse_semver);
    let mut rows: Vec<(SemVer, PreviousRelease)> = list
        .iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let sem = parse_semver(&r.tag_name)?;
            let older_than_latest = latest_sem.as_ref().is_some_and(|l| sem < *l);
            let older_than_cur = cur_sem.as_ref().is_some_and(|c| sem < *c);
            if !r.prerelease && !older_than_latest && !older_than_cur {
                return None;
            }
            let asset = r.assets.iter().find(|a| a.name.eq_ignore_ascii_case(ASSET_NAME))?;
            let sums = r.assets.iter().find(|a| a.name.eq_ignore_ascii_case(CHECKSUMS_NAME))?;
            if !allowed_update_url(&asset.browser_download_url) || !allowed_update_url(&sums.browser_download_url) {
                return None;
            }
            let version = strip_v_tag(&r.tag_name);
            let item = PreviousRelease {
                version: version.clone(),
                tag: r.tag_name.clone(),
                name: if r.name.trim().is_empty() { format!("Hyperport v{version}") } else { r.name.clone() },
                release_url: r.html_url.clone(),
                asset_url: asset.browser_download_url.clone(),
                asset_size: asset.size,
                checksums_url: sums.browser_download_url.clone(),
            };
            Some((sem, item))
        })
        .collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0));
    rows.into_iter().map(|(_, item)| item).collect()
}

fn build_release_track(
    rel: &GitHubRelease,
    fallback_url: String,
    local_client: Option<&str>,
) -> ReleaseTrack {
    let version = strip_v_tag(&rel.tag_name);
    let asset = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(ASSET_NAME));
    let checksums = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(CHECKSUMS_NAME));
    let launcher_behind = is_newer(CURRENT_VERSION, &version);
    let client_behind = local_client.is_some_and(|cv| is_newer(cv, &version));
    let update_available = (launcher_behind || client_behind) && asset.is_some();
    let is_tester = !update_available
        && (is_newer(&version, CURRENT_VERSION)
            || local_client.is_some_and(|cv| is_newer(&version, cv)));
    let parsed_notes = parse_release_notes(&rel.body);
    ReleaseTrack {
        version,
        tag: rel.tag_name.clone(),
        release_name: if rel.name.trim().is_empty() {
            rel.tag_name.clone()
        } else {
            rel.name.clone()
        },
        release_url: if rel.html_url.is_empty() {
            fallback_url
        } else {
            rel.html_url.clone()
        },
        update_available,
        is_tester,
        notes: rel.body.clone(),
        launcher_notes: parsed_notes.launcher_notes,
        client_notes: parsed_notes.client_notes,
        fixes: parsed_notes.fixes,
        contributors: parsed_notes.contributors,
        asset_url: asset.map(|a| a.browser_download_url.clone()),
        asset_size: asset.map(|a| a.size),
        checksums_url: checksums.map(|a| a.browser_download_url.clone()),
    }
}

fn check_source(
    source: &Source,
    channel: &'static str,
    client_version: Option<&str>,
    custom_server: Option<&str>,
) -> Result<UpdateInfo> {
    let _ = custom_server;
    let url = source.releases_api();
    let client = http_client(Duration::from_secs(12))?;
    let name = source.name();
    let response = send_with_retry(|| {
        client
            .get(&url)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
    })
    .with_context(|| format!("Checking {name} for Hyperport updates"))?;
    let local_client = client_version.map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
    let no_release = |msg: String,
                      latest_stable_version: Option<String>,
                      latest_stable_url: Option<String>,
                      latest_rc_version: Option<String>,
                      latest_rc_url: Option<String>,
                      stable_release: Option<ReleaseTrack>,
                      rc_release: Option<ReleaseTrack>| UpdateInfo {
        current_version: CURRENT_VERSION.to_owned(),
        client_version: local_client.clone(),
        latest_version: String::new(),
        latest_stable_version,
        latest_stable_url,
        latest_rc_version,
        latest_rc_url,
        channel: channel.to_owned(),
        update_available: false,
        is_tester: true,
        release_name: format!("Local / Tester Build v{CURRENT_VERSION}"),
        release_url: if channel == "rc" {
            source.releases_page()
        } else {
            source.latest_page()
        },
        notes: msg,
        launcher_notes: Vec::new(),
        client_notes: Vec::new(),
        fixes: Vec::new(),
        contributors: vec!["Zetra (mr-zetra)".to_owned()],
        stable_release,
        rc_release,
        asset_url: None,
        asset_size: None,
        checksums_url: None,
        previous_releases: Vec::new(),
        source: name.clone(),
    };
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(no_release(
            format!(
                "No published GitHub release exists on {REPO} yet. You are running a local tester build (Launcher v{CURRENT_VERSION}{}).",
                local_client
                    .as_deref()
                    .map(|v| format!(", Client v{v}"))
                    .unwrap_or_default()
            ),
            None,
            None,
            None,
            None,
            None,
            None,
        ));
    }
    ensure!(
        response.status().is_success(),
        "{name} returned HTTP {}",
        response.status()
    );
    let body = response
        .text()
        .with_context(|| format!("Reading the {name} release response"))?;
    let list: Vec<GitHubRelease> = serde_json::from_str(&body)
        .with_context(|| format!("Parsing the {name} release list"))?;
    let stable_rel = pick_stable_release(&list);
    let latest_stable_version = stable_rel.map(|r| strip_v_tag(&r.tag_name));
    let latest_stable_url = stable_rel
        .map(|r| if r.html_url.is_empty() { source.latest_page() } else { r.html_url.clone() });
    let rc_rel = pick_rc_prerelease(&list);
    let latest_rc_version = rc_rel.map(|r| strip_v_tag(&r.tag_name));
    let latest_rc_url = rc_rel
        .map(|r| if r.html_url.is_empty() { source.releases_page() } else { r.html_url.clone() });
    let stable_release =
        stable_rel.map(|r| build_release_track(r, source.latest_page(), local_client.as_deref()));
    let rc_release =
        rc_rel.map(|r| build_release_track(r, source.releases_page(), local_client.as_deref()));
    let previous_releases = collect_previous_releases(&list, CURRENT_VERSION, latest_stable_version.as_deref());

    let release = if channel == "rc" {
        pick_rc_release(list)
    } else {
        pick_stable_release(&list).cloned()
    };
    let Some(release) = release else {
        return Ok(no_release(
            format!(
                "No {channel} releases are published on {REPO} yet. You are running a local tester build (Launcher v{CURRENT_VERSION})."
            ),
            latest_stable_version,
            latest_stable_url,
            latest_rc_version,
            latest_rc_url,
            stable_release,
            rc_release,
        ));
    };
    let chosen = build_release_track(
        &release,
        if channel == "rc" {
            source.releases_page()
        } else {
            source.latest_page()
        },
        local_client.as_deref(),
    );

    Ok(UpdateInfo {
        current_version: CURRENT_VERSION.to_owned(),
        client_version: local_client,
        latest_version: chosen.version,
        latest_stable_version,
        latest_stable_url,
        latest_rc_version,
        latest_rc_url,
        channel: channel.to_owned(),
        update_available: chosen.update_available,
        is_tester: chosen.is_tester,
        release_name: chosen.release_name,
        release_url: chosen.release_url,
        notes: chosen.notes,
        launcher_notes: chosen.launcher_notes,
        client_notes: chosen.client_notes,
        fixes: chosen.fixes,
        contributors: chosen.contributors,
        stable_release,
        rc_release,
        asset_url: chosen.asset_url,
        asset_size: chosen.asset_size,
        checksums_url: chosen.checksums_url,
        previous_releases,
        source: name,
    })
}

fn emit_progress(app: &AppHandle, stage: &str, message: impl Into<String>, bytes: u64, total: Option<u64>) {
    let _ = app.emit(
        "update-progress",
        UpdateProgress {
            stage: stage.to_owned(),
            message: message.into(),
            bytes,
            total,
        },
    );
}

fn download_verified_zip(
    app: &AppHandle,
    client: &Client,
    info: &UpdateInfo,
    dir: &Path,
) -> Result<NamedTempFile> {
    let asset_url = info
        .asset_url
        .as_deref()
        .with_context(|| format!("Release is missing {ASSET_NAME}"))?;
    ensure!(
        allowed_update_url_with_server(asset_url, Some(asset_url).filter(|_u| info.source.contains("Server"))),
        "Refusing download from an unknown host"
    );

    let checksums_url = info
        .checksums_url
        .as_deref()
        .context("Release is missing SHA256SUMS.txt — cannot verify update integrity")?;
    ensure!(
        allowed_update_url_with_server(checksums_url, Some(checksums_url).filter(|_u| info.source.contains("Server"))),
        "Refusing checksums from an unknown host"
    );

    emit_progress(
        app,
        "checking",
        format!("Fetching checksums for v{}…", info.latest_version),
        0,
        info.asset_size,
    );
    let sums_resp = client
        .get(checksums_url)
        .send()
        .context("Downloading SHA256SUMS.txt")?;
    ensure!(
        sums_resp.status().is_success(),
        "SHA256SUMS.txt download returned HTTP {}",
        sums_resp.status()
    );
    let sums_text = sums_resp.text().context("Reading SHA256SUMS.txt")?;
    let expected_hash = parse_checksum(&sums_text, ASSET_NAME)
        .with_context(|| format!("SHA256SUMS.txt did not contain a SHA-256 entry for {ASSET_NAME}"))?;

    emit_progress(
        app,
        "downloading",
        format!("Downloading HYPERPORT v{}…", info.latest_version),
        0,
        info.asset_size,
    );
    let mut response = client
        .get(asset_url)
        .send()
        .with_context(|| format!("Downloading {ASSET_NAME}"))?;
    ensure!(
        response.status().is_success(),
        "Update download returned HTTP {}",
        response.status()
    );
    let total = response.content_length().or(info.asset_size);
    if let Some(len) = total {
        ensure!(len <= MAX_RELEASE_ZIP, "Update archive exceeds size limit");
    }

    let mut temp = NamedTempFile::new_in(dir)
        .or_else(|_| NamedTempFile::new())
        .context("Creating temporary download file")?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut downloaded = 0u64;
    let mut last_emit = Instant::now();
    loop {
        let n = response
            .read(&mut buffer)
            .context("Reading update archive")?;
        if n == 0 {
            break;
        }
        downloaded += n as u64;
        ensure!(
            downloaded <= MAX_RELEASE_ZIP,
            "Update archive exceeded size limit"
        );
        hasher.update(&buffer[..n]);
        temp.write_all(&buffer[..n])
            .context("Writing update archive")?;
        if last_emit.elapsed() >= Duration::from_millis(100) {
            emit_progress(
                app,
                "downloading",
                format!("Downloading HYPERPORT v{}…", info.latest_version),
                downloaded,
                total,
            );
            last_emit = Instant::now();
        }
    }
    temp.flush().context("Flushing update archive")?;
    temp.as_file_mut().seek(SeekFrom::Start(0))?;

    emit_progress(
        app,
        "verifying",
        "Verifying SHA-256 checksum…",
        downloaded,
        total,
    );
    let actual_hash = format!("{:x}", hasher.finalize());
    ensure!(
        actual_hash.eq_ignore_ascii_case(&expected_hash),
        "SHA-256 mismatch for {ASSET_NAME}: expected {expected_hash}, got {actual_hash}"
    );

    Ok(temp)
}

fn update_shader_name(name: &str) -> bool {
    let Some(ext) = crate::pcsetup::shader_extension(name) else {
        return false;
    };
    !name.bytes().any(|b| b.is_ascii_uppercase())
        && matches!(
            ext,
            "dxil"
                | "views"
                | "interface"
                | "cbvs"
                | "srvs"
                | "tsrvs"
                | "tuavs"
                | "uavs"
                | "samplers"
                | "roots"
                | "bindings"
                | "meta"
                | "manifest"
                | "json"
                | "toml"
                | "txt"
                | "cfg"
        )
}

/// Relative path allowed to be extracted from a HYPERPORT release archive.
/// Never touches `data/`, `cache/`, `logs/`, `mods/`, `dlls/`, `launcher-config.json`, or game files.
fn allowed_release_entry(raw: &str) -> Option<PathBuf> {
    let normalized = raw.replace('\\', "/");
    let mut trimmed = normalized.trim_start_matches("./");
    if let Some(rest) = trimmed.strip_prefix("Hyperport/") {
        trimmed = rest;
    }
    if trimmed.is_empty() || trimmed.ends_with('/') {
        return None;
    }
    let path = Path::new(trimmed);
    let mut clean = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(part) => clean.push(part),
            _ => return None,
        }
    }
    let mut iter = clean.components();
    let first = iter.next()?.as_os_str().to_str()?;
    let second = iter.next();
    match (first, second) {
        (
            "Hyperport.exe" | "HyperportLauncher.exe" | "get-runtimes.ps1" | "LICENSE" | "NOTICE"
            | "README.txt" | "THIRD_PARTY_NOTICES.txt" | "README.md" | "CHANGELOG.md",
            None,
        ) => Some(clean),
        ("shader-replace", Some(file)) => {
            let name = file.as_os_str().to_str()?;
            if name == "nvidia-od" {
                let nested = iter.next()?.as_os_str().to_str()?;
                if !update_shader_name(nested) {
                    return None;
                }
            } else if !update_shader_name(name) {
                return None;
            }
            iter.next().is_none().then_some(clean)
        }
        ("scripts" | "licenses" | "shaders" | "configuration", Some(_)) => Some(clean),
        _ => None,
    }
}

fn write_atomic_file(dest: &Path, bytes: &[u8]) -> Result<()> {
    let parent = dest
        .parent()
        .context("Missing destination parent directory")?;
    fs::create_dir_all(parent)
        .with_context(|| format!("Creating folder {}", parent.display()))?;
    let mut temp = NamedTempFile::new_in(parent)
        .with_context(|| format!("Creating temp file in {}", parent.display()))?;
    temp.write_all(bytes)
        .with_context(|| format!("Writing {}", dest.display()))?;
    temp.flush()?;
    match temp.persist(dest) {
        Ok(_) => Ok(()),
        Err(err) => {
            // On Windows `persist` fails if destination is read-only or locked; try explicit replace.
            let file = err.file;
            if dest.exists() {
                fs::remove_file(dest).with_context(|| {
                    format!(
                        "Could not replace {} — close HYPERPORT / the game before updating",
                        dest.display()
                    )
                })?;
            }
            file.persist(dest)
                .map(|_| ())
                .map_err(|e| anyhow!("Replacing {}: {}", dest.display(), e.error))
        }
    }
}

fn self_replace_executable(current_exe: &Path, new_bytes: &[u8]) -> Result<()> {
    let parent = current_exe
        .parent()
        .context("Current launcher path has no parent directory")?;
    let staged = append_suffix(current_exe, ".new");
    let backup = append_suffix(current_exe, ".old");

    {
        let mut f = File::create(&staged)
            .with_context(|| format!("Staging {}", staged.display()))?;
        f.write_all(new_bytes)
            .with_context(|| format!("Writing {}", staged.display()))?;
        f.flush()?;
    }

    if backup.exists() {
        let _ = fs::remove_file(&backup);
    }

    // Windows allows renaming a running executable on the same volume.
    fs::rename(current_exe, &backup).with_context(|| {
        format!(
            "Backing up running launcher in {} before replacement",
            parent.display()
        )
    })?;

    if let Err(err) = fs::rename(&staged, current_exe) {
        let _ = fs::rename(&backup, current_exe);
        let _ = fs::remove_file(&staged);
        return Err(err).with_context(|| format!("Installing updated {}", current_exe.display()));
    }

    Ok(())
}

/// Extract validated payload entries from `archive_file` into `install_dir`.
/// Returns any new `vodka-launcher.exe` bytes separately so the caller can perform
/// self-replacement only after every non-launcher file (including `vodka.exe`) succeeds.
fn apply_archive(archive_file: File, install_dir: &Path) -> Result<(Option<Vec<u8>>, bool)> {
    let mut archive = ZipArchive::new(archive_file).context("Opening downloaded ZIP archive")?;
    let mut entries: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    let mut launcher_bytes: Option<Vec<u8>> = None;
    let mut installed_vodka_exe = false;

    for i in 0..archive.len() {
        let mut member = archive.by_index(i).context("Reading ZIP entry")?;
        if member.is_dir() {
            continue;
        }
        let Some(rel) = allowed_release_entry(member.name()) else {
            continue;
        };
        ensure!(
            member.size() <= MAX_RELEASE_MEMBER,
            "Archive member {} exceeds size limit",
            rel.display()
        );
        let mut bytes = Vec::with_capacity(member.size().min(MAX_RELEASE_MEMBER) as usize);
        member
            .by_ref()
            .take(MAX_RELEASE_MEMBER + 1)
            .read_to_end(&mut bytes)
            .with_context(|| format!("Extracting {}", rel.display()))?;
        ensure!(
            bytes.len() as u64 <= MAX_RELEASE_MEMBER,
            "Archive member {} exceeded size limit",
            rel.display()
        );
        if rel == Path::new("Hyperport.exe") || rel == Path::new("HyperportLauncher.exe") {
            ensure!(!bytes.is_empty(), "Empty executable in update: {}", rel.display());
        }
        if rel == Path::new("HyperportLauncher.exe") {
            launcher_bytes = Some(bytes);
        } else {
            if rel == Path::new("Hyperport.exe") {
                installed_vodka_exe = true;
            }
            entries.push((rel, bytes));
        }
    }

    ensure!(
        installed_vodka_exe,
        "Downloaded release archive is missing Hyperport.exe"
    );
    ensure!(
        launcher_bytes.is_some(),
        "Downloaded HYPERPORT release is missing HyperportLauncher.exe"
    );

    let core = "Hyperport.exe";
    entries.sort_by_key(|(rel, _)| rel != Path::new(core));

    // Track shipped shader-replace/ files (including nested subdirs such as nvidia-od/) so
    // retired .dxil/.views/.interface files left over from older releases are pruned cleanly.
    let mut new_shader_files = std::collections::HashSet::new();
    for (rel, bytes) in entries {
        if let Ok(inner) = rel.strip_prefix("shader-replace") {
            if let Some(name) = inner.file_name().and_then(|n| n.to_str())
                && (update_shader_name(&name.to_ascii_lowercase())
                    || crate::pcsetup::release_shader_name(&name.to_ascii_lowercase()))
            {
                let key = inner.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
                new_shader_files.insert(key);
            }
        }
        let dest = install_dir.join(&rel);
        write_atomic_file(&dest, &bytes)?;
    }
    if !new_shader_files.is_empty() {
        let shader_dir = install_dir.join("shader-replace");
        prune_stale_shader_dir(&shader_dir, &shader_dir, &new_shader_files);
    }

    Ok((launcher_bytes, installed_vodka_exe))
}

fn prune_stale_shader_dir(
    shader_root: &Path,
    dir: &Path,
    keep: &std::collections::HashSet<String>,
) {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        if path.is_dir() {
            prune_stale_shader_dir(shader_root, &path, keep);
            let _ = fs::remove_dir(&path);
            continue;
        }
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower_name = name.to_ascii_lowercase();
        let is_shipped_kind = lower_name == ".shader-pack-version"
            || crate::pcsetup::release_shader_name(&lower_name);
        if !is_shipped_kind {
            continue;
        }
        let Ok(rel) = path.strip_prefix(shader_root) else {
            continue;
        };
        let rel_key = rel.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
        if !keep.contains(&rel_key) {
            let _ = fs::remove_file(&path);
        }
    }
}

/// Download, SHA-256 verify, extract, self-replace, and relaunch HYPERPORT.
#[allow(dead_code)]
pub fn install_and_restart(
    app: &AppHandle,
    base: &Path,
    core_exe: &Path,
    channel: &str,
    client_version: Option<&str>,
) -> Result<UpdateInfo> {
    install_and_restart_with_server(app, base, core_exe, channel, client_version, "main", "")
}

pub fn install_and_restart_with_server(
    app: &AppHandle,
    base: &Path,
    core_exe: &Path,
    channel: &str,
    client_version: Option<&str>,
    server_env: &str,
    server_url: &str,
) -> Result<UpdateInfo> {
    let info = check_with_server(channel, client_version, server_env, server_url)?;
    if !info.update_available {
        bail!("HYPERPORT v{} is already up to date", info.current_version);
    }
    install_info_and_restart(app, base, core_exe, info)
}

/// Install an eligible older stable release selected under `Game & Paths -> Previous versions`.
pub fn install_tag_and_restart(
    app: &AppHandle,
    base: &Path,
    core_exe: &Path,
    tag: &str,
    client_version: Option<&str>,
) -> Result<UpdateInfo> {
    let mut info = check("stable", client_version)?;
    let chosen = info
        .previous_releases
        .iter()
        .find(|r| r.tag.eq_ignore_ascii_case(tag) || r.version.eq_ignore_ascii_case(tag))
        .cloned()
        .with_context(|| format!("Release {tag} is not an eligible older stable release"))?;
    info.latest_version = chosen.version;
    info.release_name = chosen.name;
    info.release_url = chosen.release_url;
    info.asset_url = Some(chosen.asset_url);
    info.asset_size = Some(chosen.asset_size);
    info.checksums_url = Some(chosen.checksums_url);
    info.update_available = true;
    install_info_and_restart(app, base, core_exe, info)
}

fn install_info_and_restart(
    app: &AppHandle,
    base: &Path,
    core_exe: &Path,
    info: UpdateInfo,
) -> Result<UpdateInfo> {

    let current_exe = std::env::current_exe().context("Locating current launcher executable")?;
    let install_dir = if !core_exe.as_os_str().is_empty() {
        core_exe
            .parent()
            .map(Path::to_owned)
            .or_else(|| current_exe.parent().map(Path::to_owned))
            .context("Could not determine HYPERPORT install directory")?
    } else {
        current_exe
            .parent()
            .map(Path::to_owned)
            .context("Could not determine HYPERPORT install directory")?
    };

    let client = http_client(Duration::from_secs(300))?;
    let temp = download_verified_zip(app, &client, &info, &install_dir)?;

    emit_progress(
        app,
        "installing",
        format!("Installing HYPERPORT v{}…", info.latest_version),
        0,
        None,
    );
    let archive_file = temp.reopen().context("Reopening downloaded update archive")?;
    let (launcher_bytes, installed_vodka_exe) = apply_archive(archive_file, &install_dir)?;
    drop(temp);

    // Migrate saved launcher-config.json from legacy larp.exe -> vodka.exe if applicable.
    if installed_vodka_exe {
        if let Ok(mut cfg) = Config::load(base) {
            if crate::config::migrate_core_exe(&mut cfg.paths, Some(&install_dir)) {
                let _ = cfg.save(base);
            }
        }
        // Best-effort cleanup of stale larp.exe when Hyperport.exe is now installed alongside it.
        let legacy = install_dir.join("larp.exe");
        if legacy.is_file() && install_dir.join("Hyperport.exe").is_file() {
            let _ = fs::remove_file(&legacy);
        }
    }

    let mut relaunch_target = current_exe.clone();
    if let Some(new_launcher) = launcher_bytes {
        self_replace_executable(&current_exe, &new_launcher)?;
        let canonical_launcher = install_dir.join("HyperportLauncher.exe");
        if canonical_launcher != current_exe {
            let _ = write_atomic_file(&canonical_launcher, &new_launcher);
            relaunch_target = canonical_launcher;
        }
    }

    emit_progress(
        app,
        "restarting",
        format!("Updated to v{} — restarting HYPERPORT…", info.latest_version),
        0,
        None,
    );

    process::command(&relaunch_target)
        .spawn()
        .with_context(|| format!("Relaunching {}", relaunch_target.display()))?;
    app.exit(0);
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;

    #[test]
    fn semver_ordering_handles_v_prefix_and_prereleases() {
        assert!(is_newer("0.1.1", "0.2.0"));
        assert!(is_newer("0.1.1", "v0.2.0"));
        assert!(is_newer("0.2.9", "0.2.10"));
        assert!(is_newer("0.2.0-beta.1", "0.2.0"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.2.0", "0.1.9"));
        assert!(!is_newer("0.2.0", "0.2.0-rc.1"));
        assert!(!is_newer("0.2.0", "not-a-version"));
    }

    #[test]
    fn prerelease_numbers_compare_by_value() {
        assert!(is_newer("0.6.0-beta.2", "0.6.0-beta.10"));
        assert!(!is_newer("0.6.0-beta.10", "0.6.0-beta.2"));
        assert!(is_newer("0.6.0-rc.9", "0.6.0-rc.11"));
        assert!(is_newer("1.0.0-1", "1.0.0-2"));
        assert!(is_newer("1.0.0-9", "1.0.0-10"));
        assert!(!is_newer("0.6.0-beta.10", "0.6.0-beta.10"));
        // Longer than u64 can hold: still compared by value, no overflow.
        assert!(is_newer(
            "1.0.0-alpha.99999999999999999999998",
            "1.0.0-alpha.99999999999999999999999"
        ));
    }

    #[test]
    fn prerelease_ordering_follows_semver_spec_example() {
        // The precedence chain from SemVer 2.0.0, section 11.4.
        let chain = [
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
        ];
        for (i, older) in chain.iter().enumerate() {
            for newer in &chain[i + 1..] {
                assert!(
                    is_newer(older, newer),
                    "{newer} should be newer than {older}"
                );
                assert!(
                    !is_newer(newer, older),
                    "{older} should not be newer than {newer}"
                );
            }
        }
    }

    #[test]
    fn build_metadata_is_ignored_for_ordering() {
        assert!(!is_newer("0.6.0", "0.6.0+build.5"));
        assert!(!is_newer("0.6.0+build.5", "0.6.0"));
        assert!(is_newer("0.6.0-beta.2+abc", "0.6.0-beta.10+abc"));
        assert!(is_newer("0.5.5+win64", "v0.6.0"));
    }

    #[test]
    fn parses_sha256sums_lines() {
        let hash = "6d8e088e9e26c112fccf49f4655b974637f537947412da59fe8942ec71a720ae";
        let text = format!("# release sums\n{hash}  Hyperport-win64.zip\n");
        assert_eq!(parse_checksum(&text, ASSET_NAME).as_deref(), Some(hash));
        let star = format!("{} *dist/Hyperport-win64.zip\n", hash.to_uppercase());
        assert_eq!(parse_checksum(&star, ASSET_NAME).as_deref(), Some(hash));
        assert_eq!(parse_checksum("badhash  Hyperport-win64.zip", ASSET_NAME), None);
    }

    #[test]
    fn incomplete_release_does_not_touch_installed_files() {
        for (core, launcher) in [
            (None, Some("launcher")),
            (Some(""), Some("launcher")),
            (Some("new"), Some("")),
            (Some("new"), None),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let exe = dir.path().join("Hyperport.exe");
            let readme = dir.path().join("README.md");
            fs::write(&exe, b"installed").unwrap();
            fs::write(&readme, b"original").unwrap();
            let zip = tempfile::tempfile().unwrap();
            let mut writer = zip::ZipWriter::new(zip);
            let options = SimpleFileOptions::default();
            writer.start_file("README.md", options).unwrap();
            writer.write_all(b"update").unwrap();
            if let Some(bytes) = launcher {
                writer.start_file("HyperportLauncher.exe", options).unwrap();
                writer.write_all(bytes.as_bytes()).unwrap();
            }
            if let Some(bytes) = core {
                writer.start_file("Hyperport.exe", options).unwrap();
                writer.write_all(bytes.as_bytes()).unwrap();
            }
            assert!(apply_archive(writer.finish().unwrap(), dir.path()).is_err());
            assert_eq!(fs::read(&exe).unwrap(), b"installed");
            assert_eq!(fs::read(&readme).unwrap(), b"original");
        }
    }

    #[test]
    fn archive_extraction_updates_release_files_and_preserves_user_data() {
        let dir = tempfile::tempdir().unwrap();
        let shaders = dir.path().join("shader-replace");
        fs::create_dir(&shaders).unwrap();
        let retired = ["adc5c689b0552cc2.mesh.dxil", "adc5c689b0552cc2.mesh.views", "adc5c689b0552cc2.mesh.interface"];
        let custom = ["notes.txt", "custom.dxil", "0123456789abcdef.pixel.dxil.bak", "not-a-valid-hash.pixel.dxil"];
        for name in retired.into_iter().chain(custom) {
            fs::write(shaders.join(name), b"old").unwrap();
        }
        let nvidia_od = shaders.join("nvidia-od");
        let stale_od_dir = shaders.join("nvidia-od-stale");
        fs::create_dir_all(&nvidia_od).unwrap();
        fs::create_dir_all(&stale_od_dir).unwrap();
        fs::write(nvidia_od.join("0123456789abcdef.pixel.dxil"), b"old-nested").unwrap();
        fs::write(nvidia_od.join("custom-keep.txt"), b"keep-me").unwrap();
        fs::write(stale_od_dir.join("adc5c689b0552cc2.compute.dxil"), b"old-dir").unwrap();
        let data_dir = dir.path().join("data");
        fs::create_dir_all(&data_dir).unwrap();
        let save_file = data_dir.join("settings.ini");
        fs::write(&save_file, b"heat_haze=off\n").unwrap();

        let zip_path = dir.path().join("release.zip");
        {
            let f = File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = SimpleFileOptions::default();
            zw.start_file("Hyperport/Hyperport.exe", opts).unwrap();
            zw.write_all(b"NEW-HYPERPORT-CORE").unwrap();
            zw.start_file("Hyperport/HyperportLauncher.exe", opts).unwrap();
            zw.write_all(b"NEW-LAUNCHER").unwrap();
            zw.start_file("Hyperport/shader-replace/0123456789abcdef.pixel.dxil", opts)
                .unwrap();
            zw.write_all(b"SHADER").unwrap();
            zw.start_file("Hyperport/shader-replace/nvidia-od/fedcba9876543210.compute.dxil", opts)
                .unwrap();
            zw.write_all(b"OD-SHADER").unwrap();
            zw.start_file("../escape.txt", opts).unwrap();
            zw.write_all(b"NOPE").unwrap();
            zw.start_file("data/settings.ini", opts).unwrap();
            zw.write_all(b"OVERWRITE").unwrap();
            zw.finish().unwrap();
        }

        let (launcher, installed_core) =
            apply_archive(File::open(&zip_path).unwrap(), dir.path()).unwrap();
        assert!(installed_core);
        assert_eq!(launcher.as_deref(), Some(b"NEW-LAUNCHER".as_slice()));
        assert_eq!(fs::read(dir.path().join("Hyperport.exe")).unwrap(), b"NEW-HYPERPORT-CORE");
        assert_eq!(
            fs::read(dir.path().join("shader-replace/0123456789abcdef.pixel.dxil")).unwrap(),
            b"SHADER"
        );
        assert_eq!(
            fs::read(dir.path().join("shader-replace/nvidia-od/fedcba9876543210.compute.dxil"))
                .unwrap(),
            b"OD-SHADER"
        );
        assert!(!nvidia_od.join("0123456789abcdef.pixel.dxil").exists());
        assert_eq!(fs::read(nvidia_od.join("custom-keep.txt")).unwrap(), b"keep-me");
        assert!(!stale_od_dir.exists());
        for name in custom {
            assert_eq!(fs::read(shaders.join(name)).unwrap(), b"old", "{name}");
        }
        for name in retired {
            assert!(!shaders.join(name).exists(), "{name}");
        }
        assert_eq!(fs::read(&save_file).unwrap(), b"heat_haze=off\n");
        assert!(!dir.path().parent().unwrap().join("escape.txt").exists());
    }

    #[test]
    fn shader_pack_allowlist_accepts_promoted_sidecars_and_rejects_unsafe_files() {
        for ext in ["dxil", "views", "interface", "cbvs", "srvs", "tsrvs", "tuavs"] {
            let path = format!("Hyperport/shader-replace/2dc364df5d3278b8.compute.{ext}");
            assert!(allowed_release_entry(&path).is_some(), "{path}");
        }
        for bad in [
            "Hyperport/shader-replace/0123456789abcdef.compute.exe",
            "Hyperport/shader-replace/0123456789abcdef.compute.bat",
            "Hyperport/shader-replace/0123456789abcdef.compute.dxil.bak",
            "Hyperport/shader-replace/0123456789ABCDEF.compute.cbvs",
            "Hyperport/shader-replace/nvidia-od/bad.exe",
        ] {
            assert!(allowed_release_entry(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn allowed_github_hosts_rejects_untrusted_urls() {
        assert!(allowed_update_url(
            "https://github.com/mr-zetra/hyperport/releases/download/v0.1.0/Hyperport-win64.zip"
        ));
        assert!(allowed_update_url(
            "https://objects.githubusercontent.com/abc/Hyperport-win64.zip"
        ));
        assert!(!allowed_update_url("http://github.com/mr-zetra/hyperport"));
        assert!(!allowed_update_url("https://evil.example.com/Hyperport-win64.zip"));
    }

    #[test]
    fn parses_github_release_with_null_fields() {
        let json = r#"{"tag_name":"v0.1.0","name":null,"html_url":"https://github.com/mr-zetra/hyperport/releases/tag/v0.1.0","assets":null,"body":null}"#;
        let release: GitHubRelease = serde_json::from_str(json).unwrap();
        assert_eq!(release.tag_name, "v0.1.0");
        assert!(release.name.is_empty());
        assert!(release.body.is_empty());
        assert!(release.assets.is_empty());
        assert!(!release.prerelease);
    }

    #[test]
    fn rc_channel_picks_highest_rc_and_parses_whats_new() {
        let s1: GitHubRelease = serde_json::from_str(
            r#"{"tag_name":"v0.1.0","prerelease":false,"draft":false,"body":""}"#,
        )
        .unwrap();
        let r1: GitHubRelease = serde_json::from_str(
            r#"{"tag_name":"v0.2.0-rc.1","prerelease":true,"draft":false,"body":""}"#,
        )
        .unwrap();
        let r2: GitHubRelease = serde_json::from_str(
            r#"{"tag_name":"v0.2.0-rc.4","prerelease":true,"draft":false,"body":""}"#,
        )
        .unwrap();
        let draft: GitHubRelease = serde_json::from_str(
            r#"{"tag_name":"v0.2.0-rc.5","prerelease":true,"draft":true,"body":""}"#,
        )
        .unwrap();
        let list = vec![s1, r1, r2, draft];
        assert_eq!(strip_v_tag(&pick_stable_release(&list).unwrap().tag_name), "0.1.0");
        assert_eq!(strip_v_tag(&pick_rc_prerelease(&list).unwrap().tag_name), "0.2.0-rc.4");
        let chosen = pick_rc_release(list).unwrap();
        assert_eq!(chosen.tag_name, "v0.2.0-rc.4");

        let notes = parse_release_notes(
            "## Launcher\n- Added RC channel selector\n## Client Runtime\n- Tuned 32 MiB heaps\n## Fixes\n- Fixed DXGI budget spill\n## Contributors\n- Zetra",
        );
        assert_eq!(notes.launcher_notes, vec!["Added RC channel selector"]);
        assert_eq!(notes.client_notes, vec!["Tuned 32 MiB heaps"]);
        assert_eq!(notes.fixes, vec!["Fixed DXGI budget spill"]);
        assert_eq!(notes.contributors, vec!["Zetra"]);

        assert!(!is_newer("0.1.3-rc.1", "v0.1.3-rc1"));
        assert!(!is_newer("v0.1.3-rc1", "0.1.3-rc.1"));
        assert!(is_newer("0.1.3-rc1", "0.1.3-rc2"));
        assert!(is_newer("0.1.3-rc.3", "0.1.3-rc.final"));
        assert!(is_newer("0.1.3-rc.final", "0.1.3"));
        assert!(is_newer("0.1.3", "0.1.4-rc.1"));
        assert!(is_newer("0.1.4-rc.1", "0.1.4-rc.1.5"));
        assert!(is_newer("0.1.4-rc.1.5", "0.1.4-rc.2"));
        assert!(is_newer("0.1.4-rc.1.5", "0.1.4"));
        assert!(is_newer("0.1.3-rc.1", "0.1.3"));
    }
}
