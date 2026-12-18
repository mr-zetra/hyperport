//! Experimental XeSS Multi-Frame Generation unlocker for `libxess_fg.dll` 1.3.1.78
//! (ported from Kelvaroq, GPL-3.0-or-later). Unlocks 3x and 4x interpolation on
//! non-Intel GPUs in memory without modifying the on-disk DLL; opt out with
//! `LARP_XEFG_MFG=0`.

mod builds;
mod image;

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

use builds::{Build, Site};
use image::Module;

pub const MOST_GENERATED: u32 = 3;
#[allow(dead_code)]
const SHIPPED_MOST: u32 = 1;

static SETTING: AtomicU8 = AtomicU8::new(0);

pub fn set_setting(on: Option<bool>) {
    SETTING.store(
        match on {
            None => 0,
            Some(true) => 1,
            Some(false) => 2,
        },
        Relaxed,
    );
}

pub fn setting() -> bool {
    SETTING.load(Relaxed) != 2
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub unlocked: bool,
    pub reason_id: &'static str,
    pub reason: String,
    pub family: &'static str,
    pub runtime: Option<String>,
    pub ring: bool,
}

static DECIDED: OnceLock<Decision> = OnceLock::new();

pub fn outcome() -> Option<&'static Outcome> {
    DECIDED.get().map(|d| &d.outcome)
}

pub fn unlocked() -> bool {
    outcome().is_some_and(|o| o.unlocked)
}

/// Frame-generation ceiling for `xess` (`xefg` + `xefg_mfg`).
#[allow(dead_code)]
pub(crate) fn ceiling() -> Option<u32> {
    bound(outcome().map(|o| o.family), unlocked())
}

#[allow(dead_code)]
fn bound(family: Option<&str>, unlocked: bool) -> Option<u32> {
    match family {
        Some("intel") => None,
        _ if unlocked => Some(MOST_GENERATED),
        _ => Some(SHIPPED_MOST),
    }
}

fn env_choice() -> Option<bool> {
    let word = std::env::var("LARP_XEFG_MFG").ok()?;
    let choice = word_choice(&word);
    if choice.is_none() {
        tracing::warn!("XeSS frame generation unlock: LARP_XEFG_MFG={word} is not 0 or 1: ignored");
    }
    choice
}

fn word_choice(word: &str) -> Option<bool> {
    match word.trim().to_ascii_lowercase().as_str() {
        "0" | "off" | "false" | "no" => Some(false),
        "1" | "on" | "true" | "yes" => Some(true),
        _ => None,
    }
}

fn ring_asked() -> bool {
    std::env::var("LARP_XEFG_MFG_RING").is_ok_and(|v| word_choice(&v) == Some(true))
}

fn gpu_family() -> &'static str {
    let vendor = crate::host::host()
        .and_then(|h| h.adapter_vendor())
        .unwrap_or(0);
    match vendor {
        0x8086 => "intel",
        0x10DE => "nvidia",
        0x1002 => "amd",
        _ => "other",
    }
}

#[derive(Clone, Copy, Debug)]
struct Asked {
    player: bool,
    env: Option<bool>,
}

#[derive(Debug)]
struct Decision {
    outcome: Outcome,
    damaged: bool,
}

pub(crate) fn prepare(module: usize) -> Result<(), String> {
    if let Some(d) = DECIDED.get() {
        return if d.damaged { Err(d.outcome.reason.clone()) } else { Ok(()) };
    }
    let asked = Asked {
        player: setting(),
        env: env_choice(),
    };
    let family = gpu_family();
    let mut loaded = image::Loaded::new(module);
    let decided = decide(asked, family, &mut loaded, ring_asked);
    let o = &decided.outcome;
    let runtime = o.runtime.as_deref().unwrap_or("?");
    if o.unlocked {
        tracing::info!(
            runtime,
            family,
            ring = o.ring,
            "XeSS frame generation unlock: unlocked in memory, up to {}x",
            MOST_GENERATED + 1
        );
    } else if decided.damaged {
        tracing::error!(runtime, family, "XeSS frame generation unlock: {}", o.reason);
    } else {
        tracing::info!(
            runtime,
            family,
            reason_id = o.reason_id,
            "XeSS frame generation unlock: not applied: {}",
            o.reason
        );
    }
    let damaged = decided.damaged.then(|| o.reason.clone());
    let _ = DECIDED.set(decided);
    damaged.map_or(Ok(()), Err)
}

fn decide(
    asked: Asked,
    family: &'static str,
    module: &mut impl Module,
    ring: impl FnOnce() -> bool,
) -> Decision {
    let mut runtime = None;
    let refuse = |reason_id: &'static str, reason: String, runtime: &Option<String>| Decision {
        outcome: Outcome {
            unlocked: false,
            reason_id,
            reason,
            family,
            runtime: runtime.clone(),
            ring: false,
        },
        damaged: false,
    };
    match asked.env {
        Some(false) => return refuse("off_by_env", "LARP_XEFG_MFG=0".into(), &runtime),
        None if !asked.player => {
            return refuse("off_by_player", "turned off in settings".into(), &runtime);
        }
        _ => {}
    }
    if family == "intel" {
        return refuse(
            "intel_native",
            "Intel GPU runs XeSS multi-frame generation natively".into(),
            &runtime,
        );
    }
    let Some(version) = module.version() else {
        return refuse("runtime_version", "runtime has no readable file version".into(), &runtime);
    };
    runtime = Some(builds::version_text(version));
    let Some(build) = builds::known(version) else {
        return refuse(
            "runtime_version",
            format!("runtime {} is not a known unlock build ({})", builds::version_text(version), builds::listed()),
            &runtime,
        );
    };
    if let Err(why) = check_file(module, build) {
        return refuse("runtime_digest", why, &runtime);
    }
    if let Err(why) = check_image(module, build) {
        return refuse("runtime_image", why, &runtime);
    }
    let mut sites: Vec<&'static Site> = build.sites.iter().collect();
    let ring = ring();
    if ring {
        sites.push(&build.ring);
    }
    if let Err((reason_id, why)) = check_sites(module, &sites) {
        return refuse(reason_id, why, &runtime);
    }
    match write_all(module, &sites) {
        Ok(()) => Decision {
            outcome: Outcome {
                unlocked: true,
                reason_id: "unlocked",
                reason: format!("{} sites rewritten in memory; disk file unchanged", sites.len()),
                family,
                runtime,
                ring,
            },
            damaged: false,
        },
        Err((why, undone)) => {
            let reason = if undone {
                format!("{why}; all sites restored")
            } else {
                format!("{why}; runtime left partially patched and unusable")
            };
            Decision {
                damaged: !undone,
                ..refuse("write_failed", reason, &runtime)
            }
        }
    }
}

fn check_file(module: &impl Module, build: &Build) -> Result<(), String> {
    let (size, digest) = module.file()?;
    if size != build.file_size || digest != build.sha256 {
        return Err(format!(
            "file ({size} bytes, sha256 {}...) differs from pinned {} ({}...)",
            digest.get(..12).unwrap_or(&digest),
            build.file_size,
            &build.sha256[..12]
        ));
    }
    Ok(())
}

fn check_image(module: &impl Module, build: &Build) -> Result<(), String> {
    let header = module
        .read(0, image::HEADER_BYTES)
        .as_deref()
        .and_then(image::header)
        .ok_or("mapped image has no readable x64 PE header")?;
    if header.timestamp != build.timestamp || header.size_of_image != build.size_of_image {
        return Err(format!(
            "mapped image ({:#x}, {:#x}) differs from pinned ({:#x}, {:#x})",
            header.timestamp, header.size_of_image, build.timestamp, build.size_of_image
        ));
    }
    if header.text != Some(build.text) {
        return Err(format!("mapped .text ({:x?}) differs from pinned ({:x?})", header.text, build.text));
    }
    Ok(())
}

fn check_sites(module: &impl Module, sites: &[&Site]) -> Result<(), (&'static str, String)> {
    for site in sites {
        let len = site.original.len();
        let Some(now) = module.read(site.rva, len) else {
            return Err(("page_refused", format!("{} site is unreadable", site.role)));
        };
        if now != site.original {
            return Err(("site_changed", format!("{} site at {:#x} was modified by another tool", site.role, site.rva)));
        }
        match module.page(site.rva, len) {
            Some(page) if page.as_shipped() => {}
            page => return Err(("page_refused", format!("{} site page differs from shipped ({page:?})", site.role))),
        }
    }
    Ok(())
}

fn write_all(module: &mut impl Module, sites: &[&Site]) -> Result<(), (String, bool)> {
    for (done, site) in sites.iter().enumerate() {
        let span = site.span();
        let at = site.rva + span.start as u32;
        let failed = match module.write(at, &site.patched[span.clone()]) {
            Err(why) => Some(format!("{} site write failed: {why}", site.role)),
            Ok(()) if module.read(at, span.len()).as_deref() != Some(&site.patched[span.clone()]) => {
                Some(format!("{} site verification failed", site.role))
            }
            Ok(()) => match module.page(site.rva, site.original.len()) {
                Some(page) if page.as_shipped() => None,
                page => Some(format!("{} site page protection not restored ({page:?})", site.role)),
            },
        };
        if let Some(why) = failed {
            return Err((why, put_back(module, &sites[..=done])));
        }
    }
    Ok(())
}

fn put_back(module: &mut impl Module, sites: &[&Site]) -> bool {
    let mut whole = true;
    for site in sites.iter().rev() {
        let span = site.span();
        let at = site.rva + span.start as u32;
        let original = &site.original[span.clone()];
        if module.read(at, span.len()).as_deref() == Some(original) {
            continue;
        }
        whole &= module.write(at, original).is_ok()
            && module.read(at, span.len()).as_deref() == Some(original);
    }
    whole
}

#[cfg(test)]
mod tests {
    use super::{MOST_GENERATED, bound};

    #[test]
    fn ceiling_tracks_gpu_vendor_and_unlock_state() {
        assert_eq!(bound(Some("intel"), false), None);
        assert_eq!(bound(Some("nvidia"), true), Some(MOST_GENERATED));
        assert_eq!(bound(Some("amd"), false), Some(1));
    }
}
