//! The grid agents search: the standable cells (a body's box fits with its feet on something
//! solid), the moves between them, and a block-level A* over them with a node cap and partial
//! paths (`docs/design/ai-navigation.md` section 3). Profiles (`Profile`, read from JSON) and the
//! per-block costs for a palette (`CostTable`) are here; costs per block state and the two-level
//! search come later. Engine-free and wasm-safe.

use crate::body::{PLAYER_HALF, PLAYER_HEIGHT, STEP_UP};
use crate::in_blocks;
use crate::world::Cell;
use serde_json::{Map, Value};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap, HashMap};

/// What the grid asks about the blocks: is this cell solid? The caller combines blocks and props
/// first, as [`crate::body::with_props`] does for a body, so a prop's cells count here.
pub trait NavWorld {
    fn solid(&self, c: Cell) -> bool;

    /// Is a body of `size` standable with its feet at `feet`? The search asks this for every cell
    /// it looks at, so a world that caches the answers (the server's nav layers) overrides it; it
    /// must give exactly what [`standable`] gives. The default works it out from [`solid`].
    ///
    /// [`solid`]: NavWorld::solid
    fn standable(&self, size: Size, feet: Cell) -> bool
    where
        Self: Sized,
    {
        standable(self, size, feet)
    }

    /// Whether each of `n` cells along x from `start` is solid, pushed onto `out` in order: how
    /// [`standable_box`] reads the blocks round a nav layer. A world that can read a run faster
    /// than cell by cell (a chunk at a time) overrides it; it must agree with [`solid`]. The
    /// caller keeps `start[0] + n - 1` within `i32`.
    ///
    /// [`solid`]: NavWorld::solid
    fn solid_run(&self, start: Cell, n: u32, out: &mut Vec<bool>) {
        out.extend((0..n).map(|i| self.solid([start[0].wrapping_add(i as i32), start[1], start[2]])));
    }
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

    /// A player's box at a world's scale (docs/design/world-block-size.md).
    pub const fn player(scale: crate::Scale) -> Size {
        let p = crate::body::Player::at(scale);
        Size { half_width: p.half, height: p.height }
    }

    /// Is the size one the grid tests at all? A size that is not (too big, zero, not finite) is
    /// never standable anywhere.
    pub fn sane(self) -> bool {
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

    /// A player's moves at a world's scale: at 0.5 m a step of one cell and a drop of six.
    pub const fn player(scale: crate::Scale) -> Moves {
        let step = crate::body::Player::at(scale).step_up;
        Moves { step: step as i32, drop: scale.blocks(3.0) as i32, lift: step }
    }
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

/// The most cells a side of [`standable_box`]'s box may have.
pub const MAX_BOX_SIDE: i32 = 64;
/// The most blocks [`standable_box`] reads. A sane size and a full box reach at most 82 x 98 x 82
/// blocks; the cap guards against a reach that `f32` rounding far out might widen.
const MAX_BOX_READS: i64 = 1 << 20;

/// The cells along one axis that a body's box from `lo` to `hi` (in blocks) overlaps, by
/// [`overlaps`]' rule, as the first and last: `clear` and `standable` read these. The cells kept
/// are contiguous (a cell's `f32` coordinate does not decrease as the cell grows), so two ends say
/// them all. `None` when there are none.
fn axis_span(lo: f32, hi: f32) -> Option<(i32, i32)> {
    let mut kept = (lo.floor() as i32..=hi.floor() as i32).filter(|&c| lo < c as f32 + 1.0 && hi >= c as f32);
    let first = kept.next()?;
    Some((first, kept.next_back().unwrap_or(first)))
}

/// [`standable`] for every cell of the box `lo .. lo + n` (each side 1 to [`MAX_BOX_SIDE`]), read
/// from one copy of the blocks round it: what a nav layer is built from. Index `(y * n[2] + z) *
/// n[0] + x`, relative to `lo`. Each answer is exactly `standable`'s: the box over the feet is free
/// and some cell of the footprint one below them is solid, and the cells each test reads along an
/// axis depend only on the feet's coordinate on that axis ([`axis_span`]), so a summed-volume
/// table answers both tests in constant time. `None` for a size that is never standable, a side
/// out of range, a box leaving `i32`, or a reach over [`MAX_BOX_READS`] blocks: ask `standable`.
pub fn standable_box(w: &impl NavWorld, size: Size, lo: Cell, n: [i32; 3]) -> Option<Vec<bool>> {
    if !size.sane() || n.iter().any(|v| !(1..=MAX_BOX_SIDE).contains(v)) {
        return None;
    }
    shift(lo, n.map(|v| v - 1))?;
    let foot = |c: i32| {
        let mid = c as f32 + 0.5;
        axis_span(mid - size.half_width, mid + size.half_width)
    };
    let xs: Vec<_> = (0..n[0]).map(|i| foot(lo[0] + i)).collect();
    let zs: Vec<_> = (0..n[2]).map(|i| foot(lo[2] + i)).collect();
    let ys: Vec<_> = (0..n[1])
        .map(|i| {
            let y = (lo[1] + i) as f32;
            axis_span(y, y + size.height)
        })
        .collect();

    // the blocks every test reads: the spans, and the row under each row of feet (far out in y
    // a feet row's own span can be empty, f32 rounding away the `+ 1.0`, while `standable` still
    // reads the row under it)
    let ends = |spans: &[Option<(i32, i32)>], extra: &[i32]| {
        let all = spans.iter().flatten().flat_map(|&(a, b)| [a, b]).chain(extra.iter().copied());
        Some((all.clone().min()?, all.max()?))
    };
    let unders: Vec<i32> = (0..n[1]).filter_map(|iy| (lo[1] + iy).checked_sub(1)).collect();
    let gx = ends(&xs, &[]);
    let gz = ends(&zs, &[]);
    let gy = ends(&ys, &unders);
    let (Some(gx), Some(gy), Some(gz)) = (gx, gy, gz) else {
        // no footprint cells at all: nothing is ever under the feet
        return Some(vec![false; (n[0] * n[1] * n[2]) as usize]);
    };
    let d = [gx, gy, gz].map(|(a, b)| i64::from(b) - i64::from(a) + 1);
    if d[0] * d[1] * d[2] > MAX_BOX_READS {
        return None;
    }
    let (dx, dy, dz) = (d[0] as usize, d[1] as usize, d[2] as usize);

    // sums[(y * (dz + 1) + z) * (dx + 1) + x]: the solid cells below y, z and x in the grid.
    // Wrapping is exact: every true sum is under 2^32.
    let at = |y: usize, z: usize, x: usize| (y * (dz + 1) + z) * (dx + 1) + x;
    let mut sums = vec![0u32; (dx + 1) * (dy + 1) * (dz + 1)];
    let mut row = Vec::with_capacity(dx);
    for y in 0..dy {
        for z in 0..dz {
            row.clear();
            w.solid_run([gx.0, gy.0 + y as i32, gz.0 + z as i32], dx as u32, &mut row);
            debug_assert_eq!(row.len(), dx, "solid_run gives one answer a cell");
            for x in 0..dx {
                let v = u32::from(row.get(x).copied().unwrap_or(false));
                let s = v
                    .wrapping_add(sums[at(y, z + 1, x + 1)])
                    .wrapping_add(sums[at(y + 1, z, x + 1)])
                    .wrapping_add(sums[at(y + 1, z + 1, x)])
                    .wrapping_sub(sums[at(y, z, x + 1)])
                    .wrapping_sub(sums[at(y, z + 1, x)])
                    .wrapping_sub(sums[at(y + 1, z, x)])
                    .wrapping_add(sums[at(y, z, x)]);
                sums[at(y + 1, z + 1, x + 1)] = s;
            }
        }
    }
    // the solid cells in the inclusive world ranges (grid-relative after the shift)
    let count = |x: (i32, i32), y: (i32, i32), z: (i32, i32)| {
        let r = |v: i32, g: i32| (v - g) as usize;
        let (x0, x1) = (r(x.0, gx.0), r(x.1, gx.0) + 1);
        let (y0, y1) = (r(y.0, gy.0), r(y.1, gy.0) + 1);
        let (z0, z1) = (r(z.0, gz.0), r(z.1, gz.0) + 1);
        sums[at(y1, z1, x1)]
            .wrapping_sub(sums[at(y0, z1, x1)])
            .wrapping_sub(sums[at(y1, z0, x1)])
            .wrapping_sub(sums[at(y1, z1, x0)])
            .wrapping_add(sums[at(y0, z0, x1)])
            .wrapping_add(sums[at(y0, z1, x0)])
            .wrapping_add(sums[at(y1, z0, x0)])
            .wrapping_sub(sums[at(y0, z0, x0)])
    };

    let mut out = Vec::with_capacity((n[0] * n[1] * n[2]) as usize);
    for (iy, ys) in ys.iter().enumerate() {
        let below = lo[1].checked_add(iy as i32).and_then(|y| y.checked_sub(1));
        for zs in &zs {
            for xs in &xs {
                let standing = match (below, *xs, *zs) {
                    (Some(b), Some(xs), Some(zs)) => {
                        let clear = ys.is_none_or(|ys| count(xs, ys, zs) == 0);
                        clear && count(xs, (b, b), zs) > 0
                    }
                    _ => false,
                };
                out.push(standing);
            }
        }
    }
    Some(out)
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
    let open = |c: Option<Cell>| c.is_some_and(|c| w.standable(size, c));
    let y = at[1] as f32;
    let lifted = |col: Cell| clear(w, size, col, y + moves.lift, y + moves.lift + size.height);
    for (dx, dz) in DIRS {
        let diagonal = dx != 0 && dz != 0;
        if diagonal && !(open(shift(at, [dx, 0, 0])) && open(shift(at, [0, 0, dz]))) {
            continue;
        }
        let target = |dy: i32| shift(at, [dx, dy, dz]).filter(|&c| w.standable(size, c));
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
    if !w.standable(size, from) {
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

/// A profile's JSON is read at most this long, before any parsing.
pub const PROFILE_MAX_BYTES: usize = 16 * 1024;
/// The most entries a profile's `flags`, `tags` and `blocks` may hold.
const MAX_ENTRIES: usize = 64;
/// The block flags a profile may name: keys of a block's entry in `data/blocks.json` that
/// [`CostTable`] reads.
pub const BLOCK_FLAGS: [&str; 5] = ["liquid", "flame", "burn", "glass", "glow"];
/// The state flags a profile may name. The table does not hold them: the caller reads a block's
/// live state and a cell's slowness while it searches, and looks these entries up in
/// [`Profile::flags`].
pub const STATE_FLAGS: [&str; 4] = ["burning", "wet", "snow", "slow"];
const TOP_KEYS: [&str; 13] = [
    "profile",
    "version",
    "half_width_m",
    "height_m",
    "step_m",
    "drop_m",
    "swims",
    "opens_doors",
    "flags",
    "tags",
    "blocks",
    "search",
    "smooth",
];
const SEARCH_KEYS: [&str; 3] = ["radius_m", "max_nodes", "heuristic_weight"];
/// A profile's heuristic weight when it names none: on open ground 1.2 expands 5 to 30 times
/// fewer cells than 1.0 (docs/design/nav-bench-2026-12.md).
pub const DEFAULT_HEURISTIC_WEIGHT: f32 = 1.2;

/// One rule's cost: a multiplier on entering a cell, or never (a wall for this profile).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cost {
    /// a multiplier from 0.1 to 100
    Times(f32),
    /// the cell is never entered
    Never,
}

impl Cost {
    /// The dearer of two rules: "never" beats any number, and of numbers the larger.
    fn dearer(self, other: Cost) -> Cost {
        match (self, other) {
            (Cost::Never, _) | (_, Cost::Never) => Cost::Never,
            (Cost::Times(a), Cost::Times(b)) => Cost::Times(a.max(b)),
        }
    }
}

/// A body kind's movement, read from a profile's JSON (`docs/design/ai-navigation.md` section 3).
/// Metres are kept as written; [`Profile::size`], [`Profile::moves`] and [`Profile::search`] turn
/// them into the grid's units. `flags` holds both kinds: the block flags are applied by
/// [`CostTable`], and the state flags stay here for the caller.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    /// the profile's id: 1 to 32 of a-z, 0-9, _ and -
    pub id: String,
    pub half_width_m: f32,
    pub height_m: f32,
    pub step_m: f32,
    pub drop_m: f32,
    pub swims: bool,
    pub opens_doors: bool,
    pub flags: BTreeMap<String, Cost>,
    pub tags: BTreeMap<String, Cost>,
    pub blocks: BTreeMap<String, Cost>,
    pub search_radius_m: f32,
    pub max_nodes: u32,
    pub heuristic_weight: f32,
    pub smooth: bool,
}

impl Profile {
    /// Parse and check a profile. Refuses text over [`PROFILE_MAX_BYTES`] before parsing it,
    /// unknown keys (top level and in `search`), missing keys (all but `swims`, `opens_doors`,
    /// `smooth`, `flags`, `tags`, `blocks` and `heuristic_weight`, which default), numbers out of
    /// range or not finite, names outside their rules, and more than 64 entries in a map.
    pub fn parse(text: &str) -> Result<Profile, String> {
        if text.len() > PROFILE_MAX_BYTES {
            return Err(format!("a profile is at most {PROFILE_MAX_BYTES} bytes"));
        }
        let v: Value = serde_json::from_str(text).map_err(|e| format!("the profile is not JSON: {e}"))?;
        let top = v.as_object().ok_or("the profile must be a JSON object")?;
        known_keys(top, &TOP_KEYS, "the profile")?;
        let id = top
            .get("profile")
            .and_then(Value::as_str)
            .filter(|s| name_ok(s, 32, false))
            .ok_or("\"profile\" must be 1 to 32 of a-z, 0-9, _ and -")?;
        if top.get("version").and_then(Value::as_u64) != Some(1) {
            return Err("\"version\" must be 1".into());
        }
        let search = top.get("search").and_then(Value::as_object).ok_or("\"search\" must be an object")?;
        known_keys(search, &SEARCH_KEYS, "search")?;
        let max_nodes = search
            .get("max_nodes")
            .and_then(Value::as_u64)
            .filter(|n| (64..=32_768).contains(n))
            .ok_or("search.max_nodes must be a whole number from 64 to 32768")?;
        Ok(Profile {
            id: id.to_string(),
            half_width_m: num(top, "half_width_m", 0.1, 2.0)?,
            height_m: num(top, "height_m", 0.25, 4.0)?,
            step_m: num(top, "step_m", 0.0, 1.5)?,
            drop_m: num(top, "drop_m", 0.0, 20.0)?,
            swims: flag(top, "swims")?,
            opens_doors: flag(top, "opens_doors")?,
            flags: costs(top, "flags", |k| BLOCK_FLAGS.contains(&k) || STATE_FLAGS.contains(&k))?,
            tags: costs(top, "tags", |k| name_ok(k, 32, false))?,
            blocks: costs(top, "blocks", |k| name_ok(k, 64, true))?,
            search_radius_m: num(search, "radius_m", 1.0, 64.0)?,
            max_nodes: max_nodes as u32,
            heuristic_weight: if search.contains_key("heuristic_weight") {
                num(search, "heuristic_weight", 1.0, 4.0)?
            } else {
                DEFAULT_HEURISTIC_WEIGHT
            },
            smooth: flag(top, "smooth")?,
        })
    }

    /// The body's box in blocks.
    pub fn size(&self) -> Size {
        Size { half_width: in_blocks(self.half_width_m), height: in_blocks(self.height_m) }
    }

    /// The body's box in blocks at a world's scale.
    pub fn size_at(&self, scale: crate::Scale) -> Size {
        Size { half_width: scale.blocks(self.half_width_m), height: scale.blocks(self.height_m) }
    }

    /// The move set in cells. Both round down: `Body::travel` lifts the box by `lift` blocks, so a
    /// climb of more whole cells than that would be planned and then refused by the body, and no
    /// drop may go further than the profile allows. The design's walker (step 0.525 m = 2.1
    /// blocks, drop 3 m) so gives exactly [`Moves::PLAYER`].
    pub fn moves(&self) -> Moves {
        let step = in_blocks(self.step_m);
        Moves { step: step.floor() as i32, drop: in_blocks(self.drop_m).floor() as i32, lift: step }
    }

    /// The move set in cells at a world's scale (see [`Profile::moves`]).
    pub fn moves_at(&self, scale: crate::Scale) -> Moves {
        let step = scale.blocks(self.step_m);
        Moves { step: step.floor() as i32, drop: scale.blocks(self.drop_m).floor() as i32, lift: step }
    }

    /// The search's node cap and heuristic weight.
    pub fn search(&self) -> Search {
        Search { max_nodes: self.max_nodes, heuristic_weight: self.heuristic_weight }
    }
}

/// The keys of `obj` must all be in `known`; the first that is not is named (cut short).
fn known_keys(obj: &Map<String, Value>, known: &[&str], what: &str) -> Result<(), String> {
    match obj.keys().find(|k| !known.contains(&k.as_str())) {
        Some(k) => Err(format!("{what} has an unknown key \"{}\"", shown(k))),
        None => Ok(()),
    }
}

/// A name from untrusted text, cut short for an error message.
fn shown(s: &str) -> String {
    s.chars().take(40).collect()
}

/// Is `s` a name: 1 to `max` bytes of a-z, 0-9, _ and -, with at most one ':' (a pack's prefix)
/// that is not at either end when `colon` is allowed?
fn name_ok(s: &str, max: usize, colon: bool) -> bool {
    let chars_ok = s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-') || (colon && b == b':'));
    chars_ok && !s.is_empty() && s.len() <= max && s.matches(':').count() <= 1 && !s.starts_with(':') && !s.ends_with(':')
}

/// The number at `key` of `obj`, required to be finite and from `lo` to `hi`.
fn num(obj: &Map<String, Value>, key: &str, lo: f64, hi: f64) -> Result<f32, String> {
    let v = obj.get(key).ok_or_else(|| format!("missing \"{key}\""))?;
    let x = v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| format!("\"{key}\" must be a number"))?;
    if !(lo..=hi).contains(&x) {
        return Err(format!("\"{key}\" must be from {lo} to {hi}"));
    }
    Ok(x as f32)
}

/// The true or false at `key` of `obj`; absent means false.
fn flag(obj: &Map<String, Value>, key: &str) -> Result<bool, String> {
    match obj.get(key) {
        None => Ok(false),
        Some(v) => v.as_bool().ok_or_else(|| format!("\"{key}\" must be true or false")),
    }
}

/// A cost: a number from 0.1 to 100, or the text "never".
fn cost(v: &Value, name: &str) -> Result<Cost, String> {
    if v.as_str() == Some("never") {
        return Ok(Cost::Never);
    }
    let x = v
        .as_f64()
        .filter(|x| x.is_finite() && (0.1..=100.0).contains(x))
        .ok_or_else(|| format!("the cost of \"{}\" must be from 0.1 to 100, or \"never\"", shown(name)))?;
    Ok(Cost::Times(x as f32))
}

/// The map at `key` of `obj` (absent is empty), with each name checked by `valid` and each
/// value a [`cost`].
fn costs(obj: &Map<String, Value>, key: &str, valid: impl Fn(&str) -> bool) -> Result<BTreeMap<String, Cost>, String> {
    let Some(v) = obj.get(key) else { return Ok(BTreeMap::new()) };
    let m = v.as_object().ok_or_else(|| format!("\"{key}\" must be an object"))?;
    if m.len() > MAX_ENTRIES {
        return Err(format!("\"{key}\" holds at most {MAX_ENTRIES} entries"));
    }
    let mut out = BTreeMap::new();
    for (name, c) in m {
        if !valid(name.as_str()) {
            return Err(format!("\"{key}\" has an invalid name \"{}\"", shown(name)));
        }
        out.insert(name.clone(), cost(c, name)?);
    }
    Ok(out)
}

/// The cost of each block of a palette for one profile, by block id: id 0 is air, and palette
/// index `i` is id `i + 1`, as in `octree::Classes::from_palette`. State flags are not in the
/// table (see [`STATE_FLAGS`]).
#[derive(Clone, Debug, PartialEq)]
pub struct CostTable {
    /// `None` is never; index is the block id
    costs: Vec<Option<f32>>,
}

impl CostTable {
    /// The table for `names` (the palette, in id order) from `blocks_json` (`data/blocks.json`).
    /// Per name the rule is the profile's `blocks` entry for that exact name; else the dearest
    /// matching `tags` entry among the block's tags; else the dearest matching block flag the
    /// block's entry has (a key present whose value is not false or null); else 1.0. A name
    /// blocks.json does not know keeps the default unless `blocks` names it. Errs if the JSON
    /// does not parse or the palette is too big for a `u16` id.
    pub fn from_palette(profile: &Profile, names: &[String], blocks_json: &str) -> Result<CostTable, String> {
        if u16::try_from(names.len()).is_err() {
            return Err("a palette holds at most 65535 blocks".into());
        }
        let v: Value = serde_json::from_str(blocks_json).map_err(|e| e.to_string())?;
        let blocks = v.get("blocks").and_then(Value::as_array).ok_or("the palette has no blocks array")?;
        // the first entry with a name wins, as the palette's own reader takes it
        let mut entry_of: HashMap<&str, &Value> = HashMap::new();
        let mut bases: Vec<String> = Vec::new();
        for b in blocks {
            if let Some(name) = b.get("name").and_then(Value::as_str)
                && !entry_of.contains_key(name)
            {
                entry_of.insert(name, b);
                bases.push(name.to_string());
            }
        }
        let mut costs = Vec::with_capacity(names.len() + 1);
        costs.push(Some(1.0));
        for name in names {
            // A shaped variant (a slab, stairs, a door) is not in blocks.json: it takes its base's
            // tags and flags, as octree::Classes does, so a planks slab burns like planks.
            let base = if entry_of.contains_key(name.as_str()) {
                name.as_str()
            } else {
                crate::shape::base_of_any(name, &bases).unwrap_or(name.as_str())
            };
            let entry = entry_of.get(base).copied();
            costs.push(match rule(profile, name, base, entry).unwrap_or(Cost::Times(1.0)) {
                Cost::Times(x) => Some(x),
                Cost::Never => None,
            });
        }
        Ok(CostTable { costs })
    }

    /// The cost of entering a block of this id: `None` is never. Air is 1.0, and so is an id past
    /// the palette.
    pub fn cost(&self, id: u16) -> Option<f32> {
        match self.costs.get(usize::from(id)) {
            Some(c) => *c,
            None => Some(1.0),
        }
    }
}

/// The rule for one palette name, if any: its own `blocks` entry, else its base's; else the
/// dearest of its matching tags; else the dearest of its block flags the profile names.
fn rule(profile: &Profile, name: &str, base: &str, entry: Option<&Value>) -> Option<Cost> {
    if let Some(&c) = profile.blocks.get(name).or_else(|| profile.blocks.get(base)) {
        return Some(c);
    }
    let entry = entry?;
    let by_tag = entry
        .get("tags")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(|t| profile.tags.get(t).copied())
        .reduce(Cost::dearer);
    by_tag.or_else(|| {
        BLOCK_FLAGS
            .iter()
            .copied()
            // a flag is set unless absent, null, false or 0 (an unlit lamp has `glow: 0.0`)
            .filter(|f| {
                entry.get(*f).is_some_and(|v| !(v.is_null() || v.as_bool() == Some(false) || v.as_f64() == Some(0.0)))
            })
            .filter_map(|f| profile.flags.get(f).copied())
            .reduce(Cost::dearer)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashSet;
    use std::ops::RangeInclusive;

    /// Solid by a hash of the cell, about one cell in `1/odds`, defined everywhere (so far out too).
    struct Hashed(u64, u64);

    impl NavWorld for Hashed {
        fn solid(&self, c: Cell) -> bool {
            let mut h = self.0 ^ (c[0] as u32 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            h = (h ^ (c[1] as u32 as u64)).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
            h = (h ^ (c[2] as u32 as u64)).wrapping_mul(0x1656_67B1_9E37_79F9);
            (h ^ (h >> 29)).is_multiple_of(self.1)
        }
    }

    fn box_agrees(w: &impl NavWorld, size: Size, lo: Cell, n: [i32; 3]) -> usize {
        let got = standable_box(w, size, lo, n).expect("a box");
        let mut standing = 0;
        for y in 0..n[1] {
            for z in 0..n[2] {
                for x in 0..n[0] {
                    let c = [lo[0] + x, lo[1] + y, lo[2] + z];
                    let want = standable(w, size, c);
                    assert_eq!(got[((y * n[2] + z) * n[0] + x) as usize], want, "{size:?} at {c:?}");
                    standing += usize::from(want);
                }
            }
        }
        standing
    }

    #[test]
    fn a_box_agrees_with_standable_for_many_sizes_and_places() {
        let sizes = [
            Size::PLAYER,
            Size { half_width: 0.3, height: 1.5 },
            Size { half_width: 0.5, height: 1.0 },
            Size { half_width: 2.0, height: 4.0 },
            Size { half_width: 2.5, height: 9.0 },
            Size { half_width: MAX_HALF_WIDTH, height: MAX_HEIGHT },
        ];
        // near the origin, below it, and far out where f32 coordinates round
        let places = [[0, 0, 0], [-40, -33, -7], [1 << 20, 5, -(1 << 20)], [(1 << 24) - 9, -(1 << 24), 1 << 24]];
        let mut standing = 0;
        for (i, size) in sizes.into_iter().enumerate() {
            for (j, lo) in places.into_iter().enumerate() {
                let w = Hashed(i as u64 * 31 + j as u64, 4);
                standing += box_agrees(&w, size, lo, [24, 20, 16]);
            }
        }
        assert!(standing > 100, "the hashed worlds should have places to stand ({standing})");
    }

    #[test]
    fn a_box_agrees_on_floors_and_ledges() {
        let mut s = HashSet::new();
        fill(&mut s, -20..=40, 0..=0, -20..=40);
        fill(&mut s, 5..=9, 1..=2, 0..=12);
        fill(&mut s, 14..=14, 1..=12, -3..=30);
        fill(&mut s, -6..=2, 9..=9, -6..=2);
        let w = Solid(s);
        let standing = box_agrees(&w, Size::PLAYER, [-8, -2, -8], [32, 24, 32]);
        assert!(standing > 300, "{standing}");
    }

    #[test]
    fn a_box_refuses_what_it_cannot_answer() {
        let w = Hashed(1, 3);
        assert!(standable_box(&w, Size { half_width: 0.0, height: 2.0 }, [0; 3], [4; 3]).is_none());
        assert!(standable_box(&w, Size::PLAYER, [0; 3], [0, 4, 4]).is_none());
        assert!(standable_box(&w, Size::PLAYER, [0; 3], [MAX_BOX_SIDE + 1, 4, 4]).is_none());
        assert!(standable_box(&w, Size::PLAYER, [i32::MAX - 2, 0, 0], [4, 4, 4]).is_none());
        // the lowest row has no cell below it: never standable, as standable says
        let low = standable_box(&w, Size::PLAYER, [0, i32::MIN, 0], [4, 1, 4]).expect("a box");
        assert!(low.iter().all(|s| !s));
        // far out in y a feet row's span is empty while the row under it is still read
        box_agrees(&w, Size::PLAYER, [0, 1 << 30, 0], [1, 4, 1]);
        box_agrees(&w, Size::PLAYER, [-3, (1 << 30) - 2, 5], [8, 8, 8]);
        // the lowest rows: no cell under the first, the rest stand on solid ground at i32::MIN
        struct Bottom;
        impl NavWorld for Bottom {
            fn solid(&self, c: Cell) -> bool {
                c[1] == i32::MIN
            }
        }
        box_agrees(&Bottom, Size::PLAYER, [0, i32::MIN, 0], [4, 4, 4]);
        // far out, where f32 coordinates round by 128 blocks, the box still agrees
        let big = Size { half_width: MAX_HALF_WIDTH, height: MAX_HEIGHT };
        box_agrees(&w, big, [(1 << 30) + 56, 0, (1 << 30) - 4], [16, 8, 16]);
        box_agrees(&w, Size::PLAYER, [i32::MAX - 64, 0, i32::MAX - 40], [32, 8, 16]);
    }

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

    /// A world that answers standable itself, as a cache would: here only the row z = 0.
    struct OneRow(Solid);

    impl NavWorld for OneRow {
        fn solid(&self, c: Cell) -> bool {
            self.0.solid(c)
        }
        fn standable(&self, size: Size, feet: Cell) -> bool {
            feet[2] == 0 && standable(&self.0, size, feet)
        }
    }

    #[test]
    fn the_search_asks_the_world_for_standable_cells() {
        let w = OneRow(world(|s| fill(s, -10..=10, -1..=-1, -10..=10)));
        let p = find_path(&w, Size::PLAYER, Moves::PLAYER, unit, [0, 0, 0], [5, 0, 3], search(1000)).unwrap();
        assert!(p.partial, "z = 3 is not standable here");
        assert!(p.cells.iter().all(|c| c[2] == 0), "{:?}", p.cells);
        assert_eq!(p.cells.last(), Some(&[5, 0, 0]));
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

    /// The design's walker example (docs/design/ai-navigation.md section 3).
    const WALKER: &str = r#"{ "profile": "walker", "version": 1,
      "half_width_m": 0.3, "height_m": 1.8, "step_m": 0.525, "drop_m": 3.0,
      "swims": false, "opens_doors": true,
      "flags": { "flame": "never", "liquid": "never", "burning": "never", "slow": 2.0 },
      "tags": { "burnable": 1.2 },
      "blocks": { "cobblestone": 0.6, "mud": 4.0, "acme-castle:carpet": 0.8 },
      "search": { "radius_m": 64, "max_nodes": 8192, "heuristic_weight": 1.2 },
      "smooth": true }"#;

    const REAL_BLOCKS: &str = include_str!("../../../data/blocks.json");

    /// The walker with `edit` applied to its JSON, then parsed.
    fn edited(edit: impl FnOnce(&mut Value)) -> Result<Profile, String> {
        let mut v: Value = serde_json::from_str(WALKER).unwrap();
        edit(&mut v);
        Profile::parse(&v.to_string())
    }

    fn walker() -> Profile {
        Profile::parse(WALKER).expect("the walker parses")
    }

    fn palette(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_design_example_parses() {
        let p = walker();
        assert_eq!(p.id, "walker");
        assert_eq!((p.half_width_m, p.height_m, p.step_m, p.drop_m), (0.3, 1.8, 0.525, 3.0));
        assert!(!p.swims && p.opens_doors && p.smooth);
        assert_eq!(p.flags.get("burning"), Some(&Cost::Never));
        assert_eq!(p.flags.get("slow"), Some(&Cost::Times(2.0)));
        assert_eq!(p.tags.get("burnable"), Some(&Cost::Times(1.2)));
        assert_eq!(p.blocks.get("acme-castle:carpet"), Some(&Cost::Times(0.8)));
        assert_eq!((p.search_radius_m, p.max_nodes, p.heuristic_weight), (64.0, 8192, 1.2));
    }

    #[test]
    fn defaults_fill_the_optional_keys() {
        let p = edited(|v| {
            let top = v.as_object_mut().unwrap();
            for k in ["swims", "opens_doors", "smooth", "flags", "tags", "blocks"] {
                top.remove(k);
            }
            v["search"].as_object_mut().unwrap().remove("heuristic_weight");
        })
        .expect("optional keys may be left out");
        assert!(!p.swims && !p.opens_doors && !p.smooth);
        assert!(p.flags.is_empty() && p.tags.is_empty() && p.blocks.is_empty());
        assert_eq!(p.heuristic_weight, DEFAULT_HEURISTIC_WEIGHT);
    }

    #[test]
    fn each_refusal_holds() {
        let long = format!("{WALKER}{}", " ".repeat(PROFILE_MAX_BYTES));
        assert!(Profile::parse(&long).is_err(), "text over 16 KiB");
        assert!(edited(|v| v["speed"] = json!(1)).is_err(), "unknown top-level key");
        assert!(edited(|v| v["search"]["depth"] = json!(1)).is_err(), "unknown search key");
        assert!(edited(|v| v["version"] = json!(2)).is_err(), "version other than 1");
        assert!(edited(|v| { v.as_object_mut().unwrap().remove("half_width_m"); }).is_err(), "missing key");
        assert!(edited(|v| v["half_width_m"] = json!(2.5)).is_err(), "half_width_m above 2");
        assert!(edited(|v| v["height_m"] = json!(0.1)).is_err(), "height_m below 0.25");
        assert!(edited(|v| v["search"]["max_nodes"] = json!(100_000)).is_err(), "max_nodes above 32768");
        assert!(edited(|v| v["search"]["max_nodes"] = json!(8192.5)).is_err(), "max_nodes not whole");
        assert!(edited(|v| v["search"]["heuristic_weight"] = json!(0.5)).is_err(), "weight below 1");
        assert!(edited(|v| v["flags"]["fire"] = json!("never")).is_err(), "flag name not in the list");
        assert!(edited(|v| v["tags"]["Burn!"] = json!(1.0)).is_err(), "tag name");
        assert!(edited(|v| v["blocks"]["a:b:c"] = json!(1.0)).is_err(), "block name with two colons");
        assert!(edited(|v| v["blocks"]["mud"] = json!(0.0)).is_err(), "cost below 0.1");
        assert!(edited(|v| v["blocks"]["mud"] = json!("always")).is_err(), "cost as other text");
        assert!(edited(|v| v["profile"] = json!("Walker")).is_err(), "profile id in capitals");
        assert!(edited(|v| v["tags"] = Value::Object((0..65).map(|i| (format!("t{i}"), json!(1.0))).collect())).is_err(), "65 entries");
    }

    #[test]
    fn size_moves_and_search_come_from_the_metres() {
        let p = walker();
        assert_eq!(p.size(), Size::PLAYER);
        // 0.525 m is 2.1 blocks: two whole cells of climb, the body's lift, as Moves::PLAYER
        assert_eq!(p.moves(), Moves::PLAYER);
        assert_eq!(Moves::PLAYER.step, 2);
        assert_eq!(p.moves_at(crate::Scale::Half), Moves::player(crate::Scale::Half));
        assert_eq!(Moves::player(crate::Scale::Half).step, 1);
        assert_eq!(Moves::player(crate::Scale::Quarter), Moves::PLAYER);
        assert_eq!(p.size_at(crate::Scale::Quarter), Size::PLAYER);
        assert_eq!(p.search(), Search { max_nodes: 8192, heuristic_weight: 1.2 });
    }

    #[test]
    fn name_beats_tag_beats_flag() {
        let real = |p: &Profile, names: &[&str]| CostTable::from_palette(p, &palette(names), REAL_BLOCKS).unwrap();
        // the walker's blocks entry for cobblestone, against nothing else
        assert_eq!(real(&walker(), &["cobblestone"]).cost(1), Some(0.6));
        // a name beats the planks' burnable tag (1.2)
        let by_name = edited(|v| v["blocks"]["planks"] = json!(0.6)).unwrap();
        assert_eq!(real(&by_name, &["planks"]).cost(1), Some(0.6));
        // the tag beats a block flag: planks has a `burn` key and the walker tags it 1.2
        let flagged = edited(|v| v["flags"]["burn"] = json!(3.0)).unwrap();
        assert_eq!(real(&flagged, &["planks"]).cost(1), Some(1.2));
        // with no tag, the block flag applies
        let flag_only = edited(|v| {
            v["tags"] = json!({});
            v["flags"]["burn"] = json!(3.0);
        })
        .unwrap();
        assert_eq!(real(&flag_only, &["planks"]).cost(1), Some(3.0));
    }

    #[test]
    fn never_gives_none_and_beats_numbers_in_a_tag() {
        let never_tag = edited(|v| v["tags"]["burnable"] = json!("never")).unwrap();
        let t = CostTable::from_palette(&never_tag, &palette(&["planks"]), REAL_BLOCKS).unwrap();
        assert_eq!(t.cost(1), None);
        // two tags on one block: the dearer rule wins, and "never" beats any number
        let two = r#"{"blocks":[{"name":"x","tags":["a","b"]}]}"#;
        let p = edited(|v| v["tags"] = json!({"a": 0.5, "b": 2.0})).unwrap();
        assert_eq!(CostTable::from_palette(&p, &palette(&["x"]), two).unwrap().cost(1), Some(2.0));
        let p = edited(|v| v["tags"] = json!({"a": 0.5, "b": "never"})).unwrap();
        assert_eq!(CostTable::from_palette(&p, &palette(&["x"]), two).unwrap().cost(1), None);
    }

    #[test]
    fn air_and_unknown_ids_cost_one() {
        let t = CostTable::from_palette(&walker(), &palette(&["stone", "not-a-block"]), REAL_BLOCKS).unwrap();
        assert_eq!(t.cost(0), Some(1.0), "air");
        assert_eq!(t.cost(1), Some(1.0), "stone has no rule");
        assert_eq!(t.cost(2), Some(1.0), "a name blocks.json does not know");
        assert_eq!(t.cost(9), Some(1.0), "past the palette");
    }

    #[test]
    fn the_walker_on_real_blocks() {
        let names = palette(&["planks", "cobblestone", "stone"]);
        let t = CostTable::from_palette(&walker(), &names, REAL_BLOCKS).unwrap();
        assert_eq!((t.cost(0), t.cost(1), t.cost(2), t.cost(3)), (Some(1.0), Some(1.2), Some(0.6), Some(1.0)));
    }

    #[test]
    fn a_shaped_variant_takes_its_base_rule() {
        let names = palette(&["planks_slab_bottom", "cobblestone_slab_top", "stone_slab_bottom"]);
        let t = CostTable::from_palette(&walker(), &names, REAL_BLOCKS).unwrap();
        assert_eq!((t.cost(1), t.cost(2), t.cost(3)), (Some(1.2), Some(0.6), Some(1.0)));
    }

    #[test]
    fn a_zero_glow_is_no_glow() {
        let mut p = walker();
        p.flags.insert("glow".into(), Cost::Never);
        let t = CostTable::from_palette(&p, &palette(&["switch_lamp", "stone"]), REAL_BLOCKS).unwrap();
        assert_eq!((t.cost(1), t.cost(2)), (Some(1.0), Some(1.0)));
        // the lantern's glow is 4.0
        let t = CostTable::from_palette(&p, &palette(&["lantern"]), REAL_BLOCKS).unwrap();
        assert_eq!(t.cost(1), None);
    }

    #[test]
    fn a_pack_name_is_accepted_and_costed() {
        let t = CostTable::from_palette(&walker(), &palette(&["acme-castle:carpet"]), REAL_BLOCKS).unwrap();
        assert_eq!(t.cost(1), Some(0.8));
    }

    #[test]
    fn a_palette_too_big_for_u16_is_refused() {
        let names = vec!["stone".to_string(); 65_536];
        assert!(CostTable::from_palette(&walker(), &names, REAL_BLOCKS).is_err());
    }
}
