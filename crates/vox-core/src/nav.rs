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

/// A cell written as `"cell:x,y,z"`: how the server hands a brain a spot that is no named place
/// (a waypoint its owner has not found), through a blackboard string.
pub fn cell_text(s: &str) -> Option<crate::world::Cell> {
    let mut p = s.strip_prefix("cell:")?.split(',');
    Some([p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?])
}

#[cfg(test)]
mod tests;
