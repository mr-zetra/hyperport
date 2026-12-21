//! The generation of an AMD card, by its PCI device id rather than by what its driver offers.
//!
//! The RX 6000 workarounds (`LARP_HEAP_FIRST_LANE`, `LARP_HEAP_NONUNIFORM`) used to follow a
//! driver property alone: an AMD card whose driver offers no byte offset views
//! (`D3D12_OPTIONS22`) was taken for an RX 6000 card. An RX 9070 XT with the March 2026 driver
//! (Adrenalin 26.3.1, 32.0.23033.1002) offers none either, so it got the RX 6000 workarounds
//! (larp-amd #80). The card's device id says the generation whatever the driver: the id ranges
//! below are AMD's discrete Navi chips. An id outside them (an integrated GPU, a card this table
//! does not know) keeps the driver rule.

/// An AMD card generation the device id names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AmdGen {
    /// RX 5000 (Navi 10, 12, 14).
    Gen5000,
    /// RX 6000 (Navi 21, 22, 23, 24).
    Gen6000,
    /// RX 7000 (Navi 31, 32, 33).
    Gen7000,
    /// RX 9000 (Navi 48, 44).
    Gen9000,
}

impl AmdGen {
    /// The name for the log.
    pub(crate) fn name(self) -> &'static str {
        match self {
            AmdGen::Gen5000 => "RDNA 1 (RX 5000)",
            AmdGen::Gen6000 => "RDNA 2 (RX 6000)",
            AmdGen::Gen7000 => "RDNA 3 (RX 7000)",
            AmdGen::Gen9000 => "RDNA 4 (RX 9000)",
        }
    }
}

/// The generation of the discrete AMD card with PCI device id `device_id`, if the table knows it.
pub(crate) fn generation(device_id: u32) -> Option<AmdGen> {
    match device_id {
        // Navi 10 (0x731f: RX 5700 XT), Navi 14 (0x7340s: RX 5500), Navi 12 (0x7360).
        0x7310..=0x737f => Some(AmdGen::Gen5000),
        // Navi 33 mobile (0x73f0: RX 7600M XT) sits in 0x73a0..=0x73ff, so match it before Gen6000.
        0x73f0 => Some(AmdGen::Gen7000),
        // Navi 21 (0x73bf: RX 6800, 6800 XT, 6900 XT; 0x73a5: RX 6950 XT), Navi 22 (0x73df:
        // RX 6700 XT, 6750 XT), Navi 23 (0x73ff, 0x73ef: RX 6600, 6600 XT, 6650 XT), Navi 24
        // (0x743f: RX 6400, 6500 XT).
        0x73a0..=0x73ff | 0x7420..=0x743f => Some(AmdGen::Gen6000),
        // Navi 31 (0x744c: RX 7900 XTX, XT, GRE), Navi 32 (0x747e: RX 7700 XT, 7800 XT),
        // Navi 33 (0x7480: RX 7600, 7600 XT).
        0x7440..=0x749f => Some(AmdGen::Gen7000),
        // Navi 48 (0x7550: RX 9070, 9070 XT), Navi 44 (0x7590: RX 9060 XT).
        0x7500..=0x75ff => Some(AmdGen::Gen9000),
        _ => None,
    }
}

/// Whether the RX 6000 workarounds go on: by the generation where the table knows the card, else
/// (an unknown id, RDNA 1) by the driver rule, no byte offset views.
#[allow(dead_code)]
pub(crate) fn rdna2_workarounds(generation: Option<AmdGen>, byte_offset_views: bool) -> bool {
    match generation {
        Some(AmdGen::Gen6000) => true,
        Some(AmdGen::Gen7000 | AmdGen::Gen9000) => false,
        Some(AmdGen::Gen5000) | None => !byte_offset_views,
    }
}

/// Whether the driver is older than those larp-amd is tested with: an RX 7000 or RX 9000 card
/// whose driver offers no byte offset views (every driver of 2026-11 offers them on these cards;
/// the 26.3.1 of #80 does not).
#[allow(dead_code)]
pub(crate) fn driver_too_old(generation: Option<AmdGen>, byte_offset_views: bool) -> bool {
    matches!(generation, Some(AmdGen::Gen7000 | AmdGen::Gen9000)) && !byte_offset_views
}

/// The user-mode driver version `IDXGIAdapter::CheckInterfaceSupport` gives, as Windows writes
/// it (32.0.32029.2010).
#[allow(dead_code)]
pub(crate) fn driver_version(umd: i64) -> String {
    let v = umd as u64;
    format!("{}.{}.{}.{}", v >> 48, (v >> 32) & 0xffff, (v >> 16) & 0xffff, v & 0xffff)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_by_device_id() {
        // Cards of the reports.
        assert_eq!(generation(0x7550), Some(AmdGen::Gen9000)); // RX 9070 XT (#80: PCI 1002:7550)
        assert_eq!(generation(0x7590), Some(AmdGen::Gen9000)); // RX 9060 XT
        assert_eq!(generation(0x744c), Some(AmdGen::Gen7000)); // RX 7900 XTX
        assert_eq!(generation(0x747e), Some(AmdGen::Gen7000)); // RX 7800 XT
        assert_eq!(generation(0x7480), Some(AmdGen::Gen7000)); // RX 7600
        assert_eq!(generation(0x73bf), Some(AmdGen::Gen6000)); // RX 6800 XT, 6900 XT
        assert_eq!(generation(0x73a5), Some(AmdGen::Gen6000)); // RX 6950 XT
        assert_eq!(generation(0x73df), Some(AmdGen::Gen6000)); // RX 6700 XT, 6750 XT
        assert_eq!(generation(0x73ff), Some(AmdGen::Gen6000)); // RX 6600 XT
        assert_eq!(generation(0x73ef), Some(AmdGen::Gen6000)); // RX 6650 XT
        assert_eq!(generation(0x743f), Some(AmdGen::Gen6000)); // RX 6500 XT
        assert_eq!(generation(0x731f), Some(AmdGen::Gen5000)); // RX 5700 XT
        // Integrated GPUs and ids the table does not know keep the driver rule.
        assert_eq!(generation(0x15bf), None); // Radeon 780M
        assert_eq!(generation(0x164e), None); // Ryzen 7000 desktop graphics
        assert_eq!(generation(0x7380), None);
        assert_eq!(generation(0x0000), None);
    }

    #[test]
    fn rdna2_workarounds_by_card_then_driver() {
        // #80: an RX 9070 XT whose old driver offers no byte offset views keeps them off.
        assert!(!rdna2_workarounds(Some(AmdGen::Gen9000), false));
        assert!(!rdna2_workarounds(Some(AmdGen::Gen9000), true));
        assert!(!rdna2_workarounds(Some(AmdGen::Gen7000), false));
        // An RX 6000 card has them on, whatever its driver offers.
        assert!(rdna2_workarounds(Some(AmdGen::Gen6000), false));
        assert!(rdna2_workarounds(Some(AmdGen::Gen6000), true));
        // Unknown ids and RDNA 1: the driver rule, as before.
        assert!(rdna2_workarounds(None, false));
        assert!(!rdna2_workarounds(None, true));
        assert!(rdna2_workarounds(Some(AmdGen::Gen5000), false));
    }

    #[test]
    fn old_driver_warned_on_rx7000_and_rx9000_only() {
        assert!(driver_too_old(Some(AmdGen::Gen9000), false));
        assert!(driver_too_old(Some(AmdGen::Gen7000), false));
        assert!(!driver_too_old(Some(AmdGen::Gen9000), true));
        assert!(!driver_too_old(Some(AmdGen::Gen6000), false));
        assert!(!driver_too_old(None, false));
    }

    #[test]
    fn driver_version_as_windows_writes_it() {
        let v = |a: u64, b: u64, c: u64, d: u64| (a << 48 | b << 32 | c << 16 | d) as i64;
        assert_eq!(driver_version(v(32, 0, 32029, 2010)), "32.0.32029.2010");
        assert_eq!(driver_version(v(32, 0, 23033, 1002)), "32.0.23033.1002");
        assert_eq!(driver_version(v(32, 0, 21045, 29003)), "32.0.21045.29003");
    }
}
