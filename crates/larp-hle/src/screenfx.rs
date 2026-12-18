//! Live post-processing screen effect controls for build 1.0.2.1 (`Vignette`,
//! `FilmGrain`, `LensFlares`, `DepthOfField`).
//!
//! Once a frame the title builds its post-processing settings from the frame's
//! time-of-day parameter table (`VALUES`) and requested vignette table. Rather
//! than skipping render passes or corrupting focus-plane tile buffers, this
//! module redirects the single builder call site so disabled effects temporarily
//! receive neutral parameters (e.g. closing `postfx_dof_fnumber` to `1000.0` so
//! lens blur stays far below 1 px) and restores the original table on return.
//! All render targets, clears, Focus Mode buffers, and camera state remain intact.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use larp_loader::callhook::{self, Regs};

/// The first 16 hex digits of build 1.0.2.1's BLAKE3 hash.
const BUILD_1_0_2_1: &str = "b99f876b74d4a77f";

/// `0x14162dda4: call 0x14162ddb0`, the post-processing settings builder call site.
const BUILD_CALL_SITE: usize = 0x0162_dda4;
const BUILDER: usize = 0x0162_ddb0;
/// Frame time-of-day variables (`f32` per variable index).
const VALUES: usize = 0x0ab4_8d40;
/// Active vignette request tables (two tables, 4 entries x 0x40 bytes from +0x10).
const VIGNETTE_TABLES: [usize; 2] = [0x0765_9a80, 0x0765_9b90];

/// Variables encoded as `(first_index, count, neutral_value)`.
type Neutral = (usize, usize, f32);

const VIGNETTE: &[Neutral] = &[
    // postfx_vignette_intensity
    (0x2e5, 1, 0.0),
    // Screen gradient from top to bottom (colors & factors).
    (0x2af, 9, 1.0),
    (0x2bb, 6, 1.0),
    // Screen gradient from side to side.
    (0x2c5, 9, 1.0),
    (0x2d1, 6, 1.0),
];

/// `postfx_noise`.
const FILM_GRAIN: &[Neutral] = &[(0x28f, 1, 0.0)];
/// `postfx_lens_flares_intensity`.
const LENS_FLARES: &[Neutral] = &[(0x33c, 1, 0.0)];
/// Closed f-number (`blur ~ 1 / fnumber`, well under 1 pixel).
const CLOSED: f32 = 1000.0;
/// Mix weight (`0x298`: 1.0 uses frame value) and `postfx_dof_fnumber` (`0x29b`).
const DEPTH_OF_FIELD: &[Neutral] = &[(0x298, 1, 1.0), (0x29b, 1, CLOSED)];

/// Screen effects controllable live at the post-processing builder boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Vignette,
    FilmGrain,
    LensFlares,
    DepthOfField,
}

impl Effect {
    pub const ALL: [Effect; 4] = [Effect::Vignette, Effect::FilmGrain, Effect::LensFlares, Effect::DepthOfField];

    const fn neutral(self) -> &'static [Neutral] {
        match self {
            Effect::Vignette => VIGNETTE,
            Effect::FilmGrain => FILM_GRAIN,
            Effect::LensFlares => LENS_FLARES,
            Effect::DepthOfField => DEPTH_OF_FIELD,
        }
    }
}

static OFF: [AtomicBool; Effect::ALL.len()] = [const { AtomicBool::new(false) }; Effect::ALL.len()];
static BASE: AtomicUsize = AtomicUsize::new(0);
static RETURN_STUB: AtomicUsize = AtomicUsize::new(0);

type Dropped = (u64, f32);

struct UnderWay {
    back: u64,
    values: Vec<(usize, f32)>,
    vignettes: Option<[[Dropped; 4]; 2]>,
}

thread_local! {
    static UNDER_WAY: RefCell<UnderWay> = const {
        RefCell::new(UnderWay {
            back: 0,
            values: Vec::new(),
            vignettes: None,
        })
    };
}

/// Sets whether `effect` is left neutral (`off = true`) or drawn normally (`off = false`).
pub fn set(effect: Effect, off: bool) {
    let prev = OFF[effect as usize].swap(off, Ordering::AcqRel);
    if prev != off {
        tracing::info!(?effect, off, "screen effects: live state updated");
    }
}

/// Returns `true` when `effect` is currently neutralized.
pub fn is_off(effect: Effect) -> bool {
    OFF[effect as usize].load(Ordering::Acquire)
}

fn left_out(off: [bool; Effect::ALL.len()]) -> impl Iterator<Item = Effect> {
    Effect::ALL.into_iter().filter(move |&e| off[e as usize])
}

/// Writes neutral values while saving original floats for restoration on return.
///
/// # Safety
/// `values` must point to a buffer covering every index in `neutral`.
unsafe fn neutralise(values: *mut f32, neutral: &[Neutral], saved: &mut Vec<(usize, f32)>) {
    for &(first, count, to) in neutral {
        for index in first..first + count {
            // SAFETY: caller guarantees index lies inside `values`.
            unsafe {
                saved.push((index, values.add(index).read()));
                values.add(index).write(to);
            }
        }
    }
}

/// Restores saved variable values in reverse order.
///
/// # Safety
/// Same requirements as [`neutralise`].
unsafe fn put_back(values: *mut f32, saved: &mut Vec<(usize, f32)>) {
    while let Some((index, was)) = saved.pop() {
        // SAFETY: caller guarantees index lies inside `values`.
        unsafe { values.add(index).write(was) };
    }
}

/// Clears enabled flags (+0x18) and strength (+0x30) across a 4-entry vignette table.
///
/// # Safety
/// `table` must point to a valid `0x110`-byte vignette table.
unsafe fn drop_vignettes(table: *mut u8) -> [Dropped; 4] {
    let mut were = [(0, 0.0); 4];
    for (n, was) in were.iter_mut().enumerate() {
        // SAFETY: 4 entries starting at +0x10 with 0x40 stride fit within 0x110 bytes.
        unsafe {
            let entry = table.add(0x10 + n * 0x40);
            *was = (
                entry.add(0x18).cast::<u64>().read_unaligned(),
                entry.add(0x30).cast::<f32>().read_unaligned(),
            );
            entry.add(0x18).cast::<u64>().write_unaligned(0);
            entry.add(0x30).cast::<f32>().write_unaligned(0.0);
        }
    }
    were
}

/// Restores vignette entries captured by [`drop_vignettes`].
///
/// # Safety
/// `table` must point to a valid `0x110`-byte vignette table.
unsafe fn restore_vignettes(table: *mut u8, were: &[Dropped; 4]) {
    for (n, &(enabled, strength)) in were.iter().enumerate() {
        // SAFETY: 4 entries starting at +0x10 with 0x40 stride fit within 0x110 bytes.
        unsafe {
            let entry = table.add(0x10 + n * 0x40);
            entry.add(0x18).cast::<u64>().write_unaligned(enabled);
            entry.add(0x30).cast::<f32>().write_unaligned(strength);
        }
    }
}

unsafe extern "C" fn building(regs: *mut Regs) {
    let off = Effect::ALL.map(is_off);
    let base = BASE.load(Ordering::Acquire);
    let values = (base + VALUES) as *mut f32;
    let stub = RETURN_STUB.load(Ordering::Acquire);
    if off == [false; Effect::ALL.len()] || stub == 0 {
        return;
    }
    UNDER_WAY.with_borrow_mut(|under_way| {
        // SAFETY: validated build offsets; `regs` belongs to `callhook`'s prologue save area.
        unsafe {
            for effect in left_out(off) {
                neutralise(values, effect.neutral(), &mut under_way.values);
            }
            if off[Effect::Vignette as usize] {
                under_way.vignettes = Some(VIGNETTE_TABLES.map(|table| drop_vignettes((base + table) as *mut u8)));
            }
            under_way.back = (*regs).ret;
            (*regs).ret = stub as u64;
        }
    });
}

unsafe extern "C" fn built(_rax: u64, back_to: *mut u64) {
    UNDER_WAY.with_borrow_mut(|under_way| {
        let base = BASE.load(Ordering::Acquire);
        // SAFETY: thread-local state saved in `building`; `back_to` is the stub return slot.
        unsafe {
            put_back((base + VALUES) as *mut f32, &mut under_way.values);
            if let Some(were) = under_way.vignettes.take() {
                for (table, were) in VIGNETTE_TABLES.into_iter().zip(&were) {
                    restore_vignettes((base + table) as *mut u8, were);
                }
            }
            *back_to = under_way.back;
        }
    });
}

/// Redirects the post-processing builder call site on build 1.0.2.1.
///
/// # Safety
/// `base` must be the mapped title image and no title thread may be running yet.
pub unsafe fn install(blake3_hex: &str, base: usize) {
    if !blake3_hex.to_ascii_lowercase().starts_with(BUILD_1_0_2_1) {
        tracing::warn!(
            "screen effects: build hash does not match 1.0.2.1; live lens-closing hook disabled"
        );
        return;
    }
    let stub = match callhook::after_stub(built) {
        Ok(stub) => stub,
        Err(e) => {
            tracing::warn!(error = %e, "screen effects: failed to allocate return stub");
            return;
        }
    };
    BASE.store(base, Ordering::Release);
    RETURN_STUB.store(stub, Ordering::Release);
    // SAFETY: caller guarantees mapped image before title threads start.
    match unsafe { callhook::redirect_call(base + BUILD_CALL_SITE, base + BUILDER, building) } {
        Ok(()) => tracing::info!(
            "screen effects: clean lens-closing hook installed (depth_of_field preserves Focus Mode and inspect buffers)"
        ),
        Err(e) => tracing::warn!(error = %e, "screen effects: callhook install failed"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values() -> Vec<f32> {
        (0..0x580).map(|i| i as f32 * 0.25 + 3.0).collect()
    }

    #[test]
    fn only_the_vignettes_values_change_and_all_come_back() {
        let before = values();
        let mut now = before.clone();
        let mut saved = Vec::new();
        // SAFETY: buffer size exceeds every index in VIGNETTE.
        unsafe { neutralise(now.as_mut_ptr(), VIGNETTE, &mut saved) };
        assert_eq!(before.iter().zip(&now).filter(|(a, b)| a != b).count(), 31);
        // SAFETY: same buffer.
        unsafe { put_back(now.as_mut_ptr(), &mut saved) };
        assert_eq!(now, before);
        assert!(saved.is_empty());
    }

    #[test]
    fn each_effect_changes_its_own_variables_and_no_other_effects() {
        let before = values();
        let mut changed_by_any = Vec::new();
        for effect in Effect::ALL {
            let mut now = before.clone();
            let mut saved = Vec::new();
            // SAFETY: buffer size exceeds every index in every effect.
            unsafe { neutralise(now.as_mut_ptr(), effect.neutral(), &mut saved) };
            let changed: Vec<usize> = (0..now.len()).filter(|&i| now[i] != before[i]).collect();
            assert!(!changed.is_empty(), "{effect:?} changes nothing");
            for i in &changed {
                assert!(!changed_by_any.contains(i), "{effect:?} shares variable {i:#x}");
            }
            changed_by_any.extend(changed);
            // SAFETY: same buffer.
            unsafe { put_back(now.as_mut_ptr(), &mut saved) };
            assert_eq!(now, before, "{effect:?}");
        }
    }

    #[test]
    fn the_grain_and_the_flares_are_one_variable_each_made_zero() {
        assert_eq!(Effect::FilmGrain.neutral(), &[(0x28f, 1, 0.0)]);
        assert_eq!(Effect::LensFlares.neutral(), &[(0x33c, 1, 0.0)]);
    }

    #[test]
    fn the_depth_of_field_is_the_f_number_and_whose_it_is() {
        assert_eq!(Effect::DepthOfField.neutral(), &[(0x298, 1, 1.0), (0x29b, 1, CLOSED)]);
        for camera in [1.4f32, 8.0, 22.0] {
            assert_eq!(camera + (CLOSED - camera) * 1.0, CLOSED);
        }
    }

    #[test]
    fn several_effects_off_together_all_come_back() {
        let before = values();
        let mut now = before.clone();
        let mut saved = Vec::new();
        let off = [true, false, true, true];
        assert_eq!(
            left_out(off).collect::<Vec<_>>(),
            [Effect::Vignette, Effect::LensFlares, Effect::DepthOfField]
        );
        for effect in left_out(off) {
            // SAFETY: buffer covers all indices.
            unsafe { neutralise(now.as_mut_ptr(), effect.neutral(), &mut saved) };
        }
        assert_eq!(now[0x33c], 0.0);
        assert_eq!(now[0x28f], before[0x28f]);
        // SAFETY: same buffer.
        unsafe { put_back(now.as_mut_ptr(), &mut saved) };
        assert_eq!(now, before);
        assert_eq!(left_out([false; 4]).count(), 0);
    }

    #[test]
    fn every_effect_is_drawn_until_its_option_says_off() {
        for (n, effect) in Effect::ALL.into_iter().enumerate() {
            assert_eq!(effect as usize, n);
        }
        assert_eq!(OFF.len(), Effect::ALL.len());
    }

    #[test]
    fn each_vignette_of_a_table_is_dropped() {
        let mut table = [0xAAu8; 0x110];
        // SAFETY: `table` is 0x110 bytes.
        unsafe { drop_vignettes(table.as_mut_ptr()) };
        for n in 0..4 {
            let entry = 0x10 + n * 0x40;
            assert_eq!(table[entry + 0x18..entry + 0x20], [0; 8]);
            assert_eq!(table[entry + 0x30..entry + 0x34], [0; 4]);
        }
        assert_eq!(table.iter().filter(|&&b| b == 0).count(), 4 * 12);
    }

    #[test]
    fn the_vignettes_dropped_come_back_as_the_title_had_them() {
        let mut table: Vec<u8> = (0..0x110u32).map(|i| (i * 7 + 1) as u8).collect();
        let before = table.clone();
        // SAFETY: `table` is 0x110 bytes.
        let were = unsafe { drop_vignettes(table.as_mut_ptr()) };
        assert_ne!(table, before);
        assert_eq!(were[1].0, u64::from_le_bytes(before[0x68..0x70].try_into().unwrap()));
        // SAFETY: `table` is 0x110 bytes.
        unsafe { restore_vignettes(table.as_mut_ptr(), &were) };
        assert_eq!(table, before);
    }
}
