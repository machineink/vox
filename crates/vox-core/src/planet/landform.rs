//! Landforms: the ridged crests, the valleys and the mesa terraces the new terrain adds on land
//! (`docs/design/procgen.md`, section 1).
//!
//! The result is a height in blocks, added to the regional hills in `natural_column` before the
//! river fade, so a river's banks flatten the new relief as they flatten the hills. It takes the
//! hills' shore ramp, so nothing changes at or under sea level and a shore stays where the map put
//! it. It is scaled by `landform_permille` and by the legacy strength (`features`), so with the
//! switch at 0, or inside a tile made before this release, the ground is version 2's.
//!
//! Integers only, as the rest of the generator.

use super::features::FULL;
use super::ground::ease;
use super::noise3::ridged;
use super::{Planet, wnoise};
use crate::terrain::SEA;

/// The crest octaves: each one's hash octave and noise step in blocks. The crests of four scales
/// are added, so a range has sharp ridges with smaller ones on them. Octaves 50 and 51 belong to
/// the climate, so these start at 60.
const CREST_OCTAVES: [(u32, i64); 4] = [(60, 512), (61, 256), (62, 128), (63, 64)];

/// The hash octave and noise step of the valley noise.
const VALLEY_OCTAVE: u32 = 64;
const VALLEY_STEP: i64 = 1024;

/// Half the width of a valley's band, in the noise's units (0..65536). A column is in the band
/// when its inverted ridged noise is under this: a sixteenth of the range either side of the
/// middle, so the valleys stay narrow and are not most of the map.
const VALLEY_BAND: i64 = 4096;

/// The deepest a valley cuts, in blocks (the U's floor, on its zero line).
const VALLEY_DEPTH: i64 = 40;

/// The mesa mask's octave and step. Octave 65 is the next free one after the valleys (64).
const MESA_OCTAVE: u32 = 65;
const MESA_STEP: i64 = 1024;

/// The mesa mask (0..65536) is 0 below `MESA_LOW` and full at `MESA_LOW + MESA_SPAN`, so mesa
/// country is the high part of the mask, a fraction of the map.
const MESA_LOW: i64 = 40960;
const MESA_SPAN: i64 = 8192;

/// The terrace's level spacing in blocks: 64 blocks is 16 m. Flat tops sit on multiples of it.
const LEVEL: i64 = 64;

/// Half the width, in blocks, of the riser that joins two levels. The riser sits on the midpoint
/// between levels and rises a whole level over 16 blocks, so the step reads as a cliff.
const RISER_HALF: i64 = 8;

/// The most the terrace can pull a column, in blocks. Over a riser `out - h` peaks at about
/// 24 blocks either side; 25 is the bound the tests use.
#[cfg(test)]
const TERRACE_PULL: i64 = 25;

/// The steepest the terrace's surface climbs, in blocks per block of height: `LEVEL * 1.5 / (2 *
/// RISER_HALF)`, since the ease's peak slope is 1.5 and the riser spans `2 * RISER_HALF` blocks.
/// A one-block step of the map across a riser moves the surface by up to this much. The tests use
/// it.
#[cfg(test)]
const RISER_SLOPE: i64 = LEVEL * 3 / (4 * RISER_HALF);

impl Planet {
    /// The height the landforms add to map column `(x, z)`, in blocks: positive on a crest,
    /// negative in a valley, and 0 at or under sea level, with the switch at 0, or with the legacy
    /// strength at 0. `u` and `v` are the column's map position (`u_of`, `v_of`); `map` and
    /// `ridge` are the blended height and plate ridge, as `natural_column` has them.
    pub(super) fn landform(&self, x: i32, z: i32, u: i64, v: i64, map: i64, ridge: i64) -> i64 {
        let switch = i64::from(self.params.landform_permille);
        let sea = i64::from(SEA);
        if switch == 0 || map <= sea {
            return 0;
        }
        let strength = self.strength(x, z);
        if strength == 0 {
            return 0;
        }
        let (seed, w) = (self.seed, self.width());

        // Crests: each octave's ridged noise squared, so the lines where it peaks are sharp, then
        // averaged. Weighted by the plate ridge, so only the ranges stand up.
        let mut crest = 0;
        for (o, step) in CREST_OCTAVES {
            let r = ridged(wnoise(seed, o, u, v, step, w));
            crest += r * r / 65536;
        }
        let crest = crest / CREST_OCTAVES.len() as i64; // 0..=65536
        // Peak addition is at most a third of the highest range: `mountain_m` metres is
        // `mountain_m * 4` blocks, so a third of it is `mountain_m * 4 / 3`.
        let cap = i64::from(self.params.mountain_m) * 4 / 3;
        let up = (crest * ridge.clamp(0, 1024) / 1024 * cap / 65536).min(cap);

        // Valleys: the inverted ridged noise is 0 along the noise's middle line, which is a curve
        // in the map, and grows away from it. A smoothstep gives a U: full depth on the line and
        // none past the band.
        let inverted = 65536 - ridged(wnoise(seed, VALLEY_OCTAVE, u, v, VALLEY_STEP, w));
        let t = (1024 - inverted * 1024 / VALLEY_BAND).clamp(0, 1024);
        let down = ease(t) * VALLEY_DEPTH / 1024;

        // Plateaus and cliffs: in mesa country the height is pulled to the nearest multiple of
        // `LEVEL`. The pull is `out - h`, where `out` is a terrace of the height `h` (crests and
        // valleys included): flat at each level, with a riser on the midpoint that climbs a whole
        // level over `2 * RISER_HALF` blocks. `mesa` (0..1024) blends the terrace in, so the edge
        // of mesa country is smooth in the mask.
        let mesa = (wnoise(seed, MESA_OCTAVE, u, v, MESA_STEP, w) - MESA_LOW).clamp(0, MESA_SPAN)
            * 1024
            / MESA_SPAN;
        let h = map + up - down;
        let f = h.rem_euclid(LEVEL);
        let riser = ((f - (LEVEL / 2 - RISER_HALF)) * 1024 / (2 * RISER_HALF)).clamp(0, 1024);
        let out = h - f + LEVEL * ease(riser) / 1024;
        let pull = (out - h) * mesa / 1024;
        let delta = up - down + pull;

        // The hills' shore ramp: 0 at the sea, full 32 blocks above it. The switch and the strength
        // are both out of 1000 and 1024.
        let ramp = (map - sea).min(32);
        delta * ramp * switch * strength / (32 * 1000 * FULL)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::Params;
    use crate::terrain::TILE;

    /// The test planet's size, in tiles. A width that is a multiple of 1,024 blocks.
    const SIZE: [i32; 2] = [200, 200];

    fn planet(landform_permille: u16) -> Planet {
        Planet::new(
            7,
            SIZE,
            Params {
                landform_permille,
                ..Params::default()
            },
        )
        .unwrap()
    }

    /// The landform delta at block column `(x, z)`, with the map and ridge read as
    /// `natural_column` reads them.
    fn delta_at(p: &Planet, x: i32, z: i32) -> i64 {
        let (u, v) = (p.u_of(x), p.v_of(z));
        let map = p.blend(|i| i64::from(p.height[i]), u, v);
        let ridge = p.blend(|i| i64::from(p.ridge[i]), u, v);
        p.landform(x, z, u, v, map, ridge)
    }

    #[test]
    fn legacy_tiles_hold_version_2_ground() {
        // A legacy tile has strength 0, so the switch must not change the ground inside one. This
        // map is 16 x 16 tiles and all 256 are legacy (the most the list holds), so every column is
        // inside one: with the switch on the ground must equal the switch-off ground. (The pinned
        // default golden, which is version 2's, is `golden_is_the_pinned_values` in `mod.rs`.)
        let size = [16, 16];
        let legacy: Vec<[i32; 2]> = (0..16).flat_map(|i| (0..16).map(move |j| [i, j])).collect();
        let build = |permille: u16| {
            Planet::new(
                7,
                size,
                Params {
                    landform_permille: permille,
                    legacy: legacy.clone(),
                    ..Params::default()
                },
            )
            .unwrap()
        };
        let (on, off) = (build(1000), build(0));
        // With no legacy tile the switch does change the ground, so the sampled grid has land and
        // the check above is not empty.
        let plain = Planet::new(
            7,
            size,
            Params {
                landform_permille: 1000,
                ..Params::default()
            },
        )
        .unwrap();
        let (w, h) = (plain.width(), plain.height());
        let mut changed = 0;
        for a in 0..64 {
            for b in 0..64 {
                let x = (a * w / 64 - 512) as i32;
                let z = (b * h / 64 - 512) as i32;
                assert_eq!(delta_at(&on, x, z), 0, "at {x},{z}");
                assert_eq!(
                    on.natural_column(x, z),
                    off.natural_column(x, z),
                    "at {x},{z}"
                );
                changed += usize::from(delta_at(&plain, x, z) != 0);
            }
        }
        assert!(changed > 0, "no land on the sampled grid");
    }

    #[test]
    fn heights_agree_across_tile_edges() {
        // A sanity check, not a proof. The delta is a function of the map position alone (no tile
        // origin enters it), so a seam could only come from a noise that is not continuous there.
        // Each window of 79 columns crosses a tile edge; the step across the edge must be no bigger
        // than four times the mean step inside the window, plus 2 for a shore's onset, plus the
        // terrace's riser slope (a one-block tick of the map across a riser moves the surface by that
        // much even when the window is flat). The slope on a high crest is several blocks a column,
        // so no fixed bound would do.
        let p = planet(1000);
        let (mut windows, mut moving) = (0, 0);
        for i in (0..200).step_by(3) {
            for j in (0..200).step_by(4) {
                let z = j * TILE - 512 + 300;
                let edge = i * TILE - 512;
                let mut prev = delta_at(&p, edge - 40, z);
                let (mut at_edge, mut inside_sum) = (0, 0);
                for x in edge - 39..edge + 40 {
                    let d = delta_at(&p, x, z);
                    let step = (d - prev).abs();
                    if x == edge {
                        at_edge = step;
                    } else {
                        inside_sum += step;
                    }
                    prev = d;
                }
                let inside_mean = inside_sum / 79;
                assert!(
                    at_edge <= 4 * inside_mean + 2 + RISER_SLOPE,
                    "step {at_edge} across the edge at {edge},{z}, mean inside {inside_mean}"
                );
                if inside_sum > 0 {
                    moving += 1;
                }
                windows += 1;
            }
        }
        assert!(windows > 0 && moving > 0, "no land windows checked");
    }

    #[test]
    fn heights_wrap_east_to_west() {
        let p = planet(1000);
        let (w, h) = (p.width(), p.height());
        // a grid over the whole map, so some of it is land; each column one map round on agrees
        let mut nonzero = 0;
        for a in 0..96 {
            for b in 0..96 {
                let x = (a * w / 96 - 512) as i32;
                let z = (b * h / 96 - 512) as i32;
                let d = delta_at(&p, x, z);
                nonzero += usize::from(d != 0);
                assert_eq!(d, delta_at(&p, x + w as i32, z), "at {x},{z}");
                assert_eq!(d, delta_at(&p, x - w as i32, z), "at {x},{z}");
            }
        }
        assert!(nonzero > 0, "no land on the sampled grid");
    }

    #[test]
    fn shore_stays_put() {
        let (on, off) = (planet(1000), planet(0));
        let sea = i64::from(SEA);
        let mut shore = 0;
        for z in (-512..700).step_by(29) {
            for x in (-512..700).step_by(31) {
                let (u, v) = (on.u_of(x), on.v_of(z));
                let map = on.blend(|i| i64::from(on.height[i]), u, v);
                if map <= sea {
                    shore += 1;
                    assert_eq!(delta_at(&on, x, z), 0, "at {x},{z}");
                    assert_eq!(
                        on.natural_column(x, z),
                        off.natural_column(x, z),
                        "at {x},{z}"
                    );
                }
            }
        }
        assert!(shore > 0, "no column under the sea on the test window");
    }

    #[test]
    fn cliffs_exist() {
        // A cliff is a step of 8 blocks or more between neighbouring columns of the landform's
        // surface (the map height plus the delta). Scan 4,096-block windows along x, a few rows
        // apart, and stop at the first window with one. Mesa country is a fraction of the map, so
        // the scan reaches it within the first rows.
        let p = planet(1000);
        let surface = |x: i32, z: i32| {
            let (u, v) = (p.u_of(x), p.v_of(z));
            p.blend(|i| i64::from(p.height[i]), u, v) + delta_at(&p, x, z)
        };
        let found = (0..50).any(|row| {
            let z = -512 + row * 1024 + 300;
            (0..50).any(|win| {
                let x0 = -512 + win * 4096;
                (x0..x0 + 4096 - 1).any(|x| (surface(x + 1, z) - surface(x, z)).abs() >= 8)
            })
        });
        assert!(found, "no 8-block step in 2,500 windows of 4,096 blocks");
    }

    #[test]
    fn peaks_stay_under_the_clamp() {
        let p = planet(1000);
        let cap = i64::from(p.params.mountain_m) * 4 / 3;
        let (w, h) = (p.width(), p.height());
        let sea = i64::from(SEA);
        let lo = sea - i64::from(p.params.ocean_m) * 4 - 16;
        let hi = sea + (i64::from(p.params.mountain_m) + i64::from(p.params.continent_m)) * 4 + 64;
        for a in 0..64 {
            for b in 0..64 {
                let x = (a * w / 64 - 512) as i32;
                let z = (b * h / 64 - 512) as i32;
                let d = delta_at(&p, x, z);
                // the meaningful bound: a crest adds at most `cap`, a valley cuts at most its
                // depth, and the terrace pulls at most `TERRACE_PULL` either way
                assert!(
                    (-VALLEY_DEPTH - TERRACE_PULL..=cap + TERRACE_PULL).contains(&d),
                    "delta {d} at {x},{z}"
                );
                // only guards the clamp in `natural_column`, which holds whatever the delta is
                let c = i64::from(p.natural_column(x, z).height);
                assert!((lo..=hi).contains(&c), "height {c} at {x},{z}");
            }
        }
    }
}
