//! The planet's map layers on the coarse grid (ADR 0008 decision 2, `docs/design/planet.md`,
//! "Layers" 1): tectonic plates and the mountain ranges along their borders, hydraulic erosion,
//! and rivers.
//!
//! Plates. Each plate has a centre on the grid and a motion. A cell belongs to the plate whose
//! centre is nearest. Near a border where the two nearest plates close in on each other, the
//! cell rises into a range. That border strength is kept per cell (`ridge`) for the climate
//! layer later.
//!
//! Erosion. Each pass fills the pits in the heights (priority flood, Barnes et al. 2014), then
//! sends each land cell's water to its lowest neighbour on the filled heights, counts the cells
//! that drain through each cell (its flow), and cuts the land where the flow is large. Flat land
//! would drain in parallel straight lines, so each pass routes on heights with 0 to 2 blocks of
//! hash added to every land cell (see `routing_heights`). Filling
//! first is why rivers never end in a pit: every land cell has a route down to a sea cell or to
//! an edge row. The last pass's filled heights are the planet's heights, so every land cell has a
//! strictly lower downstream.
//!
//! Determinism. Integers only. Heaps and sorts key on `(height, cell index)`, so ties always
//! break the same way, and no `HashMap` is iterated. A cell's index is `cy * grid[0] + cx`.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use super::{Planet, wnoise};
use crate::terrain::{SEA, mix};

/// Marks a cell with no downstream: a sea cell, or an edge row.
const NONE: u32 = u32::MAX;

/// Salt for the plate hash, so plates don't follow the continents' noise.
const PLATE_SALT: u64 = 0x5f01_a7eb_0007_0001;

/// Most blocks a cell is cut by in one erosion pass.
const MAX_CUT: i64 = 24;

/// Salt for the routing jitter, so it doesn't follow the plates' or the continents' hash.
const ROUTE_SALT: u64 = 0x5eed;

/// Salt for the lake keep hash (`lake_permille`), so it doesn't follow the other hashes.
const LAKE_SALT: u64 = 0x1a4e_0000_0000_0003;

/// How far a cell's filled height must sit above its routed height, in blocks, for it to be a lake
/// cell. The flood also raises a flat cell by one block per step from its outlet, so a shallower
/// fill is flat ground, not a basin.
const LAKE_DEPTH: i32 = 4;

/// Integer square root: the largest `x` with `x * x <= n` (0 for `n <= 0`).
pub(crate) fn isqrt(n: i64) -> i64 {
    if n <= 0 {
        return 0;
    }
    // a start at or above the root, so the descent below decreases until it lands
    let mut x: i64 = 1 << (64 - n.leading_zeros()).div_ceil(2);
    loop {
        let y = (x + n / x) / 2;
        if y >= x {
            return x;
        }
        x = y;
    }
}

/// Calls `visit` with each of the 8 neighbours of cell `c`. Columns wrap east to west; rows are
/// clamped, so the first and last rows have no neighbour beyond the map. On a grid one cell
/// wide or tall a neighbour can be `c` itself; that is skipped.
pub(crate) fn for_neighbours(grid: [usize; 2], c: usize, mut visit: impl FnMut(usize)) {
    let (gx, gy) = (grid[0], grid[1]);
    let (cx, cy) = (c % gx, c / gx);
    let left = (cx + gx - 1) % gx;
    let right = (cx + 1) % gx;
    let up = cy.saturating_sub(1);
    let down = (cy + 1).min(gy - 1);
    for ny in [up, cy, down] {
        for nx in [left, cx, right] {
            let nb = ny * gx + nx;
            if nb != c {
                visit(nb);
            }
        }
    }
}

/// The heights routing uses: each land cell's height plus its jitter (0 to 2 blocks), so a flat
/// lowland has no single lowest neighbour pattern that drains in parallel lines. Sea cells keep
/// their height, so the sea stays the sea.
fn routing_heights(height: &[i32], jitter: &[i32]) -> Vec<i32> {
    height
        .iter()
        .zip(jitter)
        .map(|(&h, &j)| if h > SEA { h + j } else { h })
        .collect()
}

/// One pass of routing on `height`: fills the pits into `filled` (priority flood), gives each
/// land cell its lowest neighbour on the filled heights as `down`, and counts the flow into
/// `acc`. Sea cells and edge rows are the drains: they have no downstream.
fn route(grid: [usize; 2], height: &[i32], filled: &mut [i32], down: &mut [u32], acc: &mut [u32]) {
    let n = grid[0] * grid[1];
    let row_of = |c: usize| c / grid[0];
    let is_edge = |c: usize| row_of(c) == 0 || row_of(c) + 1 == grid[1];
    let is_drain = |c: usize| height[c] <= SEA || is_edge(c);

    // Priority flood (Barnes et al. 2014) with an epsilon of one block: a land cell reached from
    // a drain is raised to just above the cell it was reached from, so every filled cell has a
    // neighbour strictly lower than itself.
    let mut done = vec![false; n];
    let mut heap = BinaryHeap::new();
    for c in 0..n {
        if is_drain(c) {
            done[c] = true;
            filled[c] = height[c];
            heap.push(Reverse((height[c], c)));
        }
    }
    while let Some(Reverse((level, c))) = heap.pop() {
        for_neighbours(grid, c, |nb| {
            if !done[nb] {
                done[nb] = true;
                filled[nb] = height[nb].max(level + 1);
                heap.push(Reverse((filled[nb], nb)));
            }
        });
    }

    // Flow: each land cell drains to its lowest neighbour on the filled heights (ties: the lower
    // index). The neighbour found is strictly lower than the cell, because the cell was reached
    // from it.
    let mut order = Vec::new();
    for c in 0..n {
        acc[c] = 0;
        down[c] = NONE;
        if height[c] <= SEA {
            continue;
        }
        acc[c] = 1;
        order.push(c);
        if !is_edge(c) {
            let mut best = (i32::MAX, usize::MAX);
            for_neighbours(grid, c, |nb| best = best.min((filled[nb], nb)));
            if best.1 != usize::MAX {
                down[c] = best.1 as u32;
            }
        }
    }

    // Accumulation: the highest cells first, so every cell's upstream has been added before the
    // cell passes its total on.
    order.sort_unstable_by_key(|&c| (Reverse(filled[c]), c));
    for &c in &order {
        let d = down[c];
        if d != NONE {
            let total = acc[c];
            acc[d as usize] += total;
        }
    }
}

/// Finds the lakes. A lake cell is a land cell the flood filled by at least `LAKE_DEPTH`
/// (`filled - bed`); lake cells that touch (8 neighbours, wrapping east to west) form one lake. A
/// lake's level is the lowest filled height among its cells, its pour point. A lake whose hash
/// (of its lowest cell index) is not kept by `keep_permille` is dropped, so its cells stay dry.
/// Returns each cell's lake (`NONE` for none) and each lake's level.
fn find_lakes(
    grid: [usize; 2],
    seed: u64,
    keep_permille: u16,
    bed: &[i32],
    filled: &[i32],
) -> (Vec<u32>, Vec<i32>) {
    let n = grid[0] * grid[1];
    let is_lake = |c: usize| bed[c] > SEA && filled[c] - bed[c] >= LAKE_DEPTH;
    let mut lake_of = vec![NONE; n];
    let mut levels = Vec::new();
    let mut seen = vec![false; n];
    let mut stack = Vec::new();
    // cells in index order, so the lakes come out in the same order every build
    for start in 0..n {
        if seen[start] || !is_lake(start) {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let mut cells = Vec::new();
        while let Some(c) = stack.pop() {
            cells.push(c);
            for_neighbours(grid, c, |nb| {
                if !seen[nb] && is_lake(nb) {
                    seen[nb] = true;
                    stack.push(nb);
                }
            });
        }
        // `cells` is in visit order; the minimum over it does not depend on that order
        let level = cells.iter().map(|&c| filled[c]).min().unwrap_or(0);
        let key = cells.iter().copied().min().unwrap_or(0) as u64;
        if mix(seed ^ LAKE_SALT ^ key) % 1000 >= u64::from(keep_permille) {
            continue;
        }
        let id = levels.len() as u32;
        levels.push(level);
        for c in cells {
            lake_of[c] = id;
        }
    }
    (lake_of, levels)
}

impl Planet {
    /// Builds the plates and ridges, then the erosion and the rivers, from the continents. Called
    /// once by [`Planet::new`].
    pub(crate) fn build_map(&mut self) {
        let grid = self.grid;
        let n = grid[0] * grid[1];
        // generator 4: the plates' borders and hotspots (`tectonics`) in place of the one ridge
        // rule
        let tect = if self.params.generator >= 4 {
            let (delta, ridge, border) = self.tectonics(&self.continent);
            self.ridge = ridge;
            self.border = border;
            Some(delta)
        } else {
            self.ridge = self.ridges();
            None
        };

        // mountains: a ridge of full strength lifts a cell by the full height (metres to blocks)
        let mountain = i64::from(self.params.mountain_m) * 4;
        let low = i64::from(SEA) - i64::from(self.params.ocean_m) * 4;
        let high = i64::from(SEA) + mountain + i64::from(self.params.continent_m) * 4;
        let mut height: Vec<i32> = (0..n)
            .map(|c| {
                let base = self.continent[c];
                // shallow seas too: island arcs rise out of them
                let uplift = if let Some(delta) = &tect {
                    i64::from(delta[c])
                } else if base > SEA - 40 {
                    mountain * i64::from(self.ridge[c]) / 1024
                } else {
                    0
                };
                // plateaus: land gains a lump of up to half its continent height, so the
                // lowlands are not flat tables
                let plateau = if base > SEA { self.plateau(c) } else { 0 };
                (i64::from(base) + plateau + uplift).clamp(low, high) as i32
            })
            .collect();

        // the routing jitter of each cell, fixed for the whole build
        let jitter: Vec<i32> = (0..n)
            .map(|c| (mix(self.seed ^ ROUTE_SALT ^ c as u64) % 3) as i32)
            .collect();
        let mut filled = vec![0i32; n];
        let mut down = vec![NONE; n];
        let mut acc = vec![0u32; n];
        for _ in 0..self.params.erosion_passes {
            route(
                grid,
                &routing_heights(&height, &jitter),
                &mut filled,
                &mut down,
                &mut acc,
            );
            let before = height.clone();
            for c in 0..n {
                if before[c] <= SEA {
                    continue;
                }
                let cut = (isqrt(i64::from(acc[c])) * 2).min(MAX_CUT);
                let mut floor = i64::from(SEA) + 1;
                if down[c] != NONE {
                    // never cut below the cell water runs into (its height before this pass)
                    floor = floor.max(i64::from(before[down[c] as usize]) + 1);
                }
                // the cut only lowers a cell
                height[c] =
                    i64::from(before[c]).min((i64::from(before[c]) - cut).max(floor)) as i32;
            }
        }

        // the last route, on the eroded heights; its filled surface is at least the eroded
        // heights everywhere, so it is the height to store. Its input is the bed: the routed
        // height before the fill, which lakes compare the filled height with.
        let bed = routing_heights(&height, &jitter);
        route(grid, &bed, &mut filled, &mut down, &mut acc);
        let (lake_of, lake_levels) =
            find_lakes(grid, self.seed, self.params.lake_permille, &bed, &filled);
        self.height = filled;
        self.down = down;
        self.acc = acc;
        self.bed = bed;
        self.lake_of = lake_of;
        self.lake_levels = lake_levels;
    }

    /// The centre of cell `c` in map blocks `(u, v)`, as `Planet::column` measures them.
    pub(crate) fn centre_blocks(&self, c: usize) -> (i64, i64) {
        let (cx, cy) = ((c % self.grid[0]) as i64, (c / self.grid[0]) as i64);
        let cell = i64::from(self.cell);
        (cx * cell + cell / 2, cy * cell + cell / 2)
    }

    /// The plateau lift of land cell `c`, in blocks: 0 up to half the continent height, from
    /// noise on a lattice an eighth of the map across.
    fn plateau(&self, c: usize) -> i64 {
        let (u, v) = self.centre_blocks(c);
        let w = self.width();
        wnoise(self.seed, 14, u, v, w / 8, w) * i64::from(self.params.continent_m) * 4 / 2 / 65536
    }

    /// Plate centres and motions: `[x, y, mx, my]`, the centre in cells and the motion in -16..=16,
    /// each word from the seed.
    pub(crate) fn plates(&self) -> Vec<[i64; 4]> {
        let [gx, gy] = [self.grid[0] as u64, self.grid[1] as u64];
        (0..self.params.plates)
            .map(|i| {
                let base = mix(self.seed ^ PLATE_SALT ^ u64::from(i));
                let word = |k: u64| mix(base ^ k);
                [
                    (word(1) % gx) as i64,
                    (word(2) % gy) as i64,
                    (word(3) % 33) as i64 - 16,
                    (word(4) % 33) as i64 - 16,
                ]
            })
            .collect()
    }

    /// The border strength of each cell, 0..=1024: how fast its two nearest plates close in on
    /// each other, weighted down with the distance to their border over `reach` cells.
    fn ridges(&self) -> Vec<u16> {
        let [gx, gy] = self.grid;
        let mut ridge = vec![0u16; gx * gy];
        let plates = self.plates();
        // one plate has no border
        if plates.len() < 2 {
            return ridge;
        }
        // how far from a border a range still stands, in cells: a thirtieth of the grid across,
        // at least 3
        let (w, reach) = (gx as i64, ((gx / 30) as i64).max(3));
        let (block_w, cell) = (self.width(), i64::from(self.cell));
        let seed = self.seed;
        // the closing speed (motion units, along the line between the centres) that makes a
        // full-strength ridge: motions are -16..=16 each way, so a head-on pair closes at up to 45
        let full: i64 = 24;
        for (c, out) in ridge.iter_mut().enumerate() {
            let (cx, cy) = ((c % gx) as i64, (c / gx) as i64);
            // nearest and second nearest by (squared distance, plate index): ties go to the
            // lower index
            let (mut first, mut second) = ((i64::MAX, 0usize), (i64::MAX, 0usize));
            for (i, p) in plates.iter().enumerate() {
                let du = (p[0] - cx).abs();
                let du = du.min(w - du);
                let dv = p[1] - cy;
                let key = (du * du + dv * dv, i);
                if key < first {
                    second = first;
                    first = key;
                } else if key < second {
                    second = key;
                }
            }
            // Wiggle: the border moves by up to half the reach, in whole cells, sampled on a
            // lattice of four cells, so a range bends and its foot wanders instead of running
            // straight.
            let (u, v) = self.centre_blocks(c);
            let wiggle = (wnoise(seed, 12, u, v, 4 * cell, block_w) - 32768) * reach / (2 * 32768);
            let border = (isqrt(second.0) - isqrt(first.0) + wiggle).max(0);
            if border >= reach {
                continue;
            }
            let (a, b) = (plates[first.1], plates[second.1]);
            // the way from plate a's centre to plate b's, across the wrap if that is shorter
            let mut dx = b[0] - a[0];
            if dx > w / 2 {
                dx -= w;
            } else if dx < -w / 2 {
                dx += w;
            }
            let dy = b[1] - a[1];
            // positive when a moves towards b: the relative motion along the line between the
            // centres, divided by its length so plates far apart don't count for more
            let dist = isqrt(dx * dx + dy * dy).max(1);
            let closing = (((a[2] - b[2]) * dx + (a[3] - b[3]) * dy) / dist).clamp(0, full);
            let strength = closing * 1024 * (reach - border) / (full * reach);
            // peaks and passes: the ridge is scaled from half to full strength by noise on a
            // lattice of eight cells
            let peaks = 512 + wnoise(seed, 13, u, v, 8 * cell, block_w) / 128;
            *out = (strength * peaks / 1024).min(1024) as u16;
        }
        ridge
    }

    /// The height of cell `(cx, cy)` after erosion, in blocks. Outside the grid it is sea level.
    pub fn height_at_cell(&self, cx: usize, cy: usize) -> i32 {
        if cx >= self.grid[0] || cy >= self.grid[1] {
            return SEA;
        }
        self.height[cy * self.grid[0] + cx]
    }

    /// The cell that water on `(cx, cy)` runs into, or `None` for a sea cell, an edge row, or a
    /// cell outside the grid.
    pub fn downstream(&self, cx: usize, cy: usize) -> Option<(usize, usize)> {
        if cx >= self.grid[0] || cy >= self.grid[1] {
            return None;
        }
        let d = self.down[cy * self.grid[0] + cx];
        if d == NONE {
            return None;
        }
        let d = d as usize;
        Some((d % self.grid[0], d / self.grid[0]))
    }

    /// How many cells drain through `(cx, cy)`, itself included. 0 outside the grid.
    pub fn flow(&self, cx: usize, cy: usize) -> u32 {
        if cx >= self.grid[0] || cy >= self.grid[1] {
            return 0;
        }
        self.acc[cy * self.grid[0] + cx]
    }

    /// The level of the lake covering cell `(cx, cy)`: the lowest filled height among its lake
    /// cells, its pour point. `None` for land that is in no lake, for sea, and outside the grid.
    /// Lakes exist only where `lake_permille` keeps them.
    pub fn lake_level(&self, cx: usize, cy: usize) -> Option<i32> {
        if cx >= self.grid[0] || cy >= self.grid[1] {
            return None;
        }
        let id = self.lake_of[cy * self.grid[0] + cx];
        (id != NONE).then(|| self.lake_levels[id as usize])
    }

    /// Whether `(cx, cy)` is a river: land that carries at least `river_cells` cells of flow.
    pub fn is_river(&self, cx: usize, cy: usize) -> bool {
        if cx >= self.grid[0] || cy >= self.grid[1] {
            return false;
        }
        let i = cy * self.grid[0] + cx;
        self.height[i] > SEA && self.acc[i] >= self.params.river_cells
    }
}

#[cfg(test)]
mod tests {
    use super::super::Params;
    use super::*;

    /// A hash of the height, downstream and flow of every cell, in order.
    fn fold(p: &Planet) -> u64 {
        let mut h = 0u64;
        for &v in &p.height {
            h = mix(h.rotate_left(13) ^ (v as i64 as u64));
        }
        for &d in &p.down {
            h = mix(h.rotate_left(13) ^ u64::from(d));
        }
        for &a in &p.acc {
            h = mix(h.rotate_left(13) ^ u64::from(a));
        }
        h
    }

    #[test]
    fn isqrt_is_the_floor_root() {
        assert_eq!(isqrt(-5), 0);
        for n in 0..5000i64 {
            let r = isqrt(n);
            assert!(r * r <= n && (r + 1) * (r + 1) > n, "isqrt({n}) = {r}");
        }
        let big = 4_194_304i64 * 4_194_304;
        assert_eq!(isqrt(big), 4_194_304);
        assert_eq!(isqrt(big - 1), 4_194_303);
    }

    #[test]
    fn water_runs_downhill_to_the_sea() {
        let p = Planet::new(7, [64, 32], Params::default()).unwrap();
        let [gx, gy] = p.grid;
        let mut land = 0;
        for cy in 0..gy {
            for cx in 0..gx {
                if p.height_at_cell(cx, cy) <= SEA {
                    continue;
                }
                land += 1;
                let (mut x, mut y) = (cx, cy);
                let mut steps = 0;
                while let Some((nx, ny)) = p.downstream(x, y) {
                    assert!(
                        p.height_at_cell(nx, ny) < p.height_at_cell(x, y),
                        "({x},{y}) -> ({nx},{ny}) does not fall"
                    );
                    (x, y) = (nx, ny);
                    steps += 1;
                    assert!(steps <= gx * gy, "no end from ({cx},{cy})");
                }
                // the walk ends at a drain: a sea cell or an edge row
                assert!(
                    p.height_at_cell(x, y) <= SEA || y == 0 || y + 1 == gy,
                    "({cx},{cy}) ends at ({x},{y})"
                );
            }
        }
        assert!(land > 0);
    }

    #[test]
    fn only_edge_rows_lack_a_downstream() {
        let p = Planet::new(7, [64, 32], Params::default()).unwrap();
        let gy = p.grid[1];
        for cy in 0..gy {
            for cx in 0..p.grid[0] {
                if p.height_at_cell(cx, cy) > SEA && p.downstream(cx, cy).is_none() {
                    assert!(cy == 0 || cy + 1 == gy, "land ({cx},{cy}) has no way down");
                }
            }
        }
    }

    #[test]
    fn mountains_rise_on_the_plate_borders() {
        let started = std::time::Instant::now();
        let p = Planet::new(7, [200, 200], Params::default()).unwrap();
        println!("Planet::new(7, [200, 200]) took {:?}", started.elapsed());
        let top = p.height.iter().copied().max().unwrap();
        // half of the mountain height, in blocks
        assert!(
            top >= SEA + i32::from(p.params.mountain_m) * 2,
            "highest cell {top}"
        );
    }

    #[test]
    fn rivers_run_to_the_sea() {
        let p = Planet::new(7, [200, 200], Params::default()).unwrap();
        let [gx, gy] = p.grid;
        let mut rivers = 0;
        for cy in 0..gy {
            for cx in 0..gx {
                if !p.is_river(cx, cy) {
                    continue;
                }
                rivers += 1;
                match p.downstream(cx, cy) {
                    Some((nx, ny)) => assert!(
                        p.is_river(nx, ny) || p.height_at_cell(nx, ny) <= SEA,
                        "river ({cx},{cy}) runs into ({nx},{ny}), neither a river nor the sea"
                    ),
                    None => assert!(cy == 0 || cy + 1 == gy, "river ({cx},{cy}) ends inland"),
                }
            }
        }
        assert!(rivers > 0, "no rivers");
    }

    #[test]
    fn map_is_pinned() {
        let planet = Planet::new(7, [64, 32], Params::default()).unwrap();
        let got = fold(&planet);
        println!("golden map hash (seed 7, 64x32 tiles): {got:#x}");
        // Pins today's output. Changing the map's layers means raising VERSION and this value
        // together.
        const GOLDEN: u64 = 0x9914_af72_f74c_80db;
        assert_eq!(got, GOLDEN);
    }

    #[test]
    fn building_twice_gives_equal_planets() {
        let a = Planet::new(7, [64, 32], Params::default()).unwrap();
        let b = Planet::new(7, [64, 32], Params::default()).unwrap();
        assert_eq!(a, b);
    }

    /// The default parameters with every lake kept.
    fn with_lakes() -> Params {
        Params {
            lake_permille: 1000,
            ..Params::default()
        }
    }

    #[test]
    fn lakes_are_basins_with_one_level() {
        let p = Planet::new(7, [200, 200], with_lakes()).unwrap();
        let [gx, gy] = p.grid;
        let mut lakes: Vec<Vec<usize>> = vec![Vec::new(); p.lake_levels.len()];
        for c in 0..gx * gy {
            let (cx, cy) = (c % gx, c / gx);
            let Some(level) = p.lake_level(cx, cy) else {
                continue;
            };
            let id = p.lake_of[c] as usize;
            lakes[id].push(c);
            // a lake cell is land, filled by the flood, and its water is at or above its ground
            assert!(p.bed[c] > SEA && p.height[c] - p.bed[c] >= LAKE_DEPTH);
            assert!(
                p.height[c] >= level,
                "cell {c} filled under its lake's level"
            );
            // touching lake cells are one lake, so they share its level
            for_neighbours([gx, gy], c, |nb| {
                if p.lake_of[nb] != NONE {
                    assert_eq!(p.lake_of[nb], p.lake_of[c], "touching lake cells split");
                }
            });
        }
        assert!(!lakes.is_empty(), "no lakes");
        for (id, cells) in lakes.iter().enumerate() {
            // the level is the lowest filled cell's, and that cell's ground lies under it
            let lowest = cells.iter().map(|&c| p.height[c]).min().unwrap();
            assert_eq!(p.lake_levels[id], lowest, "lake {id} level");
            let floor = cells.iter().find(|&&c| p.height[c] == lowest).unwrap();
            assert!(
                p.bed[*floor] < lowest,
                "lake {id} floor is not under its level"
            );
        }
    }

    #[test]
    fn home_has_a_lake_and_few_lake_cells() {
        // home is seed 7 on 200 x 200 tiles with the default parameters (`data/worlds/home`)
        let p = Planet::new(7, [200, 200], with_lakes()).unwrap();
        let land = p.bed.iter().filter(|&&b| b > SEA).count();
        let lake_cells = p.lake_of.iter().filter(|&&id| id != NONE).count();
        println!(
            "home lakes: {} lakes, {lake_cells} lake cells of {land} land cells ({}.{} %)",
            p.lake_levels.len(),
            lake_cells * 100 / land,
            lake_cells * 1000 / land % 10,
        );
        assert!(!p.lake_levels.is_empty(), "home has no lake");
        assert!(
            lake_cells * 20 < land,
            "{lake_cells} lake cells of {land} land cells"
        );
    }

    #[test]
    fn no_lakes_with_the_switch_at_0() {
        let p = Planet::new(
            7,
            [200, 200],
            Params {
                lake_permille: 0,
                ..Params::default()
            },
        )
        .unwrap();
        assert!(p.lake_levels.is_empty());
        assert!(p.lake_of.iter().all(|&id| id == NONE));
    }

    #[test]
    fn rivers_still_run_to_the_sea() {
        // the lakes change no height, downstream or flow: only the lake arrays differ
        let dry = Planet::new(
            7,
            [200, 200],
            Params {
                lake_permille: 0,
                ..Params::default()
            },
        )
        .unwrap();
        let wet = Planet::new(7, [200, 200], with_lakes()).unwrap();
        assert!(dry.lake_levels.is_empty());
        assert!(!wet.lake_levels.is_empty());
        assert_eq!(wet.height, dry.height);
        assert_eq!(wet.down, dry.down);
        assert_eq!(wet.acc, dry.acc);
        let [gx, gy] = wet.grid;
        for cy in 0..gy {
            for cx in 0..gx {
                if !wet.is_river(cx, cy) {
                    continue;
                }
                match wet.downstream(cx, cy) {
                    Some((nx, ny)) => assert!(
                        wet.is_river(nx, ny)
                            || wet.height_at_cell(nx, ny) <= SEA
                            || wet.lake_level(nx, ny).is_some(),
                        "river ({cx},{cy}) runs into ({nx},{ny}), neither a river, a lake nor the sea"
                    ),
                    None => assert!(cy == 0 || cy + 1 == gy, "river ({cx},{cy}) ends inland"),
                }
            }
        }
    }

    #[test]
    fn map_build_stays_deterministic() {
        let a = Planet::new(7, [200, 200], with_lakes()).unwrap();
        let b = Planet::new(7, [200, 200], with_lakes()).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    #[ignore = "timing: cargo test --release -p vox-core map_build_time -- --ignored --nocapture"]
    fn map_build_time() {
        let started = std::time::Instant::now();
        let p = Planet::new(7, [200, 200], with_lakes()).unwrap();
        println!(
            "Planet::new(7, [200, 200]) with lakes took {:?}",
            started.elapsed()
        );
        assert!(!p.lake_levels.is_empty());
    }
}
