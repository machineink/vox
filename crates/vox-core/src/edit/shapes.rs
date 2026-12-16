//! Shapes for building with a gamepad (the gamepad build scheme, prototyped in HTML first): the
//! shoulder buttons held together pick a shape by chord, the shape is sized from an anchor, and
//! it is painted with a main and an accent block in a pattern (stone trim round brick, say).
//!
//! Everything here is pure: the cells a shape fills, the block each cell gets, and how those
//! cells split into boxes the hand rule accepts ([`super::hand_fill`]: one block thick and in
//! reach), so a shape is sent as a few ordinary `Fill`s and the server judges it as it judges a
//! drag. No I/O, no clocks: wasm-safe.

use crate::world::Cell;
use std::collections::HashMap;

use super::MAX_FILL_SIDE;

/// Shoulder bits in a chord: LB 1, RB 2, LT 4, RT 8.
pub const LB: u8 = 1;
/// See [`LB`].
pub const RB: u8 = 2;
/// See [`LB`].
pub const LT: u8 = 4;
/// See [`LB`].
pub const RT: u8 = 8;

/// Most cells one shape may hold: it is sent piece by piece, so this keeps one press from
/// queueing minutes of fills.
pub const MAX_SHAPE_CELLS: usize = 16_384;

/// What a chord builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shape {
    /// one block (no shoulder held)
    Block,
    Line,
    Wall,
    Floor,
    Box,
    Stairs,
    Room,
    Tower,
    Pyramid,
    Dome,
    Roof,
    /// clears the box to air
    Erase,
}

impl Shape {
    /// Every shape, in chord order (the HUD's list).
    pub const ALL: [Shape; 12] = [
        Shape::Block,
        Shape::Line,
        Shape::Wall,
        Shape::Floor,
        Shape::Box,
        Shape::Stairs,
        Shape::Room,
        Shape::Tower,
        Shape::Pyramid,
        Shape::Dome,
        Shape::Roof,
        Shape::Erase,
    ];

    /// The shoulders that pick it.
    pub fn chord(self) -> u8 {
        match self {
            Shape::Block => 0,
            Shape::Line => LB,
            Shape::Wall => RB,
            Shape::Floor => LT,
            Shape::Box => RT,
            Shape::Stairs => LB | RB,
            Shape::Room => LT | RT,
            Shape::Tower => LB | LT,
            Shape::Pyramid => RB | LT,
            Shape::Dome => LB | RT,
            Shape::Roof => RB | RT,
            Shape::Erase => LB | RB | LT | RT,
        }
    }

    /// The shape a chord picks; `None` for the three-button chords, which pick nothing (yet).
    pub fn from_chord(mask: u8) -> Option<Shape> {
        Shape::ALL.into_iter().find(|s| s.chord() == mask & 15)
    }

    pub fn label(self) -> &'static str {
        match self {
            Shape::Block => "Block",
            Shape::Line => "Line",
            Shape::Wall => "Wall",
            Shape::Floor => "Floor",
            Shape::Box => "Box",
            Shape::Stairs => "Stairs",
            Shape::Room => "Room",
            Shape::Tower => "Tower",
            Shape::Pyramid => "Pyramid",
            Shape::Dome => "Dome",
            Shape::Roof => "Roof",
            Shape::Erase => "Erase",
        }
    }

    /// The size a shape starts at when picked, from its anchor: across (x), up (y), deep (z).
    /// Signs are filled in from the way the player faces.
    pub fn start_size(self) -> [i32; 3] {
        match self {
            Shape::Block => [1, 1, 1],
            Shape::Line => [6, 1, 1],
            Shape::Wall => [6, 4, 1],
            Shape::Floor => [5, 1, 5],
            Shape::Box => [3, 3, 3],
            Shape::Stairs => [3, 4, 4],
            Shape::Room => [6, 4, 6],
            Shape::Tower => [4, 8, 4],
            Shape::Pyramid => [7, 4, 7],
            Shape::Dome => [7, 4, 7],
            Shape::Roof => [6, 3, 7],
            Shape::Erase => [3, 3, 3],
        }
    }
}

/// How the accent block is laid over the main one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pattern {
    /// the main block only
    Solid,
    /// the accent round the edges
    Trim,
    /// the accent along the bottom and the top
    BaseCap,
    /// every third course in the accent
    Bands,
    /// the accent up the corners, every other course
    Quoins,
    Checker,
    /// about one block in four in the accent, scattered
    Speckle,
}

impl Pattern {
    pub const ALL: [Pattern; 7] =
        [Pattern::Solid, Pattern::Trim, Pattern::BaseCap, Pattern::Bands, Pattern::Quoins, Pattern::Checker, Pattern::Speckle];

    pub fn label(self) -> &'static str {
        match self {
            Pattern::Solid => "Solid",
            Pattern::Trim => "Trim",
            Pattern::BaseCap => "Base and cap",
            Pattern::Bands => "Bands",
            Pattern::Quoins => "Quoins",
            Pattern::Checker => "Checker",
            Pattern::Speckle => "Speckle",
        }
    }

    /// The next (or, `back`, the previous) pattern, wrapping.
    pub fn step(self, back: bool) -> Pattern {
        let i = Pattern::ALL.iter().position(|p| *p == self).unwrap_or(0);
        let n = Pattern::ALL.len();
        Pattern::ALL[if back { (i + n - 1) % n } else { (i + 1) % n }]
    }

    /// Whether cell `c` of the shape whose bounding box is `min..=max` takes the accent.
    pub fn accent(self, c: Cell, min: Cell, max: Cell) -> bool {
        let at_end = |i: usize| c[i] == min[i] || c[i] == max[i];
        // the box's own edges: a cell on two of its faces at once (on a flat wall, its rim)
        let ends = (0..3).filter(|&i| at_end(i) && min[i] != max[i]).count();
        let flat = (0..3).filter(|&i| min[i] == max[i]).count();
        let y = i64::from(c[1]) - i64::from(min[1]);
        match self {
            Pattern::Solid => false,
            Pattern::Trim => ends + flat >= 2,
            Pattern::BaseCap => c[1] == min[1] || c[1] == max[1],
            Pattern::Bands => y % 3 == 0,
            Pattern::Quoins => {
                let corner = (c[0] == min[0] || c[0] == max[0]) && (c[2] == min[2] || c[2] == max[2] || min[2] == max[2] || min[0] == max[0]);
                corner && y % 2 == 0
            }
            Pattern::Checker => (i64::from(c[0]) + i64::from(c[1]) + i64::from(c[2])).rem_euclid(2) == 0,
            Pattern::Speckle => speckle(c) < 64,
        }
    }
}

/// A small fixed hash of a cell, 0 to 255: the speckle reads the same from every client.
fn speckle(c: Cell) -> u32 {
    let mut h = (c[0] as u32).wrapping_mul(0x9E37_79B1) ^ (c[1] as u32).wrapping_mul(0x85EB_CA77) ^ (c[2] as u32).wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h & 255
}

/// The box a shape covers: from `anchor` by `size` (signed: a negative side runs the other way;
/// zero counts as one), each side held to [`MAX_FILL_SIDE`]. Ordered corners.
pub fn shape_box(anchor: Cell, size: [i32; 3]) -> (Cell, Cell) {
    let far: Cell = std::array::from_fn(|i| {
        let s = size[i].clamp(-MAX_FILL_SIDE, MAX_FILL_SIDE);
        let d = if s > 0 { s - 1 } else if s < 0 { s + 1 } else { 0 };
        (i64::from(anchor[i]) + i64::from(d)).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
    });
    (std::array::from_fn(|i| anchor[i].min(far[i])), std::array::from_fn(|i| anchor[i].max(far[i])))
}

/// The cells of `shape` in the box `min..=max`. `run_x` says which way a stair or a roof runs:
/// true along x, false along z (the HUD's facing picks it). Empty past [`MAX_SHAPE_CELLS`].
pub fn shape_cells(shape: Shape, min: Cell, max: Cell, run_x: bool) -> Vec<Cell> {
    let side = |i: usize| (i64::from(max[i]) - i64::from(min[i]) + 1).max(1);
    if side(0) * side(1) * side(2) > (MAX_SHAPE_CELLS as i64) * 4 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let (w, h, d) = (side(0) as i32, side(1) as i32, side(2) as i32);
    // the longer of x and z, for shapes one block thick the other way
    let long_x = w >= d;
    for y in 0..h {
        for z in 0..d {
            for x in 0..w {
                let on_x = x == 0 || x == w - 1;
                let on_z = z == 0 || z == d - 1;
                let keep = match shape {
                    Shape::Block | Shape::Box | Shape::Erase => true,
                    Shape::Line => y == 0 && if long_x { z == 0 } else { x == 0 },
                    Shape::Wall => if long_x { z == 0 } else { x == 0 },
                    Shape::Floor => y == 0,
                    Shape::Room => y == 0 || on_x || on_z,
                    Shape::Tower => on_x || on_z,
                    Shape::Stairs => {
                        // a step per course: course y is the run's cells from y to y (one deep),
                        // and the run is filled below so it is a solid flight
                        let (run, len) = if run_x { (x, w) } else { (z, d) };
                        let step = (i64::from(run) * i64::from(h) / i64::from(len.max(1))) as i32;
                        y <= step
                    }
                    Shape::Pyramid => {
                        // each course steps in by one on every side; a hollow shell
                        let inset = y;
                        let inside = x >= inset && x < w - inset && z >= inset && z < d - inset;
                        let rim = x == inset || x == w - 1 - inset || z == inset || z == d - 1 - inset;
                        inside && (rim || y == h - 1)
                    }
                    Shape::Dome => {
                        // a half ellipsoid's shell, flat side down
                        let (rx, ry, rz) = (f64::from(w) / 2.0, f64::from(h), f64::from(d) / 2.0);
                        let e = |x: f64, y: f64, z: f64| ((x - rx) / rx).powi(2) + (y / ry).powi(2) + ((z - rz) / rz).powi(2);
                        let (cx, cy, cz) = (f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5);
                        let inside = e(cx, cy, cz) <= 1.0;
                        // a cell on the shell has a neighbour outside
                        let outer = [(1.0, 0.0, 0.0), (-1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0), (0.0, 0.0, -1.0)]
                            .iter()
                            .any(|(a, b, c)| e(cx + a, cy + b, cz + c) > 1.0);
                        inside && outer
                    }
                    Shape::Roof => {
                        // a gable: the two slopes meet over the middle of the span across the run
                        let (across, span) = if run_x { (z, d) } else { (x, w) };
                        let from_edge = across.min(span - 1 - across);
                        y == from_edge.min(h - 1) || (y == h - 1 && from_edge >= h - 1)
                    }
                };
                if keep {
                    out.push([min[0] + x, min[1] + y, min[2] + z]);
                }
            }
        }
    }
    if out.len() > MAX_SHAPE_CELLS {
        out.clear();
    }
    out
}

/// Each cell with its block: `main`, or `accent` where `pattern` says. Erasing is all air.
pub fn paint(shape: Shape, cells: &[Cell], pattern: Pattern, main: u16, accent: u16) -> Vec<(Cell, u16)> {
    if shape == Shape::Erase {
        return cells.iter().map(|c| (*c, 0)).collect();
    }
    let Some((min, max)) = bounds(cells) else { return Vec::new() };
    cells.iter().map(|c| (*c, if pattern.accent(*c, min, max) { accent } else { main })).collect()
}

/// The smallest box holding every cell; `None` for none.
pub fn bounds(cells: &[Cell]) -> Option<(Cell, Cell)> {
    let first = *cells.first()?;
    Some(cells.iter().fold((first, first), |(lo, hi), c| (std::array::from_fn(|i| lo[i].min(c[i])), std::array::from_fn(|i| hi[i].max(c[i])))))
}

/// One piece of a shape as sent: a box one block thick, all one block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    pub min: Cell,
    pub max: Cell,
    pub block: u16,
}

/// Splits painted cells into as few one-thick boxes as a greedy pass finds: from each cell not
/// yet covered, the biggest flat rectangle of cells with its block through it, on any of the
/// three planes. Boxes may overlap where they agree, never where they don't, and cover no cell
/// that is not in the shape. Sides are held to [`MAX_FILL_SIDE`].
pub fn pieces(cells: &[(Cell, u16)]) -> Vec<Piece> {
    let want: HashMap<Cell, u16> = cells.iter().copied().collect();
    let mut order: Vec<Cell> = want.keys().copied().collect();
    // bottom up, so floors and lower courses are sent first and the build rises
    order.sort_by_key(|c| (c[1], c[2], c[0]));
    let mut covered: std::collections::HashSet<Cell> = std::collections::HashSet::new();
    let mut out = Vec::new();
    for seed in order {
        if covered.contains(&seed) {
            continue;
        }
        let block = want[&seed];
        let has = |c: Cell| want.get(&c) == Some(&block);
        let mut best: Option<(Cell, Cell, i64)> = None;
        for normal in [1usize, 0, 2] {
            let plane: Vec<usize> = (0..3).filter(|&i| i != normal).collect();
            for (u, v) in [(plane[0], plane[1]), (plane[1], plane[0])] {
                let (lo, hi) = grow(seed, u, v, &has);
                let area = (i64::from(hi[u]) - i64::from(lo[u]) + 1) * (i64::from(hi[v]) - i64::from(lo[v]) + 1);
                if best.is_none_or(|b| area > b.2) {
                    best = Some((lo, hi, area));
                }
            }
        }
        let (lo, hi, _) = best.unwrap_or((seed, seed, 1));
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    covered.insert([x, y, z]);
                }
            }
        }
        out.push(Piece { min: lo, max: hi, block });
    }
    out
}

/// The rectangle grown from `seed` along `u` both ways, then along `v` while each whole row is
/// there, sides held to [`MAX_FILL_SIDE`].
fn grow(seed: Cell, u: usize, v: usize, has: &impl Fn(Cell) -> bool) -> (Cell, Cell) {
    let at = |c: Cell, i: usize, val: i32| {
        let mut c = c;
        c[i] = val;
        c
    };
    let (mut lo, mut hi) = (seed, seed);
    let span = |lo: Cell, hi: Cell, i: usize| i64::from(hi[i]) - i64::from(lo[i]) + 1;
    while span(lo, hi, u) < i64::from(MAX_FILL_SIDE) && lo[u] > i32::MIN && has(at(seed, u, lo[u] - 1)) {
        lo[u] -= 1;
    }
    while span(lo, hi, u) < i64::from(MAX_FILL_SIDE) && hi[u] < i32::MAX && has(at(seed, u, hi[u] + 1)) {
        hi[u] += 1;
    }
    let (ulo, uhi) = (lo[u], hi[u]);
    let row = |val: i32| (ulo..=uhi).all(|k| has(at(at(seed, u, k), v, val)));
    while span(lo, hi, v) < i64::from(MAX_FILL_SIDE) && lo[v] > i32::MIN && row(lo[v] - 1) {
        lo[v] -= 1;
    }
    while span(lo, hi, v) < i64::from(MAX_FILL_SIDE) && hi[v] < i32::MAX && row(hi[v] + 1) {
        hi[v] += 1;
    }
    (lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn covers_exactly(cells: &[(Cell, u16)], ps: &[Piece]) {
        let want: HashMap<Cell, u16> = cells.iter().copied().collect();
        let mut got = HashSet::new();
        for p in ps {
            let flat = (0..3).any(|i| p.min[i] == p.max[i]);
            assert!(flat, "{p:?} is not one block thick");
            for x in p.min[0]..=p.max[0] {
                for y in p.min[1]..=p.max[1] {
                    for z in p.min[2]..=p.max[2] {
                        assert_eq!(want.get(&[x, y, z]), Some(&p.block), "{p:?} covers {:?} wrongly", [x, y, z]);
                        got.insert([x, y, z]);
                    }
                }
            }
        }
        assert_eq!(got.len(), want.len(), "every cell is covered");
    }

    #[test]
    fn every_two_shoulder_chord_picks_a_shape_and_each_shape_its_own() {
        let mut seen = HashSet::new();
        for s in Shape::ALL {
            assert_eq!(Shape::from_chord(s.chord()), Some(s));
            assert!(seen.insert(s.chord()), "{s:?} shares a chord");
        }
        assert_eq!(Shape::from_chord(LB | RB | LT), None);
        assert_eq!(Shape::from_chord(LT | RT), Some(Shape::Room));
    }

    #[test]
    fn a_box_runs_either_way_from_its_anchor() {
        assert_eq!(shape_box([0, 0, 0], [3, 2, -4]), ([0, 0, -3], [2, 1, 0]));
        assert_eq!(shape_box([5, 5, 5], [0, 1, 1]), ([5, 5, 5], [5, 5, 5]));
        assert_eq!(shape_box([0, 0, 0], [500, 1, 1]).1[0], MAX_FILL_SIDE - 1);
        let (lo, hi) = shape_box([i32::MAX, 0, 0], [10, 1, 1]);
        assert_eq!((lo[0], hi[0]), (i32::MAX, i32::MAX));
    }

    #[test]
    fn a_room_is_five_pieces_and_a_wall_one() {
        let (min, max) = shape_box([0, 0, 0], [6, 4, 6]);
        let cells = paint(Shape::Room, &shape_cells(Shape::Room, min, max, true), Pattern::Solid, 3, 4);
        let ps = pieces(&cells);
        covers_exactly(&cells, &ps);
        assert!(ps.len() <= 5, "{} pieces", ps.len());
        let (min, max) = shape_box([0, 0, 0], [6, 4, 1]);
        let cells = paint(Shape::Wall, &shape_cells(Shape::Wall, min, max, true), Pattern::Solid, 3, 4);
        assert_eq!(pieces(&cells).len(), 1);
    }

    #[test]
    fn every_shape_and_pattern_splits_into_exact_flat_pieces() {
        for s in Shape::ALL {
            for p in Pattern::ALL {
                let (min, max) = shape_box([10, 2, -7], s.start_size());
                let cells = shape_cells(s, min, max, s == Shape::Roof);
                assert!(!cells.is_empty(), "{s:?} has cells");
                let painted = paint(s, &cells, p, 3, 4);
                covers_exactly(&painted, &pieces(&painted));
            }
        }
    }

    #[test]
    fn a_trimmed_wall_has_its_rim_in_the_accent() {
        let (min, max) = shape_box([0, 0, 0], [5, 4, 1]);
        let cells = paint(Shape::Wall, &shape_cells(Shape::Wall, min, max, true), Pattern::Trim, 1, 2);
        let accent: HashSet<Cell> = cells.iter().filter(|(_, b)| *b == 2).map(|(c, _)| *c).collect();
        assert!(accent.contains(&[0, 0, 0]) && accent.contains(&[4, 3, 0]) && accent.contains(&[2, 0, 0]) && accent.contains(&[0, 2, 0]));
        assert!(!accent.contains(&[2, 2, 0]));
        // a rim of 14 and a middle of 6 make a frame: a few pieces, not one per cell
        assert!(pieces(&cells).len() <= 6);
    }

    #[test]
    fn erase_clears_and_stairs_climb_along_the_run() {
        let (min, max) = shape_box([0, 0, 0], [2, 2, 2]);
        assert!(paint(Shape::Erase, &shape_cells(Shape::Erase, min, max, true), Pattern::Checker, 3, 4).iter().all(|(_, b)| *b == 0));
        let (min, max) = shape_box([0, 0, 0], [4, 4, 1]);
        let cells: HashSet<Cell> = shape_cells(Shape::Stairs, min, max, true).into_iter().collect();
        assert!(cells.contains(&[0, 0, 0]) && !cells.contains(&[0, 1, 0]));
        assert!(cells.contains(&[3, 3, 0]) && cells.contains(&[3, 0, 0]));
    }

    #[test]
    fn a_huge_shape_is_refused_as_empty() {
        assert!(shape_cells(Shape::Box, [0, 0, 0], [63, 63, 63], true).is_empty());
    }
}
