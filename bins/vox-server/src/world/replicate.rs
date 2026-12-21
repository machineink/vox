//! Who gets whose pose, and how often (pure; M1 A5). A spatial hash finds the players near a
//! point, and `pose_rate` says what share of a sender's poses one receiver gets. Nothing calls
//! this yet: the pose broadcast is wired to it in a later bead.
// Wired to nothing yet, so only the tests use it for now.
#![cfg_attr(not(test), allow(dead_code))]

use std::collections::HashMap;
use vox_core::Scale;

/// A cell's edge in blocks. Two chunks wide: a radius of a few chunks reads a handful of cells.
pub(crate) const CELL: f32 = 64.0;

/// How near a player counts as "near", in metres: everyone inside it gets every pose.
pub(crate) const NEAR_M: f32 = 32.0;

/// The near radius in blocks of a world at `scale`.
pub(crate) fn near_blocks(scale: Scale) -> f32 {
    scale.blocks(NEAR_M)
}

/// Players hashed by where they stand (x and z; height is ignored), rebuilt each tick.
pub(crate) struct Grid {
    cell: f32,
    /// each entry keeps its position so `near` can cut to the exact radius
    cells: HashMap<[i32; 2], Vec<(u64, [f32; 2])>>,
}

impl Grid {
    pub(crate) fn new() -> Grid {
        Grid { cell: CELL, cells: HashMap::new() }
    }

    /// The cell holding (`x`, `z`). `as i32` saturates, so a huge coordinate cannot wrap.
    fn key(&self, x: f32, z: f32) -> [i32; 2] {
        [(x / self.cell).floor() as i32, (z / self.cell).floor() as i32]
    }

    /// Forget everyone and index `positions` (id, position in blocks). A non-finite position
    /// is left out: such a player is near nobody.
    pub(crate) fn rebuild(&mut self, positions: impl Iterator<Item = (u64, [f32; 3])>) {
        self.cells.clear();
        for (id, p) in positions {
            if !p.iter().all(|c| c.is_finite()) {
                continue;
            }
            let k = self.key(p[0], p[2]);
            self.cells.entry(k).or_default().push((id, [p[0], p[2]]));
        }
    }

    /// The ids within `radius` blocks of `at` on the ground plane (inclusive). A non-finite
    /// `at` or `radius`, or a negative radius, finds nobody. Order is not defined.
    pub(crate) fn near(&self, at: [f32; 3], radius: f32) -> impl Iterator<Item = u64> + '_ {
        let ok = at[0].is_finite() && at[2].is_finite() && radius.is_finite() && radius >= 0.0;
        let (x, z) = (at[0], at[2]);
        let r2 = radius * radius;
        let (lo, hi) = if ok { (self.key(x - radius, z - radius), self.key(x + radius, z + radius)) } else { ([0, 0], [-1, -1]) };
        // A huge radius would walk more cells than exist: go through the occupied ones instead.
        // checked: a radius near f32::MAX spans 2^32 cells a side, and the product overflows i64
        let span = (hi[0] as i64 - lo[0] as i64 + 1).max(0).checked_mul((hi[1] as i64 - lo[1] as i64 + 1).max(0));
        let scan_all = ok && span.is_none_or(|n| n > self.cells.len() as i64);
        let walked = (lo[0]..=hi[0]).flat_map(move |cx| (lo[1]..=hi[1]).map(move |cz| [cx, cz]));
        let keys: Box<dyn Iterator<Item = [i32; 2]> + '_> = if !ok {
            Box::new(std::iter::empty())
        } else if scan_all {
            Box::new(self.cells.keys().copied())
        } else {
            Box::new(walked)
        };
        keys.filter_map(move |k| self.cells.get(&k)).flatten().filter_map(move |(id, p)| {
            let (dx, dz) = (p[0] - x, p[1] - z);
            (dx * dx + dz * dz <= r2).then_some(*id)
        })
    }
}

/// How much of a sender's pose stream one receiver gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rate {
    /// every pose
    Full,
    /// one pose in every `n`
    Every(u8),
    /// one pose in every `n`, for a raid party member at any distance
    Party(u8),
    /// none
    Skip,
}

/// The share for a watcher or a receiver's far players: one in three, about 10 Hz from a 30 Hz sender.
pub(crate) const FAR_EVERY: u8 = 3;
/// The share for a party member: one in six, about 5 Hz. They stay on your map, not in your face.
pub(crate) const PARTY_EVERY: u8 = 6;

/// The rate at which a sender's poses go to a receiver. Distances are in blocks (turn metres
/// into blocks with the world's `Scale`; `near_blocks` does it for the near radius). In order:
/// a sender with no usable position gets `Skip`; a receiver with no view (`view_blocks` is
/// `None`, an old client) gets `Full`, as before; a watcher gets `Every(3)`; within `near_blocks` it
/// is `Full` (a party member beside you too: never fewer poses than a stranger there); a party
/// member farther off gets `Party(6)` at any distance; within the receiver's view radius
/// `Every(3)`; otherwise `Skip`.
pub(crate) fn pose_rate(dist_blocks: f32, near_blocks: f32, view_blocks: Option<f32>, same_party: bool, watcher: bool) -> Rate {
    if !dist_blocks.is_finite() {
        return Rate::Skip;
    }
    let Some(view) = view_blocks else { return Rate::Full };
    if watcher {
        return Rate::Every(FAR_EVERY);
    }
    if dist_blocks <= near_blocks {
        Rate::Full
    } else if same_party {
        Rate::Party(PARTY_EVERY)
    } else if dist_blocks <= view {
        Rate::Every(FAR_EVERY)
    } else {
        Rate::Skip
    }
}

/// Whether the sender's `n`th pose goes out at `rate`. `n` is the sender's own pose counter, so
/// the poses a receiver misses are evenly spread. An `Every(0)` is taken as every pose.
pub(crate) fn due(rate: Rate, n: u64) -> bool {
    match rate {
        Rate::Full => true,
        Rate::Every(k) | Rate::Party(k) => k == 0 || n.is_multiple_of(u64::from(k)),
        Rate::Skip => false,
    }
}
