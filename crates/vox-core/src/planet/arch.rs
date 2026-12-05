//! Arches and alcoves: the only overhangs the planet makes (`docs/design/procgen.md`, section 1).
//!
//! A lattice of 256-block cells, global in x and z, gives each cell eight candidate points. A
//! candidate is an **arch** when a tunnel runs through a ridge from one side to the other, or an
//! **alcove** when it runs into a cliff from one side. The tunnel runs along one horizontal axis:
//! an arch reaches 24 blocks each way from the candidate; an alcove runs from its exit, 24 blocks
//! out, to 16 to 32 blocks inside. Its cross-section is an ellipse in the plane of the other
//! horizontal axis and up: 24 to 40 blocks across and 16 to 28 high, with its floor at `floor`.
//!
//! This module only says where the openings are. `chunk.rs` carves them (a later bead), so nothing
//! here changes the ground. Only rock the column function already made is carved, so nothing floats.
//!
//! The cells wrap east to west at the map's width, so a candidate and its copy one width away are
//! the same arch. Strength is read at the candidate and must be full, so every chunk the tunnel
//! reaches makes the same choice. Integers only.

use super::Planet;
use super::features::FULL;
use crate::terrain::{SEA, mix};

/// The side of a candidate's cell, in blocks. A divisor of the map's width (a multiple of 1,024).
const CELL: i64 = 256;
/// Candidate points per cell.
const CANDIDATES: u64 = 8;
/// How far the tunnel reaches each way from its candidate along its axis, in blocks: an arch
/// runs from `-REACH` to `REACH`, and an alcove's exit is at one of those ends.
const REACH: i64 = 24;
/// The ground at the candidate stands at least this far above sea level.
const MIN_ABOVE_SEA: i64 = 40;
/// The ground at both ends of the tunnel is at least this far under the candidate's.
const DROP: i64 = 30;
/// The floor may sit at most this far above the ground at each exit.
const ABOVE_EXIT: i64 = 4;
/// Rock that must stay over the opening at the candidate, in blocks.
const ROOF: i64 = 6;
/// Spacing of the water probes around the candidate, in blocks, out to `2 * REACH` each way: every
/// column within `REACH` of the opening is probed.
const PROBE: i64 = 8;

/// Salt for the candidates' hashes, so they differ from every other hash of the seed.
const SALT: u64 = 0x8e1d_5a37_c2f4_6b09;

/// One opening: an arch or an alcove (see the module doc).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arch {
    /// The candidate point, in map columns (the same `x` and `z` as `Planet::column`).
    pub x: i32,
    pub z: i32,
    /// The tunnel runs along x (else along z).
    pub along_x: bool,
    /// The tunnel's extent along its axis, from the candidate: `lo..=hi`.
    pub lo: i32,
    pub hi: i32,
    /// Half the opening's width across the tunnel, in blocks (12 to 20).
    pub half_width: i32,
    /// Half the opening's height, in blocks (8 to 14).
    pub half_height: i32,
    /// The opening's floor, in blocks: the lowest point of its cross-section.
    pub floor: i32,
    /// True for an alcove: one exit (the end at `±REACH`), and the tunnel stops inside the cliff.
    pub alcove: bool,
}

impl Arch {
    /// The lowest and highest block of the opening (inclusive), as `[x, y, z]`.
    pub(super) fn bounds(&self) -> ([i32; 3], [i32; 3]) {
        let w = self.half_width;
        let (dx, dz) = if self.along_x {
            ((self.lo, self.hi), (-w, w))
        } else {
            ((-w, w), (self.lo, self.hi))
        };
        let top = self.floor + 2 * self.half_height;
        (
            [self.x + dx.0, self.floor, self.z + dz.0],
            [self.x + dx.1, top, self.z + dz.1],
        )
    }

    /// Whether block `(x, y, z)` is inside the opening: its ellipse across the tunnel, and its
    /// extent along the tunnel. Whole numbers only, so the carve and the checks agree.
    pub(super) fn contains(&self, x: i32, y: i32, z: i32) -> bool {
        let (along, across) = if self.along_x {
            (x - self.x, z - self.z)
        } else {
            (z - self.z, x - self.x)
        };
        let along = i64::from(along);
        if along < i64::from(self.lo) || along > i64::from(self.hi) {
            return false;
        }
        // (across / hw)^2 + (dy / hy)^2 <= 1, scaled by (hw * hy)^2
        let (hw, hy) = (i64::from(self.half_width), i64::from(self.half_height));
        let across = i64::from(across);
        let dy = i64::from(y) - i64::from(self.floor) - hy;
        across * across * hy * hy + dy * dy * hw * hw <= hw * hw * hy * hy
    }
}

/// A hash for one field of one candidate: the cell (its index wrapped to the map), the candidate
/// number `k` and the field's number.
fn draw(seed: u64, ix: i64, iz: i64, k: u64, field: u64) -> u64 {
    let cell = mix((ix as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (iz as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f)
        ^ (k << 56)
        ^ (field << 48));
    mix(seed ^ SALT ^ cell)
}

impl Planet {
    /// The openings whose box meets the box `lo..=hi` (inclusive, `[x, y, z]`), in cell order.
    /// Empty with the landform switch at 0, so the ground stays version 2's.
    pub(super) fn arches_near(&self, lo: [i32; 3], hi: [i32; 3]) -> Vec<Arch> {
        let mut out = Vec::new();
        if self.params.landform_permille == 0 {
            return out;
        }
        // A candidate's opening stays within REACH of the candidate, so the cells that could reach
        // the box are those within REACH of it.
        let cells = |a: i32, b: i32| {
            (
                (i64::from(a) - REACH).div_euclid(CELL),
                (i64::from(b) + REACH).div_euclid(CELL),
            )
        };
        let (x0, x1) = cells(lo[0], hi[0]);
        let (z0, z1) = cells(lo[2], hi[2]);
        for iz in z0..=z1 {
            for ix in x0..=x1 {
                for k in 0..CANDIDATES {
                    let Some(arch) = self.candidate(ix, iz, k) else {
                        continue;
                    };
                    let (low, high) = arch.bounds();
                    if (0..3).all(|i| high[i] >= lo[i] && low[i] <= hi[i]) {
                        out.push(arch);
                    }
                }
            }
        }
        out
    }

    /// Candidate `k` of cell `(ix, iz)`, if it qualifies (the module doc lists the rules). The
    /// cell index is unwrapped, so a copy of the cell one map width away gives the copy's arch.
    fn candidate(&self, ix: i64, iz: i64, k: u64) -> Option<Arch> {
        let wcells = self.width() / CELL;
        let hx = ix.rem_euclid(wcells);
        let d = |field: u64| draw(self.seed, hx, iz, k, field);
        let x = i32::try_from(ix * CELL + (d(0) % CELL as u64) as i64).ok()?;
        let z = i32::try_from(iz * CELL + (d(1) % CELL as u64) as i64).ok()?;
        // `v_of` puts row `z` at `z + 512`, clamped to the map's rows; a candidate outside them
        // would copy an edge row, so it is not a candidate.
        let row = i64::from(z) + 512;
        if !(0..self.height()).contains(&row) {
            return None;
        }

        let along_x = d(2) & 1 == 0;
        let alcove = d(3) % 3 == 0;
        let half_width = 12 + (d(4) % 9) as i32;
        let half_height = 8 + (d(5) % 7) as i32;
        let side: i64 = if d(6) & 1 == 0 { -1 } else { 1 };
        let depth = 16 + (d(7) % 17) as i64;
        let (lo, hi) = if !alcove {
            (-REACH, REACH)
        } else if side > 0 {
            (REACH - depth, REACH)
        } else {
            (-REACH, depth - REACH)
        };

        // The point `t` blocks along the tunnel's axis from the candidate.
        let at = |t: i64| -> (i32, i32) {
            if along_x {
                ((i64::from(x) + t) as i32, z)
            } else {
                (x, (i64::from(z) + t) as i32)
            }
        };
        let ground = |p: (i32, i32)| i64::from(self.column(p.0, p.1).height);

        let g0 = ground((x, z));
        if g0 < i64::from(SEA) + MIN_ABOVE_SEA || self.strength(x, z) != FULL {
            return None;
        }
        // A crest or a cliff lip: both ends of the tunnel stand well under the candidate.
        let (ga, gb) = (ground(at(-REACH)), ground(at(REACH)));
        if ga > g0 - DROP || gb > g0 - DROP {
            return None;
        }
        // The floor sits 2 blocks under the higher exit, so it leaves through the slope. An alcove
        // has only its own exit; an arch needs both, and the floor must be near each.
        let exits = if alcove {
            let e = if side > 0 { gb } else { ga };
            [e, e]
        } else {
            [ga, gb]
        };
        let floor = exits[0].max(exits[1]) - 2;
        if exits.iter().any(|&g| floor - g > ABOVE_EXIT) {
            return None;
        }
        // Rock over the opening: at the candidate, and at the tunnel's inner end.
        let top = floor + 2 * i64::from(half_height);
        let inner = if alcove {
            at(if side > 0 { lo } else { hi })
        } else {
            (x, z)
        };
        if g0 - top < ROOF || ground(inner) - top < ROOF {
            return None;
        }
        // No water near the opening, and no place's reach: a column that a place changes is one
        // whose ground is not the natural ground (a place's effect is always to change it).
        for oz in (-2 * REACH..=2 * REACH).step_by(PROBE as usize) {
            for ox in (-2 * REACH..=2 * REACH).step_by(PROBE as usize) {
                let (qx, qz) = (x.checked_add(ox as i32)?, z.checked_add(oz as i32)?);
                let c = self.column(qx, qz);
                if c.water > c.height || c != self.natural_column(qx, qz) {
                    return None;
                }
            }
        }

        Some(Arch {
            x,
            z,
            along_x,
            lo: lo as i32,
            hi: hi as i32,
            half_width,
            half_height,
            floor: floor as i32,
            alcove,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::{Params, PlaceShape};
    use crate::terrain::TILE;

    /// The test map: 64 × 32 tiles, 65,536 × 32,768 blocks. It has arches and runs quickly.
    const SIZE: [i32; 2] = [64, 32];

    fn planet() -> Planet {
        Planet::new(
            7,
            SIZE,
            Params {
                landform_permille: 1000,
                ..Params::default()
            },
        )
        .unwrap()
    }

    /// The whole map's box (every row and column of it, any height).
    fn whole(p: &Planet) -> ([i32; 3], [i32; 3]) {
        (
            [-512, -4096, -512],
            [p.width() as i32 - 513, 1 << 20, p.height() as i32 - 513],
        )
    }

    fn all(p: &Planet) -> Vec<Arch> {
        let (lo, hi) = whole(p);
        p.arches_near(lo, hi)
    }

    /// The points where the tunnel leaves the rock: each end that is at `±REACH`.
    fn exits(a: &Arch) -> Vec<(i32, i32)> {
        [a.lo, a.hi]
            .into_iter()
            .filter(|&t| i64::from(t).abs() == REACH)
            .map(|t| {
                if a.along_x {
                    (a.x + t, a.z)
                } else {
                    (a.x, a.z + t)
                }
            })
            .collect()
    }

    #[test]
    fn arches_are_deterministic() {
        let (a, b) = (planet(), planet());
        let first = all(&a);
        assert!(
            !first.is_empty(),
            "no arch on the test map: widen the search"
        );
        assert_eq!(first, all(&a));
        assert_eq!(first, all(&b));
    }

    #[test]
    fn arches_wrap_east_to_west() {
        // A window round a real arch, and the same window one map width on: the arches are the
        // same, moved by the width.
        let p = planet();
        let w = p.width() as i32;
        let a = all(&p)[0];
        let (lo, hi) = (
            [a.x - 300, -4096, a.z - 300],
            [a.x + 300, 1 << 20, a.z + 300],
        );
        let here = p.arches_near(lo, hi);
        assert!(here.contains(&a));
        let copy = p.arches_near([lo[0] + w, lo[1], lo[2]], [hi[0] + w, hi[1], hi[2]]);
        let shifted: Vec<Arch> = here.iter().map(|b| Arch { x: b.x + w, ..*b }).collect();
        assert_eq!(shifted, copy);
    }

    #[test]
    fn an_arch_has_a_roof_and_two_exits() {
        let p = planet();
        let arches = all(&p);
        assert!(arches.iter().any(|a| !a.alcove), "no arch, only alcoves");
        for a in &arches {
            let top = a.floor + 2 * a.half_height;
            assert!(
                p.column(a.x, a.z).height - top >= ROOF as i32,
                "no roof at {a:?}"
            );
            // The opening is open at each exit: the floor is at most 4 over the ground, and the
            // ground is under the opening's middle, so the tunnel meets the air.
            let mid = a.floor + a.half_height;
            let ends = exits(a);
            assert_eq!(ends.len(), if a.alcove { 1 } else { 2 }, "{a:?}");
            for (ex, ez) in ends {
                let g = p.column(ex, ez).height;
                assert!(
                    a.floor - g <= ABOVE_EXIT as i32,
                    "floor over the exit: {a:?}"
                );
                assert!(g <= mid, "exit buried in the slope: {a:?}");
            }
            // The middle of the tunnel, at the middle of its height, is inside it; the roof is not.
            let t = (a.lo + a.hi) / 2;
            let (mx, mz) = if a.along_x {
                (a.x + t, a.z)
            } else {
                (a.x, a.z + t)
            };
            assert!(a.contains(mx, mid, mz), "{a:?}");
            assert!(!a.contains(mx, top + 1, mz), "{a:?}");
        }
    }

    #[test]
    fn no_arch_near_water() {
        let p = planet();
        for a in all(&p) {
            for oz in (-2 * REACH..=2 * REACH).step_by(PROBE as usize) {
                for ox in (-2 * REACH..=2 * REACH).step_by(PROBE as usize) {
                    let (qx, qz) = (a.x + ox as i32, a.z + oz as i32);
                    assert!(
                        p.water_at(qx, qz).is_none(),
                        "water at {qx},{qz} near {a:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn no_arch_in_a_place_or_legacy_tile() {
        let plain = planet();
        // An arch inside the map (place tiles start at 0), with its tile as `Params.legacy` names
        // tiles (`features`: the map's u and v).
        let a = *all(&plain)
            .iter()
            .find(|b| b.x >= 0 && b.z >= 0)
            .expect("an arch inside the map");
        let tile = [
            (plain.u_of(a.x) / i64::from(TILE)) as i32,
            (plain.v_of(a.z) / i64::from(TILE)) as i32,
        ];

        // A legacy tile holds version 2's ground, so no arch is made in it.
        let legacy = Planet::new(
            7,
            SIZE,
            Params {
                landform_permille: 1000,
                legacy: vec![tile],
                ..Params::default()
            },
        )
        .unwrap();
        let (lo, hi) = (
            [a.x - 300, -4096, a.z - 300],
            [a.x + 300, 1 << 20, a.z + 300],
        );
        let found = legacy.arches_near(lo, hi);
        assert!(!found.contains(&a), "an arch in a legacy tile: {a:?}");
        assert!(found.iter().all(|b| legacy.strength(b.x, b.z) == FULL));

        // A place round the candidate changes the ground there, so no arch is made in its reach.
        let (ti, tj) = (a.x.div_euclid(TILE), a.z.div_euclid(TILE));
        let (ux, uz) = (a.x - ti * TILE, a.z - tj * TILE);
        let floor_y = plain.column(a.x, a.z).height + 5;
        let mut placed = planet();
        placed
            .set_places(vec![PlaceShape {
                name: "test".into(),
                tile: [ti, tj],
                at: [0, floor_y, 0],
                lo: [ux - 120, uz - 120],
                hi: [ux + 120, uz + 120],
                floor: -1,
                blend: 64,
                biome: "meadow".into(),
            }])
            .unwrap();
        assert_ne!(placed.column(a.x, a.z), plain.column(a.x, a.z));
        assert!(
            !placed.arches_near(lo, hi).contains(&a),
            "an arch in a place: {a:?}"
        );
    }
}
