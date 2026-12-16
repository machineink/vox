//! The small seeded generator the planners share (the dungeon's and the city's): a counter run
//! through the lattice hash, integer only, so every machine plans the same.

use crate::terrain::mix;

pub(crate) struct Rng(u64);

impl Rng {
    /// A generator for `seed` and a `salt` (an attempt number, a lot's index).
    pub(crate) fn new(seed: u64, salt: u32) -> Rng {
        Rng(mix(seed ^ mix(u64::from(salt) + 0x51ed_270b_1f2c_9a3d)))
    }

    pub(crate) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        mix(self.0)
    }

    /// `lo..hi` (an empty range gives `lo`).
    pub(crate) fn range(&mut self, lo: i32, hi: i32) -> i32 {
        if hi <= lo {
            return lo;
        }
        lo + (self.next() % (hi - lo) as u64) as i32
    }
}
