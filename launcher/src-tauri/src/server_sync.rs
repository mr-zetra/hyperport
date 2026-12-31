//! Hyperport Reborn serverless telemetry client, update index, and Discord ZIP relay.
//! Never stores database credentials or Discord webhook URLs in the client.
use std::{
    fs,
    io::Write,
    path::Path,
    sync::{Mutex, OnceLock},
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::{config::Config, hardware::Hardware};

pub const DEFAULT_SERVER_URL: &str = "https://hyperport-server.zetrax472.workers.dev";
#[allow(dead_code)]
pub const FALLBACK_SERVER_URL: &str = "https://hyperport-server.zetrax472.workers.dev";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerOverview {
    pub online: bool,
    pub channel: String,
    pub server_url: String,
    pub players_online: u64,
    pub main_players: u64,
    pub testing_players: u64,
    pub latest_version: Option<String>,
    pub mirror_healthy: bool,
    pub message: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportReceipt {
    pub ticket_id: String,
    pub channel: String,
    pub server_url: String,
    pub message: String,
}

pub fn normalize_server_env(_raw: &str) -> &'static str {
    "main"
}

pub fn resolve_server_bases(custom: &str) -> Vec<String> {
    let trimmed = custom.trim().trim_end_matches('/');
    if !trimmed.is_empty()
        && (trimmed.starts_with("https://") || trimmed.starts_with("http://"))
        && !trimmed.contains("plugged.host")
        && !trimmed.contains("51.159.118.250")
        && !trimmed.contains("hyperport-server.zetra.workers.dev")
    {
        return vec![trimmed.to_owned()];
    }
    if let Some(env_url) = option_env!("HYPERPORT_SERVER_URL")
        && !env_url.trim().is_empty()
    {
        return vec![env_url.trim().trim_end_matches('/').to_owned()];
    }
    vec![DEFAULT_SERVER_URL.to_owned()]
}

fn client_instance_id(base: &Path) -> String {
    static ID: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    let lock = ID.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().unwrap();
    if let Some(ref existing) = *guard {
        return existing.clone();
    }
    let id_file = base.join("config").join("instance.id");
    if let Ok(existing) = fs::read_to_string(&id_file) {
        let trimmed = existing.trim();
        if trimmed.len() >= 12 && trimmed.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
            *guard = Some(trimmed.to_owned());
            return trimmed.to_owned();
        }
    }
    use sha2::{Digest, Sha256};
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut h = Sha256::new();
    h.update(nanos.to_le_bytes());
    h.update(std::process::id().to_le_bytes());
    let digest = format!("{:x}", h.finalize());
    let generated = format!("hp-{}", &digest[..16]);
    let _ = fs::create_dir_all(base.join("config"));
    let _ = fs::write(&id_file, &generated);
    *guard = Some(generated.clone());
    generated
}

fn build_http_client(timeout: Duration) -> Result<Client> {
    Client::builder()
        .connect_timeout(Duration::from_secs(6))
        .timeout(timeout)
        .user_agent(concat!("HyperportLauncher/", env!("CARGO_PKG_VERSION")))
        .build()
        .context("Building server HTTP client")
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiStatusPayload {
    #[serde(default)]
    players_online: u64,
    #[serde(default)]
    main_players: u64,
    #[serde(default)]
    testing_players: u64,
    #[serde(default)]
    latest_version: Option<String>,
    #[serde(default)]
    mirror_healthy: bool,
    #[serde(default)]
    message: Option<String>,
}

pub fn fetch_overview_and_heartbeat(
    base: &Path,
    config: &Config,
    hw: &Hardware,
    client_version: Option<&str>,
    playing: bool,
) -> ServerOverview {
    let channel = normalize_server_env(&config.server_env).to_owned();
    let bases = resolve_server_bases(&config.server_url);
    let primary_url = bases[0].clone();
    let Ok(client) = build_http_client(Duration::from_secs(7)) else {
        return ServerOverview {
            online: false,
            channel,
            server_url: primary_url,
            players_online: 0,
            main_players: 0,
            testing_players: 0,
            latest_version: None,
            mirror_healthy: false,
            message: Some("HTTP client unavailable".into()),
        };
    };

    if config.telemetry_opt_in {
        let payload = serde_json::json!({
            "instanceId": client_instance_id(base),
            "channel": channel,
            "appVersion": crate::updater::CURRENT_VERSION,
            "clientVersion": client_version.unwrap_or(crate::updater::CURRENT_VERSION),
            "os": hw.os,
            "gpu": hw.gpu.clone().unwrap_or_else(|| "Unknown".into()),
            "gpuArch": hw.arch,
            "vendorId": hw.vendor_id,
            "vramGb": hw.vram_bytes.map(|b| (b as f64) / 1_073_741_824.0),
            "logicalCores": hw.logical_cores,
            "playing": playing,
        });
        let body = serde_json::to_vec(&payload).unwrap_or_default();
        for endpoint in &bases {
            let url = format!("{endpoint}/api/v1/{channel}/heartbeat");
            if let Ok(resp) = client
                .post(&url)
                .header("Content-Type", "application/json")
                .body(body.clone())
                .send()
                && resp.status().is_success()
            {
                if let Ok(text) = resp.text()
                    && let Ok(parsed) = serde_json::from_str::<ApiStatusPayload>(&text)
                {
                    return ServerOverview {
                        online: true,
                        channel,
                        server_url: endpoint.clone(),
                        players_online: parsed.players_online,
                        main_players: parsed.main_players,
                        testing_players: parsed.testing_players,
                        latest_version: parsed.latest_version,
                        mirror_healthy: parsed.mirror_healthy,
                        message: parsed.message,
                    };
                }
            }
        }
    }

    for endpoint in &bases {
        let url = format!("{endpoint}/api/v1/{channel}/status");
        if let Ok(resp) = client.get(&url).send()
            && resp.status().is_success()
            && let Ok(text) = resp.text()
            && let Ok(parsed) = serde_json::from_str::<ApiStatusPayload>(&text)
        {
            return ServerOverview {
                online: true,
                channel,
                server_url: endpoint.clone(),
                players_online: parsed.players_online,
                main_players: parsed.main_players,
                testing_players: parsed.testing_players,
                latest_version: parsed.latest_version,
                mirror_healthy: parsed.mirror_healthy,
                message: parsed.message,
            };
        }
    }

    ServerOverview {
        online: false,
        channel,
        server_url: primary_url,
        players_online: 0,
        main_players: 0,
        testing_players: 0,
        latest_version: None,
        mirror_healthy: false,
        message: Some("Server unreachable (offline mode)".into()),
    }
}

pub fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = *chunk.get(1).unwrap_or(&0) as usize;
        let b2 = *chunk.get(2).unwrap_or(&0) as usize;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[(n >> 18) & 63] as char);
        out.push(TABLE[(n >> 12) & 63] as char);
        out.push(if chunk.len() > 1 { TABLE[(n >> 6) & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[n & 63] as char } else { '=' });
    }
    out
}

pub fn redact_local_paths(raw: &str) -> String {
    let mut out = crate::sanitize_user_paths(raw);
    for (prefix, token) in [
        ("C:\\Users\\", "C:\\Users\\<user>\\"),
        ("C:/Users/", "C:/Users/<user>/"),
    ] {
        while let Some(pos) = out.find(prefix) {
            let after = &out[pos + prefix.len()..];
            if after.starts_with("<user>") {
                break;
            }
            let sep = after.find(['\\', '/', '"', '\'', ' ', '\t', '\r', '\n']).unwrap_or(after.len());
            if sep == 0 {
                break;
            }
            let tail = after[sep..].trim_start_matches(['\\', '/']).to_owned();
            let head = out[..pos].to_owned();
            out = format!("{head}{token}{tail}");
        }
    }
    out
}

pub fn submit_bug_report(
    base: &Path,
    config: &Config,
    hw: &Hardware,
    client_version: Option<&str>,
    title: &str,
    description: &str,
    console_text: &str,
    crash_summary: Option<&str>,
    automatic: bool,
    event_type: Option<&str>,
    fps_avg: Option<f64>,
    fps_1low: Option<f64>,
    shader_count: Option<u64>,
    error_count: Option<u32>,
) -> Result<ReportReceipt> {
    let title = title.trim();
    let description = description.trim();
    ensure!(!title.is_empty(), "Enter a short summary title for your report.");
    ensure!(!description.is_empty(), "Describe what happened before submitting.");

    let channel = normalize_server_env(&config.server_env).to_owned();
    let bases = resolve_server_bases(&config.server_url);

    let mut zip_buf = Vec::new();
    {
        let mut writer = ZipWriter::new(std::io::Cursor::new(&mut zip_buf));
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        let mut add_text = |name: &str, content: &str| -> Result<()> {
            writer.start_file(name, opts)?;
            writer.write_all(redact_local_paths(content).as_bytes())?;
            Ok(())
        };

        let meta = serde_json::json!({
            "channel": channel,
            "eventType": event_type,
            "appVersion": crate::updater::CURRENT_VERSION,
            "clientVersion": client_version.unwrap_or(crate::updater::CURRENT_VERSION),
            "os": hw.os,
            "gpu": hw.gpu,
            "arch": hw.arch,
            "vendorId": hw.vendor_id,
            "vramGb": hw.vram_bytes.map(|b| (b as f64) / 1_073_741_824.0),
            "driver": hw.driver,
            "cores": hw.logical_cores,
            "console": config.launch.console,
            "resolution": config.launch.resolution,
            "rt": config.launch.rt,
            "fpsAvg": fps_avg,
            "fps1Low": fps_1low,
            "shaderCount": shader_count,
            "errorCount": error_count,
            "crashSummary": crash_summary,
        });
        add_text("system-summary.json", &serde_json::to_string_pretty(&meta)?)?;

        if !console_text.trim().is_empty() {
            let trimmed: String = console_text
                .lines()
                .rev()
                .take(400)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join("\n");
            add_text("console-tail.log", &trimmed)?;
        }

        let launcher_log = base.join("logs").join("launcher.log");
        if let Ok(text) = fs::read_to_string(&launcher_log) {
            let scoped = match text.rfind("=== Hyperport ") {
                Some(pos) => &text[pos..],
                None => text.as_str(),
            };
            let tail: String = scoped
                .lines()
                .rev()
                .take(400)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join("\n");
            add_text("launcher.log", &tail)?;
        }

        if let Ok(data_dir) = crate::config::data_dir(&config.paths.data_dir) {
            if event_type != Some("shader-prepare") {
                let crashes = data_dir.join("7952987A").join("crashes.log");
                if let Ok(text) = fs::read_to_string(&crashes) {
                    let tail: String = text
                        .lines()
                        .rev()
                        .take(400)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect::<Vec<_>>()
                        .join("\n");
                    add_text("crashes.log", &tail)?;
                }
            }
            let ini = data_dir.join("7952987A").join("settings.ini");
            let ini_fallback = data_dir.join("settings.ini");
            if let Ok(text) = fs::read_to_string(&ini).or_else(|_| fs::read_to_string(&ini_fallback)) {
                add_text("settings.ini", &text)?;
            }
            if event_type != Some("shader-prepare") {
                let observed = data_dir.join("7952987A").join("vram-observed.json");
                if let Ok(text) = fs::read_to_string(&observed) {
                    add_text("vram-observed.json", &text)?;
                }
            }
        }
        writer.finish()?;
    }

    ensure!(zip_buf.len() <= 4 * 1024 * 1024, "Report archive exceeds 4 MB limit.");
    let client = build_http_client(Duration::from_secs(20))?;
    let payload = serde_json::json!({
        "instanceId": client_instance_id(base),
        "channel": channel,
        "title": title,
        "description": redact_local_paths(description),
        "appVersion": crate::updater::CURRENT_VERSION,
        "clientVersion": client_version.unwrap_or(crate::updater::CURRENT_VERSION),
        "os": hw.os,
        "gpu": hw.gpu.clone().unwrap_or_else(|| "Unknown".into()),
        "gpuArch": hw.arch,
        "vendorId": hw.vendor_id,
        "vramGb": hw.vram_bytes.map(|b| (b as f64) / 1_073_741_824.0),
        "driver": hw.driver,
        "logicalCores": hw.logical_cores,
        "crashSummary": crash_summary.map(redact_local_paths),
        "automatic": automatic,
        "eventType": event_type,
        "fpsAvg": fps_avg,
        "fps1Low": fps_1low,
        "shaderCount": shader_count,
        "errorCount": error_count,
        "bundleZipBase64": encode_base64(&zip_buf),
    });

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ServerReportResp {
        ticket_id: String,
        #[serde(default)]
        message: Option<String>,
    }

    let mut errors = Vec::new();
    let body = serde_json::to_vec(&payload).context("Serializing bug report payload")?;
    for endpoint in &bases {
        let url = format!("{endpoint}/api/v1/{channel}/reports");
        match client
            .post(&url)
            .header("Content-Type", "application/json")
            .body(body.clone())
            .send()
        {
            Ok(resp) if resp.status().is_success() => {
                let text = resp.text().context("Reading server report confirmation")?;
                let parsed: ServerReportResp =
                    serde_json::from_str(&text).context("Parsing server report confirmation")?;
                return Ok(ReportReceipt {
                    ticket_id: parsed.ticket_id,
                    channel,
                    server_url: endpoint.clone(),
                    message: parsed
                        .message
                        .unwrap_or_else(|| "Diagnostics uploaded cleanly.".into()),
                });
            }
            Ok(resp) => {
                errors.push(format!("{endpoint}: HTTP {}", resp.status()));
            }
            Err(err) => {
                errors.push(format!("{endpoint}: {err}"));
            }
        }
    }
    bail!("Could not upload report to Hyperport server ({}).", errors.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_and_path_redaction_work_without_leaks() {
        assert_eq!(encode_base64(b"hyper"), "aHlwZXI=");
        assert_eq!(encode_base64(b"HP"), "SFA=");
        let sanitized = redact_local_paths("Error reading C:\\Users\\alice\\AppData\\Local\\Hyperport\\log.txt");
        assert!(!sanitized.contains("alice"), "{sanitized}");
    }
}
