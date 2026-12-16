//! The city's plan: a road network, the blocks between the roads, the lots in the blocks, and a
//! building on each lot, from a seed and numbers, with no blocks yet (`docs/design/world-generators.md`,
//! step 4). Planned once, whole, in the city's own frame (`[0, size)`), then every chunk reads it.
//!
//! The roads are a bitmap, one cell a block, from one of three patterns (a grid, rings and spokes,
//! a grid warped by noise). A plaza is paved where the plan's middle road meets. The blocks are the
//! road-free regions (flood fill); each is cut into lots by repeated halving; a lot that is not
//! wholly road-free is dropped, and so is one that has no road beside it. A lot's street is the side
//! with the most road along it; its building's door faces that street. Buildings are templates
//! from the pool for the lot's role (`<pool>_house`, `_shop`, `_hall`) whose door can be turned to
//! the street and which fit; otherwise a procedural building is made to fit. All integer
//! arithmetic, so every machine plans the same city.

use super::house;
use super::{CityLayout, CityParams, Role};
use crate::generator::TemplatePools;
use crate::generator::marker::{Marker, MarkerKind};
use crate::generator::rng::Rng;
use crate::generator::template::{AnchorKind, Facing, Placement, Template, Transform};
use crate::terrain::mix;
use std::collections::VecDeque;
use std::sync::Arc;

/// Rock-free ring kept at the plan's edge: no lot or road is made nearer.
const EDGE: i32 = 2;
/// Smallest side of a lot, in blocks.
pub const LOT_MIN: i32 = 11;
/// Plans tried before the plain grid.
const ATTEMPTS: u32 = 8;

/// A building's place: its lot and its footprint in the plan's frame.
#[derive(Clone, Debug)]
pub struct Building {
    pub lot: usize,
    pub role: Role,
    pub template: Arc<Template>,
    pub transform: Transform,
    /// Low corner x and z of the turned footprint.
    pub at: [i32; 2],
    /// The cell in front of the door, outside the building and beside the road.
    pub front: [i32; 2],
    pub facing: Facing,
    /// Whether the template was made for this lot (not drawn from a pool).
    pub procedural: bool,
}

#[derive(Clone, Debug)]
pub struct Lot {
    /// `[x0, z0, x1, z1)`.
    pub rect: [i32; 4],
    pub facing: Facing,
    pub role: Role,
}

#[derive(Clone, Debug)]
pub struct CityPlan {
    pub size: [i32; 2],
    /// Road cells, `z * size[0] + x`.
    pub road: Vec<bool>,
    /// The paved plaza `[x0, z0, x1, z1)`.
    pub plaza: [i32; 4],
    /// River cells, `z * size[0] + x`; empty when the city has no river (`CityParams::river`).
    pub river: Vec<bool>,
    pub lots: Vec<Lot>,
    pub buildings: Vec<Building>,
    pub markers: Vec<Marker>,
    pub attempt: u32,
    pub layout: CityLayout,
}

impl CityPlan {
    pub fn is_road(&self, x: i32, z: i32) -> bool {
        x >= 0
            && z >= 0
            && x < self.size[0]
            && z < self.size[1]
            && self.road[(z * self.size[0] + x) as usize]
    }

    /// Whether `(x, z)` is in the river. A road cell in it is a bridge.
    pub fn is_river(&self, x: i32, z: i32) -> bool {
        !self.river.is_empty()
            && x >= 0
            && z >= 0
            && x < self.size[0]
            && z < self.size[1]
            && self.river[(z * self.size[0] + x) as usize]
    }

    pub fn in_plaza(&self, x: i32, z: i32) -> bool {
        x >= self.plaza[0] && x < self.plaza[2] && z >= self.plaza[1] && z < self.plaza[3]
    }

    /// Whether all road cells are one region (4-connected).
    pub fn roads_connected(&self) -> bool {
        let [w, d] = self.size;
        let Some(start) = self.road.iter().position(|&r| r) else {
            return false;
        };
        let mut seen = vec![false; self.road.len()];
        let mut q = VecDeque::from([start]);
        seen[start] = true;
        let mut count = 1;
        while let Some(i) = q.pop_front() {
            let (x, z) = (i as i32 % w, i as i32 / w);
            for [dx, dz] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
                let (nx, nz) = (x + dx, z + dz);
                if nx >= 0 && nz >= 0 && nx < w && nz < d {
                    let j = (nz * w + nx) as usize;
                    if self.road[j] && !seen[j] {
                        seen[j] = true;
                        count += 1;
                        q.push_back(j);
                    }
                }
            }
        }
        count == self.road.iter().filter(|&&r| r).count()
    }

    /// The buildings as placements in the city's frame, their floors one above ground `level`, the
    /// city's low corner at `origin` (x, z).
    pub fn placements(&self, origin: [i64; 2], level: i64) -> Vec<Placement> {
        self.buildings
            .iter()
            .map(|b| Placement {
                template: b.template.clone(),
                at: [
                    origin[0] + i64::from(b.at[0]),
                    level + 1,
                    origin[1] + i64::from(b.at[1]),
                ],
                transform: b.transform,
                swaps: Vec::new(),
            })
            .collect()
    }
}

/// The plan for `params` with the templates in `pools`. Re-rolls a pattern whose roads do not join
/// from the seed and an attempt number, and uses the plain grid, which does, after the last.
pub fn plan(params: &CityParams, pools: &TemplatePools) -> CityPlan {
    for attempt in 0..ATTEMPTS {
        let p = attempt_plan(params, pools, params.layout, attempt);
        if p.roads_connected() && !p.lots.is_empty() {
            return CityPlan { attempt, ..p };
        }
    }
    CityPlan {
        attempt: ATTEMPTS,
        ..attempt_plan(params, pools, CityLayout::Grid, ATTEMPTS)
    }
}

fn attempt_plan(
    params: &CityParams,
    pools: &TemplatePools,
    layout: CityLayout,
    attempt: u32,
) -> CityPlan {
    let mut rng = Rng::new(params.seed, attempt);
    let [w, d] = params.size;
    let (road, centre) = roads(params, layout, &mut rng);
    let mut plan = CityPlan {
        size: params.size,
        road,
        plaza: [0; 4],
        river: Vec::new(),
        lots: Vec::new(),
        buildings: Vec::new(),
        markers: Vec::new(),
        attempt,
        layout,
    };
    // the plaza: a square paved over the pattern's hub
    let r = params.plaza / 2;
    let c = [
        centre[0].clamp(r + EDGE, w - r - EDGE),
        centre[1].clamp(r + EDGE, d - r - EDGE),
    ];
    plan.plaza = [c[0] - r, c[1] - r, c[0] + r + 1, c[1] + r + 1];
    for z in plan.plaza[1]..plan.plaza[3] {
        for x in plan.plaza[0]..plan.plaza[2] {
            plan.road[(z * w + x) as usize] = true;
        }
    }
    lots(&mut plan, params, c, &mut rng);
    // a river runs north to south across the city, and no lot stands in it (roads cross it as bridges)
    plan.river = river(params, plan.plaza);
    if !plan.river.is_empty() {
        let wet = |l: &Lot| {
            (l.rect[1] - 1..l.rect[3] + 1)
                .any(|z| (l.rect[0] - 1..l.rect[2] + 1).any(|x| plan.is_river(x, z)))
        };
        let keep: Vec<bool> = plan.lots.iter().map(|l| !wet(l)).collect();
        let mut it = keep.iter();
        plan.lots.retain(|_| *it.next().unwrap_or(&true));
    }
    buildings(&mut plan, params, pools, c);
    markers(&mut plan, c);
    plan
}

/// The river: a band `params.river` wide, running along z at a fifth of the city's width (or four
/// fifths, by the seed), swaying with a smooth noise. Empty when `river` is 0, or when it would
/// touch the plaza (the city's hub is never wet).
fn river(params: &CityParams, plaza: [i32; 4]) -> Vec<bool> {
    let [w, d] = params.size;
    if params.river == 0 {
        return Vec::new();
    }
    let base = if params.seed & 1 == 0 {
        w / 5
    } else {
        w - w / 5 - params.river
    };
    let mut out = vec![false; (w * d) as usize];
    for z in 0..d {
        let sway = noise(params.seed ^ 0x51_7e_a4, z, 24) * 5 / 1024;
        let x0 = (base + sway).clamp(EDGE + 1, w - params.river - EDGE - 1);
        for x in x0..x0 + params.river {
            out[(z * w + x) as usize] = true;
            if x >= plaza[0] - 3 && x < plaza[2] + 3 && z >= plaza[1] - 3 && z < plaza[3] + 3 {
                return Vec::new();
            }
        }
    }
    out
}

// ---- the road patterns ----

/// A smooth integer noise in `-1024..=1024` along one axis: hashed values at every `scale`, eased
/// between.
fn noise(seed: u64, x: i32, scale: i32) -> i32 {
    let (i, f) = (x.div_euclid(scale), x.rem_euclid(scale));
    let at =
        |k: i32| (mix(seed ^ (k as i64 as u64).wrapping_mul(0x9e37_79b9)) % 2049) as i32 - 1024;
    let t = f * 1024 / scale;
    let s = t * t / 1024 * (3 * 1024 - 2 * t) / 1024;
    at(i) + (at(i + 1) - at(i)) * s / 1024
}

fn isqrt(n: i64) -> i64 {
    let mut r = (n as f64).sqrt() as i64;
    while r * r > n {
        r -= 1;
    }
    while (r + 1) * (r + 1) <= n {
        r += 1;
    }
    r
}

/// Spoke lines through the hub, sixty degrees apart (six spokes), scaled by 1024.
const SPOKES: [[i64; 2]; 3] = [[1024, 0], [512, 887], [-512, 887]];

/// The road bitmap and the hub (where the plaza goes).
fn roads(params: &CityParams, layout: CityLayout, rng: &mut Rng) -> (Vec<bool>, [i32; 2]) {
    let [w, d] = params.size;
    let (s, half) = (params.spacing, params.road);
    let mut road = vec![false; (w * d) as usize];
    let seed = params.seed ^ 0xc17a_0000;
    let line_jit: Vec<i32> = (0..64).map(|_| rng.range(0, 3)).collect();
    let width_of = |k: i32| half + if k.rem_euclid(3) == 0 { 2 } else { 0 };
    // a grid line: the period `s`, one line in three an avenue two wider; `u` is the cell's
    // coordinate across the line
    let on_line = |u: i32| -> bool {
        let shifted = u - s / 2;
        let k = shifted.div_euclid(s);
        let r = shifted.rem_euclid(s);
        let pos = r - line_jit[k.rem_euclid(64) as usize];
        pos >= 0 && pos < width_of(k)
    };
    let centre = |k: i32| k * s + s / 2 + line_jit[k.rem_euclid(64) as usize] + width_of(k) / 2;
    let mut hub = [w / 2, d / 2];
    match layout {
        CityLayout::Grid | CityLayout::Organic => {
            let warp = layout == CityLayout::Organic;
            let amp = s / 5;
            let lam = s * 3;
            for z in 0..d {
                for x in 0..w {
                    let (u, v) = if warp {
                        (
                            x + amp * noise(seed, z, lam) / 1024,
                            z + amp * noise(seed ^ 0x55, x, lam) / 1024,
                        )
                    } else {
                        (x, z)
                    };
                    if on_line(u) || on_line(v) {
                        road[(z * w + x) as usize] = true;
                    }
                }
            }
            // the hub: the avenue crossing nearest the middle (the grid's lines are a known place)
            let near = |mid: i32| {
                let k = (mid - s / 2).div_euclid(s);
                let (a, b) = (centre(k), centre(k + 1));
                if (mid - a).abs() <= (b - mid).abs() {
                    a
                } else {
                    b
                }
            };
            hub = [near(w / 2), near(d / 2)];
        }
        CityLayout::Radial => {
            let (cx, cz) = (i64::from(w / 2), i64::from(d / 2));
            let rmax = i64::from(w.min(d) / 2 - EDGE - 1);
            for z in 0..d {
                for x in 0..w {
                    let (dx, dz) = (i64::from(x) - cx, i64::from(z) - cz);
                    let dist = isqrt(dx * dx + dz * dz);
                    if dist > rmax {
                        continue;
                    }
                    let off = dist % i64::from(s);
                    let ring = off.min(i64::from(s) - off) < i64::from(half) / 2 + 1
                        && dist >= i64::from(s) / 2;
                    let spoke = SPOKES
                        .iter()
                        .any(|[sx, sz]| (dx * sz - dz * sx).abs() / 1024 < i64::from(half) / 2 + 1);
                    if ring || spoke {
                        road[(z * w + x) as usize] = true;
                    }
                }
            }
        }
    }
    (road, hub)
}

// ---- blocks and lots ----

/// The count of free (road-free) cells in `[x0, x1) × [z0, z1)`, from prefix sums.
struct Free {
    w: i32,
    sums: Vec<i32>,
}

impl Free {
    fn new(plan: &CityPlan) -> Free {
        let [w, d] = plan.size;
        let mut sums = vec![0; ((w + 1) * (d + 1)) as usize];
        for z in 0..d {
            for x in 0..w {
                let free = i32::from(
                    !plan.road[(z * w + x) as usize]
                        && x >= EDGE
                        && z >= EDGE
                        && x < w - EDGE
                        && z < d - EDGE,
                );
                sums[((z + 1) * (w + 1) + x + 1) as usize] = free
                    + sums[(z * (w + 1) + x + 1) as usize]
                    + sums[((z + 1) * (w + 1) + x) as usize]
                    - sums[(z * (w + 1) + x) as usize];
            }
        }
        Free { w: w + 1, sums }
    }

    fn count(&self, r: [i32; 4]) -> i32 {
        let s = |x: i32, z: i32| self.sums[(z * self.w + x) as usize];
        s(r[2], r[3]) - s(r[0], r[3]) - s(r[2], r[1]) + s(r[0], r[1])
    }

    fn whole(&self, r: [i32; 4]) -> bool {
        self.count(r) == (r[2] - r[0]) * (r[3] - r[1])
    }
}

/// The lots: every road-free region halved until its sides are in range, the fully free pieces kept.
fn lots(plan: &mut CityPlan, params: &CityParams, hub: [i32; 2], rng: &mut Rng) {
    let [w, d] = plan.size;
    // regions: 4-connected road-free cells
    let mut label = vec![u32::MAX; (w * d) as usize];
    let mut boxes: Vec<[i32; 4]> = Vec::new();
    for start in 0..(w * d) as usize {
        if plan.road[start] || label[start] != u32::MAX {
            continue;
        }
        let id = boxes.len() as u32;
        let mut bb = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
        let mut q = VecDeque::from([start]);
        label[start] = id;
        while let Some(i) = q.pop_front() {
            let (x, z) = (i as i32 % w, i as i32 / w);
            bb = [
                bb[0].min(x),
                bb[1].min(z),
                bb[2].max(x + 1),
                bb[3].max(z + 1),
            ];
            for [dx, dz] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
                let (nx, nz) = (x + dx, z + dz);
                if nx >= 0 && nz >= 0 && nx < w && nz < d {
                    let j = (nz * w + nx) as usize;
                    if !plan.road[j] && label[j] == u32::MAX {
                        label[j] = id;
                        q.push_back(j);
                    }
                }
            }
        }
        boxes.push(bb);
    }
    let free = Free::new(plan);
    let (lo, hi) = (
        params.lot[0].max(LOT_MIN),
        params.lot[1].max(LOT_MIN * 3 / 2),
    );
    let mut leaves: Vec<[i32; 4]> = Vec::new();
    let mut work: Vec<[i32; 4]> = boxes
        .into_iter()
        .filter(|b| b[2] - b[0] >= lo && b[3] - b[1] >= lo)
        .collect();
    while let Some(r) = work.pop() {
        let (rw, rd) = (r[2] - r[0], r[3] - r[1]);
        let whole = free.whole(r);
        if whole && rw <= hi && rd <= hi {
            leaves.push(r);
            continue;
        }
        // split the longer side; a piece must stay at least `lo` wide
        let along_x = rw >= rd;
        let len = if along_x { rw } else { rd };
        if len < 2 * lo {
            leaves.push(r);
            continue;
        }
        // the middle third, so pieces are not slivers
        let (a, b) = (lo.max(len / 2 - len / 6), (len - lo).min(len / 2 + len / 6));
        let mid = rng.range(a, b.max(a) + 1);
        let (a, b) = if along_x {
            (
                [r[0], r[1], r[0] + mid, r[3]],
                [r[0] + mid, r[1], r[2], r[3]],
            )
        } else {
            (
                [r[0], r[1], r[2], r[1] + mid],
                [r[0], r[1] + mid, r[2], r[3]],
            )
        };
        work.push(b);
        work.push(a);
    }
    leaves.sort();
    // a curved street leaves a piece not wholly free: take the free rectangle left by pulling in
    // each side that has a road or the edge in its outer row
    let shrink = |mut r: [i32; 4]| -> Option<[i32; 4]> {
        loop {
            let mut changed = false;
            for side in 0..4 {
                let line = match side {
                    0 => [r[0], r[1], r[0] + 1, r[3]],
                    1 => [r[2] - 1, r[1], r[2], r[3]],
                    2 => [r[0], r[1], r[2], r[1] + 1],
                    _ => [r[0], r[3] - 1, r[2], r[3]],
                };
                if !free.whole(line) {
                    match side {
                        0 => r[0] += 1,
                        1 => r[2] -= 1,
                        2 => r[1] += 1,
                        _ => r[3] -= 1,
                    }
                    changed = true;
                    if r[2] - r[0] < LOT_MIN || r[3] - r[1] < LOT_MIN {
                        return None;
                    }
                }
            }
            if !changed {
                return Some(r);
            }
        }
    };
    // a curved block's bounding box can hold another block's cells: a cell goes to the first lot
    let mut taken = vec![false; (w * d) as usize];
    let leaves: Vec<[i32; 4]> = leaves
        .into_iter()
        .filter_map(shrink)
        .filter(|&r| free.whole(r))
        .filter(|&r| {
            let cells =
                || (r[1]..r[3]).flat_map(move |z| (r[0]..r[2]).map(move |x| (z * w + x) as usize));
            if cells().any(|i| taken[i]) {
                return false;
            }
            cells().for_each(|i| taken[i] = true);
            true
        })
        .collect();
    // what the halving left: pack lots greedily, each at a corner that hugs a road, the largest
    // that is wholly free and untaken first (curved and wedge-shaped blocks end up here)
    let mut leaves = leaves;
    let mut sizes = vec![hi, (hi + lo) / 2, lo];
    sizes.dedup();
    for z in EDGE..d - EDGE {
        for x in EDGE..w - EDGE {
            let i = (z * w + x) as usize;
            if taken[i]
                || plan.road[i]
                || !((1..=3).any(|k| plan.is_road(x - k, z) || plan.is_road(x, z - k)))
            {
                continue;
            }
            'found: for &rw in &sizes {
                for &rd in &sizes {
                    let r = [x, z, x + rw, z + rd];
                    if r[2] > w - EDGE || r[3] > d - EDGE || !free.whole(r) {
                        continue;
                    }
                    let cells = || {
                        (r[1]..r[3])
                            .flat_map(move |z| (r[0]..r[2]).map(move |x| (z * w + x) as usize))
                    };
                    if cells().any(|i| taken[i]) {
                        continue;
                    }
                    cells().for_each(|i| taken[i] = true);
                    leaves.push(r);
                    break 'found;
                }
            }
        }
    }
    leaves.sort();
    for r in leaves {
        // the street: the side with the most road beside it
        // a road within three blocks of a cell counts as beside it (curved streets meet a square lot
        // at a slant)
        let near_road = |x: i32, z: i32, dx: i32, dz: i32| {
            (1..=3).any(|k| plan.is_road(x + dx * k, z + dz * k))
        };
        let strip = |f: Facing| -> i32 {
            let mut n = 0;
            match f {
                Facing::North => (r[0]..r[2]).for_each(|x| {
                    n += i32::from(near_road(x, r[1] - 1, 0, -1) || plan.is_road(x, r[1] - 1))
                }),
                Facing::South => (r[0]..r[2]).for_each(|x| {
                    n += i32::from(near_road(x, r[3], 0, 1) || plan.is_road(x, r[3]))
                }),
                Facing::West => (r[1]..r[3]).for_each(|z| {
                    n += i32::from(near_road(r[0] - 1, z, -1, 0) || plan.is_road(r[0] - 1, z))
                }),
                Facing::East => (r[1]..r[3]).for_each(|z| {
                    n += i32::from(near_road(r[2], z, 1, 0) || plan.is_road(r[2], z))
                }),
            }
            n
        };
        let best = [Facing::North, Facing::East, Facing::South, Facing::West]
            .into_iter()
            .map(|f| (strip(f), f))
            .fold((0, Facing::South), |a, b| if b.0 > a.0 { b } else { a });
        let side = if matches!(best.1, Facing::North | Facing::South) {
            r[2] - r[0]
        } else {
            r[3] - r[1]
        };
        if best.0 * 3 < side {
            continue; // a third of its side on a road at least: else no front door
        }
        plan.lots.push(Lot {
            rect: r,
            facing: best.1,
            role: Role::House,
        });
    }
    // roles by distance to the hub: the lots on the plaza are the hall and shops, the ring round
    // it shops, the rest houses with the odd shop
    let near_plaza = |l: &Lot| {
        let c = [(l.rect[0] + l.rect[2]) / 2, (l.rect[1] + l.rect[3]) / 2];
        (c[0] - hub[0]).abs().max((c[1] - hub[1]).abs())
    };
    let reach = params.plaza / 2 + hi;
    let mut on_plaza: Vec<usize> = Vec::new();
    let roles: Vec<(Role, bool)> = plan
        .lots
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let n = near_plaza(l);
            let role = if n <= reach || (mix(params.seed ^ i as u64) & 7) == 0 {
                Role::Shop
            } else {
                Role::House
            };
            (role, n <= reach)
        })
        .collect();
    for (i, (role, near)) in roles.into_iter().enumerate() {
        plan.lots[i].role = role;
        if near {
            on_plaza.push(i);
        }
    }
    // the biggest lot beside the plaza is the hall
    if let Some(&hall) = on_plaza.iter().max_by_key(|&&i| {
        let r = plan.lots[i].rect;
        ((r[2] - r[0]) * (r[3] - r[1]), std::cmp::Reverse(i))
    }) {
        plan.lots[hall].role = Role::Hall;
    }
}

// ---- buildings ----

fn turn_to(from: Facing, to: Facing) -> u8 {
    let mut f = from;
    for t in 0..4 {
        if f == to {
            return t;
        }
        f = f.turned();
    }
    0
}

fn buildings(plan: &mut CityPlan, params: &CityParams, pools: &TemplatePools, hub: [i32; 2]) {
    let _ = hub;
    for i in 0..plan.lots.len() {
        let lot = plan.lots[i].clone();
        let r = lot.rect;
        let (lw, ld) = (r[2] - r[0] - 2, r[3] - r[1] - 2);
        let mut rng = Rng::new(params.seed ^ 0xb111_d000, i as u32);
        // a template from the pool whose door can face the street and that fits
        let tag = format!("{}_{}", params.pool, lot.role.name());
        let mut fits: Vec<(Arc<Template>, Transform, [i32; 2])> = Vec::new();
        for t in pools.tagged(&tag) {
            let Some(door) = t
                .spec
                .anchors
                .iter()
                .find(|a| matches!(a.kind, AnchorKind::Door | AnchorKind::Road))
            else {
                continue;
            };
            for turns in 0..4u8 {
                for mirror in [false, true] {
                    let tf = Transform { turns, mirror };
                    if tf.facing(door.facing) != lot.facing {
                        continue;
                    }
                    let s = tf.size(t.spec.size);
                    if s[0] <= lw && s[2] <= ld {
                        fits.push((t.clone(), tf, [s[0], s[2]]));
                    }
                }
            }
        }
        let (template, transform, dims, procedural) = if fits.is_empty() {
            let Some((t, tf, dims)) = procedural(&lot, lw, ld, params, &mut rng) else {
                continue;
            };
            (t, tf, dims, true)
        } else {
            let (t, tf, dims) = fits[rng.next() as usize % fits.len()].clone();
            (t, tf, dims, false)
        };
        // flush toward the street with one block of margin, centred along it; slid along the street
        // until the door's front is within three blocks of a road (a curved street leaves a square lot
        // with its road at one end)
        let step = match lot.facing {
            Facing::North => [0, -1],
            Facing::East => [1, 0],
            Facing::South => [0, 1],
            Facing::West => [-1, 0],
        };
        let along_x = matches!(lot.facing, Facing::North | Facing::South);
        let span = if along_x {
            (r[2] - r[0]) - dims[0]
        } else {
            (r[3] - r[1]) - dims[1]
        };
        let mut found = None;
        for k in 0..=span {
            // 0, +1, -1, +2, ... around the middle
            let off = span / 2 + if k % 2 == 1 { (k + 1) / 2 } else { -(k / 2) };
            if !(0..=span).contains(&off) {
                continue;
            }
            let (bx, bz) = match lot.facing {
                Facing::South => (r[0] + off, r[3] - 1 - dims[1]),
                Facing::North => (r[0] + off, r[1] + 1),
                Facing::East => (r[2] - 1 - dims[0], r[1] + off),
                Facing::West => (r[0] + 1, r[1] + off),
            };
            let placement = Placement {
                template: template.clone(),
                at: [i64::from(bx), 0, i64::from(bz)],
                transform,
                swaps: Vec::new(),
            };
            let Some(door) = placement
                .anchors()
                .into_iter()
                .find(|a| matches!(a.kind, AnchorKind::Door | AnchorKind::Road))
            else {
                break;
            };
            let front = [door.at[0] as i32 + step[0], door.at[2] as i32 + step[1]];
            if (-3..=3).any(|dx| (-3..=3).any(|dz| plan.is_road(front[0] + dx, front[1] + dz))) {
                found = Some(([bx, bz], front));
                break;
            }
        }
        let Some(([bx, bz], front)) = found else {
            continue;
        };
        plan.buildings.push(Building {
            lot: i,
            role: lot.role,
            template,
            transform,
            at: [bx, bz],
            front,
            facing: lot.facing,
            procedural,
        });
    }
}

/// A building made to fit a lot, its door turned to the street.
fn procedural(
    lot: &Lot,
    lw: i32,
    ld: i32,
    params: &CityParams,
    rng: &mut Rng,
) -> Option<(Arc<Template>, Transform, [i32; 2])> {
    // the footprint after turning: what the lot's size allows, up to the role's size
    let (cap_w, cap_d) = lot.role.cap();
    let (fw, fd) = (
        (lw.min(cap_w) - rng.range(0, 2)).max(0),
        (ld.min(cap_d) - rng.range(0, 2)).max(0),
    );
    if fw < house::MIN_SIDE || fd < house::MIN_SIDE {
        return None;
    }
    let turns = turn_to(Facing::South, lot.facing);
    // the template is made with its door on the south; a quarter turn swaps its sides
    let (tw, td) = if turns % 2 == 1 { (fd, fw) } else { (fw, fd) };
    let name = format!("{}_{}_{}x{}", params.pool, lot.role.name(), tw, td);
    let t = house::building(&name, [tw, td], lot.role, params, rng.next());
    Some((
        Arc::new(t),
        Transform {
            turns,
            mirror: false,
        },
        [fw, fd],
    ))
}

// ---- markers ----

fn markers(plan: &mut CityPlan, hub: [i32; 2]) {
    let stand = |x: i32, z: i32| [i64::from(x), 0, i64::from(z)];
    plan.markers.push(Marker {
        kind: MarkerKind::Spawn,
        at: stand(hub[0], hub[1]),
        facing: None,
        room: 0,
        tag: "plaza".into(),
    });
    let [x0, z0, x1, z1] = plan.plaza;
    for (x, z) in [(x0, z0), (x1 - 1, z0), (x0, z1 - 1), (x1 - 1, z1 - 1)] {
        plan.markers.push(Marker {
            kind: MarkerKind::Light,
            at: stand(x, z),
            facing: None,
            room: 0,
            tag: "lamp".into(),
        });
    }
    for (x, z) in [
        (hub[0], z0),
        (hub[0], z1 - 1),
        (x0, hub[1]),
        (x1 - 1, hub[1]),
    ] {
        plan.markers.push(Marker {
            kind: MarkerKind::Mob,
            at: stand(x, z),
            facing: None,
            room: 0,
            tag: "guard".into(),
        });
    }
    for (i, b) in plan.buildings.iter().enumerate() {
        let tag = match b.role {
            Role::Shop => "shopkeeper",
            Role::Hall => "mayor",
            Role::House => continue,
        };
        plan.markers.push(Marker {
            kind: MarkerKind::Mob,
            at: stand(b.front[0], b.front[1]),
            facing: Some(b.facing),
            room: i as u32,
            tag: tag.into(),
        });
    }
}
