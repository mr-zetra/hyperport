// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted for HYPERPORT (Powered by Zetra) from LarpCity (`apps/larp/src/safe_mode.rs`).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::Console;

pub const STREAM_BUDGET_MB: u64 = 2000;
pub const CARD_BUDGET_MB: u64 = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Override {
    pub var: &'static str,
    pub value: String,
    pub why: &'static str,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Given {
    pub console: Option<Console>,
    pub stream_budget: Option<u64>,
    pub card_budget: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub safe: bool,
    pub strict: bool,
    pub console: Option<Console>,
    pub stream_budget: Option<u64>,
    pub card_budget: Option<u64>,
    pub overrides: Vec<Override>,
    pub left_alone: Vec<(&'static str, &'static str)>,
    pub given: Given,
    pub from_previous_crash: bool,
}

impl Plan {
    pub fn from_previous_crash(mut self) -> Self {
        self.from_previous_crash = true;
        self
    }
}

pub fn env_flags(safe: Option<&str>, strict: Option<&str>) -> (bool, bool) {
    let strict = is_on(strict);
    (is_on(safe) || strict, strict)
}

pub fn from_env() -> (bool, bool) {
    let safe = std::env::var("HYPERPORT_SAFE_MODE")
        .ok()
        .or_else(|| std::env::var("LARP_SAFE_MODE").ok());
    let strict = std::env::var("HYPERPORT_SAFE_STRICT")
        .ok()
        .or_else(|| std::env::var("LARP_SAFE_STRICT").ok());
    env_flags(safe.as_deref(), strict.as_deref())
}

fn is_on(value: Option<&str>) -> bool {
    value.is_some_and(|v| {
        matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "on" | "yes"
        )
    })
}

pub fn pipelines_dir(cache_dir: &Path) -> PathBuf {
    cache_dir.join("pipelines").join("safe-mode")
}

const MARKER_FILE: &str = "safe-mode.marker";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Executable {
    pub path: PathBuf,
    pub size: u64,
    pub modified: Option<u128>,
}

impl Executable {
    pub fn of(exe: &Path) -> std::io::Result<Self> {
        let path = std::fs::canonicalize(exe)
            .or_else(|_| std::path::absolute(exe))
            .unwrap_or_else(|_| exe.to_path_buf());
        let metadata = std::fs::metadata(&path)?;
        let modified = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|age| age.as_nanos());
        Ok(Self {
            path,
            size: metadata.len(),
            modified,
        })
    }
}

fn marker_text(exe: &Executable) -> Option<String> {
    let path = exe.path.to_str()?;
    if path.contains(['\n', '\r']) {
        return None;
    }
    let modified = exe
        .modified
        .map_or_else(|| "none".to_owned(), |nanos| nanos.to_string());
    Some(format!(
        "hyperport-safe-mode-marker=1\npath={path}\nsize={}\nmodified={modified}\n",
        exe.size
    ))
}

fn parse_marker(text: &str) -> Option<Executable> {
    let mut lines = text.lines();
    if lines.next()? != "hyperport-safe-mode-marker=1" {
        return None;
    }
    let (mut path, mut size, mut modified) = (None, None, None);
    for line in lines.filter(|line| !line.is_empty()) {
        let (key, value) = line.split_once('=')?;
        match key {
            "path" if path.is_none() => path = Some(PathBuf::from(value)),
            "size" if size.is_none() => size = Some(value.parse::<u64>().ok()?),
            "modified" if modified.is_none() => {
                modified = Some(if value == "none" {
                    None
                } else {
                    Some(value.parse::<u128>().ok()?)
                });
            }
            _ => return None,
        }
    }
    Some(Executable {
        path: path?,
        size: size?,
        modified: modified?,
    })
}

pub fn marker_path(cache_dir: &Path) -> PathBuf {
    cache_dir.join(MARKER_FILE)
}

#[derive(Clone)]
pub struct CrashMarker {
    path: PathBuf,
    exe: Executable,
}

pub struct CrashMarkerGuard(Option<CrashMarker>);

impl Drop for CrashMarkerGuard {
    fn drop(&mut self) {
        if let Some(marker) = &self.0 {
            marker.clear();
        }
    }
}

impl CrashMarker {
    pub fn new(cache_dir: &Path, exe: &Path) -> Option<Self> {
        Executable::of(exe).ok().map(|exe| Self {
            path: marker_path(cache_dir),
            exe,
        })
    }

    pub fn take_previous(&self) -> bool {
        let Ok(text) = std::fs::read_to_string(&self.path) else {
            return false;
        };
        let current = parse_marker(&text).is_some_and(|previous| previous == self.exe);
        self.clear();
        current
    }

    pub fn arm_guard(self) -> CrashMarkerGuard {
        if let Some(text) = marker_text(&self.exe) {
            let _ = write_atomic(&self.path, &text);
        }
        CrashMarkerGuard(Some(self))
    }

    pub fn clear(&self) {
        match std::fs::remove_file(&self.path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => tracing::warn!(
                "safe mode: crash marker {} not removed ({error})",
                self.path.display()
            ),
        }
    }
}

fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    larp_core::ensure_outside_repo(dir).map_err(std::io::Error::other)?;
    std::fs::create_dir_all(dir)?;
    let temp = dir.join(format!(".{MARKER_FILE}.{}.tmp", std::process::id()));
    let written = (|| {
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written
}

pub fn plan(safe: bool, strict: bool, cache_dir: &Path, given: Given) -> Plan {
    let safe = safe || strict;
    if !safe {
        return Plan {
            safe: false,
            strict: false,
            console: given.console,
            stream_budget: given.stream_budget,
            card_budget: given.card_budget,
            overrides: Vec::new(),
            left_alone: Vec::new(),
            given,
            from_previous_crash: false,
        };
    }

    let mut overrides = vec![Override {
        var: "LARP_NO_MODS",
        value: "1".to_owned(),
        why: "no mods are loaded in Safe Mode",
    }];
    if strict {
        overrides.extend([
            Override {
                var: "LARP_MFG_UNLOCKER",
                value: "0".to_owned(),
                why: "MFG Unlocker disabled in Strict Safe Mode",
            },
            Override {
                var: "LARP_FRAME_GENERATION",
                value: "off".to_owned(),
                why: "frame generation off in Strict Safe Mode",
            },
            Override {
                var: "LARP_DISPLAY_MODE",
                value: "windowed".to_owned(),
                why: "windowed presentation in Strict Safe Mode",
            },
            Override {
                var: "LARP_PIPELINE_CACHE_DIR",
                value: pipelines_dir(cache_dir).to_string_lossy().into_owned(),
                why: "isolated strict safe-mode pipeline cache",
            },
            Override {
                var: "LARP_UPSCALER",
                value: "off".to_owned(),
                why: "native title upscaler only",
            },
            Override {
                var: "LARP_SHADER_REPLACE",
                value: "0".to_owned(),
                why: "translated shaders only, no replacements",
            },
        ]);
    }

    let mut left_alone = Vec::new();
    if strict {
        left_alone.push(("LARP_AGILITY", "Agility SDK is chosen before CLI parsing"));
    }

    Plan {
        safe: true,
        strict,
        console: given.console.or(Some(Console::SeriesS)),
        stream_budget: given.stream_budget.or(Some(STREAM_BUDGET_MB)),
        card_budget: if strict {
            given.card_budget.or(Some(CARD_BUDGET_MB))
        } else {
            given.card_budget
        },
        overrides,
        left_alone,
        given,
        from_previous_crash: false,
    }
}

pub fn apply(plan: &Plan) {
    if !plan.safe {
        return;
    }
    for o in &plan.overrides {
        // SAFETY: called at startup before title threads spawn.
        unsafe { std::env::set_var(o.var, &o.value) };
    }
    for line in banner(plan).lines() {
        println!("{line}");
        tracing::info!("{line}");
    }
}

pub fn banner(plan: &Plan) -> String {
    if !plan.safe {
        return String::new();
    }
    let mut text = String::new();
    text.push_str(if plan.strict {
        "HYPERPORT SAFE MODE (strict): crash-recovery overrides for this run\n"
    } else {
        "HYPERPORT SAFE MODE: crash-recovery overrides for this run\n"
    });
    if plan.from_previous_crash {
        text.push_str("  reason: previous run exited without clearing crash marker\n");
    }
    for o in &plan.overrides {
        text.push_str(&format!("  {}={}  ({})\n", o.var, o.value, o.why));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_mode_plan_isolates_pipelines_and_disables_mods() {
        let dir = std::env::temp_dir().join("hyperport-safe-mode-test");
        let p = plan(true, false, &dir, Given::default());
        assert!(p.safe);
        assert!(!p.strict);
        assert_eq!(p.stream_budget, Some(STREAM_BUDGET_MB));
        assert_eq!(p.card_budget, None);
        assert!(p.overrides.iter().any(|o| o.var == "LARP_NO_MODS" && o.value == "1"));
        assert!(!p.overrides.iter().any(|o| o.var == "LARP_FRAME_GENERATION"));
        assert!(!p.overrides.iter().any(|o| o.var == "LARP_MFG_UNLOCKER"));
        assert!(!p.overrides.iter().any(|o| o.var == "LARP_PIPELINE_CACHE_DIR"));

        let strict_p = plan(true, true, &dir, Given::default());
        assert!(strict_p.strict);
        assert_eq!(strict_p.card_budget, Some(CARD_BUDGET_MB));
        assert!(strict_p.overrides.iter().any(|o| o.var == "LARP_FRAME_GENERATION" && o.value == "off"));
        assert!(strict_p.overrides.iter().any(|o| o.var == "LARP_PIPELINE_CACHE_DIR"));
    }
}
