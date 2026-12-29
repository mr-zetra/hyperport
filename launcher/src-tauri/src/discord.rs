use std::{
    fs::OpenOptions,
    io::{Read, Write},
    sync::{Condvar, Mutex, Once, OnceLock},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::Serialize;

pub const DEFAULT_DISCORD_APP_ID: &str = "1359894210000000000";
pub const HYPERPORT_GITHUB_URL: &str = "https://github.com/mr-zetra/hyperport";
pub const LARGE_IMAGE_KEY: &str = "hyperportlogo";
pub const SMALL_IMAGE_KEY: &str = "hyperport";

const OP_HANDSHAKE: u32 = 0;
const OP_FRAME: u32 = 1;
const OP_CLOSE: u32 = 2;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscordStatus {
    pub enabled: bool,
    pub connected: bool,
    pub playing: bool,
    pub app_id: String,
    pub pipe_name: Option<String>,
    pub detail: String,
}

struct DiscordState {
    enabled: bool,
    playing: bool,
    app_id: String,
    connected: bool,
    pipe_name: Option<String>,
    last_error: Option<String>,
    start_epoch: u64,
    revision: u64,
}

impl Default for DiscordState {
    fn default() -> Self {
        Self {
            enabled: true,
            playing: false,
            app_id: DEFAULT_DISCORD_APP_ID.to_owned(),
            connected: false,
            pipe_name: None,
            last_error: None,
            start_epoch: unix_now(),
            revision: 0,
        }
    }
}

struct Shared {
    state: Mutex<DiscordState>,
    wake: Condvar,
}

fn shared() -> &'static Shared {
    static SHARED: OnceLock<Shared> = OnceLock::new();
    SHARED.get_or_init(|| Shared {
        state: Mutex::new(DiscordState::default()),
        wake: Condvar::new(),
    })
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn effective_app_id(raw: &str) -> String {
    let trimmed = raw.trim();
    if !trimmed.is_empty() && trimmed.chars().all(|c| c.is_ascii_digit()) {
        trimmed.to_owned()
    } else {
        DEFAULT_DISCORD_APP_ID.to_owned()
    }
}

pub fn encode_frame(opcode: u32, json_payload: &str) -> Vec<u8> {
    let body = json_payload.as_bytes();
    let mut frame = Vec::with_capacity(8 + body.len());
    frame.extend_from_slice(&opcode.to_le_bytes());
    frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
    frame.extend_from_slice(body);
    frame
}

pub fn build_activity_payload(playing: bool, start_epoch: u64, pid: u32, nonce: u64) -> String {
    let state_line = "Using Hyperport Reborn Launcher";
    let large_text = if playing {
        "Hyperport Reborn (In Game)"
    } else {
        "Hyperport Reborn"
    };
    serde_json::json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": pid,
            "activity": {
                "details": if playing { "Playing via Hyperport Reborn" } else { "Hyperport Reborn Launcher" },
                "state": state_line,
                "timestamps": {
                    "start": start_epoch
                },
                "assets": {
                    "large_image": LARGE_IMAGE_KEY,
                    "large_text": large_text,
                    "small_image": SMALL_IMAGE_KEY,
                    "small_text": "Hyperport Launcher"
                },
                "buttons": [
                    {
                        "label": "Hyperport GitHub",
                        "url": HYPERPORT_GITHUB_URL
                    }
                ]
            }
        },
        "nonce": format!("hyperport-{nonce}")
    })
    .to_string()
}

pub fn build_clear_payload(pid: u32, nonce: u64) -> String {
    serde_json::json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": pid
        },
        "nonce": format!("hyperport-clear-{nonce}")
    })
    .to_string()
}

pub fn sync(enabled: bool, app_id: &str, playing: bool) {
    ensure_worker();
    let s = shared();
    let mut guard = s.state.lock().unwrap_or_else(|e| e.into_inner());
    let next_app = effective_app_id(app_id);
    if guard.playing != playing {
        guard.start_epoch = unix_now();
    }
    guard.enabled = enabled;
    guard.playing = playing;
    guard.app_id = next_app;
    guard.revision = guard.revision.saturating_add(1);
    drop(guard);
    s.wake.notify_all();
}

pub fn set_playing(playing: bool) {
    ensure_worker();
    let s = shared();
    let mut guard = s.state.lock().unwrap_or_else(|e| e.into_inner());
    if guard.playing != playing {
        guard.playing = playing;
        guard.start_epoch = unix_now();
        guard.revision = guard.revision.saturating_add(1);
    }
    drop(guard);
    s.wake.notify_all();
}

pub fn status() -> DiscordStatus {
    let s = shared();
    let guard = s.state.lock().unwrap_or_else(|e| e.into_inner());
    let detail = if !guard.enabled {
        "Discord Rich Presence is turned off.".to_owned()
    } else if guard.connected {
        format!(
            "Connected on {} ({})",
            guard.pipe_name.as_deref().unwrap_or("discord-ipc"),
            if guard.playing { "Playing" } else { "Launcher idle" }
        )
    } else {
        guard
            .last_error
            .clone()
            .unwrap_or_else(|| "Waiting for local Discord client IPC pipe (discord-ipc-0..9).".to_owned())
    };
    DiscordStatus {
        enabled: guard.enabled,
        connected: guard.connected,
        playing: guard.playing,
        app_id: guard.app_id.clone(),
        pipe_name: guard.pipe_name.clone(),
        detail,
    }
}

fn ensure_worker() {
    static WORKER: Once = Once::new();
    WORKER.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("hyperport-discord-rpc".into())
            .spawn(worker_loop);
    });
}

#[cfg(windows)]
fn open_discord_pipe() -> Option<(std::fs::File, String)> {
    for idx in 0..10 {
        let name = format!(r"\\.\pipe\discord-ipc-{idx}");
        if let Ok(file) = OpenOptions::new().read(true).write(true).open(&name) {
            return Some((file, format!("discord-ipc-{idx}")));
        }
    }
    None
}

#[cfg(not(windows))]
fn open_discord_pipe() -> Option<(std::fs::File, String)> {
    None
}

fn send_handshake(pipe: &mut std::fs::File, app_id: &str) -> std::io::Result<()> {
    let payload = serde_json::json!({
        "v": 1,
        "client_id": app_id
    })
    .to_string();
    let frame = encode_frame(OP_HANDSHAKE, &payload);
    pipe.write_all(&frame)?;
    pipe.flush()?;
    let mut header = [0u8; 8];
    pipe.read_exact(&mut header)?;
    let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    if len > 0 && len < 64 * 1024 {
        let mut buf = vec![0u8; len];
        let _ = pipe.read_exact(&mut buf);
    }
    Ok(())
}

fn send_json_frame(pipe: &mut std::fs::File, payload: &str) -> std::io::Result<()> {
    let frame = encode_frame(OP_FRAME, payload);
    pipe.write_all(&frame)?;
    pipe.flush()?;
    Ok(())
}

fn worker_loop() {
    let s = shared();
    let pid = std::process::id();
    let mut pipe: Option<(std::fs::File, String, String)> = None;
    let mut applied_rev = u64::MAX;

    loop {
        let (enabled, app_id, playing, start_epoch, rev) = {
            let mut guard = s.state.lock().unwrap_or_else(|e| e.into_inner());
            if applied_rev == guard.revision {
                let wait_dur = if guard.enabled && !guard.connected {
                    Duration::from_secs(12)
                } else {
                    Duration::from_secs(30)
                };
                let (next, _) = s.wake.wait_timeout(guard, wait_dur).unwrap_or_else(|e| e.into_inner());
                guard = next;
            }
            (
                guard.enabled,
                guard.app_id.clone(),
                guard.playing,
                guard.start_epoch,
                guard.revision,
            )
        };

        if !enabled {
            if let Some((mut file, _, _)) = pipe.take() {
                let clear = build_clear_payload(pid, rev);
                let _ = send_json_frame(&mut file, &clear);
                let close = encode_frame(OP_CLOSE, "{}");
                let _ = file.write_all(&close);
            }
            let mut guard = s.state.lock().unwrap_or_else(|e| e.into_inner());
            guard.connected = false;
            guard.pipe_name = None;
            guard.last_error = None;
            applied_rev = rev;
            continue;
        }

        if pipe.as_ref().is_some_and(|(_, _, connected_id)| connected_id != &app_id) {
            if let Some((mut old_file, _, _)) = pipe.take() {
                let _ = old_file.write_all(&encode_frame(OP_CLOSE, "{}"));
            }
        }

        if pipe.is_none() {
            match open_discord_pipe() {
                Some((mut file, pipe_name)) => match send_handshake(&mut file, &app_id) {
                    Ok(()) => {
                        pipe = Some((file, pipe_name.clone(), app_id.clone()));
                        let mut guard = s.state.lock().unwrap_or_else(|e| e.into_inner());
                        guard.connected = true;
                        guard.pipe_name = Some(pipe_name);
                        guard.last_error = None;
                    }
                    Err(e) => {
                        let mut guard = s.state.lock().unwrap_or_else(|e| e.into_inner());
                        guard.connected = false;
                        guard.pipe_name = None;
                        guard.last_error = Some(format!("Discord IPC handshake failed: {e}"));
                        applied_rev = rev;
                        continue;
                    }
                },
                None => {
                    let mut guard = s.state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.connected = false;
                    guard.pipe_name = None;
                    guard.last_error = Some("Discord desktop client not detected.".to_owned());
                    applied_rev = rev;
                    continue;
                }
            }
        }

        if let Some((ref mut file, _, _)) = pipe {
            let payload = build_activity_payload(playing, start_epoch, pid, rev);
            if let Err(e) = send_json_frame(file, &payload) {
                pipe = None;
                let mut guard = s.state.lock().unwrap_or_else(|e| e.into_inner());
                guard.connected = false;
                guard.pipe_name = None;
                guard.last_error = Some(format!("Discord IPC write failed: {e}"));
            } else {
                applied_rev = rev;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_discord_ipc_little_endian_frames() {
        let frame = encode_frame(OP_FRAME, "{\"cmd\":\"SET_ACTIVITY\"}");
        assert_eq!(&frame[0..4], &1u32.to_le_bytes());
        let len = u32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]) as usize;
        assert_eq!(len, frame.len() - 8);
    }

    #[test]
    fn builds_hyperport_rich_presence_with_github_button() {
        let json_str = build_activity_payload(true, 1_700_000_000, 42, 7);
        let parsed: serde_json::Value = serde_json::from_str(&json_str).unwrap();
        let activity = &parsed["args"]["activity"];
        assert_eq!(activity["details"], "Playing via Hyperport Reborn");
        assert_eq!(activity["state"], "Using Hyperport Reborn Launcher");
        assert_eq!(activity["assets"]["large_image"], "hyperportlogo");
        assert_eq!(activity["buttons"][0]["url"], HYPERPORT_GITHUB_URL);
    }

    #[test]
    fn effective_app_id_falls_back_cleanly() {
        assert_eq!(effective_app_id(""), DEFAULT_DISCORD_APP_ID);
        assert_eq!(effective_app_id("not-numeric"), DEFAULT_DISCORD_APP_ID);
        assert_eq!(effective_app_id("123456789012345678"), "123456789012345678");
    }
}
