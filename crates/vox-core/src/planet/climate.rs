//! The planet's base climate on the coarse grid (ADR 0008 decision 8, `docs/design/planet.md`,
//! "Layers" 1): what each cell's weather is like on average over a long time. Weather layers
//! later move around these numbers; they do not replace them.
//!
//! Temperature, in tenths of a degree C. Latitude sets it: `280 - 560 * lat² / 90°²`, so 28.0 C
//! at the equator and -28.0 C at a pole. Height lowers it on land by 6.5 C per 1,000 m above sea
//! level, the usual lapse rate, so mountains are cold. Sea cells have no lapse.
//!
//! Coast distance, in cells: how far each cell is from the sea, counted in steps through the
//! eight neighbours (a breadth-first search from every sea cell). Sea cells are 0.
//!
//! Moisture, 0..=1000. The prevailing wind of each row depends on its latitude: easterlies in
//! the tropics (|lat| under 30°), westerlies in the middle latitudes (30° to 60°), and polar
//! easterlies beyond. Air picks up moisture over the sea and loses it as rain over land; land gives
//! back a third of the rain it gets, as it evaporates, so the interiors are not dry. Rain
//! falls more where the land rises into the air's path, so air that crosses a mountain reaches
//! the land behind it dry: a rain shadow. Each row is swept twice round, because the row wraps
//! east to west: the first lap only sets the air's state, and the second records each cell's
//! moisture, so the result does not depend on the row's western edge.
//!
//! Determinism. Integers only, no floats and no `HashMap`. Every value comes from the heights
//! `map` has already settled.

use super::Planet;
use super::map::for_neighbours;
use crate::terrain::SEA;

/// Moisture a sea cell adds to the air passing over it, on the 0..=1000 scale.
const SEA_PICKUP: i64 = 150;

/// Sweeps one row of the map for air moving along it: `dir` is `-1` for air moving towards
/// smaller cx (west) and `1` for air moving towards larger cx (east); any negative value counts
/// as `-1`. `heights` are the row's heights in blocks, west to east.
///
/// The air starts dry at cell 0 and goes round the row twice (see the module doc). A sea cell
/// adds [`SEA_PICKUP`] to the air and has moisture 1000. A land cell rises above its upwind
/// neighbour by `rise` blocks, and drops `m * (15 + min(rise, 400) * 2) / 1000` of the air's
/// moisture `m` as rain there, then gets back a third of that rain by evaporation. Its moisture
/// is what passes it plus what falls on it.
pub(crate) fn sweep_row(heights: &[i32], dir: i8) -> Vec<u16> {
    let n = heights.len();
    let mut out = vec![0u16; n];
    if n == 0 {
        return out;
    }
    // Processing step `k` of the two laps visits cell `idx(k)`: cell 0 first, then its
    // neighbours in the wind's direction, wrapping round the row.
    let idx = |k: usize| -> usize { if dir < 0 { (n - k % n) % n } else { k % n } };
    let mut m: i64 = 0;
    // the air arrives at the first cell from the last one of the row
    let mut upwind = idx(2 * n - 1);
    for k in 0..2 * n {
        let i = idx(k);
        let second_lap = k >= n;
        if heights[i] <= SEA {
            m = (m + SEA_PICKUP).min(1000);
            if second_lap {
                out[i] = 1000;
            }
        } else {
            let rise = (i64::from(heights[i]) - i64::from(heights[upwind])).max(0);
            let rain = m * (15 + rise.min(400) * 2) / 1000;
            m -= rain;
            if second_lap {
                out[i] = (m + rain).min(1000) as u16;
            }
            m = (m + rain / 3).min(1000);
        }
        upwind = i;
    }
    out
}

impl Planet {
    /// Fills the base climate of every cell: temperature, moisture and coast distance. Called
    /// once by [`Planet::new`], after the map is built.
    pub(crate) fn build_climate(&mut self) {
        let [gx, gy] = self.grid;
        let n = gx * gy;
        let cell = i64::from(self.cell);
        let mut temp = vec![0i16; n];
        let mut moist = vec![0u16; n];

        for cy in 0..gy {
            // the row's centre, in map rows (`v_of` takes a map z and gives back `v`)
            let v = cy as i64 * cell + cell / 2;
            let lat = i64::from(self.latitude_mdeg((v - 512) as i32));
            // the planet's own offset (`Params::temp_offset_dc`): 0 on Home
            let base = 280 - 560 * lat * lat / (90_000 * 90_000) + i64::from(self.params.temp_offset_dc);
            // the winds: easterlies, then westerlies, then polar easterlies
            let dir: i8 = if lat.abs() < 30_000 {
                -1
            } else if lat.abs() <= 60_000 {
                1
            } else {
                -1
            };
            for cx in 0..gx {
                let c = cy * gx + cx;
                let h = self.height[c];
                let mut t = base;
                if h > SEA {
                    // blocks above sea level, 4 blocks to a metre; 65 tenths of a degree per km
                    t -= i64::from(h - SEA) * 65 / 4000;
                }
                temp[c] = t as i16;
            }
            let row = sweep_row(&self.height[cy * gx..(cy + 1) * gx], dir);
            moist[cy * gx..(cy + 1) * gx].copy_from_slice(&row);
        }

        // Coast distance: breadth-first from every sea cell. Each cell is reached first by a
        // shortest route, so the order the queue is read in does not change the distances.
        let mut coast = vec![u16::MAX; n];
        let mut queue: Vec<usize> = Vec::with_capacity(n);
        for c in 0..n {
            if self.height[c] <= SEA {
                coast[c] = 0;
                queue.push(c);
            }
        }
        let mut head = 0;
        while head < queue.len() {
            let c = queue[head];
            head += 1;
            let next = coast[c].saturating_add(1);
            for_neighbours(self.grid, c, |nb| {
                if coast[nb] == u16::MAX {
                    coast[nb] = next;
                    queue.push(nb);
                }
            });
        }

        self.temp = temp;
        self.moist = moist;
        self.coast = coast;
    }

    /// The base temperature of cell `(cx, cy)`, in tenths of a degree C. 0 outside the grid.
    pub fn temperature_dc(&self, cx: usize, cy: usize) -> i16 {
        if cx >= self.grid[0] || cy >= self.grid[1] {
            return 0;
        }
        self.temp[cy * self.grid[0] + cx]
    }

    /// The base moisture of cell `(cx, cy)`, 0..=1000 (sea cells are 1000). 0 outside the grid.
    pub fn moisture(&self, cx: usize, cy: usize) -> u16 {
        if cx >= self.grid[0] || cy >= self.grid[1] {
            return 0;
        }
        self.moist[cy * self.grid[0] + cx]
    }

    /// How many cells `(cx, cy)` is from the sea, by steps through the eight neighbours; 0 on
    /// the sea, 65535 at most. 0 outside the grid.
    pub fn coast_cells(&self, cx: usize, cy: usize) -> u16 {
        if cx >= self.grid[0] || cy >= self.grid[1] {
            return 0;
        }
        self.coast[cy * self.grid[0] + cx]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::Params;
    use crate::terrain::mix;

    /// A hash of every cell's temperature, moisture and coast distance, in order.
    fn fold(planet: &Planet) -> u64 {
        let mut h = 0u64;
        for &t in &planet.temp {
            h = mix(h.rotate_left(13) ^ (i64::from(t) as u64));
        }
        for &m in &planet.moist {
            h = mix(h.rotate_left(13) ^ u64::from(m));
        }
        for &c in &planet.coast {
            h = mix(h.rotate_left(13) ^ u64::from(c));
        }
        h
    }

    #[test]
    fn rain_shadow_dries_the_land_behind_a_mountain() {
        // sea x5, land 20, land 20, mountain 600, land 20, land 20 (blocks)
        let row = [0, 0, 0, 0, 0, 20, 20, 600, 20, 20];
        // air moving towards larger cx: the mountain is at 7, the land before it at 6, behind
        // it at 8
        let east = sweep_row(&row, 1);
        assert!(east[8] < east[6], "{east:?}");
        // air moving towards smaller cx: the land behind is at 6, the land before at 8
        let west = sweep_row(&row, -1);
        assert!(west[6] < west[8], "{west:?}");
    }

    #[test]
    fn sea_is_wet_and_coast_is_one_step_away() {
        let planet = Planet::new(7, [200, 200], Params::default()).unwrap();
        let (gx, gy) = (planet.grid[0], planet.grid[1]);
        for cy in 0..gy {
            for cx in 0..gx {
                let c = cy * gx + cx;
                if planet.height[c] <= SEA {
                    assert_eq!(planet.coast_cells(cx, cy), 0);
                    assert_eq!(planet.moisture(cx, cy), 1000);
                } else {
                    assert!(planet.coast_cells(cx, cy) >= 1);
                    let mut by_sea = false;
                    for_neighbours(planet.grid, c, |nb| {
                        by_sea |= planet.height[nb] <= SEA;
                    });
                    if by_sea {
                        assert_eq!(planet.coast_cells(cx, cy), 1, "cell {cx},{cy}");
                    }
                }
            }
        }
    }

    #[test]
    fn first_row_is_colder_than_the_middle() {
        let planet = Planet::new(7, [200, 200], Params::default()).unwrap();
        let mean = |cy: usize| {
            let sum: i64 = (0..planet.grid[0])
                .map(|cx| i64::from(planet.temperature_dc(cx, cy)))
                .sum();
            sum / planet.grid[0] as i64
        };
        let (first, middle) = (mean(0), mean(planet.grid[1] / 2));
        println!("mean temperature, first row {first}, middle row {middle} (tenths of a degree)");
        assert!(first < middle, "first {first} middle {middle}");
    }

    /// The lapse rate, checked where it applies: in a row with sea, the sea's temperature is
    /// the row's base, and every land cell is that minus 6.5 tenths a 100 m above the sea.
    #[test]
    fn land_is_colder_by_its_height() {
        let planet = Planet::new(7, [200, 200], Params::default()).unwrap();
        let mut lapsed = 0;
        for cy in 0..planet.grid[1] {
            let Some(base) = (0..planet.grid[0])
                .find(|&cx| planet.height_at_cell(cx, cy) <= SEA)
                .map(|cx| planet.temperature_dc(cx, cy))
            else {
                continue;
            };
            for cx in 0..planet.grid[0] {
                let h = planet.height_at_cell(cx, cy);
                if h > SEA {
                    let want = i64::from(base) - i64::from(h - SEA) * 65 / 4000;
                    assert_eq!(
                        i64::from(planet.temperature_dc(cx, cy)),
                        want,
                        "cell {cx},{cy}"
                    );
                    lapsed += usize::from(want < i64::from(base));
                }
            }
        }
        assert!(
            lapsed > 0,
            "some land is high enough to be colder than its row"
        );
    }

    #[test]
    fn climate_is_pinned() {
        let planet = Planet::new(7, [64, 32], Params::default()).unwrap();
        let again = Planet::new(7, [64, 32], Params::default()).unwrap();
        assert_eq!(planet, again);
        let got = fold(&planet);
        println!("golden climate hash (seed 7, 64x32 tiles): {got:#x}");
        // Pins today's output (VERSION 2, climate layer). Changing the climate means changing
        // this value with it.
        const GOLDEN: u64 = 0x756d_bc82_a3e3_442f;
        assert_eq!(got, GOLDEN);
    }
}
