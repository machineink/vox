//! Char decay (docs/design/char-decay-and-far-state.md, decisions 1 and 3): how a burnt plant's
//! `PlantChar` counts down to 0 and the ground grows back. The value itself is the clock: each
//! pass of a cell's regrow roll takes one step off it, so no timer is stored. As the other rules,
//! every roll is [`roll`], so no clock, no RNG and no float: every server makes the same changes
//! from the same ticks. Nothing here touches the network or the world's blocks; the sweep applies
//! the values these return.

use vox_core::state::Kind;
use vox_core::world::{Cell, World};

use crate::sim::roll;
use crate::snow::{ChunkRotation, states_at};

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

/// The sweep over the world's chunks for char decay. It reads the chunks the snow and wet sweeps
/// read (`snow::ChunkRotation`), so a chunk is read once in `n / 4` ticks, and a read covers the
/// ticks since the chunk's last read. The value of a burnt plant is kept in the world, so a restart
/// carries on from it.
#[derive(Debug, Default)]
pub struct DecaySweep {
    rot: ChunkRotation,
}

impl DecaySweep {
    pub fn new() -> Self {
        Self::default()
    }

    /// One sim tick. Returns the new `PlantChar` value of each burnt plant that changed, chunk by
    /// chunk in the order read, each chunk's cells in cell order. A value of 0 means the state is
    /// removed. The caller applies the changes; this only reads the world.
    pub fn step(&mut self, world: &World, tick: u64, seed: u32) -> Vec<(Cell, u16)> {
        let mut out = Vec::new();
        for (key, gap) in self.rot.reads(world, tick) {
            // sorted, because `states_at` returns a set whose order is not fixed, and the changes
            // must not depend on it
            let mut cells: Vec<Cell> = states_at(world, key, Kind::PlantChar).into_iter().collect();
            cells.sort();
            for cell in cells {
                // a block change clears its cell's states, so air here is a stale state: leave it
                if world.get(cell) == 0 {
                    continue;
                }
                // a burning plant is burning again, so it does not grow back yet
                if world.state(cell, Kind::Burning) != 0 {
                    continue;
                }
                // scorched ground (`Char` on the anchor) waits for its grass to come back (decision 3)
                if world.state(cell, Kind::Char) != 0 {
                    continue;
                }
                let stored = world.state(cell, Kind::PlantChar);
                let new = next_value(seed, cell, tick, gap, stored);
                if new != stored {
                    out.push((cell, new));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::world::ChunkKey;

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

    const BLOCKS: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data/blocks.json"
    ));

    fn palette() -> Vec<String> {
        vox_core::palette_names(BLOCKS).unwrap()
    }

    fn id(name: &str) -> u16 {
        (palette().iter().position(|n| n == name).unwrap() + 1) as u16
    }

    /// Twenty burnt anchors, ten in each of two chunks (x 0 to 27 and x 40 to 67), on y 5.
    fn anchors() -> Vec<Cell> {
        (0..10)
            .flat_map(|i| [[i * 3, 5, 4], [40 + i * 3, 5, 4]])
            .collect()
    }

    /// A world with stone at each anchor and `PlantChar` 255 there.
    fn burnt_world() -> World {
        let p = palette();
        let mut w = World::new(vox_core::world::Bounds::default(), p.len() as u16);
        for a in anchors() {
            w.set(a, id("stone"));
            w.set_state(a, Kind::PlantChar, 255).unwrap();
        }
        w
    }

    /// Runs the sweep over ticks `from..=to`, applying each change as the server does, and returns
    /// the changes in the order made.
    fn run(
        w: &mut World,
        sweep: &mut DecaySweep,
        seed: u32,
        from: u64,
        to: u64,
    ) -> Vec<(Cell, u16)> {
        let mut all = Vec::new();
        for tick in from..=to {
            for (cell, v) in sweep.step(w, tick, seed) {
                w.set_state(cell, Kind::PlantChar, v).unwrap();
                all.push((cell, v));
            }
        }
        all
    }

    #[test]
    fn decay_same_schedule_gives_the_same_bytes() {
        let mut a = burnt_world();
        let mut b = burnt_world();
        let ca = run(&mut a, &mut DecaySweep::new(), SEED, 1, 2_000);
        let cb = run(&mut b, &mut DecaySweep::new(), SEED, 1, 2_000);
        assert!(!ca.is_empty(), "no plant grew back in 2,000 ticks");
        assert_eq!(ca, cb);
        for key in [ChunkKey::of([0, 5, 4]), ChunkKey::of([40, 5, 4])] {
            assert_eq!(
                a.states(key).map(|s| s.encode()),
                b.states(key).map(|s| s.encode())
            );
        }
    }

    #[test]
    fn decay_a_new_sweep_carries_on_and_values_only_fall() {
        let mut w = burnt_world();
        let mut first = run(&mut w, &mut DecaySweep::new(), SEED, 1, 1_000);
        // a replaced sweep has forgotten its last reads: its first read covers one tick only
        let second = run(&mut w, &mut DecaySweep::new(), SEED, 1_001, 3_000);
        assert!(!second.is_empty(), "no fall after the swap");
        first.extend(second);
        let mut last: std::collections::HashMap<Cell, u16> =
            anchors().into_iter().map(|a| (a, 255)).collect();
        for (cell, v) in first {
            let prev = last[&cell];
            assert!(v < prev, "{cell:?} went from {prev} to {v}");
            last.insert(cell, v);
        }
    }

    #[test]
    fn decay_burning_and_charred_anchors_are_left_alone() {
        let mut w = burnt_world();
        let burning = anchors()[0];
        let charred = anchors()[1];
        w.set_state(burning, Kind::Burning, 60_000).unwrap();
        w.set_state(charred, Kind::Char, 255).unwrap();
        let changes = run(&mut w, &mut DecaySweep::new(), SEED, 1, 5_000);
        assert!(
            changes.iter().all(|(c, _)| *c != burning && *c != charred),
            "a skipped anchor changed"
        );
        assert_eq!(w.state(burning, Kind::PlantChar), 255);
        assert_eq!(w.state(charred, Kind::PlantChar), 255);
        assert!(!changes.is_empty(), "the other anchors did not change");
    }

    #[test]
    fn decay_a_value_reaches_zero_in_at_most_sixteen_changes() {
        let mut w = burnt_world();
        let mut s = DecaySweep::new();
        let mut count: std::collections::HashMap<Cell, usize> = std::collections::HashMap::new();
        let mut tick = 1u64;
        // about 156 periods: far more than the 32 a value of 255 needs on average
        while tick <= 40_000 && anchors().iter().any(|&a| w.state(a, Kind::PlantChar) != 0) {
            for (cell, v) in s.step(&w, tick, SEED) {
                w.set_state(cell, Kind::PlantChar, v).unwrap();
                *count.entry(cell).or_default() += 1;
            }
            tick += 1;
        }
        for a in anchors() {
            assert_eq!(w.state(a, Kind::PlantChar), 0, "{a:?} did not reach 0");
            assert!(
                count.get(&a).copied().unwrap_or(0) <= 16,
                "{a:?} took more than 16 changes"
            );
            assert!(
                w.states(ChunkKey::of(a)).is_none(),
                "the state at {a:?} was not removed"
            );
        }
    }

    #[test]
    fn decay_a_block_change_stops_the_sweep_for_that_cell() {
        let mut w = burnt_world();
        let a = anchors()[2];
        w.set(a, id("dirt"));
        assert_eq!(
            w.state(a, Kind::PlantChar),
            0,
            "the block change did not clear the state"
        );
        let changes = run(&mut w, &mut DecaySweep::new(), SEED, 1, 3_000);
        assert!(
            changes.iter().all(|(c, _)| *c != a),
            "the sweep changed a cell with no state"
        );
    }

    const REACTIONS: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data/reactions.json"
    ));

    /// The world at a fresh database, opened as the server opens one: the real palette, and the
    /// reaction rows. `decay` is the `--decay` flag.
    fn open_world(name: &str, decay: bool) -> crate::WorldState {
        let dir = std::env::temp_dir().join(format!("vox-decay-unit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(format!("{name}.db"));
        let _ = std::fs::remove_file(&p);
        let mut c = crate::Config::new(p.to_str().unwrap().to_string(), palette());
        c.name = "unit".into();
        c.blocks_json = Some(BLOCKS.into());
        c.reactions_json = Some(REACTIONS.into());
        c.decay = decay;
        crate::WorldState::open(c).unwrap()
    }

    #[test]
    fn decay_a_burnt_plant_grows_back_in_the_world_tick() {
        let anchor: Cell = [4, 10, 4];
        let mut s = open_world("grow", true);
        s.world.set(anchor, id("stone"));
        s.world.set_state(anchor, Kind::PlantChar, 32).unwrap();
        // two passes take 32 to 0 (about 39 passes are due in 20,000 ticks)
        s.sim_run(20_000);
        assert_eq!(s.world.state(anchor, Kind::PlantChar), 0);
        assert!(s.world.states(ChunkKey::of(anchor)).is_none());
    }

    #[test]
    fn decay_off_keeps_a_burnt_plant_charred() {
        let anchor: Cell = [4, 10, 4];
        let mut s = open_world("off", false);
        s.world.set(anchor, id("stone"));
        s.world.set_state(anchor, Kind::PlantChar, 32).unwrap();
        s.sim_run(20_000);
        assert_eq!(s.world.state(anchor, Kind::PlantChar), 32);
    }
}
