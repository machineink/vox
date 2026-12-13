//! Generator 4's plate tectonics on the coarse grid (`Params::generator`; generator 3 keeps the
//! single ridge rule in `map`).
//!
//! Plates. The plates are generator 3's (`Planet::plates`: a centre and a motion each), and a
//! cell still belongs to the nearest centre, with the border wiggled as `map` wiggles it. New
//! here, each plate has a crust: continental or oceanic. Plates are taken in an order from the
//! seed and made continental until they cover a little more than the land share, so the
//! continents (`build_continents`, which lifts continental plates and sinks oceanic ones) sit on
//! continental plates and the open ocean on oceanic ones.
//!
//! Borders. Near a border the two plates' relative motion is split along the line between their
//! centres (closing or opening) and across it (sliding). Whichever dominates names the border:
//!
//! - convergent, continent on continent: a wide, high range (the Himalaya);
//! - convergent, ocean under continent: a trench on the ocean side, a coastal range a little
//!   inland on the continent's (the Andes);
//! - convergent, ocean under ocean: a trench on the side that sinks (the plate with the lower
//!   index), an arc of volcanic islands on the other (the Aleutians);
//! - divergent in the ocean: a mid-ocean ridge, a long rise that stays under the sea;
//! - divergent on a continent: a rift, a narrow valley between raised shoulders (East Africa);
//! - transform: a scarp, one side a little up and the other a little down (the San Andreas).
//!
//! Hotspots. A few points fixed under the moving plates. The newest volcano stands over the
//! point; older ones were carried off with the plate, so a chain runs from the hotspot along the
//! plate's motion, each volcano lower than the one before until the oldest are drowned seamounts
//! (Hawaii). On a continental plate the cones are half as high. Tempest's basalt stacks come
//! from these.
//!
//! Determinism. Integers only, no `HashMap`; ties go to the lower plate index, as in `map`.

use super::map::isqrt;
use super::{Planet, wnoise};
use crate::terrain::{SEA, mix};

/// Salt for the crust order, so it doesn't follow the plate positions' hash.
const CRUST_SALT: u64 = 0xC0A5_7000_0004_0001;
/// Salt for the hotspots.
const HOTSPOT_SALT: u64 = 0x4075_9070_0004_0002;
/// Volcanoes in a hotspot chain, the active one included.
const CHAIN: i64 = 7;

/// What kind of plate border a cell is near (or `None` inside a plate). Stored per cell as a
/// `u8` for the map pictures and the tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Border {
    None = 0,
    /// Continent against continent: a high, wide range.
    Collision = 1,
    /// The trench where an oceanic plate sinks.
    Trench = 2,
    /// The coastal range above a sinking oceanic plate.
    CoastalRange = 3,
    /// The volcanic island arc above a sinking oceanic plate.
    IslandArc = 4,
    /// A mid-ocean ridge where two plates part under the sea.
    MidOceanRidge = 5,
    /// A rift valley where a continent is pulled apart.
    Rift = 6,
    /// A transform fault where two plates slide past each other.
    Transform = 7,
    /// A hotspot volcano or seamount.
    Hotspot = 8,
}

impl Border {
    pub fn from_u8(v: u8) -> Border {
        match v {
            1 => Border::Collision,
            2 => Border::Trench,
            3 => Border::CoastalRange,
            4 => Border::IslandArc,
            5 => Border::MidOceanRidge,
            6 => Border::Rift,
            7 => Border::Transform,
            8 => Border::Hotspot,
            _ => Border::None,
        }
    }
}

/// Each cell's nearest plate, its second nearest, and how far the (wiggled) border between them
/// is, in cells.
pub(crate) struct Nearest {
    pub first: Vec<u16>,
    pub second: Vec<u16>,
    pub border: Vec<i64>,
}

/// The way from `a` to `b` across the wrap if that is shorter, on a grid `w` cells round.
fn wrap_dx(a: i64, b: i64, w: i64) -> i64 {
    let mut dx = b - a;
    if dx > w / 2 {
        dx -= w;
    } else if dx < -w / 2 {
        dx += w;
    }
    dx
}

/// A bump of height 1024 at `d == centre`, falling linearly to 0 at `width` away.
fn peak(d: i64, centre: i64, width: i64) -> i64 {
    let width = width.max(1);
    (1024 - (d - centre).abs() * 1024 / width).max(0)
}

impl Planet {
    /// The nearest and second nearest plate of every cell, and the distance to their border with
    /// the same wiggle `map::ridges` uses.
    pub(crate) fn nearest_plates(&self, plates: &[[i64; 4]]) -> Nearest {
        let [gx, gy] = self.grid;
        let n = gx * gy;
        let (w, reach) = (gx as i64, self.plate_reach());
        let (block_w, cell) = (self.width(), i64::from(self.cell));
        let mut out = Nearest {
            first: vec![0; n],
            second: vec![0; n],
            border: vec![i64::MAX; n],
        };
        // Plates are not polygons: the point a cell is measured from is pushed about by two
        // octaves of noise, up to a tenth of the grid across, so borders bend and wander. Distances
        // are in sixteenths of a cell so the border distance is smooth.
        const SUB: i64 = 16;
        let warp = (w / 10).max(2) * SUB;
        for c in 0..n {
            let (u, v) = self.centre_blocks(c);
            let push = |o: u32| {
                (wnoise(self.seed, o, u, v, block_w / 8, block_w) - 32768) * warp / 32768
                    + (wnoise(self.seed, o + 2, u, v, block_w / 32, block_w) - 32768) * warp
                        / (3 * 32768)
            };
            let cx = (c % gx) as i64 * SUB + push(15);
            let cy = (c / gx) as i64 * SUB + push(16);
            let (mut first, mut second) = ((i64::MAX, 0usize), (i64::MAX, 0usize));
            for (i, p) in plates.iter().enumerate() {
                let du = (p[0] * SUB - cx).rem_euclid(w * SUB);
                let du = du.min(w * SUB - du);
                let dv = p[1] * SUB - cy;
                let key = (du * du + dv * dv, i);
                if key < first {
                    second = first;
                    first = key;
                } else if key < second {
                    second = key;
                }
            }
            out.first[c] = first.1 as u16;
            out.second[c] = second.1 as u16;
            if plates.len() >= 2 {
                let wiggle =
                    (wnoise(self.seed, 12, u, v, 4 * cell, block_w) - 32768) * reach / (4 * 32768);
                // the gap between the two distances (about twice the distance to the border
                // itself), as `map` measures it
                out.border[c] = ((isqrt(second.0) - isqrt(first.0)) / SUB + wiggle).max(0);
            }
        }
        out
    }

    /// How far from a border its landforms reach, in cells: a thirtieth of the grid across, at
    /// least 3 (as in `map`).
    pub(crate) fn plate_reach(&self) -> i64 {
        ((self.grid[0] / 30) as i64).max(3)
    }

    /// Which plates are continental: plates in an order from the seed, each made continental
    /// until their cells cover the land share and a fifth more (at least one plate when there is
    /// any land at all).
    pub(crate) fn plate_crust(&self, plates: &[[i64; 4]], first: &[u16]) -> Vec<bool> {
        let mut area = vec![0i64; plates.len()];
        for &p in first {
            area[usize::from(p)] += 1;
        }
        let mut order: Vec<usize> = (0..plates.len()).collect();
        order.sort_unstable_by_key(|&i| (mix(self.seed ^ CRUST_SALT ^ i as u64), i));
        let n = first.len() as i64;
        let want = n * i64::from(self.params.land_permille) * 12 / 10_000;
        let mut continental = vec![false; plates.len()];
        let mut have = 0;
        for i in order {
            if have >= want || (self.params.land_permille == 0) {
                break;
            }
            continental[i] = true;
            have += area[i];
        }
        continental
    }

    /// Builds the plates' crust and border kinds into the planet (`plate_of`, `continental`).
    /// Called by `Planet::new` before the continents, which lean on the crust.
    pub(crate) fn build_plates(&mut self) {
        let plates = self.plates();
        let near = self.nearest_plates(&plates);
        self.continental = self.plate_crust(&plates, &near.first);
        self.plate_of = near.first;
    }

    /// The crust lean of each cell for the continents' noise: +1024 on a continental plate,
    /// -1024 on an oceanic one, eased towards 0 over the last cells before a border between the
    /// two kinds, so a coast is not cut along the border's line.
    pub(crate) fn crust_lean(&self) -> Vec<i64> {
        let plates = self.plates();
        let near = self.nearest_plates(&plates);
        let reach = self.plate_reach();
        (0..near.first.len())
            .map(|c| {
                let a = self.continental[usize::from(near.first[c])];
                let b = self.continental[usize::from(near.second[c])];
                let sign = if a { 1024 } else { -1024 };
                let ease = reach * 3;
                if a != b && near.border[c] < ease {
                    // none of the lean at the border itself, all of it `ease` cells in
                    sign * near.border[c] / ease
                } else {
                    sign
                }
            })
            .collect()
    }

    /// The tectonic change of every cell's height, in blocks, the ridge strength `landform`
    /// reads (0..=1024, the ranges and arcs), and each cell's border kind. `base` is the
    /// continent heights.
    pub(crate) fn tectonics(&self, base: &[i32]) -> (Vec<i32>, Vec<u16>, Vec<u8>) {
        let [gx, gy] = self.grid;
        let n = gx * gy;
        let plates = self.plates();
        let near = self.nearest_plates(&plates);
        let reach = self.plate_reach();
        let (w, block_w, cell) = (gx as i64, self.width(), i64::from(self.cell));
        let p = &self.params;
        let mountain = i64::from(p.mountain_m) * 4;
        let ocean = i64::from(p.ocean_m) * 4;
        let continent = i64::from(p.continent_m) * 4;
        let sea = i64::from(SEA);
        let mut delta = vec![0i64; n];
        let mut ridge = vec![0u16; n];
        let mut kind = vec![Border::None as u8; n];
        // the speed (motion units) that makes a border full strength: motions are -16..=16 each
        // way, so a head-on pair meets at up to 45
        const FULL: i64 = 24;
        // below this along the line, a border is not converging or diverging
        const SLOW: i64 = 4;

        if plates.len() >= 2 {
            for c in 0..n {
                let border = near.border[c];
                // collisions reach half as far again; everything else the plain reach
                if border >= reach * 3 / 2 {
                    continue;
                }
                let (ia, ib) = (usize::from(near.first[c]), usize::from(near.second[c]));
                let (a, b) = (plates[ia], plates[ib]);
                let (ca, cb) = (self.continental[ia], self.continental[ib]);
                let dx = wrap_dx(a[0], b[0], w);
                let dy = b[1] - a[1];
                let dist = isqrt(dx * dx + dy * dy).max(1);
                // a's motion relative to b, along the line a -> b (closing) and across it
                let (rx, ry) = (a[2] - b[2], a[3] - b[3]);
                let closing = (rx * dx + ry * dy) / dist;
                let slide = (rx * dy - ry * dx).abs() / dist;
                let (u, v) = self.centre_blocks(c);
                // peaks and passes along a border: half to full strength from noise on a lattice
                // of eight cells, as in `map`
                let peaks = 512 + wnoise(self.seed, 13, u, v, 8 * cell, block_w) / 128;
                // 0..=1024, falling to 0 at `r` cells from the border
                let fall = |r: i64| ((r - border).max(0) * 1024 / r.max(1)).min(1024);
                let k: Border;
                let d: i64;
                let mut crest = 0i64;
                if closing >= SLOW && closing >= slide / 2 {
                    let s = closing.min(FULL) * 1024 / FULL * peaks / 1024;
                    if ca && cb {
                        // continent on continent: the widest and highest
                        k = Border::Collision;
                        let f = fall(reach * 3 / 2);
                        d = mountain * s / 1024 * f / 1024;
                        crest = s * f / 1024;
                    } else if border >= reach {
                        continue;
                    } else {
                        // which plate sinks: the oceanic one, or between two oceanic plates the
                        // lower index
                        let a_sinks = if ca != cb { !ca } else { ia < ib };
                        if a_sinks {
                            // the trench: deepest a cell or two from the border
                            k = Border::Trench;
                            d = -ocean * s / 1024 * peak(border, 1, reach / 2 + 1) / 1024;
                        } else if ca {
                            // the coastal range, a third of the reach inland
                            k = Border::CoastalRange;
                            let f = peak(border, reach / 3, reach * 2 / 3);
                            d = mountain * 8 / 10 * s / 1024 * f / 1024;
                            crest = s * f / 1024;
                        } else {
                            // the island arc: from the ocean floor up past the sea, broken into
                            // islands by the peaks noise
                            k = Border::IslandArc;
                            let f = peak(border, reach / 3, reach / 2);
                            let floor = (sea - i64::from(base[c])).max(0);
                            let lift = floor + mountain / 3;
                            let broken = (peaks - 640).max(0) * 1024 / 384;
                            d = lift * s / 1024 * f / 1024 * broken / 1024;
                            crest = s * f / 1024 * broken / 1024;
                        }
                    }
                } else if closing <= -SLOW && -closing >= slide / 2 {
                    if border >= reach {
                        continue;
                    }
                    let s = (-closing).min(FULL) * 1024 / FULL;
                    // under the sea it is a ridge; where the continents' noise made land, a rift
                    if i64::from(base[c]) <= sea {
                        // the mid-ocean ridge: a broad rise, kept under the sea below
                        k = Border::MidOceanRidge;
                        d = ocean / 2 * s / 1024 * fall(reach) / 1024;
                    } else {
                        // the rift: a valley down the border, shoulders either side
                        k = Border::Rift;
                        let valley = peak(border, 0, reach / 3 + 1);
                        let shoulder = peak(border, reach / 3 + 1, reach / 3 + 1);
                        d = ((continent + mountain / 4) * shoulder / 2048
                            - (continent * 3 / 2 + 8) * valley / 1024)
                            * s
                            / 1024;
                    }
                } else if slide >= SLOW * 2 {
                    if border >= reach / 2 {
                        continue;
                    }
                    // the transform: the side that slides one way stands a little higher
                    k = Border::Transform;
                    let s = slide.min(FULL) * 1024 / FULL;
                    let side = if ia < ib { 1 } else { -1 };
                    d = side * (continent / 2 + 8) * s / 1024 * fall(reach / 2) / 1024;
                } else {
                    continue;
                }
                // a border's kind only where its landform reaches
                if d.abs() < 4 && crest < 64 {
                    continue;
                }
                delta[c] = d;
                ridge[c] = crest.clamp(0, 1024) as u16;
                kind[c] = k as u8;
            }
        }

        self.hotspots(
            &plates,
            &near.first,
            base,
            &mut delta,
            &mut ridge,
            &mut kind,
        );

        // a mid-ocean ridge stays under the sea
        let out = (0..n)
            .map(|c| {
                let mut d = delta[c];
                if kind[c] == Border::MidOceanRidge as u8 {
                    let room = (sea - 8 - i64::from(base[c])).max(0);
                    d = d.min(room);
                }
                d.clamp(-(1 << 20), 1 << 20) as i32
            })
            .collect();
        (out, ridge, kind)
    }

    /// Lays the hotspot chains into `delta`: `2 + plates / 3` hotspots, each a chain of
    /// [`CHAIN`] cones along its plate's motion, the newest the highest.
    fn hotspots(
        &self,
        plates: &[[i64; 4]],
        plate_of: &[u16],
        base: &[i32],
        delta: &mut [i64],
        ridge: &mut [u16],
        kind: &mut [u8],
    ) {
        let [gx, gy] = self.grid;
        let (w, h) = (gx as i64, gy as i64);
        let p = &self.params;
        let mountain = i64::from(p.mountain_m) * 4;
        let sea = i64::from(SEA);
        let count = 2 + i64::from(p.plates) / 3;
        // a cone's radius and the step between cones, in cells
        let radius = (w / 96).max(2);
        let step = radius * 3 / 2 + 1;
        for i in 0..count {
            let word = |k: u64| mix(self.seed ^ HOTSPOT_SALT ^ (i as u64) << 8 ^ k);
            let hx = (word(1) % w as u64) as i64;
            // not in the edge rows' ice
            let hy = h / 8 + (word(2) % ((h * 3 / 4).max(1)) as u64) as i64;
            let plate = usize::from(plate_of[(hy.clamp(0, h - 1) * w + hx) as usize]);
            let (mut mx, mut my) = (plates[plate][2], plates[plate][3]);
            if mx == 0 && my == 0 {
                mx = (word(3) % 33) as i64 - 16;
                my = (word(4) % 33) as i64 - 16;
                if mx == 0 && my == 0 {
                    mx = 1;
                }
            }
            let len = isqrt(mx * mx + my * my).max(1);
            let continental = self.continental[plate];
            for k in 0..CHAIN {
                // the k-th oldest cone, carried k steps along the plate's motion
                let ox = hx + mx * step * k / len;
                let oy = hy + my * step * k / len;
                if !(0..h).contains(&oy) {
                    break;
                }
                // the newest stands well clear of the sea; each older one is lower, the last few
                // drowned
                let top = (mountain * 2 / 3 + 24) * (CHAIN - k * 3 / 2) / CHAIN;
                let r = radius + (word(10 + k as u64) % 2) as i64;
                for dy in -r..=r {
                    let y = oy + dy;
                    if !(0..h).contains(&y) {
                        continue;
                    }
                    for dx in -r..=r {
                        let dd = isqrt(dx * dx + dy * dy);
                        if dd > r {
                            continue;
                        }
                        let x = (ox + dx).rem_euclid(w);
                        let c = (y * w + x) as usize;
                        let f = (r - dd) * 1024 / r;
                        // a cone from the ocean floor (or from the land) to `top` above the sea
                        let floor = i64::from(base[c]) + delta[c];
                        let mut peak_h = sea + top;
                        if continental {
                            peak_h = floor.max(sea) + top / 2;
                        }
                        let lift = (peak_h - floor).max(0) * f / 1024;
                        if lift > 0 {
                            delta[c] += lift;
                            ridge[c] = ridge[c].max((f / 2) as u16);
                            kind[c] = Border::Hotspot as u8;
                        }
                    }
                }
            }
        }
    }

    /// The border kind of cell `(cx, cy)` (generator 4; always `None` under generator 3).
    pub fn border_at_cell(&self, cx: usize, cy: usize) -> Border {
        if cx >= self.grid[0] || cy >= self.grid[1] || self.border.is_empty() {
            return Border::None;
        }
        Border::from_u8(self.border[cy * self.grid[0] + cx])
    }

    /// The plate of cell `(cx, cy)` and whether it is continental (generator 4; `None` under
    /// generator 3 or outside the grid).
    pub fn plate_at_cell(&self, cx: usize, cy: usize) -> Option<(u16, bool)> {
        if cx >= self.grid[0] || cy >= self.grid[1] || self.plate_of.is_empty() {
            return None;
        }
        let p = self.plate_of[cy * self.grid[0] + cx];
        Some((p, self.continental[usize::from(p)]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::Params;

    fn v4(seed: u64, size: [i32; 2]) -> Planet {
        Planet::new(
            seed,
            size,
            Params {
                generator: 4,
                ..Params::default()
            },
        )
        .unwrap()
    }

    #[test]
    fn generator_3_has_no_plates_and_is_the_default() {
        let a = Planet::new(7, [64, 32], Params::default()).unwrap();
        assert!(a.plate_of.is_empty() && a.border.is_empty() && a.temp_adj.is_empty());
        assert_eq!(a.border_at_cell(3, 3), Border::None);
        assert_eq!(a.plate_at_cell(3, 3), None);
        let b = Planet::new(
            7,
            [64, 32],
            Params {
                generator: 3,
                ..Params::default()
            },
        )
        .unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn land_sits_on_continental_plates() {
        let p = v4(7, [256, 128]);
        let (mut land, mut on_cont, mut sea, mut sea_on_ocean) = (0, 0, 0, 0);
        for (c, &h) in p.continent.iter().enumerate() {
            let cont = p.continental[usize::from(p.plate_of[c])];
            if h > SEA {
                land += 1;
                on_cont += usize::from(cont);
            } else {
                sea += 1;
                sea_on_ocean += usize::from(!cont);
            }
        }
        assert!(
            on_cont * 10 > land * 6,
            "{on_cont} of {land} land cells continental"
        );
        assert!(
            sea_on_ocean * 10 > sea * 6,
            "{sea_on_ocean} of {sea} sea cells oceanic"
        );
    }

    #[test]
    fn borders_make_their_landforms() {
        // over a few seeds every kind turns up, and each lies the right way from the sea
        let mut seen = [0usize; 9];
        for seed in [7u64, 11, 2118999712] {
            let p = v4(seed, [256, 128]);
            for (c, &k) in p.border.iter().enumerate() {
                seen[usize::from(k)] += 1;
                let base = p.continent[c];
                match Border::from_u8(k) {
                    // a mid-ocean ridge stays under the sea, raised from the floor around it
                    Border::MidOceanRidge => assert!(p.bed[c] < SEA, "ridge above sea at {c}"),
                    // under the sea, a trench is no higher than the floor the continents gave it
                    Border::Trench if base <= SEA => {
                        assert!(p.bed[c] <= base, "trench at {c}: {} > {base}", p.bed[c])
                    }
                    _ => {}
                }
            }
        }
        for kind in [
            Border::Collision,
            Border::Trench,
            Border::CoastalRange,
            Border::MidOceanRidge,
            Border::Rift,
            Border::Transform,
            Border::Hotspot,
        ] {
            assert!(seen[kind as usize] > 0, "no {kind:?}: {seen:?}");
        }
    }

    #[test]
    fn hotspot_chains_rise_out_of_the_sea() {
        let p = v4(2118999712, [256, 128]);
        // some hotspot cell stands above the sea, and some is a drowned seamount
        let hot: Vec<usize> = (0..p.border.len())
            .filter(|&c| p.border[c] == Border::Hotspot as u8)
            .collect();
        assert!(hot.iter().any(|&c| p.height[c] > SEA));
        assert!(hot.iter().any(|&c| p.height[c] <= SEA));
    }
}
