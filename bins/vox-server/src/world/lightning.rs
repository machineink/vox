//! Lightning's dice and rules (moved verbatim from world.rs, G2).

use super::*;

/// Lightning is rolled once a second of sim time (`sim::TICK_MS` is half a second, so every other tick).
pub(super) const LIGHTNING_EVERY: u64 = 1000 / sim::TICK_MS;
/// Most strikes a second on a tile, so a storm cannot flood one tile's fire.
pub(super) const MAX_STRIKES: i32 = 2;
/// A strike is told to players this near: 64 m, in blocks.
pub(super) const LIGHTNING_NEAR: f32 = vox_core::in_blocks(64.0);
/// A player is told of a strike at most this often: 10 s of sim ticks.
pub(super) const LIGHTNING_TELL_TICKS: u64 = 10_000 / sim::TICK_MS;
/// The salts of lightning's dice (`lightning_roll`), apart from the fire's, snow's and wet's.
pub(super) const SALT_STRIKE: u8 = 160;
pub(super) const SALT_COL_X: u8 = 161;
pub(super) const SALT_COL_Z: u8 = 162;

/// A 32-bit seeded roll for lightning: strike `strike` (0 or 1 in a second) and `which` (its chance,
/// or its column x or z). Four of the sim's byte rolls, one for each byte, so it is as deterministic
/// as the fire's rolls. Four bytes, not two: a 16-bit roll could never strike at a chance below one
/// in 65,536 a second, and a weak storm's chance can be far below that.
pub(super) fn lightning_roll(seed: u32, tick: u64, strike: i32, which: u8) -> u32 {
    (0..4).fold(0u32, |v, b| (v << 8) | u32::from(sim::roll(seed, tick, [strike, b, 0], which)))
}

/// The plot rule for fire (docs/design/block-state.md §4): fire never enters a cell in a plot its
/// igniter cannot build in. The same test the edit path makes (`Why::Claimed`).
pub(super) fn may_burn(plots: &[Plot], cell: [i32; 3], account: Option<u64>) -> bool {
    !plots.iter().any(|pl| pl.holds(cell) && !account.is_some_and(|a| pl.builders.contains(&a)))
}
