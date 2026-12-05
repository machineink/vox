//! The grid agents search: the standable cells (a body's box fits with its feet on something
//! solid), the moves between them, and a block-level A* over them with a node cap and partial
//! paths (`docs/design/ai-navigation.md` section 3). Profiles, costs per block state and the
//! two-level search come later. Engine-free and wasm-safe.

use crate::body::{PLAYER_HALF, PLAYER_HEIGHT, STEP_UP};
use crate::in_blocks;
use crate::world::Cell;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

/// What the grid asks about the blocks: is this cell solid? The caller combines blocks and props
/// first, as [`crate::body::with_props`] does for a body, so a prop's cells count here.
pub trait NavWorld {
    fn solid(&self, c: Cell) -> bool;
}

/// A body's box in blocks: `half_width` either side of the feet in x and z, `height` up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub half_width: f32,
    pub height: f32,
}

/// The largest box the grid tests, in blocks: bigger sizes (or ones that are not finite) are never
/// standable, so a size read from a pack cannot make one test walk millions of cells.
const MAX_HALF_WIDTH: f32 = 8.0;
const MAX_HEIGHT: f32 = 32.0;
/// The most cells a move may climb or drop, whatever [`Moves`] asks: each cell tried is a box
/// test, and a profile's limit (20 m, 80 cells) is well under it.
const MAX_STEP_CELLS: i32 = 128;

impl Size {
    /// A player's box: the same size as [`crate::body::Body`] uses for a player.
    pub const PLAYER: Size = Size { half_width: PLAYER_HALF, height: PLAYER_HEIGHT };

    fn sane(self) -> bool {
        self.half_width > 0.0 && self.half_width <= MAX_HALF_WIDTH && self.height > 0.0 && self.height <= MAX_HEIGHT
    }
}

/// How far a body can move from one standable cell to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moves {
    /// the most cells up a move may climb
    pub step: i32,
    /// the most cells down a move may drop
    pub drop: i32,
    /// how far, in blocks, the body rises to climb: `Body::travel` lifts the whole box by its
    /// `step_up` before moving across, so that much headroom is needed over both cells
    pub lift: f32,
}

impl Moves {
    /// A player walks up [`STEP_UP`] (2 cells, 0.525 m) and drops 3 m (12 cells).
    pub const PLAYER: Moves = Moves { step: STEP_UP as i32, drop: in_blocks(3.0) as i32, lift: STEP_UP };
}

/// The cost of a move along a row or a column.
pub const STRAIGHT: f32 = 1.0;
/// The cost of a diagonal move (about the square root of two).
pub const DIAGONAL: f32 = 1.41;
/// Added for each cell a move climbs.
pub const STEP_COST: f32 = 0.5;
/// Added for each cell a move drops.
pub const DROP_COST: f32 = 0.25;

/// The eight horizontal directions, in the order [`neighbours`] tries them and emits them, so
/// the same grid always gives the same list.
const DIRS: [(i32, i32); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];

/// Does the body box `lo..hi` overlap the whole solid cell `c`? The same rule as `Body::blocked`:
/// a top exactly on the cell's low face touches it, and a bottom exactly on its high face does not.
fn overlaps(lo: [f32; 3], hi: [f32; 3], c: Cell) -> bool {
    (0..3).all(|i| lo[i] < c[i] as f32 + 1.0 && hi[i] >= c[i] as f32)
}

/// `c` moved by `d`, or `None` if a coordinate would leave i32.
fn shift(c: Cell, d: [i32; 3]) -> Option<Cell> {
    Some([c[0].checked_add(d[0])?, c[1].checked_add(d[1])?, c[2].checked_add(d[2])?])
}

/// Is `feet` a cell where the body fits standing: its feet at the middle of the cell, its box
/// clear of solid cells, and a solid cell anywhere under the box's footprint.
///
/// Anywhere, not only under the middle: that is `Body::on_ground`'s rule, and it matters. A box
/// wider than a cell (a player's covers three) can never stand beside a step's ledge, so with
/// "under the middle" the cell from which a step is climbed would never be standable, and no
/// path would ever take a step. With this rule the cell above the floor next to the ledge is
/// standable on the ledge's top, as a body stepping up actually stands.
pub fn standable(w: &impl NavWorld, size: Size, feet: Cell) -> bool {
    let Some(below) = feet[1].checked_sub(1) else { return false };
    let y = feet[1] as f32;
    if !clear(w, size, feet, y, y + size.height) {
        return false;
    }
    let (lo, hi) = footprint(size, feet);
    // the footprint's cells one below the feet, tested in x and z only
    let under = |x: i32, z: i32| lo[0] < x as f32 + 1.0 && hi[0] >= x as f32 && lo[1] < z as f32 + 1.0 && hi[1] >= z as f32 && w.solid([x, below, z]);
    let (a, b) = (lo.map(|v| v.floor() as i32), hi.map(|v| v.floor() as i32));
    (a[0]..=b[0]).any(|x| (a[1]..=b[1]).any(|z| under(x, z)))
}

/// The box's low and high corners in x and z for a body whose feet are at the middle of `col`.
fn footprint(size: Size, col: Cell) -> ([f32; 2], [f32; 2]) {
    let mid = [col[0] as f32 + 0.5, col[2] as f32 + 0.5];
    ([mid[0] - size.half_width, mid[1] - size.half_width], [mid[0] + size.half_width, mid[1] + size.half_width])
}

/// Is the body's footprint over column `col` (its y is ignored) free of solid cells from height
/// `y_lo` up to `y_hi`, in blocks? The same overlap rule as `Body::blocked`. Standing, the climb
/// of a step and the fall of a drop are all this test with different heights.
fn clear(w: &impl NavWorld, size: Size, col: Cell, y_lo: f32, y_hi: f32) -> bool {
    if !size.sane() || !(y_lo.is_finite() && y_hi.is_finite()) {
        return false;
    }
    let (f_lo, f_hi) = footprint(size, col);
    let lo = [f_lo[0], y_lo, f_lo[1]];
    let hi = [f_hi[0], y_hi, f_hi[1]];
    let a = lo.map(|v| v.floor() as i32);
    let b = hi.map(|v| v.floor() as i32);
    for x in a[0]..=b[0] {
        for y in a[1]..=b[1] {
            for z in a[2]..=b[2] {
                let c = [x, y, z];
                if overlaps(lo, hi, c) && w.solid(c) {
                    return false;
                }
            }
        }
    }
    true
}

/// The standable cells one move from `at`, with their costs, into `out` (cleared first). For each
/// horizontal direction the first standable cell wins: the same height, else up to `moves.step`
/// higher (lowest first), else up to `moves.drop` lower (nearest first). Each move must also be
/// one `Body::travel` can make: a climb needs the box lifted by `moves.lift` to be clear over both
/// cells (the body rises before it moves across), and a drop needs the box clear over the target
/// column from the landing up to `at`'s height (the body walks off at its own height, then falls).
/// A diagonal is only tried when both orthogonal cells beside it are standable at `at`'s height,
/// so a body does not squeeze past a corner; on a stair that refuses the diagonal, and the path
/// takes two straight moves instead. `at` itself is not checked here; the caller starts from a
/// standable cell.
pub fn neighbours(w: &impl NavWorld, size: Size, moves: Moves, at: Cell, out: &mut Vec<(Cell, f32)>) {
    out.clear();
    let open = |c: Option<Cell>| c.is_some_and(|c| standable(w, size, c));
    let y = at[1] as f32;
    let lifted = |col: Cell| clear(w, size, col, y + moves.lift, y + moves.lift + size.height);
    for (dx, dz) in DIRS {
        let diagonal = dx != 0 && dz != 0;
        if diagonal && !(open(shift(at, [dx, 0, 0])) && open(shift(at, [0, 0, dz]))) {
            continue;
        }
        let target = |dy: i32| shift(at, [dx, dy, dz]).filter(|&c| standable(w, size, c));
        // a diagonal climb slides x then z at the lifted height, so the box also passes over
        // the two orthogonal columns; a straight one is covered by its two ends
        let beside = |d: [i32; 3]| shift(at, d).is_some_and(lifted);
        let climbs = |c: &Cell| lifted(at) && lifted(*c) && (!diagonal || (beside([dx, 0, 0]) && beside([0, 0, dz])));
        let falls = |c: &Cell| clear(w, size, *c, c[1] as f32, y + size.height);
        let found = target(0)
            .map(|c| (c, 0))
            .or_else(|| (1..=moves.step.min(MAX_STEP_CELLS)).find_map(|up| target(up).filter(|c| climbs(c)).map(|c| (c, up))))
            .or_else(|| (1..=moves.drop.min(MAX_STEP_CELLS)).find_map(|down| target(-down).filter(|c| falls(c)).map(|c| (c, -down))));
        let Some((cell, dy)) = found else { continue };
        let base = if diagonal { DIAGONAL } else { STRAIGHT };
        let cost = if dy > 0 { base + dy as f32 * STEP_COST } else { base + (-dy) as f32 * DROP_COST };
        out.push((cell, cost));
    }
}

/// The most cells one search may expand, whatever a caller asks: a search is bounded work.
pub const MAX_SEARCH_NODES: u32 = 32_768;

/// How a search runs: its node cap and how hard it leans on the heuristic.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Search {
    /// the most cells the search may expand (capped at [`MAX_SEARCH_NODES`])
    pub max_nodes: u32,
    /// the heuristic's weight: 1 is plain A*, more is faster and less optimal; clamped to 1 to 4,
    /// and a value that is not finite counts as 1
    pub heuristic_weight: f32,
}

impl Search {
    fn weight(self) -> f32 {
        if self.heuristic_weight.is_finite() { self.heuristic_weight.clamp(1.0, 4.0) } else { 1.0 }
    }

    fn limit(self) -> u32 {
        self.max_nodes.min(MAX_SEARCH_NODES)
    }
}

/// A search's answer: the cells from `from` to the end, both included.
#[derive(Clone, Debug, PartialEq)]
pub struct PathResult {
    pub cells: Vec<Cell>,
    /// the search ran out before reaching the goal, so `cells` ends at the expanded cell nearest it
    pub partial: bool,
    /// the cells the search expanded
    pub expanded: u32,
}

/// A cell waiting in the search's heap. The heap pops its greatest entry, so `Ord` is reversed:
/// the smallest f comes first, then the smallest g, then the smallest coordinates.
#[derive(PartialEq, Eq)]
struct Open {
    f: u32,
    g: u32,
    cell: Cell,
}

impl Open {
    /// The costs are finite and not negative, so their bit patterns order like their values.
    fn new(f: f32, g: f32, cell: Cell) -> Open {
        Open { f: f.to_bits(), g: g.to_bits(), cell }
    }
}

impl Ord for Open {
    fn cmp(&self, other: &Self) -> Ordering {
        (other.f, other.g, other.cell).cmp(&(self.f, self.g, self.cell))
    }
}

impl PartialOrd for Open {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The octile distance from `a` to `b` in x and z (STRAIGHT for the longer axis' excess, DIAGONAL
/// for the shorter), plus the height change (STEP_COST a cell up, DROP_COST a cell down). Differences
/// go through i64 and `unsigned_abs`, so no step overflows.
fn heuristic(a: Cell, b: Cell) -> f32 {
    let dx = (i64::from(b[0]) - i64::from(a[0])).unsigned_abs() as f32;
    let dz = (i64::from(b[2]) - i64::from(a[2])).unsigned_abs() as f32;
    let dy = i64::from(b[1]) - i64::from(a[1]);
    let (short, long) = if dx < dz { (dx, dz) } else { (dz, dx) };
    let planar = (long - short) * STRAIGHT + short * DIAGONAL;
    let height = if dy > 0 { dy as f32 * STEP_COST } else { dy.unsigned_abs() as f32 * DROP_COST };
    planar + height
}

/// The cells from `from` to `end` along the parents map, in order.
fn trace(parent: &HashMap<Cell, Cell>, from: Cell, end: Cell) -> Vec<Cell> {
    let mut cells = vec![end];
    let mut at = end;
    // a parent chain can only reach `from`; the bound only stops a broken map from looping
    while at != from && cells.len() <= parent.len() {
        let Some(&p) = parent.get(&at) else { break };
        cells.push(p);
        at = p;
    }
    cells.reverse();
    cells
}

/// A* over standable cells from `from` towards `to`. Each move costs what [`neighbours`] gives,
/// times `cost` of the cell it enters; `None`, or a value that is not finite or not above zero,
/// makes that cell impassable. `None` if `from` is not standable. `cost(from)` is never asked:
/// an agent already standing somewhere may always leave. A goal that is impassable or not
/// standable is never reached, so the search ends with a partial path.
///
/// With cost multipliers below 1, or a weight above 1, the heuristic can overestimate, and the
/// answer is a good path rather than the shortest; that trade is the weight's purpose.
///
/// If the goal is not reached within `s.max_nodes` expansions, or the open cells run out, the
/// answer is the path to the expanded cell nearest the goal (by the plain heuristic, then the
/// cheaper g, then the coordinates) with `partial` set. The search is deterministic: the open cells
/// are a heap with a total order, and the partial choice reads the expanded list, never a map.
pub fn find_path(
    w: &impl NavWorld,
    size: Size,
    moves: Moves,
    cost: impl Fn(Cell) -> Option<f32>,
    from: Cell,
    to: Cell,
    s: Search,
) -> Option<PathResult> {
    if !standable(w, size, from) {
        return None;
    }
    if from == to {
        return Some(PathResult { cells: vec![from], partial: false, expanded: 0 });
    }
    let weight = s.weight();
    let limit = s.limit();
    let mut best_g: HashMap<Cell, f32> = HashMap::new();
    let mut parent: HashMap<Cell, Cell> = HashMap::new();
    let mut open = BinaryHeap::new();
    // the cells expanded, in order, with their g
    let mut done: Vec<(Cell, f32)> = Vec::new();
    let mut expanded = 0u32;
    let mut out = Vec::new();
    best_g.insert(from, 0.0);
    open.push(Open::new(weight * heuristic(from, to), 0.0, from));
    let mut reached = false;
    while let Some(e) = open.pop() {
        let g = f32::from_bits(e.g);
        // a stale entry: this cell was reached again more cheaply after it was pushed
        if best_g.get(&e.cell).is_some_and(|&b| g > b) {
            continue;
        }
        if e.cell == to {
            reached = true;
            break;
        }
        if expanded >= limit {
            break;
        }
        expanded += 1;
        done.push((e.cell, g));
        neighbours(w, size, moves, e.cell, &mut out);
        for &(next, base) in &out {
            let Some(k) = cost(next) else { continue };
            if !(k.is_finite() && k > 0.0) {
                continue;
            }
            let ng = g + base * k;
            if !ng.is_finite() || best_g.get(&next).is_some_and(|&b| ng >= b) {
                continue;
            }
            best_g.insert(next, ng);
            parent.insert(next, e.cell);
            open.push(Open::new(ng + weight * heuristic(next, to), ng, next));
        }
    }
    if reached {
        return Some(PathResult { cells: trace(&parent, from, to), partial: false, expanded });
    }
    let nearest = done.iter().min_by(|a, b| {
        heuristic(a.0, to).total_cmp(&heuristic(b.0, to)).then(a.1.total_cmp(&b.1)).then(a.0.cmp(&b.0))
    });
    let end = nearest.map_or(from, |&(c, _)| c);
    Some(PathResult { cells: trace(&parent, from, end), partial: true, expanded })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::ops::RangeInclusive;

    struct Solid(HashSet<Cell>);

    impl NavWorld for Solid {
        fn solid(&self, c: Cell) -> bool {
            self.0.contains(&c)
        }
    }

    /// Mark every cell in the inclusive ranges solid.
    fn fill(s: &mut HashSet<Cell>, x: RangeInclusive<i32>, y: RangeInclusive<i32>, z: RangeInclusive<i32>) {
        for a in x.clone() {
            for b in y.clone() {
                for c in z.clone() {
                    s.insert([a, b, c]);
                }
            }
        }
    }

    fn world(lay: impl FnOnce(&mut HashSet<Cell>)) -> Solid {
        let mut s = HashSet::new();
        lay(&mut s);
        Solid(s)
    }

    fn walk(w: &Solid, moves: Moves, at: Cell) -> Vec<(Cell, f32)> {
        let mut out = Vec::new();
        neighbours(w, Size::PLAYER, moves, at, &mut out);
        out
    }

    fn cost_to(out: &[(Cell, f32)], cell: Cell) -> Option<f32> {
        out.iter().find(|(c, _)| *c == cell).map(|(_, k)| *k)
    }

    #[test]
    fn player_moves_are_the_design_numbers() {
        assert_eq!(Moves::PLAYER, Moves { step: 2, drop: 12, lift: STEP_UP });
    }

    #[test]
    fn flat_floor_gives_eight_neighbours() {
        let w = world(|s| fill(s, -3..=3, -1..=-1, -3..=3));
        let out = walk(&w, Moves::PLAYER, [0, 0, 0]);
        assert_eq!(out.len(), 8);
        assert_eq!(cost_to(&out, [1, 0, 0]), Some(STRAIGHT));
        assert_eq!(cost_to(&out, [1, 0, 1]), Some(DIAGONAL));
    }

    #[test]
    fn two_cell_step_is_taken() {
        // a ledge whose top is two cells above the floor, from x = 2. The player's box is three
        // cells wide, so the cell beside the ledge (x = 1) is only standable on the ledge's top.
        let w = world(|s| {
            fill(s, -3..=5, -1..=-1, -3..=3);
            fill(s, 2..=5, 0..=1, -3..=3);
        });
        assert!(standable(&w, Size::PLAYER, [0, 0, 0]), "the start is standable");
        let out = walk(&w, Moves::PLAYER, [0, 0, 0]);
        assert_eq!(cost_to(&out, [1, 0, 0]), None);
        assert_eq!(cost_to(&out, [1, 2, 0]), Some(STRAIGHT + 2.0 * STEP_COST));
    }

    #[test]
    fn three_cell_wall_is_refused() {
        let w = world(|s| {
            fill(s, -3..=5, -1..=-1, -3..=3);
            fill(s, 2..=2, 0..=2, -3..=3);
        });
        assert!(standable(&w, Size::PLAYER, [0, 0, 0]), "the start is standable");
        let out = walk(&w, Moves::PLAYER, [0, 0, 0]);
        assert!(out.iter().all(|(c, _)| c[0] != 1), "{out:?}");
    }

    #[test]
    fn standing_needs_ground_somewhere_under_the_box() {
        let w = world(|s| fill(s, -3..=0, -1..=-1, -3..=3));
        // the middle over air, the box's edge over the floor's last column: standing, as a body is
        assert!(standable(&w, Size::PLAYER, [1, 0, 0]));
        // nothing under the box at all
        assert!(!standable(&w, Size::PLAYER, [2, 0, 0]));
    }

    #[test]
    fn drop_of_twelve_is_taken_and_eleven_is_refused() {
        // a platform whose last column is x = 0 (its top at y = 12), and lower ground at y = -1
        // from x = 1. From x = 1 (standing on the platform's edge) the next cell has nothing under
        // its box until the lower ground, 12 cells down.
        let w = world(|s| {
            fill(s, -5..=0, 11..=11, -5..=5);
            fill(s, 1..=5, -1..=-1, -5..=5);
        });
        assert!(standable(&w, Size::PLAYER, [1, 12, 0]), "the start is standable");
        let out = walk(&w, Moves::PLAYER, [1, 12, 0]);
        assert_eq!(cost_to(&out, [2, 0, 0]), Some(STRAIGHT + 12.0 * DROP_COST));
        let short = Moves { drop: 11, ..Moves::PLAYER };
        assert_eq!(cost_to(&walk(&w, short, [1, 12, 0]), [2, 0, 0]), None);
    }

    #[test]
    fn diagonal_past_a_corner_is_refused() {
        // no floor under (1, 0, 0)'s whole box, so it is not standable; the diagonal target
        // (1, 0, 1) has floor under its box's far row and is refused only by the corner rule
        let hole = world(|s| {
            fill(s, -3..=3, -1..=-1, -3..=3);
            for x in 0..=2 {
                for z in -1..=1 {
                    s.remove(&[x, -1, z]);
                }
            }
        });
        assert!(standable(&hole, Size::PLAYER, [0, 0, 0]), "the start is standable");
        assert!(standable(&hole, Size::PLAYER, [1, 0, 1]), "the target is standable");
        assert!(!standable(&hole, Size::PLAYER, [1, 0, 0]));
        assert_eq!(cost_to(&walk(&hole, Moves::PLAYER, [0, 0, 0]), [1, 0, 1]), None);
        let solid = world(|s| fill(s, -3..=3, -1..=-1, -3..=3));
        assert_eq!(cost_to(&walk(&solid, Moves::PLAYER, [0, 0, 0]), [1, 0, 1]), Some(DIAGONAL));
    }

    #[test]
    fn player_needs_eight_cells_of_air() {
        // a ceiling whose underside is 7 cells above the floor's top is in the body's way;
        // one 8 cells above is not
        let under = |bottom: i32| {
            world(|s| {
                fill(s, -4..=4, -1..=-1, -4..=4);
                fill(s, -4..=4, bottom..=bottom, -4..=4);
            })
        };
        assert!(!standable(&under(7), Size::PLAYER, [0, 0, 0]));
        assert!(standable(&under(8), Size::PLAYER, [0, 0, 0]));
    }

    #[test]
    fn a_step_needs_headroom_for_the_lift() {
        // the step of two_cell_step_is_taken, with a beam 9 cells up over the column behind the
        // start only: both ends are standable, but the body lifted by STEP_UP (2.1) to climb
        // would put its head into the beam, so Body::travel would not take the step
        let w = world(|s| {
            fill(s, -3..=5, -1..=-1, -3..=3);
            fill(s, 2..=5, 0..=1, -3..=3);
            fill(s, -1..=-1, 9..=9, -3..=3);
        });
        assert!(standable(&w, Size::PLAYER, [0, 0, 0]));
        assert!(standable(&w, Size::PLAYER, [1, 2, 0]));
        assert_eq!(cost_to(&walk(&w, Moves::PLAYER, [0, 0, 0]), [1, 2, 0]), None);
    }

    #[test]
    fn a_drop_needs_a_clear_way_off_and_down() {
        // the drop of drop_of_twelve_is_taken_and_eleven_is_refused, with a branch 3 cells above
        // the platform over the target's column only: the landing is standable, but the body
        // walking off at its own height would hit the branch
        let w = world(|s| {
            fill(s, -5..=0, 11..=11, -5..=5);
            fill(s, 1..=5, -1..=-1, -5..=5);
            fill(s, 3..=3, 15..=15, -5..=5);
        });
        assert!(standable(&w, Size::PLAYER, [1, 12, 0]));
        assert!(standable(&w, Size::PLAYER, [2, 0, 0]));
        assert_eq!(cost_to(&walk(&w, Moves::PLAYER, [1, 12, 0]), [2, 0, 0]), None);
    }

    #[test]
    fn sizes_past_the_caps_are_never_standable() {
        let w = world(|s| fill(s, -40..=40, -1..=-1, -40..=40));
        assert!(!standable(&w, Size { half_width: 9.0, height: 7.2 }, [0, 0, 0]));
        assert!(!standable(&w, Size { half_width: 1.2, height: f32::INFINITY }, [0, 0, 0]));
        assert!(!standable(&w, Size { half_width: f32::NAN, height: 7.2 }, [0, 0, 0]));
    }

    fn search(max_nodes: u32) -> Search {
        Search { max_nodes, heuristic_weight: 1.0 }
    }

    fn route(w: &Solid, cost: impl Fn(Cell) -> Option<f32>, from: Cell, to: Cell, s: Search) -> Option<PathResult> {
        find_path(w, Size::PLAYER, Moves::PLAYER, cost, from, to, s)
    }

    fn unit(_: Cell) -> Option<f32> {
        Some(1.0)
    }

    #[test]
    fn edge_cases_of_the_search() {
        let w = world(|s| fill(s, -10..=10, -1..=-1, -10..=10));
        let same = route(&w, unit, [0, 0, 0], [0, 0, 0], search(0)).unwrap();
        assert_eq!((same.cells, same.partial), (vec![[0, 0, 0]], false));
        let none = route(&w, unit, [0, 0, 0], [5, 0, 0], search(0)).unwrap();
        assert_eq!((none.cells, none.partial, none.expanded), (vec![[0, 0, 0]], true, 0));
        let huge = Search { max_nodes: u32::MAX, heuristic_weight: f32::NAN };
        assert_eq!((huge.limit(), huge.weight()), (MAX_SEARCH_NODES, 1.0));
        assert_eq!(Search { max_nodes: 1, heuristic_weight: 9.0 }.weight(), 4.0);
        // zero, negative and NaN costs are walls, like None
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            let p = route(&w, |c| if c[0] == 3 { Some(bad) } else { Some(1.0) }, [0, 0, 0], [5, 0, 0], search(5000)).unwrap();
            assert!(p.partial, "{bad}");
        }
        // a goal in the air is never reached
        assert!(route(&w, unit, [0, 0, 0], [5, 4, 0], search(5000)).unwrap().partial);
    }

    #[test]
    fn straight_line_on_a_flat_floor() {
        let w = world(|s| fill(s, -10..=10, -1..=-1, -10..=10));
        let p = route(&w, unit, [0, 0, 0], [5, 0, 0], search(1000)).expect("a path");
        assert!(!p.partial);
        assert_eq!(p.cells.first(), Some(&[0, 0, 0]));
        assert_eq!(p.cells.last(), Some(&[5, 0, 0]));
        assert_eq!(p.cells.len(), 6, "{:?}", p.cells);
        assert!(
            p.cells.windows(2).all(|pair| {
                let (a, b) = (pair[0], pair[1]);
                a[1] == b[1] && (a[0] - b[0]).abs() <= 1 && (a[2] - b[2]).abs() <= 1 && a != b
            }),
            "{:?}",
            p.cells
        );
    }

    #[test]
    fn detour_round_a_wall() {
        let w = world(|s| {
            fill(s, -10..=10, -1..=-1, -10..=10);
            fill(s, 2..=2, 0..=2, -3..=3);
        });
        let p = route(&w, unit, [0, 0, 0], [4, 0, 0], search(1000)).expect("a path");
        assert!(!p.partial);
        assert_eq!(p.cells.last(), Some(&[4, 0, 0]));
        assert!(!p.cells.iter().any(|c| c[0] == 2 && (-3..=3).contains(&c[2])), "{:?}", p.cells);
        assert!(p.cells.len() > 5, "{:?}", p.cells);
    }

    #[test]
    fn walled_off_goal_gives_a_partial_path_to_the_nearest_cell() {
        // the player's box is about 2.4 blocks wide, so a wall at x = 2 would also stop x = 1;
        // at x = 3 the last standable cells on this side are x = 1
        let w = world(|s| {
            fill(s, -10..=10, -1..=-1, -10..=10);
            fill(s, 3..=3, 0..=2, -10..=10);
        });
        let p = route(&w, unit, [0, 0, 0], [5, 0, 0], search(MAX_SEARCH_NODES)).expect("a path");
        assert!(p.partial);
        assert_eq!(p.cells.first(), Some(&[0, 0, 0]));
        assert_eq!(p.cells.last(), Some(&[1, 0, 0]), "{:?}", p.cells);
    }

    #[test]
    fn node_cap_gives_a_partial_path_within_the_cap() {
        // the floor runs well past the goal, so a row of straight moves is what the search expands
        let w = world(|s| fill(s, -40..=40, -1..=-1, -40..=40));
        let p = route(&w, unit, [0, 0, 0], [30, 0, 0], search(10)).expect("a path");
        assert!(p.partial);
        assert_eq!(p.expanded, 10);
        assert_eq!(p.cells.first(), Some(&[0, 0, 0]));
        assert_eq!(p.cells.last(), Some(&[9, 0, 0]), "{:?}", p.cells);
    }

    #[test]
    fn same_search_gives_the_same_answer() {
        let w = world(|s| {
            fill(s, -10..=10, -1..=-1, -10..=10);
            fill(s, 2..=2, 0..=2, -3..=3);
        });
        let a = route(&w, unit, [0, 0, 0], [4, 0, 0], search(1000));
        assert_eq!(a, route(&w, unit, [0, 0, 0], [4, 0, 0], search(1000)));
        let b = route(&w, unit, [0, 0, 0], [5, 0, 0], search(20));
        assert_eq!(b, route(&w, unit, [0, 0, 0], [5, 0, 0], search(20)));
    }

    #[test]
    fn a_cost_of_none_forces_the_long_way_round() {
        // a wall at x = 2 with two gaps: z -1..=1 (the short way) and z 7..=9. The short gap's
        // cells cost None, so the path must take the long one.
        let w = world(|s| {
            fill(s, -10..=10, -1..=-1, -10..=10);
            fill(s, 2..=2, 0..=2, -10..=-2);
            fill(s, 2..=2, 0..=2, 2..=6);
            fill(s, 2..=2, 0..=2, 10..=10);
        });
        let blocked = |c: Cell| if c[0] == 2 && (-1..=1).contains(&c[2]) { None } else { Some(1.0) };
        let p = route(&w, blocked, [0, 0, 0], [4, 0, 0], search(MAX_SEARCH_NODES)).expect("a path");
        assert!(!p.partial);
        assert_eq!(p.cells.last(), Some(&[4, 0, 0]));
        assert!(!p.cells.iter().any(|c| c[0] == 2 && (-1..=1).contains(&c[2])), "{:?}", p.cells);
        assert!(p.cells.iter().any(|c| c[0] == 2 && (7..=9).contains(&c[2])), "{:?}", p.cells);
    }

    #[test]
    fn a_start_that_is_not_standable_gives_none() {
        let w = world(|s| fill(s, -10..=10, -1..=-1, -10..=10));
        assert!(route(&w, unit, [0, 5, 0], [4, 0, 0], search(100)).is_none());
    }
}
