//! Generator 4's climate on the coarse grid: moisture carried across the map by the prevailing
//! winds, and the temperature's departure from the latitude rule (`Params::generator`; generator
//! 3 keeps `climate`'s row sweeps). Runs after `climate`, which has set the temperatures and the
//! coast distances; this replaces the moisture and adjusts the temperature.
//!
//! Winds. Three cells a hemisphere, as on Earth: the trade winds blow from the east and towards
//! the equator below 30°, the westerlies from the west and towards the pole from 30° to 60°, and
//! the polar easterlies beyond. The bands blend over 5° either side of each line, so the wind
//! turns instead of flipping. A wind is a step per pass in 1024ths of a cell, east and south.
//!
//! Moisture. A field of water in the air is moved along the wind every pass (semi-Lagrangian: each
//! cell takes the air from upwind, sampled between cells). Over the sea the air takes up water,
//! more over a warm sea, up to what air that warm can hold. Over land it rains: a base rate by
//! latitude (heavy in the rising air near the equator, light under the sinking air near 30°, the
//! deserts' latitudes, moderate in the stormy westerlies, light at the poles), and much more where
//! the land rises into the wind, so the far side of a range is dry: a rain shadow. Land gives back
//! a third of its rain to the air. After the air has crossed the map once, each land cell's rain
//! is averaged, and that is its moisture, 0..=1000; the sea is 1000. The biomes follow from it.
//!
//! Temperature. Away from the sea, the year's swing grows, and the year's mean is colder poleward
//! of 40°: a land cell loses up to 4 C with distance from the coast there. Coasts the westerlies
//! blow onto are milder: up to 2 C warmer within a few cells of the sea.
//!
//! Determinism. Integers only, no `HashMap`; every pass reads the last pass's field.

use super::Planet;
use crate::terrain::SEA;

/// Passes the air is moved: enough for a trade wind to cross most of a continent.
const PASSES: usize = 160;
/// The last passes, whose rain is averaged into the moisture.
const RECORD: usize = 48;
/// One cell, in the wind's and the samples' fixed point.
const ONE: i64 = 1024;

/// The wind at latitude `lat` (millidegrees, north positive): `(east, south)` in 1024ths of a
/// cell per pass.
pub(crate) fn wind_at(lat: i64) -> (i64, i64) {
    // each band's wind, as (east, towards the equator) at its middle
    let band = |b: u8| -> (i64, i64) {
        match b {
            0 => (-800, 300), // trades: from the east, towards the equator
            1 => (800, -300), // westerlies: from the west, towards the pole
            _ => (-600, 250), // polar easterlies
        }
    };
    let a = lat.abs();
    const EDGE: i64 = 5_000;
    let blend = |x: (i64, i64), y: (i64, i64), t: i64| {
        (x.0 + (y.0 - x.0) * t / 1024, x.1 + (y.1 - x.1) * t / 1024)
    };
    let (east, equatorward) = if a < 30_000 - EDGE {
        band(0)
    } else if a <= 30_000 + EDGE {
        blend(band(0), band(1), (a - (30_000 - EDGE)) * 1024 / (2 * EDGE))
    } else if a < 60_000 - EDGE {
        band(1)
    } else if a <= 60_000 + EDGE {
        // the polar front: the wind turns from westerly to easterly but does not stall, so the
        // front's storms still carry water in
        let (e, s) = blend(band(1), band(2), (a - (60_000 - EDGE)) * 1024 / (2 * EDGE));
        (if e >= 0 { e.max(300) } else { e.min(-300) }, s)
    } else {
        band(2)
    };
    // south is +z: towards the equator is south in the north, north in the south; near the
    // equator the two trades meet, so their pull fades over the last 5°
    let toward = equatorward * (a.min(EDGE)) / EDGE;
    let south = if lat >= 0 { toward } else { -toward };
    (east, south)
}

/// The base rain rate at latitude `lat` (millidegrees), in thousandths of the air's water per
/// pass over land.
pub(crate) fn rain_rate(lat: i64) -> i64 {
    // (latitude in degrees, rate): the rising air at the equator, the dry subtropics, the
    // westerlies' storms, the cold dry poles; linear between
    const STOPS: [(i64, i64); 7] = [
        (0, 36),
        (10, 28),
        (20, 8),
        (28, 4),
        (40, 18),
        (60, 20),
        (90, 6),
    ];
    let a = lat.abs();
    for pair in STOPS.windows(2) {
        let ((l0, r0), (l1, r1)) = (pair[0], pair[1]);
        if a <= l1 * 1000 {
            return r0 + (r1 - r0) * (a - l0 * 1000) / ((l1 - l0) * 1000);
        }
    }
    STOPS[STOPS.len() - 1].1
}

/// Bilinear sample of `field` at `(x, y)` in 1024ths of a cell, wrapping east to west and clamped
/// north to south.
fn sample(field: &[i64], grid: [usize; 2], x: i64, y: i64) -> i64 {
    let (gx, gy) = (grid[0] as i64, grid[1] as i64);
    let y = y.clamp(0, (gy - 1) * ONE);
    let (x0, y0) = (x.div_euclid(ONE), y.div_euclid(ONE));
    let (fx, fy) = (x.rem_euclid(ONE), y.rem_euclid(ONE));
    let xa = x0.rem_euclid(gx);
    let xb = (xa + 1) % gx;
    let ya = y0.min(gy - 1);
    let yb = (y0 + 1).min(gy - 1);
    let at = |cx: i64, cy: i64| field[(cy * gx + cx) as usize];
    let top = at(xa, ya) * (ONE - fx) + at(xb, ya) * fx;
    let bottom = at(xa, yb) * (ONE - fx) + at(xb, yb) * fx;
    (top * (ONE - fy) + bottom * fy) / (ONE * ONE)
}

/// The moisture of every cell, 0..=1000 (see the module doc): the air carried along the winds of
/// each row's latitude `lats` (millidegrees) over `height` (blocks), taking up water over the sea
/// and raining it out over the land, with `temp` (tenths of a degree C) setting what the air holds
/// and what a sea gives it.
pub(crate) fn carry_moisture(
    grid: [usize; 2],
    height: &[i32],
    temp: &[i16],
    lats: &[i64],
) -> Vec<u16> {
    let [gx, gy] = grid;
    let n = gx * gy;
    let sea = SEA;
    let height: Vec<i64> = height.iter().map(|&h| i64::from(h)).collect();
    let winds: Vec<(i64, i64)> = lats.iter().map(|&l| wind_at(l)).collect();
    let rates: Vec<i64> = lats.iter().map(|&l| rain_rate(l)).collect();
    // what the air can hold and what a sea cell gives it, by temperature (tenths of a C)
    let cap: Vec<i64> = temp
        .iter()
        .map(|&t| (300 + i64::from(t) * 25 / 10).clamp(200, 1000))
        .collect();
    let evap: Vec<i64> = temp
        .iter()
        .map(|&t| (20 + i64::from(t).max(0) / 7).clamp(20, 80))
        .collect();

    let mut q = vec![0i64; n];
    let mut next = vec![0i64; n];
    let mut rain = vec![0i64; n];
    for pass in 0..PASSES {
        let record = pass >= PASSES - RECORD;
        for cy in 0..gy {
            let (we, ws) = winds[cy];
            for cx in 0..gx {
                let c = cy * gx + cx;
                let (sx, sy) = (cx as i64 * ONE - we, cy as i64 * ONE - ws);
                let mut m = sample(&q, grid, sx, sy);
                if height[c] <= i64::from(sea) {
                    m = (m + evap[c]).min(cap[c].max(m.min(1000)));
                } else {
                    let up = sample(&height, grid, sx, sy);
                    // rising into the wind: blocks over the step the air took
                    let rise = (height[c] - up).clamp(0, 400);
                    let rate = (rates[cy] + rise * 2).min(900);
                    let r = m * rate / 1000;
                    m = m - r + r / 3;
                    // air colder than it can hold drops the rest as rain too
                    let over = (m - cap[c]).max(0);
                    m -= over;
                    if record {
                        rain[c] += r + over;
                    }
                }
                next[c] = m.clamp(0, 1000);
            }
        }
        std::mem::swap(&mut q, &mut next);
    }

    let mut moist = vec![0u16; n];
    for c in 0..n {
        moist[c] = if height[c] <= i64::from(sea) {
            1000
        } else {
            // an average of 20 a pass is as wet as land gets
            (rain[c] * 1000 / (RECORD as i64 * 20)).clamp(0, 1000) as u16
        };
    }
    moist
}

impl Planet {
    /// The latitude of grid row `cy`'s centre, in millidegrees.
    fn row_lat(&self, cy: usize) -> i64 {
        let cell = i64::from(self.cell);
        let v = cy as i64 * cell + cell / 2;
        i64::from(self.latitude_mdeg((v - 512) as i32))
    }

    /// Generator 4's departure from the latitude and height rule at map block `(u, v)`, in
    /// tenths of a degree C (`temp_adj`), as the biomes read it; 0 under generator 3.
    pub(crate) fn temp_adj_at(&self, u: i64, v: i64) -> i64 {
        if self.temp_adj.is_empty() {
            return 0;
        }
        self.blend(|k| i64::from(self.temp_adj[k]), u, v)
    }

    /// Replaces the moisture with the winds' and adjusts the temperature (see the module doc).
    /// Called by `Planet::new` after `build_climate` under generator 4.
    pub(crate) fn build_winds(&mut self) {
        let grid = self.grid;
        let [gx, gy] = grid;
        let n = gx * gy;
        let sea = SEA;
        // the temperature first: the moisture's uptake reads it
        let mut adj = vec![0i16; n];
        for cy in 0..gy {
            let lat = self.row_lat(cy).abs();
            let onshore = wind_at(self.row_lat(cy)).0 > 0;
            for cx in 0..gx {
                let c = cy * gx + cx;
                if self.height[c] <= sea {
                    continue;
                }
                let coast = i64::from(self.coast[c]);
                let mut a = 0i64;
                if lat > 40_000 {
                    // interiors are colder poleward of 40°: up to 4 C, over 24 cells inland
                    a -= 40 * coast.min(24) / 24 * (lat - 40_000).min(30_000) / 30_000;
                }
                if onshore && coast <= 4 {
                    // westerly coasts are milder
                    a += 20 * (5 - coast) / 5;
                }
                adj[c] = a as i16;
            }
        }
        for (t, a) in self.temp.iter_mut().zip(&adj) {
            *t = t.saturating_add(*a);
        }

        let lats: Vec<i64> = (0..gy).map(|cy| self.row_lat(cy)).collect();
        let moist = carry_moisture(grid, &self.height, &self.temp, &lats);
        self.moist = moist;
        self.temp_adj = adj;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winds_by_band() {
        // trades from the east, towards the equator
        let (e, s) = wind_at(15_000);
        assert!(e < 0 && s > 0, "{e} {s}");
        let (e, s) = wind_at(-15_000);
        assert!(e < 0 && s < 0, "{e} {s}");
        // westerlies from the west, towards the pole
        let (e, s) = wind_at(45_000);
        assert!(e > 0 && s < 0, "{e} {s}");
        let (e, s) = wind_at(-45_000);
        assert!(e > 0 && s > 0, "{e} {s}");
        // polar easterlies
        assert!(wind_at(75_000).0 < 0);
        // blended across the line, not flipped
        let (e, _) = wind_at(30_000);
        assert!(e.abs() < 100, "{e}");
    }

    #[test]
    fn rain_shadow_behind_a_range() {
        // 64 x 16 cells at 45° (the westerlies, from the west): sea in the west, then low land, a
        // range at x 30..34, then low land again; the land behind the range is drier
        let grid = [64usize, 16];
        let mut height = vec![SEA - 40; 64 * 16];
        for y in 0..16 {
            for x in 12..60 {
                height[y * 64 + x] = if (30..34).contains(&x) {
                    SEA + 900
                } else {
                    SEA + 20
                };
            }
        }
        let temp = vec![150i16; 64 * 16];
        let lats = vec![45_000i64; 16];
        let m = carry_moisture(grid, &height, &temp, &lats);
        let at = |x: usize| m[8 * 64 + x];
        assert!(at(5) == 1000, "sea");
        // wet on the windward slope, dry in the lee
        assert!(at(30) > at(40) * 2, "windward {} lee {}", at(30), at(40));
        assert!(at(26) > at(40), "before {} lee {}", at(26), at(40));
        // the trades blow the other way: the same range shadows its west side
        let lats = vec![15_000i64; 16];
        let mut height2 = height.clone();
        // sea in the east too, so the trades bring water from there
        for y in 0..16 {
            for x in 50..64 {
                height2[y * 64 + x] = SEA - 40;
            }
        }
        let m = carry_moisture(grid, &height2, &vec![250i16; 64 * 16], &lats);
        let at = |x: usize| m[8 * 64 + x];
        assert!(at(33) > at(24) * 2, "windward {} lee {}", at(33), at(24));
    }

    #[test]
    fn subtropics_are_drier_than_the_equator_and_westerlies() {
        assert!(rain_rate(25_000) < rain_rate(0) / 4);
        assert!(rain_rate(25_000) < rain_rate(50_000) / 2);
    }
}
