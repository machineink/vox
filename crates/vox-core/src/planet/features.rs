//! The legacy mask: how much of the new ground features show at a column (`docs/design/procgen.md`,
//! "Existing tiles").
//!
//! Tiles made before this release keep version 2's ground. A column in one has strength 0. Outside
//! it the strength rises by smoothstep to full (1024) at `legacy_blend` blocks, measured as the
//! larger of the x and z gaps (the same square margin as a place's blend). Every new feature
//! multiplies its effect by this, so the ground stays continuous across a legacy tile's edge.
//!
//! Integers only, so every machine gives the same answer. The list holds at most 256 tiles, so the
//! mask is worked out from the list at each column. A per-tile table would cost one byte per map
//! tile, which is 10^10 bytes for a 100,000-tile map with a list of a few entries.

use super::Planet;
use crate::terrain::TILE;

/// Full strength: a feature acts as far as its switch allows.
pub(crate) const FULL: i64 = 1024;

/// How far the value `p` is from the columns `a..b` (exclusive), 0 inside.
fn span_gap(p: i64, a: i64, b: i64) -> i64 {
    if p < a {
        a - p
    } else if p >= b {
        p - (b - 1)
    } else {
        0
    }
}

impl Planet {
    /// How much the new features show at map column `(x, z)`: 0 inside a legacy tile, 1024 far
    /// from one, and a smoothstep in between (see the module doc). Always in `0..=1024`.
    pub fn strength(&self, x: i32, z: i32) -> i64 {
        let (u, v) = (self.u_of(x), self.v_of(z));
        // FULL stands for "no legacy tile near": a gap of a whole blend or more is full anyway,
        // and the blend is at most 1024. With no legacy tiles this loop does nothing.
        let mut near = FULL;
        for &[ti, tj] in &self.params.legacy {
            let gap = self.tile_gap(u, v, i64::from(ti), i64::from(tj));
            if gap == 0 {
                return 0;
            }
            near = near.min(gap);
        }
        self.ramp(near)
    }

    /// The Chebyshev distance, in blocks, from map column `(u, v)` to tile `(ti, tj)`'s rectangle.
    /// The rectangle is looked up one map round either way, so a tile across the east-west wrap
    /// is as near as one next door.
    fn tile_gap(&self, u: i64, v: i64, ti: i64, tj: i64) -> i64 {
        let t = i64::from(TILE);
        let (a, b) = (ti * t, ti * t + t);
        let w = self.width();
        let dx = [-w, 0, w]
            .into_iter()
            .map(|k| span_gap(u + k, a, b))
            .min()
            .unwrap_or(0);
        let dz = span_gap(v, tj * t, tj * t + t);
        dx.max(dz)
    }

    /// The smoothstep from 0 at a legacy tile's edge to full at `legacy_blend` blocks, in
    /// `0..=1024`. A blend of 0 is full at once.
    fn ramp(&self, d: i64) -> i64 {
        let blend = i64::from(self.params.legacy_blend);
        if blend <= 0 {
            return FULL;
        }
        let t = (d * FULL / blend).clamp(0, FULL);
        t * t * (3 * FULL - 2 * t) / (FULL * FULL)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::Params;

    /// Version 2's golden values (`golden(7, [64, 32])`): the same numbers the module tests pin.
    /// `sky` pins its own part as `sky::GOLDEN`.
    const V2_GOLDEN: [u64; 5] = [
        0x4f58_7a5b_2e2c_3d47,
        0x9914_af72_f74c_80db,
        0x756d_bc82_a3e3_442f,
        0x154f_6492_601d_9618,
        0x4a35_dcc9_f354_632e,
    ];

    fn with_legacy(legacy: Vec<[i32; 2]>) -> Planet {
        Planet::new(
            7,
            [64, 32],
            Params {
                legacy,
                ..Params::default()
            },
        )
        .unwrap()
    }

    /// The block column at the centre of tile `(i, j)`: map x is `i * TILE` and z is `j * TILE`.
    fn centre(i: i32, j: i32) -> (i32, i32) {
        (i * TILE, j * TILE)
    }

    #[test]
    fn legacy_mask_is_zero_inside_and_full_far_out() {
        let p = with_legacy(vec![[2, 3]]);
        let (x, z) = centre(2, 3);
        assert_eq!(p.strength(x, z), 0);
        // the rectangle's last column is 512 blocks from a column 512 further out: full there
        let edge = (x + 512 - 1) + 512;
        assert_eq!(p.strength(edge, z), FULL);
        // far away: full
        let (fx, fz) = centre(10, 20);
        assert_eq!(p.strength(fx, fz), FULL);
        // the strength is never outside 0..=1024
        for dz in (-3000..3000).step_by(211) {
            for dx in (-3000..3000).step_by(197) {
                let s = p.strength(x + dx, z + dz);
                assert!((0..=FULL).contains(&s), "strength {s} at {dx},{dz}");
            }
        }
    }

    #[test]
    fn legacy_mask_is_continuous_at_tile_edges() {
        // a legacy tile in the middle, one at a corner: each edge is crossed by scanning columns
        let p = with_legacy(vec![[2, 3], [0, 0], [63, 31]]);
        // rows and columns that cross the legacy tile's edges, one step at a time
        for z in [2300, 3072, 3900] {
            let mut prev = p.strength(1000, z);
            for x in 1001..3600 {
                let s = p.strength(x, z);
                // the ramp's slope is at most 3 a column at this blend; 4 leaves room for rounding
                assert!((s - prev).abs() <= 4, "jump {prev} to {s} at {x},{z}");
                prev = s;
            }
        }
        for x in [1700, 2048, 2400] {
            let mut prev = p.strength(x, 2000);
            for z in 2001..4200 {
                let s = p.strength(x, z);
                assert!((s - prev).abs() <= 4, "jump {prev} to {s} at {x},{z}");
                prev = s;
            }
        }
    }

    #[test]
    fn legacy_mask_wraps_east_to_west() {
        // the east tile of row 5 is legacy: the columns just past the west edge feel it
        let east = with_legacy(vec![[63, 5]]);
        let west_edge_x = -412; // u = 100: 101 columns from the legacy tile across the wrap
        let z = 5 * TILE;
        let s = east.strength(west_edge_x, z);
        assert!(s > 0 && s < FULL, "strength {s} across the wrap");
        // the west tile's columns feel the east one, and the east tile's the west one
        let west = with_legacy(vec![[0, 5]]);
        let w_x = 64 * TILE - 512 - 100; // u = W - 100, across the wrap from tile 0
        let s2 = west.strength(w_x, z);
        assert!(s2 > 0 && s2 < FULL, "strength {s2} across the wrap");
        // a planet with its legacy tile far off does not
        let far = with_legacy(vec![[30, 5]]);
        assert_eq!(far.strength(west_edge_x, z), FULL);
        // periodic: a column and the same column one map round on agree
        let w = 64 * TILE;
        for x in (-600..600).step_by(37) {
            assert_eq!(east.strength(x, z), east.strength(x + w, z), "x {x}");
        }
    }

    #[test]
    fn legacy_entries_off_the_map_are_dropped() {
        let p = Planet::new(
            7,
            [64, 32],
            Params {
                legacy: vec![[64, 0], [-1, 0], [0, 32], [1, 1]],
                ..Params::default()
            },
        )
        .unwrap();
        assert_eq!(p.params.legacy, vec![[1, 1]]);
        let (x, z) = centre(1, 1);
        assert_eq!(p.strength(x, z), 0);
    }

    #[test]
    fn golden_equals_v2_golden() {
        // Every new switch at 0 is version 2's ground. `golden` now uses the new defaults (pgn.24),
        // so this test must not use them.
        // The first five hashes are version 2's; the water and chunk hashes (procgen pgn.25) have no
        // version 2 value, so they are not compared here.
        let v2 = crate::planet::v2_params();
        let got = crate::planet::golden_with(7, [64, 32], &v2);
        assert_eq!(got[..5], V2_GOLDEN);
    }
}
