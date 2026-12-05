//! Three-dimensional value noise for the planet's landforms and caves: the 3D twin of `wnoise`
//! (`planet/mod.rs`), in whole numbers, so every machine and wasm32 give the same bits.
//!
//! As `wnoise` does, the step snaps to a divisor of the period so the period closes, and the
//! lattice repeats every `period` along `u` (east to west, so tiles join). `v` (z) and `y` do not
//! wrap. No floats reach the terrain from here.

use super::divisor_near;
use crate::terrain::mix;

/// A value in 0..65536 for lattice point `(x, y, z)` of octave `o`: `wnoise`'s hash with a third
/// coordinate.
fn lattice3(seed: u64, o: u32, x: i64, y: i64, z: i64) -> i64 {
    let h = mix(seed
        ^ mix((x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ (y as u64).wrapping_mul(0x8cb9_2ba7_2f3d_8dd7)
            ^ (z as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f)
            ^ u64::from(o) << 56));
    (h >> 48) as i64
}

/// Periodic smooth value noise at `(u, v, y)` with lattice spacing `step`, in 0..65536, whole
/// numbers only. It repeats exactly every `period` along `u`. A `step` that does not divide
/// `period` is replaced by the nearest one that does, as in `wnoise`.
#[cfg_attr(not(test), allow(dead_code))] // used by the landform and cave beads (pgn.3, pgn.12)
pub(crate) fn wnoise3(seed: u64, o: u32, u: i64, v: i64, y: i64, step: i64, period: i64) -> i64 {
    let s = divisor_near(step, period);
    let n = period.max(1) / s;
    let (x0, z0, y0) = (u.div_euclid(s), v.div_euclid(s), y.div_euclid(s));
    // the position inside the cell, in 0..1024
    let frac = |t: i64| t.rem_euclid(s) * 1024 / s;
    // smoothstep in 0..1024, as `wnoise` uses
    let ease = |t: i64| t * t * (3 * 1024 - 2 * t) / (1024 * 1024);
    let (ex, ez, ey) = (ease(frac(u)), ease(frac(v)), ease(frac(y)));
    let xa = x0.rem_euclid(n);
    let xb = (xa + 1) % n;
    let lerp = |a: i64, b: i64, t: i64| a + (b - a) * t / 1024;
    // the four edges along x, then the two lines along z, then the blend along y
    let edge = |yy: i64, zz: i64| {
        lerp(
            lattice3(seed, o, xa, yy, zz),
            lattice3(seed, o, xb, yy, zz),
            ex,
        )
    };
    let plane = |yy: i64| lerp(edge(yy, z0), edge(yy, z0 + 1), ez);
    lerp(plane(y0), plane(y0 + 1), ey)
}

/// Ridged noise: `n` folded so it is 65536 at the midpoint (0.5) and 0 at both ends, giving the
/// sharp crests the landforms need. `n` is clamped to 0..65536 first.
#[cfg_attr(not(test), allow(dead_code))] // used by the landform bead (pgn.3)
pub(crate) fn ridged(n: i64) -> i64 {
    let n = n.clamp(0, 65536);
    65536 - (2 * n - 65536).abs()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The period the planet uses: 200 tiles of 1,024 blocks.
    const PERIOD: i64 = 204_800;

    /// The steps the tests try: powers of two, one that divides the period, and some that do not.
    const STEPS: [i64; 7] = [1024, 512, 64, 300, 7, 1, 102_400];

    #[test]
    fn same_input_same_output() {
        for u in (-5_000i64..5_000).step_by(997) {
            for y in (-300i64..300).step_by(37) {
                let a = wnoise3(7, 2, u, u / 3, y, 256, PERIOD);
                assert_eq!(a, wnoise3(7, 2, u, u / 3, y, 256, PERIOD));
            }
        }
    }

    #[test]
    fn the_period_closes_in_u() {
        for step in STEPS {
            for v in (-3_000i64..3_000).step_by(911) {
                for y in (-200i64..200).step_by(53) {
                    for u in (-300_000i64..300_000).step_by(4_231) {
                        let a = wnoise3(7, 1, u, v, y, step, PERIOD);
                        assert_eq!(
                            a,
                            wnoise3(7, 1, u + PERIOD, v, y, step, PERIOD),
                            "step {step} u {u} v {v} y {y}"
                        );
                        assert_eq!(
                            a,
                            wnoise3(7, 1, u - PERIOD, v, y, step, PERIOD),
                            "step {step} u {u} v {v} y {y}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn values_stay_in_range() {
        for step in STEPS {
            for i in -400i64..400 {
                let (u, v, y) = (i * 613 - 90_000, i * 271, i * 97 - 15_000);
                let a = wnoise3(9, 0, u, v, y, step, PERIOD);
                assert!((0..65536).contains(&a), "step {step} got {a}");
            }
        }
    }

    #[test]
    fn ridged_peaks_at_the_midpoint_and_falls_to_zero() {
        assert_eq!(ridged(0), 0);
        assert_eq!(ridged(32_768), 65_536);
        assert_eq!(ridged(65_536), 0);
        assert_eq!(ridged(-5), 0);
        assert_eq!(ridged(70_000), 0);
        for n in (0..65_536).step_by(129) {
            assert!((0..=65_536).contains(&ridged(n)));
        }
    }

    #[test]
    fn a_thousand_samples_are_pinned() {
        // A fold of 1,000 samples over several octaves, steps and seams. It pins the hash and
        // the interpolation: any change to either moves it.
        let mut h = 0u64;
        for i in 0..1_000i64 {
            let u = i * 37 - 5_000;
            let v = i * 11 - 3_000;
            let y = 80 - i * 5 % 200;
            let step = [512, 300, 1024][(i % 3) as usize];
            let o = (i % 4) as u32;
            let n = wnoise3(7, o, u, v, y, step, PERIOD);
            h = mix(h.rotate_left(13) ^ (n as u64));
        }
        assert_eq!(h, PINNED);
    }

    /// Recorded from the first run of `a_thousand_samples_are_pinned`. There is no outside
    /// reference: the value guards against drift, it does not prove the noise is right.
    const PINNED: u64 = 5_008_616_918_749_363_128;
}
