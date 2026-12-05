//! Char decay (docs/design/char-decay-and-far-state.md, decisions 1 and 3): how a burnt plant's
//! `PlantChar` counts down to 0 and the ground grows back. The value itself is the clock: each
//! pass of a cell's regrow roll takes one step off it, so no timer is stored. As the other rules,
//! every roll is [`roll`], so no clock, no RNG and no float: every server makes the same changes
//! from the same ticks. Nothing here touches the network or the world's blocks; the sweep applies
//! the values these return.

use vox_core::world::Cell;

use crate::sim::roll;

/// Ticks between two regrow rolls of one cell. Each cell rolls once per period, at a phase of its
/// own (see [`phase`]), so the cells of one patch do not all roll on the same tick. A value of
/// 255 takes 16 passes, and a pass comes about every two periods, so about 68 minutes.
pub const PERIOD: u64 = 256;
/// A pass succeeds when its roll is below this (out of 256): half the periods pass, so a step
/// comes about every two periods.
pub const REGROW_CHANCE: u8 = 128;
/// How much one pass takes off a value. 16 passes take 255 to 0.
pub const STEP: u16 = 16;
/// Most passes one read counts. A read after a long gap (a world that slept) would otherwise
/// count one pass per period of the gap; with the cap, a plant takes at most 16 state changes to
/// reach 0.
pub const MAX_PASSES: u64 = 16;

// The salts of the rolls this module makes (see `sim::roll`). They sit above the other rules'
// salts, so a roll here never matches one of theirs.
const SALT_PHASE: u8 = 60;
const SALT_REGROW: u8 = 61;

/// The tick phase (0 to 255) at which this cell rolls, fixed for the cell and the seed.
pub fn phase(seed: u32, cell: Cell) -> u64 {
    u64::from(roll(seed, 0, cell, SALT_PHASE))
}

/// How many of the ticks in `(tick - gap, tick]` are a pass of this cell, at most [`MAX_PASSES`].
/// A pass is a tick whose number is `phase` modulo [`PERIOD`] where the regrow roll succeeds. The
/// first candidate is found with integer arithmetic and the rest step by a period, so the work is
/// at most `gap / PERIOD + 1` rolls however long the gap.
pub fn passes(seed: u32, cell: Cell, tick: u64, gap: u64) -> u64 {
    if gap == 0 {
        return 0;
    }
    // The range starts at `tick - gap + 1`, and at 0 if the gap reaches back past the start.
    let start = if gap > tick { 0 } else { tick - gap + 1 };
    let phase = phase(seed, cell);
    let mut t = start + (phase + PERIOD - start % PERIOD) % PERIOD;
    let mut count = 0;
    while t <= tick && count < MAX_PASSES {
        if roll(seed, t, cell, SALT_REGROW) < REGROW_CHANCE {
            count += 1;
        }
        match t.checked_add(PERIOD) {
            Some(next) => t = next,
            None => break,
        }
    }
    count
}

/// The value of a burnt cell after `gap` ticks: one step off for each pass, and never below 0.
/// Lowering a value only ever takes steps, so a read after a gap gives the same value as reading
/// every tick of the gap (saturating subtraction composes).
pub fn next_value(seed: u32, cell: Cell, tick: u64, gap: u64, value: u16) -> u16 {
    // At most 16 passes, so the step is at most 256 and fits a u16.
    let steps = STEP * (passes(seed, cell, tick, gap) as u16);
    value.saturating_sub(steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: u32 = 0x5EED_0001;

    fn cells() -> [Cell; 4] {
        [[0, 0, 0], [7, 64, -3], [-120, 9, 33], [1024, 1, -1024]]
    }

    // Whether tick `t` is a pass of the cell, one tick at a time: the rule written out.
    fn is_pass(seed: u32, cell: Cell, t: u64) -> bool {
        t % PERIOD == phase(seed, cell) && roll(seed, t, cell, SALT_REGROW) < REGROW_CHANCE
    }

    #[test]
    fn decay_counted_beats_have_the_cell_phase() {
        for cell in cells() {
            let p = phase(SEED, cell);
            assert!(p < PERIOD);
            for t in 0..5_000u64 {
                if is_pass(SEED, cell, t) {
                    assert_eq!(t % PERIOD, p);
                }
            }
        }
    }

    #[test]
    fn decay_passes_match_a_tick_by_tick_count() {
        for cell in cells() {
            // prefix[t] is the passes in ticks 0..t, counted one tick at a time.
            let mut prefix = vec![0u64; 5_001];
            for t in 0..5_000u64 {
                prefix[t as usize + 1] = prefix[t as usize] + u64::from(is_pass(SEED, cell, t));
            }
            for tick in (0..5_000u64).step_by(37) {
                for gap in [0u64, 1, 2, 255, 256, 257, 1_000, 3_000] {
                    let lo = tick.saturating_sub(gap);
                    let brute = if gap == 0 {
                        0
                    } else if gap > tick {
                        prefix[tick as usize + 1]
                    } else {
                        prefix[tick as usize + 1] - prefix[lo as usize + 1]
                    };
                    assert_eq!(
                        passes(SEED, cell, tick, gap),
                        brute.min(MAX_PASSES),
                        "cell {cell:?} tick {tick} gap {gap}"
                    );
                }
            }
        }
    }

    #[test]
    fn decay_gap_read_equals_reads_of_one_tick() {
        for cell in cells() {
            // One read over the last 1,000 ticks against 1,000 reads of one tick, from 255.
            let whole = next_value(SEED, cell, 1_000, 1_000, 255);
            let mut each = 255u16;
            for t in 1..=1_000u64 {
                each = next_value(SEED, cell, t, 1, each);
            }
            assert_eq!(whole, each, "cell {cell:?}");
        }
    }

    #[test]
    fn decay_next_value_never_rises() {
        for cell in cells() {
            for value in [0u16, 1, 15, 16, 17, 128, 254, 255] {
                for tick in [1u64, 300, 9_000] {
                    assert!(next_value(SEED, cell, tick, 5_000, value) <= value);
                }
            }
        }
    }

    #[test]
    fn decay_zero_stays_zero() {
        for cell in cells() {
            assert_eq!(next_value(SEED, cell, 50_000, 50_000, 0), 0);
        }
    }

    #[test]
    fn decay_sixteen_passes_take_255_to_zero() {
        // A gap of 64 periods holds about 32 candidate ticks, so most cells pass the cap. Find one
        // that does, so the test does not depend on luck.
        let cell = (0..500)
            .map(|i| [i, 3, -i])
            .find(|&c| passes(SEED, c, 64 * PERIOD, 64 * PERIOD) == MAX_PASSES)
            .expect("a cell with 16 passes in 64 periods");
        assert_eq!(next_value(SEED, cell, 64 * PERIOD, 64 * PERIOD, 255), 0);
        assert_eq!(next_value(SEED, cell, 64 * PERIOD, 64 * PERIOD, 15), 0);
    }

    #[test]
    fn decay_no_gap_no_change() {
        for cell in cells() {
            assert_eq!(passes(SEED, cell, 4_000, 0), 0);
            assert_eq!(next_value(SEED, cell, 4_000, 0, 200), 200);
        }
    }
}
