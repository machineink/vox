//! The dungeon's plan: rooms, corridors, floors and markers, from a seed and parameters, with no
//! blocks yet. Planned once, whole (a dungeon is a few hundred blocks across), then every chunk reads
//! it. The plan is checked for a way from the entrance to the goal that a player can walk (step up
//! one block, drop up to three) before it is accepted; a plan that fails is re-rolled from the seed
//! and the attempt number, and after the last attempt a straight line of rooms, which cannot fail,
//! is used. All integer arithmetic, so every machine plans the same dungeon.

use super::{DungeonParams, Layout, TemplatePools};
use crate::generator::marker::{Marker, MarkerKind};
use crate::generator::rng::Rng;
use crate::generator::template::{AnchorKind, Facing, Placement, Template, Transform};
use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;

/// The lowest a floor may be, in blocks: two blocks of rock under it, and the floor block.
pub const BASE_FLOOR: i32 = 3;
/// Most a floor may rise above [`BASE_FLOOR`].
pub const MAX_RISE: i32 = 6;
/// A corridor's height in blocks, and its width.
pub const CORRIDOR_H: i32 = 4;
/// Rock kept round the dungeon's edge, in blocks: nothing is carved nearer.
pub const MARGIN: i32 = 3;
/// A room's side, in blocks, when it is procedural.
const ROOM_MIN: i32 = 7;
const ROOM_MAX: i32 = 15;
/// The fallback's entrance room is this wide. The exit's volume (three across, five along its
/// plane's normal) goes west of the spawn at the room's middle, 2 blocks off at the nearest, and
/// must clear the west wall and the corner lights, which a 7-wide room cannot hold.
const ENTRANCE_WIDTH: i32 = 11;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomKind {
    Entrance,
    Normal,
    Goal,
}

/// Where a corridor meets a room: the doorway's cell and the way out of it (none for a
/// procedural room, which is open all through, so a corridor may start at its middle).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Port {
    pub at: [i32; 2],
    pub out: Option<[i32; 2]>,
}

#[derive(Clone, Debug)]
pub struct Room {
    pub id: usize,
    pub kind: RoomKind,
    /// Low corner and size on x and z.
    pub min: [i32; 2],
    pub size: [i32; 2],
    /// The standing level: the y of the cells a player's feet are in.
    pub floor: i32,
    /// Air above the floor, in blocks.
    pub height: i32,
    pub placement: Option<Placement>,
    pub ports: Vec<Port>,
}

impl Room {
    pub fn max(&self) -> [i32; 2] {
        [self.min[0] + self.size[0], self.min[1] + self.size[1]]
    }
    pub fn centre(&self) -> [i32; 2] {
        [
            self.min[0] + self.size[0] / 2,
            self.min[1] + self.size[1] / 2,
        ]
    }
    pub fn contains(&self, p: [i32; 2]) -> bool {
        p[0] >= self.min[0] && p[0] < self.max()[0] && p[1] >= self.min[1] && p[1] < self.max()[1]
    }
    /// Whether the room, grown by `by` blocks, holds `p`.
    fn near(&self, p: [i32; 2], by: i32) -> bool {
        p[0] >= self.min[0] - by
            && p[0] < self.max()[0] + by
            && p[1] >= self.min[1] - by
            && p[1] < self.max()[1] + by
    }
}

/// A corridor: the cells its middle line passes (x, z) and the standing level at each.
#[derive(Clone, Debug)]
pub struct Corridor {
    pub a: usize,
    pub b: usize,
    pub path: Vec<[i32; 2]>,
    pub ys: Vec<i32>,
}

/// A box of air, `min` inclusive and `max` exclusive (x, y, z).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AirBox {
    pub min: [i32; 3],
    pub max: [i32; 3],
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub size: [i32; 2],
    /// The rock's height: everything under it is rock but the air.
    pub top: i32,
    pub rooms: Vec<Room>,
    pub corridors: Vec<Corridor>,
    pub markers: Vec<Marker>,
    /// Which attempt made this plan (0 first); `attempts` means the fallback line.
    pub attempt: u32,
    /// Whether the walk check passed (always true for what [`plan`] returns).
    pub solved: bool,
}

fn step(f: Facing) -> [i32; 2] {
    match f {
        Facing::North => [0, -1],
        Facing::East => [1, 0],
        Facing::South => [0, 1],
        Facing::West => [-1, 0],
    }
}

impl Plan {
    /// The air of the whole dungeon as boxes: each room's volume and each corridor point's.
    pub fn air(&self) -> Vec<AirBox> {
        let mut out = Vec::new();
        for r in &self.rooms {
            out.push(AirBox {
                min: [r.min[0], r.floor, r.min[1]],
                max: [r.max()[0], r.floor + r.height, r.max()[1]],
            });
        }
        for c in &self.corridors {
            for (p, &y) in c.path.iter().zip(&c.ys) {
                out.push(AirBox {
                    min: [p[0] - 1, y, p[1] - 1],
                    max: [p[0] + 2, y + CORRIDOR_H, p[1] + 2],
                });
            }
        }
        out
    }

    /// The standable levels of every column (`z * size + x`), sorted: air with air above and no air
    /// below.
    fn floors(&self) -> Vec<Vec<i32>> {
        let [w, d] = self.size;
        let mut air: Vec<BTreeSet<i32>> = vec![BTreeSet::new(); (w * d) as usize];
        for b in self.air() {
            for z in b.min[2]..b.max[2] {
                for x in b.min[0]..b.max[0] {
                    air[(z * w + x) as usize].extend(b.min[1]..b.max[1]);
                }
            }
        }
        air.iter()
            .map(|ys| {
                ys.iter()
                    .copied()
                    .filter(|y| !ys.contains(&(y - 1)) && ys.contains(&(y + 1)))
                    .collect()
            })
            .collect()
    }

    /// Whether a player can walk from the entrance's spawn to inside the goal room: one block up or
    /// up to three down per step, over the floors the air gives.
    pub fn walkable(&self) -> bool {
        let [w, d] = self.size;
        let floors = self.floors();
        let (Some(entrance), Some(goal)) = (
            self.rooms.iter().find(|r| r.kind == RoomKind::Entrance),
            self.rooms.iter().find(|r| r.kind == RoomKind::Goal),
        ) else {
            return false;
        };
        let start = self
            .markers
            .iter()
            .find(|m| m.kind == MarkerKind::Spawn)
            .map_or(
                [entrance.centre()[0], entrance.floor, entrance.centre()[1]],
                |m| [m.at[0] as i32, m.at[1] as i32, m.at[2] as i32],
            );
        let mut seen: BTreeSet<[i32; 3]> = BTreeSet::new();
        let mut queue = VecDeque::from([start]);
        seen.insert(start);
        while let Some([x, y, z]) = queue.pop_front() {
            if goal.contains([x, z]) && y == goal.floor {
                return true;
            }
            for [dx, dz] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
                let (nx, nz) = (x + dx, z + dz);
                if nx < 0 || nz < 0 || nx >= w || nz >= d {
                    continue;
                }
                for &f in &floors[(nz * w + nx) as usize] {
                    if (-3..=1).contains(&(f - y)) && seen.insert([nx, f, nz]) {
                        queue.push_back([nx, f, nz]);
                    }
                }
            }
        }
        false
    }
}

/// The plan for `params` (already made sane): the first of `attempts` that passes the walk check,
/// else the straight line.
pub fn plan(params: &DungeonParams, pools: &TemplatePools) -> Plan {
    for attempt in 0..params.attempts {
        let mut rng = Rng::new(params.seed, attempt);
        if let Some(mut p) = attempt_plan(params, pools, &mut rng) {
            p.attempt = attempt;
            if p.walkable() {
                p.solved = true;
                return p;
            }
        }
    }
    let mut p = line_plan(params);
    p.attempt = params.attempts;
    p.solved = p.walkable();
    p
}

/// A candidate room before it has a floor: where, how big, and its template if it has one.
struct Cand {
    min: [i32; 2],
    size: [i32; 2],
    template: Option<(Arc<Template>, Transform)>,
}

/// A template that can be a room: a corridor or door anchor to join at, and a size that fits.
fn usable(t: &Template, params: &DungeonParams) -> bool {
    let [x, y, z] = t.spec.size;
    x <= 40
        && z <= 40
        && y <= 20
        && x >= 5
        && z >= 5
        && y >= 3
        && x + 2 * MARGIN < params.size[0]
        && z + 2 * MARGIN < params.size[1]
        && t.spec
            .anchors
            .iter()
            .any(|a| matches!(a.kind, AnchorKind::Corridor | AnchorKind::Door))
}

/// The pool template for room `kind` (`crypt_entrance` and so on), picked by the rng.
fn pick(
    pools: &TemplatePools,
    params: &DungeonParams,
    kind: RoomKind,
    rng: &mut Rng,
) -> Option<(Arc<Template>, Transform)> {
    let tag = match kind {
        RoomKind::Entrance => "entrance",
        RoomKind::Normal => "room",
        RoomKind::Goal => "goal",
    };
    let list: Vec<&Arc<Template>> = pools
        .tagged(&format!("{}_{tag}", params.pool))
        .iter()
        .filter(|t| usable(t, params))
        .collect();
    if list.is_empty() {
        return None;
    }
    let t = list[(rng.next() % list.len() as u64) as usize].clone();
    let tf = Transform {
        turns: (rng.next() % 4) as u8,
        mirror: rng.next() % 2 == 1,
    };
    Some((t, tf))
}

fn cand(
    kind: RoomKind,
    pools: &TemplatePools,
    params: &DungeonParams,
    rng: &mut Rng,
    room_w: i32,
    room_d: i32,
) -> Cand {
    match pick(pools, params, kind, rng) {
        Some((t, tf)) => {
            let s = tf.size(t.spec.size);
            Cand {
                min: [0, 0],
                size: [s[0], s[2]],
                template: Some((t, tf)),
            }
        }
        None => Cand {
            min: [0, 0],
            size: [room_w, room_d],
            template: None,
        },
    }
}

fn kind_of(i: usize, n: usize) -> RoomKind {
    if i == 0 {
        RoomKind::Entrance
    } else if i == n - 1 {
        RoomKind::Goal
    } else {
        RoomKind::Normal
    }
}

/// Rooms-and-corridors: rooms dropped at random without overlapping.
/// The candidate rooms and the edges between them (indices), as a layout makes them.
type Layout2 = (Vec<Cand>, Vec<(usize, usize)>);

fn layout_rooms(params: &DungeonParams, pools: &TemplatePools, rng: &mut Rng) -> Option<Layout2> {
    let n = usize::from(params.rooms);
    let [w, d] = params.size;
    let mut rooms: Vec<Cand> = Vec::new();
    for i in 0..n {
        let kind = kind_of(i, n);
        for _ in 0..30 {
            let (rw, rd) = (
                rng.range(ROOM_MIN, ROOM_MAX + 1),
                rng.range(ROOM_MIN, ROOM_MAX + 1),
            );
            let mut c = cand(kind, pools, params, rng, rw, rd);
            if c.size[0] + 2 * MARGIN > w || c.size[1] + 2 * MARGIN > d {
                continue;
            }
            c.min = [
                rng.range(MARGIN, w - MARGIN - c.size[0] + 1),
                rng.range(MARGIN, d - MARGIN - c.size[1] + 1),
            ];
            let gap = 5;
            let clash = rooms.iter().any(|o| {
                c.min[0] < o.min[0] + o.size[0] + gap
                    && o.min[0] < c.min[0] + c.size[0] + gap
                    && c.min[1] < o.min[1] + o.size[1] + gap
                    && o.min[1] < c.min[1] + c.size[1] + gap
            });
            if !clash {
                rooms.push(c);
                break;
            }
        }
    }
    if rooms.len() < 2 {
        return None;
    }
    // the last placed room is the goal: the kinds were chosen by index, so fix them to what was placed
    let centres: Vec<[i32; 2]> = rooms
        .iter()
        .map(|c| [c.min[0] + c.size[0] / 2, c.min[1] + c.size[1] / 2])
        .collect();
    Some((rooms, edges_by_distance(&centres, rng)))
}

fn dist(a: [i32; 2], b: [i32; 2]) -> i32 {
    (a[0] - b[0]).abs() + (a[1] - b[1]).abs()
}

/// A minimum spanning tree over the centres (Prim), then the shortest few non-tree pairs as loops.
fn edges_by_distance(centres: &[[i32; 2]], rng: &mut Rng) -> Vec<(usize, usize)> {
    let n = centres.len();
    let mut in_tree = vec![false; n];
    in_tree[0] = true;
    let mut edges = Vec::new();
    for _ in 1..n {
        let mut best: Option<(i32, usize, usize)> = None;
        for a in (0..n).filter(|&a| in_tree[a]) {
            for b in (0..n).filter(|&b| !in_tree[b]) {
                let d = dist(centres[a], centres[b]);
                if best.is_none_or(|(bd, ..)| d < bd) {
                    best = Some((d, a, b));
                }
            }
        }
        let (_, a, b) = best.expect("a node is outside the tree");
        in_tree[b] = true;
        edges.push((a, b));
    }
    let mut rest: Vec<(i32, usize, usize)> = (0..n)
        .flat_map(|a| (a + 1..n).map(move |b| (a, b)))
        .filter(|&(a, b)| !edges.contains(&(a, b)) && !edges.contains(&(b, a)))
        .map(|(a, b)| (dist(centres[a], centres[b]), a, b))
        .collect();
    rest.sort();
    let loops = (n / 4).max(1);
    for &(_, a, b) in rest
        .iter()
        .take(loops * 2)
        .filter(|_| rng.next().is_multiple_of(2))
        .take(loops)
    {
        edges.push((a, b));
    }
    edges
}

/// BSP: the area is split until it has enough leaves, each leaf holds one room, and sibling
/// subtrees are joined by their nearest pair of rooms.
fn layout_bsp(params: &DungeonParams, pools: &TemplatePools, rng: &mut Rng) -> Option<Layout2> {
    let n = usize::from(params.rooms);
    // a leaf is `[x0, z0, x1, z1]`
    let mut leaves: Vec<[i32; 4]> = vec![[
        MARGIN,
        MARGIN,
        params.size[0] - MARGIN,
        params.size[1] - MARGIN,
    ]];
    while leaves.len() < n {
        // the largest leaf that can still split
        let Some(i) = (0..leaves.len())
            .filter(|&i| leaf_splittable(leaves[i]))
            .max_by_key(|&i| (leaves[i][2] - leaves[i][0]) * (leaves[i][3] - leaves[i][1]))
        else {
            break;
        };
        let [x0, z0, x1, z1] = leaves[i];
        let wide = x1 - x0 >= z1 - z0;
        let (lo, hi) = if wide { (x0, x1) } else { (z0, z1) };
        let cut = rng
            .range(lo + (hi - lo) * 4 / 10, lo + (hi - lo) * 6 / 10 + 1)
            .clamp(lo + 12, hi - 12);
        let (a, b) = if wide {
            ([x0, z0, cut, z1], [cut, z0, x1, z1])
        } else {
            ([x0, z0, x1, cut], [x0, cut, x1, z1])
        };
        leaves[i] = a;
        leaves.push(b);
    }
    // order leaves by position (x then z), so the first is the entrance and the last the goal
    let mut order: Vec<usize> = (0..leaves.len()).collect();
    order.sort_by_key(|&i| (leaves[i][0], leaves[i][1]));
    let count = leaves.len();
    if count < 2 {
        return None;
    }
    let mut rooms = Vec::new();
    for (rank, &i) in order.iter().enumerate() {
        let [x0, z0, x1, z1] = leaves[i];
        let kind = kind_of(rank, count);
        let (fw, fd) = (x1 - x0 - 2, z1 - z0 - 2);
        let (cw, cd) = (
            rng.range(ROOM_MIN.min(fw), ROOM_MAX.min(fw) + 1),
            rng.range(ROOM_MIN.min(fd), ROOM_MAX.min(fd) + 1),
        );
        let c0 = cand(kind, pools, params, rng, cw, cd);
        let mut c = if c0.size[0] > fw || c0.size[1] > fd {
            Cand {
                min: [0, 0],
                size: [fw.min(ROOM_MAX), fd.min(ROOM_MAX)],
                template: None,
            }
        } else {
            c0
        };
        c.min = [
            rng.range(x0 + 1, x1 - 1 - c.size[0] + 1),
            rng.range(z0 + 1, z1 - 1 - c.size[1] + 1),
        ];
        rooms.push(c);
    }
    // joins: neighbouring leaves (touching along a cut) in rank order form a tree; add the nearest
    // touching pairs not yet joined as loops
    let rect = |r: usize| leaves[order[r]];
    let touching = |a: usize, b: usize| {
        let (p, q) = (rect(a), rect(b));
        (p[2] == q[0] || q[2] == p[0]) && p[1] < q[3] && q[1] < p[3]
            || (p[3] == q[1] || q[3] == p[1]) && p[0] < q[2] && q[0] < p[2]
    };
    let centres: Vec<[i32; 2]> = rooms
        .iter()
        .map(|c| [c.min[0] + c.size[0] / 2, c.min[1] + c.size[1] / 2])
        .collect();
    let mut edges = Vec::new();
    let mut joined = vec![false; count];
    joined[0] = true;
    for _ in 1..count {
        // nearest touching pair between the joined set and the rest
        let mut best: Option<(i32, usize, usize)> = None;
        for a in (0..count).filter(|&a| joined[a]) {
            for b in (0..count).filter(|&b| !joined[b] && touching(a, b)) {
                let d = dist(centres[a], centres[b]);
                if best.is_none_or(|(bd, ..)| d < bd) {
                    best = Some((d, a, b));
                }
            }
        }
        // a leaf with no touching joined neighbour (cannot happen in a BSP) falls back to nearest
        let (_, a, b) = best.or_else(|| {
            let mut f: Option<(i32, usize, usize)> = None;
            for a in (0..count).filter(|&a| joined[a]) {
                for b in (0..count).filter(|&b| !joined[b]) {
                    let d = dist(centres[a], centres[b]);
                    if f.is_none_or(|(bd, ..)| d < bd) {
                        f = Some((d, a, b));
                    }
                }
            }
            f
        })?;
        joined[b] = true;
        edges.push((a, b));
    }
    let mut extra: Vec<(i32, usize, usize)> = (0..count)
        .flat_map(|a| (a + 1..count).map(move |b| (a, b)))
        .filter(|&(a, b)| touching(a, b) && !edges.contains(&(a, b)) && !edges.contains(&(b, a)))
        .map(|(a, b)| (dist(centres[a], centres[b]), a, b))
        .collect();
    extra.sort();
    for &(_, a, b) in extra.iter().take((count / 4).max(1)) {
        edges.push((a, b));
    }
    Some((rooms, edges))
}

fn leaf_splittable(l: [i32; 4]) -> bool {
    (l[2] - l[0]).max(l[3] - l[1]) >= 24
}

/// A plan from one rng: layout, floors, rooms, corridors, markers. `None` when the layout cannot
/// be made or a tree corridor cannot be routed.
fn attempt_plan(params: &DungeonParams, pools: &TemplatePools, rng: &mut Rng) -> Option<Plan> {
    let (cands, edges) = match params.layout {
        Layout::Rooms => layout_rooms(params, pools, rng)?,
        Layout::Bsp => layout_bsp(params, pools, rng)?,
    };
    let n = cands.len();
    // floors by walking the tree from the entrance: each child's floor is near its parent's
    let mut floor = vec![BASE_FLOOR; n];
    let mut adj = vec![Vec::new(); n];
    for &(a, b) in &edges {
        adj[a].push(b);
        adj[b].push(a);
    }
    let mut seen = vec![false; n];
    seen[0] = true;
    let mut q = VecDeque::from([0usize]);
    while let Some(a) = q.pop_front() {
        for &b in &adj[a] {
            if !seen[b] {
                seen[b] = true;
                floor[b] = (floor[a] + rng.range(-2, 3)).clamp(BASE_FLOOR, BASE_FLOOR + MAX_RISE);
                q.push_back(b);
            }
        }
    }
    let rooms: Vec<Room> = cands
        .into_iter()
        .enumerate()
        .map(|(i, c)| make_room(i, n, c, floor[i], params))
        .collect();
    let mut corridors = Vec::new();
    // tree edges (the first n - 1) must route; the loops are dropped when they cannot
    for (k, &(a, b)) in edges.iter().enumerate() {
        match route(&rooms, a, b, rng.next().is_multiple_of(2), params) {
            Some(c) => corridors.push(c),
            None if k < n - 1 => return None,
            None => {}
        }
    }
    finish(params, rooms, corridors, rng)
}

fn make_room(i: usize, n: usize, c: Cand, floor: i32, params: &DungeonParams) -> Room {
    let kind = kind_of(i, n);
    let height = params.height;
    match c.template {
        None => Room {
            id: i,
            kind,
            min: c.min,
            size: c.size,
            floor,
            height,
            placement: None,
            ports: vec![Port {
                at: [c.min[0] + c.size[0] / 2, c.min[1] + c.size[1] / 2],
                out: None,
            }],
        },
        Some((t, tf)) => {
            let s = tf.size(t.spec.size);
            // the template's second layer (y 1) is where feet stand; its first is the floor
            let placement = Placement {
                template: t.clone(),
                at: [
                    i64::from(c.min[0]),
                    i64::from(floor) - 1,
                    i64::from(c.min[1]),
                ],
                transform: tf,
                swaps: vec![],
            };
            let ports = placement
                .anchors()
                .into_iter()
                .filter(|a| matches!(a.kind, AnchorKind::Corridor | AnchorKind::Door))
                .map(|a| Port {
                    at: [a.at[0] as i32, a.at[2] as i32],
                    out: Some(step(a.facing)),
                })
                .collect();
            Room {
                id: i,
                kind,
                min: c.min,
                size: [s[0], s[2]],
                floor,
                height: (s[1] - 1).max(params.height.min(s[1] - 1)),
                placement: Some(placement),
                ports,
            }
        }
    }
}

/// Routes a corridor between rooms `a` and `b`: from the port of each nearest the other, out of the
/// doorway, then in an L (x first or z first). Fails when it would pass another room, leave the
/// area, or cannot ramp between the floors at one block a step.
fn route(
    rooms: &[Room],
    a: usize,
    b: usize,
    x_first: bool,
    params: &DungeonParams,
) -> Option<Corridor> {
    // a doorway that faces away from the target would send the corridor back through its own room
    let near = |r: &Room, to: [i32; 2]| {
        *r.ports
            .iter()
            .min_by_key(|p| {
                dist(p.at, to)
                    + p.out.map_or(0, |o| {
                        if (to[0] - p.at[0]) * o[0] + (to[1] - p.at[1]) * o[1] < 0 {
                            1000
                        } else {
                            0
                        }
                    })
            })
            .expect("a room has a port")
    };
    let (pa, pb) = (
        near(&rooms[a], rooms[b].centre()),
        near(&rooms[b], rooms[a].centre()),
    );
    let mut pts = vec![pa.at];
    let stub = |p: Port| p.out.map(|o| [p.at[0] + 2 * o[0], p.at[1] + 2 * o[1]]);
    let (sa, sb) = (stub(pa), stub(pb));
    if let Some(o) = pa.out {
        pts.push([pa.at[0] + o[0], pa.at[1] + o[1]]);
    }
    let from = sa.unwrap_or(pa.at);
    let to = sb.unwrap_or(pb.at);
    let mut cur = from;
    let walk = |cur: &mut [i32; 2], target: [i32; 2], on_x: bool, pts: &mut Vec<[i32; 2]>| {
        let axis = usize::from(!on_x);
        while cur[axis] != target[axis] {
            cur[axis] += (target[axis] - cur[axis]).signum();
            pts.push(*cur);
        }
    };
    if pts.last() != Some(&from) {
        pts.push(from);
    }
    walk(&mut cur, to, x_first, &mut pts);
    walk(&mut cur, to, !x_first, &mut pts);
    if let Some(o) = pb.out {
        pts.push([pb.at[0] + o[0], pb.at[1] + o[1]]);
        pts.push(pb.at);
    }
    pts.dedup();
    let [w, d] = params.size;
    let ok = pts.iter().all(|p| {
        p[0] > MARGIN
            && p[1] > MARGIN
            && p[0] < w - MARGIN - 1
            && p[1] < d - MARGIN - 1
            && rooms
                .iter()
                .all(|r| r.id == a || r.id == b || !r.near(*p, 2))
    });
    // between its doorways a corridor stays out of its own rooms, or it would cut through them
    let last = pts.len() - 1;
    let through = pts.iter().enumerate().any(|(i, p)| {
        let own = |r: &Room, port: Port, end: bool| {
            port.out.is_some() && r.contains(*p) && !(if end { i == last } else { i == 0 })
        };
        own(&rooms[a], pa, false) || own(&rooms[b], pb, true)
    });
    if !ok || through {
        return None;
    }
    // the profile: flat inside a room, a ramp across the cells between (outside both rooms)
    let inside = |p: &[i32; 2]| -> Option<i32> {
        if rooms[a].contains(*p) {
            Some(rooms[a].floor)
        } else if rooms[b].contains(*p) {
            Some(rooms[b].floor)
        } else {
            None
        }
    };
    let (ya, yb) = (rooms[a].floor, rooms[b].floor);
    let first_out = pts.iter().position(|p| inside(p).is_none());
    let mut ys = vec![0; pts.len()];
    match first_out {
        None => {
            for (i, p) in pts.iter().enumerate() {
                ys[i] = inside(p).unwrap_or(ya);
            }
        }
        Some(s) => {
            let e = pts
                .iter()
                .rposition(|p| inside(p).is_none())
                .expect("one outside cell");
            let m = (e - s + 1) as i32;
            if (yb - ya).abs() > m {
                return None;
            }
            for (i, p) in pts.iter().enumerate() {
                ys[i] = match inside(p) {
                    Some(y) => y,
                    None => ya + (yb - ya) * (i - s + 1) as i32 / (m + 1),
                };
            }
            // a room's own floor on the near side: the profile starts at `a`'s level and ends at `b`'s
            if ys[0] != ya || ys[ys.len() - 1] != yb {
                return None;
            }
        }
    }
    if ys.windows(2).any(|w| (w[0] - w[1]).abs() > 1) {
        return None;
    }
    Some(Corridor {
        a,
        b,
        path: pts,
        ys,
    })
}

/// The markers, once the rooms and corridors stand: spawn, goal, lights, loot and mobs.
fn finish(
    params: &DungeonParams,
    rooms: Vec<Room>,
    corridors: Vec<Corridor>,
    rng: &mut Rng,
) -> Option<Plan> {
    let mut markers = Vec::new();
    for r in &rooms {
        let standing = |at: [i32; 2]| [i64::from(at[0]), i64::from(r.floor), i64::from(at[1])];
        let anchor = |kind: AnchorKind| {
            r.placement
                .as_ref()
                .and_then(|p| p.anchors().into_iter().find(|a| a.kind == kind))
        };
        let tag = format!("{}_room", params.pool);
        match r.kind {
            RoomKind::Entrance => {
                let (at, facing) = match anchor(AnchorKind::Spawn) {
                    Some(a) => ([a.at[0], a.at[1], a.at[2]], Some(a.facing)),
                    None => (standing(r.centre()), None),
                };
                markers.push(Marker {
                    kind: MarkerKind::Spawn,
                    at,
                    facing,
                    room: r.id as u32,
                    tag: "entrance".into(),
                });
            }
            RoomKind::Goal => {
                let at = anchor(AnchorKind::Spawn).map_or(standing(r.centre()), |a| a.at);
                markers.push(Marker {
                    kind: MarkerKind::Goal,
                    at,
                    facing: None,
                    room: r.id as u32,
                    tag: "altar".into(),
                });
            }
            RoomKind::Normal => {}
        }
        // lights in the corners of a procedural room (a template places its own)
        if r.placement.is_none() {
            for (cx, cz) in [
                (r.min[0], r.min[1]),
                (r.max()[0] - 1, r.min[1]),
                (r.min[0], r.max()[1] - 1),
                (r.max()[0] - 1, r.max()[1] - 1),
            ] {
                markers.push(Marker {
                    kind: MarkerKind::Light,
                    at: standing([cx, cz]),
                    facing: None,
                    room: r.id as u32,
                    tag: tag.clone(),
                });
            }
        }
        if r.kind != RoomKind::Entrance {
            // mobs and loot on the floor, off the middle (the altar's); a procedural room's corners
            // are its lights', but a template places its own
            // a template names its own spots with Spawn anchors; one with none (the crypt's hall)
            // would otherwise leave its room empty, so it is scattered like a procedural room
            let named: Vec<[i64; 3]> = r.placement.as_ref().map_or_else(Vec::new, |p| {
                p.anchors()
                    .into_iter()
                    .filter(|a| a.kind == AnchorKind::Spawn)
                    .map(|a| a.at)
                    .collect()
            });
            // the columns where the template has a block at feet or head height (the hall's
            // pillars): a mob or a chest there would stand inside stone. Empty for a procedural room.
            let solid: BTreeSet<(i64, i64)> = r.placement.as_ref().map_or_else(BTreeSet::new, |p| {
                p.template
                    .cells()
                    .into_iter()
                    .map(|(c, _)| p.world_cell(c))
                    .filter(|w| w[1] == i64::from(r.floor) || w[1] == i64::from(r.floor) + 1)
                    .map(|w| (w[0], w[2]))
                    .collect()
            });
            let scattered = named.is_empty();
            let spots: Vec<[i64; 3]> = if scattered {
                (0..3)
                    .filter_map(|_| {
                        // a few redraws when a draw lands in a block, so the count holds and the
                        // same seed still gives the same spots
                        (0..8).find_map(|_| {
                            let s = standing([
                                rng.range(r.min[0] + 1, r.max()[0] - 1),
                                rng.range(r.min[1] + 1, r.max()[1] - 1),
                            ]);
                            (!solid.contains(&(s[0], s[2]))).then_some(s)
                        })
                    })
                    .filter(|s| [s[0] as i32, s[2] as i32] != r.centre())
                    .collect()
            } else {
                named
            };
            for (i, at) in spots.into_iter().enumerate() {
                let kind = if r.kind == RoomKind::Goal || i % 3 != 2 {
                    MarkerKind::Mob
                } else {
                    MarkerKind::Loot
                };
                markers.push(Marker {
                    kind,
                    at,
                    facing: None,
                    room: r.id as u32,
                    tag: tag.clone(),
                });
            }
            // the corner chest only where the room was scattered: a template that names its own
            // spots has placed what it wants
            let corner = standing([r.min[0] + 1, r.min[1] + 1]);
            if r.kind == RoomKind::Normal && scattered && !solid.contains(&(corner[0], corner[2])) {
                let at = corner;
                markers.push(Marker {
                    kind: MarkerKind::Loot,
                    at,
                    facing: None,
                    room: r.id as u32,
                    tag: tag.clone(),
                });
            }
        }
    }
    let top = rooms.iter().map(|r| r.floor + r.height).max()? + 3;
    Some(Plan {
        size: params.size,
        top,
        rooms,
        corridors,
        markers,
        attempt: 0,
        solved: false,
    })
}

/// The fallback: procedural rooms in a straight row, each joined to the next by a level corridor.
/// The entrance room is wider than the rest so that the exit has room (`ENTRANCE_WIDTH`); without
/// that, a dungeon that fell back to the line had no way out but dying.
fn line_plan(params: &DungeonParams) -> Plan {
    let [w, d] = params.size;
    let (rw, gap) = (ROOM_MIN, 6);
    let extra = ENTRANCE_WIDTH - rw;
    let n = (((w - 2 * MARGIN - 2 - extra) / (rw + gap)).clamp(2, i32::from(params.rooms))) as usize;
    let rd = ROOM_MIN.min(d - 2 * MARGIN - 4);
    let z = (d - rd) / 2;
    let rooms: Vec<Room> = (0..n)
        .map(|i| {
            // the first room is `extra` wider, so the rest are slid east by as much
            let (width, x) = if i == 0 {
                (ENTRANCE_WIDTH, MARGIN + 1)
            } else {
                (rw, MARGIN + 1 + extra + i as i32 * (rw + gap))
            };
            let min = [x, z];
            Room {
                id: i,
                kind: kind_of(i, n),
                min,
                size: [width, rd],
                floor: BASE_FLOOR,
                height: params.height,
                placement: None,
                ports: vec![Port {
                    at: [min[0] + width / 2, min[1] + rd / 2],
                    out: None,
                }],
            }
        })
        .collect();
    let corridors = (0..n - 1)
        .filter_map(|i| route(&rooms, i, i + 1, true, params))
        .collect();
    let mut rng = Rng::new(params.seed, params.attempts);
    finish(params, rooms, corridors, &mut rng).unwrap_or(Plan {
        size: params.size,
        top: 12,
        rooms: vec![],
        corridors: vec![],
        markers: vec![],
        attempt: params.attempts,
        solved: false,
    })
}
