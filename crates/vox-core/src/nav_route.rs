//! Long routes (docs/design/ai-navigation.md, "The search", phase N4). Block A* alone floods
//! behind a wall: 8,192 nodes is a 22 m square, so one building in the way ends in a partial path.
//! Here a coarse A* runs first over chunks (32 blocks, 8 m): two neighbouring chunks are joined
//! when some standable cell on their shared face has a legal move across it. The chunks it picks
//! are the **corridor**, and the block search then runs as usual but may only enter corridor
//! chunks, so it never wanders into the rooms a wall closes off. Within one chunk or its
//! neighbour the plain search is used unchanged.

use std::collections::{BinaryHeap, HashMap};

use crate::nav::{self, Moves, NavWorld, PathResult, Search, Size};
use crate::world::{CHUNK, Cell, ChunkKey};

/// A goal this near (blocks, along x and z, and as far in y) is a short trip: the plain search.
const SHORT: i32 = CHUNK;
/// The most chunks the coarse search expands.
const MAX_COARSE: usize = 256;
/// Face probes (cells asked for their moves) per extra unit of `expanded`, so the world's search
/// credit pays for the coarse level too.
const PROBES_PER_NODE: u32 = 32;

/// A path from `from` to `to`, by legs through a corridor of chunks when the goal is farther
/// than a chunk. The answer is [`nav::find_path`]'s: a partial path when the goal is not reached,
/// and `None` only when `from` is not standable. When the coarse level cannot join the chunks the
/// plain search is used.
///
/// Each leg runs from one chunk's exit to the next chunk's, inside those two chunks only, so the
/// block search never floods the rooms a wall closes off, and the whole route costs a few
/// legs' nodes, not one huge search. The exits are the cells of each shared face that make the
/// trip shortest (`from` to the cell to `to`, by the plain heuristic).
pub fn find_route(w: &impl NavWorld, size: Size, moves: Moves, cost: impl Fn(Cell) -> Option<f32>, from: Cell, to: Cell, s: Search) -> Option<PathResult> {
    let near = (0..3).all(|i| (i64::from(from[i]) - i64::from(to[i])).abs() <= i64::from(SHORT));
    if near || !w.standable(size, from) {
        return nav::find_path(w, size, moves, cost, from, to, s);
    }
    let mut probes = 0;
    let Some(mut chunks) = corridor(w, size, moves, ChunkKey::of(from), ChunkKey::of(to), &mut probes) else {
        return nav::find_path(w, size, moves, cost, from, to, s);
    };
    chunks.reverse();
    let leg = Search { max_nodes: (s.max_nodes / 2).max(256), ..s };
    let budget = u64::from(s.max_nodes) * 2;
    let mut out = PathResult { cells: vec![from], partial: false, expanded: probes / PROBES_PER_NODE };
    let mut at = from;
    // the exits, in order, then the goal
    let mut stops: Vec<Option<Cell>> = Vec::new();
    for pair in chunks.windows(2) {
        match portal(w, size, moves, pair[0], pair[1], at, to, &mut probes) {
            Some((_, enter)) => {
                stops.push(Some(enter));
                at = enter;
            }
            // joined a moment ago and gone now (an edit): the plain search from here
            None => {
                stops.push(None);
                break;
            }
        }
    }
    out.expanded = probes / PROBES_PER_NODE;
    at = from;
    for stop in stops.into_iter().chain(std::iter::once(Some(to))) {
        let Some(goal) = stop else { break };
        let (c0, c1) = (ChunkKey::of(at), ChunkKey::of(goal));
        let r = nav::find_path(w, size, moves, |c| {
            let k = ChunkKey::of(c);
            if k == c0 || k == c1 { cost(c) } else { None }
        }, at, goal, leg)?;
        out.expanded = out.expanded.saturating_add(r.expanded);
        out.cells.extend(r.cells.iter().skip(1));
        if r.partial || u64::from(out.expanded) > budget {
            out.partial = true;
            return Some(out);
        }
        at = goal;
    }
    out.partial = at != to;
    if out.partial {
        // a leg was cut short by an edit: plain search from the last stop
        let rest = nav::find_path(w, size, moves, cost, at, to, leg)?;
        out.expanded = out.expanded.saturating_add(rest.expanded);
        out.cells.extend(rest.cells.iter().skip(1));
        out.partial = rest.partial;
    }
    Some(out)
}

/// The best way across the face from chunk `a` to its neighbour `b`: a standable cell of `a` and
/// the cell in `b` a legal move from it reaches, picked to shorten the trip `from` -> exit ->
/// `to`. `None` when there is no such move.
#[allow(clippy::too_many_arguments)]
fn portal(w: &impl NavWorld, size: Size, moves: Moves, a: ChunkKey, b: ChunkKey, from: Cell, to: Cell, probes: &mut u32) -> Option<(Cell, Cell)> {
    let flat = |p: Cell, q: Cell| {
        let (dx, dz) = ((i64::from(p[0]) - i64::from(q[0])).abs(), (i64::from(p[2]) - i64::from(q[2])).abs());
        dx.max(dz) * 2 + dx.min(dz) + (i64::from(p[1]) - i64::from(q[1])).abs()
    };
    let mut best: Option<(i64, Cell, Cell)> = None;
    let mut out = Vec::new();
    for c in face(a, b) {
        *probes = probes.saturating_add(1);
        if !firm(w, size, c) {
            continue;
        }
        nav::neighbours(w, size, moves, c, &mut out);
        let Some(&(n, _)) = out.iter().filter(|&&(n, _)| ChunkKey::of(n) == b && firm(w, size, n)).min_by_key(|&&(n, _)| flat(n, to)) else { continue };
        let score = flat(from, c) + flat(n, to);
        if best.is_none_or(|(s, ..)| score < s) {
            best = Some((score, c, n));
        }
    }
    best.map(|(_, c, n)| (c, n))
}

/// Is `c` a cell a body truly stands on: standable, with a solid block right under its middle?
/// `standable` also lets a wide body hang over a ledge by its edge, a cell nothing can walk to, and
/// a crossing must not be placed there.
fn firm(w: &impl NavWorld, size: Size, c: Cell) -> bool {
    w.standable(size, c) && w.solid([c[0], c[1] - 1, c[2]])
}

/// The cells of chunk `a` in the layer next to its neighbour `b`.
fn face(a: ChunkKey, b: ChunkKey) -> impl Iterator<Item = Cell> {
    let axis = (0..3).find(|&i| a.0[i] != b.0[i]).unwrap_or(0);
    let lo = a.origin();
    let edge = lo[axis] + if b.0[axis] > a.0[axis] { CHUNK - 1 } else { 0 };
    let (u, v) = match axis {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    (0..CHUNK).flat_map(move |i| {
        (0..CHUNK).map(move |j| {
            let mut c = lo;
            c[axis] = edge;
            c[u] += i;
            c[v] += j;
            c
        })
    })
}

/// The chunks from `a` to `b`, by A* over chunks joined by [`joined`], or `None` when they are
/// not (within [`MAX_COARSE`] expansions).
fn corridor(w: &impl NavWorld, size: Size, moves: Moves, a: ChunkKey, b: ChunkKey, probes: &mut u32) -> Option<Vec<ChunkKey>> {
    let dist = |p: ChunkKey, q: ChunkKey| (0..3).map(|i| (p.0[i] - q.0[i]).abs()).sum::<i32>();
    let mut best: HashMap<ChunkKey, i32> = HashMap::from([(a, 0)]);
    let mut parent: HashMap<ChunkKey, ChunkKey> = HashMap::new();
    let mut open = BinaryHeap::new();
    // the heap pops the greatest: negate, and break ties by the key so the answer is deterministic
    open.push((-dist(a, b), std::cmp::Reverse(a)));
    let mut memo: HashMap<(ChunkKey, ChunkKey), bool> = HashMap::new();
    let mut expanded = 0;
    while let Some((_, std::cmp::Reverse(at))) = open.pop() {
        if at == b {
            let mut out = vec![b];
            while let Some(&p) = parent.get(out.last()?) {
                out.push(p);
            }
            return Some(out);
        }
        expanded += 1;
        if expanded > MAX_COARSE {
            return None;
        }
        let g = best[&at];
        for d in [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [0, 1, 0], [0, -1, 0]] {
            let next = ChunkKey([at.0[0] + d[0], at.0[1] + d[1], at.0[2] + d[2]]);
            if best.get(&next).is_some_and(|&n| n <= g + 1) {
                continue;
            }
            let ok = *memo.entry((at, next)).or_insert_with(|| joined(w, size, moves, at, next, probes));
            if ok {
                best.insert(next, g + 1);
                parent.insert(next, at);
                open.push((-(g + 1 + dist(next, b)), std::cmp::Reverse(next)));
            }
        }
    }
    None
}

/// Does a body stand in `a` and move into the neighbouring chunk `b` from some cell? Counts the
/// cells asked in `probes`. Stops at the first such cell.
fn joined(w: &impl NavWorld, size: Size, moves: Moves, a: ChunkKey, b: ChunkKey, probes: &mut u32) -> bool {
    let mut out = Vec::new();
    for c in face(a, b) {
        *probes = probes.saturating_add(1);
        if !firm(w, size, c) {
            continue;
        }
        nav::neighbours(w, size, moves, c, &mut out);
        if out.iter().any(|&(n, _)| ChunkKey::of(n) == b) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::HashSet;

    /// Solid cells in a set, nothing else.
    struct Blocks(HashSet<Cell>);

    impl NavWorld for Blocks {
        fn solid(&self, c: Cell) -> bool {
            self.0.contains(&c)
        }
    }

    /// A floor at y -1 over `x` and `z` in -100..100, and a wall across z = 0 from x -100 to 59:
    /// 60 blocks of detour to the gap, the height of the body and more.
    fn walled() -> Blocks {
        let mut s = HashSet::new();
        for x in -100..100 {
            for z in -100..100 {
                s.insert([x, -1, z]);
            }
        }
        for x in -100..60 {
            for y in 0..12 {
                s.insert([x, y, 0]);
            }
        }
        Blocks(s)
    }

    fn unit(_: Cell) -> Option<f32> {
        Some(1.0)
    }

    fn at(r: &PathResult) -> Cell {
        *r.cells.last().unwrap()
    }

    #[test]
    fn a_route_round_a_wall_is_found_where_the_plain_search_runs_out() {
        let w = walled();
        let (from, to) = ([-40, 0, -30], [-40, 0, 30]);
        let s = Search { max_nodes: 1200, heuristic_weight: 1.2 };
        let plain = nav::find_path(&w, Size::PLAYER, Moves::PLAYER, unit, from, to, s).unwrap();
        assert!(plain.partial, "block A* alone floods behind the wall");
        let r = find_route(&w, Size::PLAYER, Moves::PLAYER, unit, from, to, s).unwrap();
        assert!(!r.partial && at(&r) == to, "the corridor reaches the goal: {} cells, partial {}", r.cells.len(), r.partial);
        assert!(r.cells.iter().any(|c| c[0] >= 60), "the route goes through the gap");
        assert!(r.expanded <= 2 * 1200 + 4096, "{}", r.expanded);
    }

    #[test]
    fn a_short_trip_is_the_plain_search() {
        let w = walled();
        let s = Search { max_nodes: 4096, heuristic_weight: 1.0 };
        let (from, to) = ([0, 0, 10], [20, 0, 25]);
        assert_eq!(
            find_route(&w, Size::PLAYER, Moves::PLAYER, unit, from, to, s),
            nav::find_path(&w, Size::PLAYER, Moves::PLAYER, unit, from, to, s)
        );
    }

    #[test]
    fn a_goal_walled_off_entirely_gives_a_partial_path_not_a_flood() {
        let mut w = walled();
        // close the gap: nothing joins the two halves
        for x in 60..100 {
            for y in 0..12 {
                w.0.insert([x, y, 0]);
            }
        }
        let s = Search { max_nodes: 4096, heuristic_weight: 1.2 };
        let r = find_route(&w, Size::PLAYER, Moves::PLAYER, unit, [-40, 0, -30], [-40, 0, 30], s).unwrap();
        assert!(r.partial);
        assert!(r.cells.iter().all(|c| c[2] < 0), "the path stays on its own side");
    }
}
