//! Pre-dispatch UAV barrier for compute shaders whose title accumulation
//! dispatches race on Intel Arc GPUs (`214cae4f6e1ef745`, auto exposure
//! accumulation following `d511f57ab09c0a90` with no title barrier between
//! them). Adapted from Palmline / larpcity/larp #1156.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::host::HostList;
use crate::pipeline::host::HostPipeline;

/// accumulation shader hash (`214cae4f6e1ef745`).
const LISTED: [u64; 1] = [0x214c_ae4f_6e1e_f745];

pub(crate) fn listed(hash: u64) -> bool {
    LISTED.contains(&hash)
}

pub(crate) fn listed_hex(hash: &str) -> bool {
    hash.len() == 16 && u64::from_str_radix(hash, 16).is_ok_and(listed)
}

fn env_override(name: &str) -> Option<bool> {
    let raw = std::env::var(name).ok()?;
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" => Some(true),
        "0" | "off" | "false" => Some(false),
        _ => None,
    }
}

pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        env_override("HYPERPORT_EXPOSURE_BARRIER")
            .or_else(|| env_override("PALMLINE_EXPOSURE_BARRIER"))
            .unwrap_or_else(crate::host::is_intel)
    })
}

fn wanted(listed: bool, enabled: impl FnOnce() -> bool) -> bool {
    listed && enabled()
}

static SAID: AtomicBool = AtomicBool::new(false);

pub(crate) fn before(list: &HostList, p: &HostPipeline) {
    let Some(stage) = p.stages.first() else {
        return;
    };
    if !wanted(stage.uav_barrier, on) {
        return;
    }
    crate::barriers::uav_before(list);
    if !SAID.swap(true, Ordering::Relaxed) {
        tracing::info!(
            program = %stage.shader.hash,
            "exposure barrier: recording compute UAV barrier before {} to prevent Intel Arc exposure runaway",
            stage.shader.hash,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_listed_programs_match() {
        assert!(listed(0x214c_ae4f_6e1e_f745));
        assert!(listed_hex("214cae4f6e1ef745"));
        assert!(listed_hex("214CAE4F6E1EF745"));
        assert!(!listed(0xd511_f57a_b09c_0a90));
        assert!(!listed_hex("d511f57ab09c0a90"));
        assert!(!listed_hex(""));
    }

    #[test]
    fn a_barrier_only_for_a_listed_program_with_the_switch_on() {
        assert!(wanted(true, || true));
        assert!(!wanted(true, || false));
        assert!(!wanted(false, || true));
        assert!(!wanted(false, || panic!("switch queried for unlisted shader")));
    }
}
