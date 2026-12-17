//! Moving a box (a player) through the blocks: it can't pass through solid blocks, and when
//! walking it steps up onto a block one high. Props add their own cells beside the blocks
//! ([`Occupancy`], [`with_props`]); the caller passes the combined test to [`Body::travel`].

use std::collections::BTreeSet;

use crate::entity::{PROP_CELL_BLOCKS, PROP_UNITS_PER_CELL, PROP_YAWS, prop_cell};
use crate::shape::{Box16, UNITS};
use crate::world::Cell;

use crate::{Scale, in_blocks};

const EPS: f32 = 1e-3;
/// [`UNITS`] as a float: a box's sixteenths become blocks by dividing by it.
const UNITS_F: f32 = UNITS as f32;
/// One full cube: the boxes of a solid whole cell.
const FULL_CUBE: &[Box16] = &[Box16::FULL];

/// The boxes of a whole cell: one full cube if `solid`, otherwise air (no boxes).
fn cube(solid: bool) -> Option<&'static [Box16]> {
    solid.then_some(FULL_CUBE)
}

/// A box's low and high corners in blocks, for the cell it sits in.
fn box_extent(cell: Cell, b: &Box16) -> ([f32; 3], [f32; 3]) {
    let at = |s: [u8; 3]| -> [f32; 3] { std::array::from_fn(|i| cell[i] as f32 + f32::from(s[i]) / UNITS_F) };
    (at(b.min()), at(b.max()))
}

/// Does the body (`lo` to `hi`, in blocks) overlap `b` in `cell`? A body whose top is exactly at
/// the box's low face counts as touching it, and one whose bottom is exactly at the high face
/// does not. That is the rule the whole-cell test always had: a cube is the cells from
/// `floor(lo)` to `floor(hi)`.
fn overlaps(lo: [f32; 3], hi: [f32; 3], cell: Cell, b: &Box16) -> bool {
    let (min, max) = box_extent(cell, b);
    (0..3).all(|i| lo[i] < max[i] && hi[i] >= min[i])
}

/// A player's sizes in a world's blocks (docs/design/world-block-size.md): the same in metres at
/// every [`Scale`], so a different number of blocks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Player {
    /// half the box's width, either side of the feet (0.3 m)
    pub half: f32,
    /// the box's height (1.8 m)
    pub height: f32,
    /// eye height above the feet (1.6 m)
    pub eyes: f32,
    /// what walking climbs without a jump (0.525 m)
    pub step_up: f32,
}

impl Player {
    /// A player's sizes at `scale`.
    pub const fn at(scale: Scale) -> Player {
        Player { half: scale.blocks(0.3), height: scale.blocks(1.8), eyes: scale.blocks(1.6), step_up: scale.blocks(0.525) }
    }

    /// A player's box with its feet at `pos`.
    pub const fn body(&self, pos: [f32; 3]) -> Body {
        Body { pos, half: self.half, height: self.height }
    }
}

// The constants below are a player at [`Scale::Quarter`] (the default worlds), for tests and
// tools; code that runs in a world asks [`Player::at`] with the world's scale.

/// A player's box: 0.6 m across (half of it either side of the feet) and 1.8 m tall, in blocks.
pub const PLAYER_HALF: f32 = in_blocks(0.3);
pub const PLAYER_HEIGHT: f32 = in_blocks(1.8);
/// Eye height above the feet, in blocks (1.6 m).
pub const EYES: f32 = in_blocks(1.6);
/// Walking climbs onto anything up to this high without a jump, in blocks: half a metre and
/// a little, so a half-metre step (two blocks) is walked up.
pub const STEP_UP: f32 = in_blocks(0.525);
/// Moves are cut into pieces this long so nothing tunnels through a block.
const PIECE: f32 = 0.25;
/// The most cells [`Body::overlapped`] lists. A box is a player's, a few cells across; the cap
/// only bites on a box given a huge size.
const MAX_OVERLAP: usize = 4096;

/// A player's box: `pos` is the middle of the feet; it reaches `half` either side in x and
/// z and `height` up. All in blocks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub pos: [f32; 3],
    pub half: f32,
    pub height: f32,
}

/// What a move ran into.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Contact {
    /// blocked along x, y, z
    pub hit: [bool; 3],
    /// standing on something (blocked while moving down)
    pub ground: bool,
    /// stepped up onto a block
    pub stepped: bool,
}

impl Body {
    fn lo_hi(&self, p: [f32; 3]) -> ([f32; 3], [f32; 3]) {
        (
            [p[0] - self.half, p[1], p[2] - self.half],
            [p[0] + self.half, p[1] + self.height, p[2] + self.half],
        )
    }

    /// Is the box at `p` inside any solid block?
    pub fn blocked(&self, solid: &impl Fn(Cell) -> bool, p: [f32; 3]) -> bool {
        self.blocked_in(&|c: Cell| cube(solid(c)), p)
    }

    /// Is the box at `p` inside any of the boxes `boxes` gives for its cells?
    fn blocked_in<'a>(&self, boxes: &impl Fn(Cell) -> Option<&'a [Box16]>, p: [f32; 3]) -> bool {
        let (lo, hi) = self.lo_hi(p);
        let a = lo.map(|v| v.floor() as i32);
        let b = hi.map(|v| v.floor() as i32);
        for x in a[0]..=b[0] {
            for y in a[1]..=b[1] {
                for z in a[2]..=b[2] {
                    let cell = [x, y, z];
                    if boxes(cell).is_some_and(|bs| bs.iter().any(|bx| overlaps(lo, hi, cell, bx))) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// How far the box can move along `axis` before a box stops it, in blocks: between 0 and
    /// `|d|` (`d`'s sign is the way). A box stops the move when the body overlaps it across the
    /// move and it lies ahead of the body's face. The stop is at the box's face, not the cell's,
    /// so a slab's top or a post's side is where a body meets it.
    fn reach<'a>(&self, boxes: &impl Fn(Cell) -> Option<&'a [Box16]>, axis: usize, d: f32) -> f32 {
        let (lo, hi) = self.lo_hi(self.pos);
        let (u, v) = match axis {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        // The cells the box can reach: its extent, widened along `axis` by the move and by EPS.
        // The EPS matters: a body a hair short of a face can round onto it in f32, so a box
        // just past the move must still be tested. Nothing is allocated: this is the hot path.
        let mut a = lo.map(|x| x.floor() as i32);
        let mut b = hi.map(|x| x.floor() as i32);
        a[axis] = (lo[axis] + d.min(0.0) - EPS).floor() as i32;
        b[axis] = (hi[axis] + d.max(0.0) + EPS).floor() as i32;
        let mut gap = d.abs();
        for x in a[0]..=b[0] {
            for y in a[1]..=b[1] {
                for z in a[2]..=b[2] {
                    let cell = [x, y, z];
                    let Some(bs) = boxes(cell) else { continue };
                    for bx in bs {
                        let (min, max) = box_extent(cell, bx);
                        // only a box the body overlaps across the move can stop it
                        if !(lo[u] < max[u] && hi[u] >= min[u] && lo[v] < max[v] && hi[v] >= min[v]) {
                            continue;
                        }
                        let to = if d > 0.0 {
                            if max[axis] <= lo[axis] {
                                continue;
                            }
                            min[axis] - EPS - hi[axis]
                        } else {
                            if min[axis] >= hi[axis] {
                                continue;
                            }
                            lo[axis] - max[axis] - EPS
                        };
                        // a box already overlapped gives a negative gap: no move at all
                        gap = gap.min(to.max(0.0));
                    }
                }
            }
        }
        gap
    }

    /// Move along one axis as far as possible; true if something was in the way. The move is
    /// cut into pieces of at most [`PIECE`], so a long move is checked as it goes.
    fn slide<'a>(&mut self, boxes: &impl Fn(Cell) -> Option<&'a [Box16]>, axis: usize, d: f32) -> bool {
        let mut left = d;
        while left.abs() > 0.0 {
            let piece = left.clamp(-PIECE, PIECE);
            left -= piece;
            let free = self.reach(boxes, axis, piece);
            self.pos[axis] += free * piece.signum();
            if free < piece.abs() {
                return true;
            }
        }
        false
    }

    /// Move by `delta`, x then z then y, against each cell's boxes: `boxes` gives a cell's boxes,
    /// and `None` or an empty slice is air. With `step_up`, a walk blocked by something up to
    /// `step_up` high climbs onto it instead.
    pub fn travel_shaped<'a>(
        &mut self,
        boxes: impl Fn(Cell) -> Option<&'a [Box16]>,
        delta: [f32; 3],
        step_up: f32,
    ) -> Contact {
        let mut c = Contact::default();
        let start = self.pos;
        let flat = [delta[0], delta[2]];
        let hit_x = self.slide(&boxes, 0, flat[0]);
        let hit_z = self.slide(&boxes, 2, flat[1]);
        if (hit_x || hit_z) && step_up > 0.0 && delta[1] <= 0.0 {
            // try again from higher up and keep it if it gets further
            let walked = self.pos;
            let mut up = *self;
            up.pos = start;
            if !up.slide(&boxes, 1, step_up) {
                let hx = up.slide(&boxes, 0, flat[0]);
                let hz = up.slide(&boxes, 2, flat[1]);
                let far = |p: [f32; 3]| (p[0] - start[0]).powi(2) + (p[2] - start[2]).powi(2);
                if far(up.pos) > far(walked) + 1e-6 {
                    up.slide(&boxes, 1, -step_up);
                    self.pos = up.pos;
                    c.stepped = true;
                    c.hit = [hx, false, hz];
                }
            }
            if !c.stepped {
                c.hit = [hit_x, false, hit_z];
            }
        } else {
            c.hit = [hit_x, false, hit_z];
        }
        c.hit[1] = self.slide(&boxes, 1, delta[1]);
        c.ground = c.hit[1] && delta[1] < 0.0;
        c
    }

    /// Move by `delta` against whole cells: each `solid` cell is one full cube. The same as
    /// [`Body::travel_shaped`] with cubes, so callers that only know solid cells keep working.
    pub fn travel(&mut self, solid: impl Fn(Cell) -> bool, delta: [f32; 3], step_up: f32) -> Contact {
        self.travel_shaped(|c: Cell| cube(solid(c)), delta, step_up)
    }

    /// A body that ends up inside solid boxes (a floor or a row built under its feet by a fill, a
    /// drag or a stamp, which the server accepts without looking at the builder's box) is lifted
    /// to the nearest height above them where it fits, at most `max_up` blocks. Without this it
    /// is stuck: [`Body::reach`] gives a box it already overlaps no room at all. Returns whether
    /// it moved. A body with no room above (a ceiling) stays where it is.
    pub fn pop_out<'a>(&mut self, boxes: impl Fn(Cell) -> Option<&'a [Box16]>, max_up: f32) -> bool {
        if !self.blocked_in(&boxes, self.pos) {
            return false;
        }
        let (lo, hi) = self.lo_hi(self.pos);
        let a = lo.map(|v| v.floor() as i32);
        let b = hi.map(|v| v.floor() as i32);
        // the heights the feet could rest at: on top of a box the body overlaps now
        let mut tops = Vec::new();
        for x in a[0]..=b[0] {
            for y in a[1]..=b[1] {
                for z in a[2]..=b[2] {
                    let cell = [x, y, z];
                    for bx in boxes(cell).into_iter().flatten() {
                        if overlaps(lo, hi, cell, bx) {
                            tops.push(box_extent(cell, bx).1[1] + EPS);
                        }
                    }
                }
            }
        }
        tops.sort_by(f32::total_cmp);
        for y in tops {
            if y - self.pos[1] > max_up {
                break;
            }
            let at = [self.pos[0], y, self.pos[2]];
            if !self.blocked_in(&boxes, at) {
                self.pos = at;
                return true;
            }
        }
        false
    }

    /// Is there ground just under the feet?
    pub fn on_ground(&self, solid: impl Fn(Cell) -> bool) -> bool {
        self.on_ground_shaped(|c: Cell| cube(solid(c)))
    }

    /// [`Body::on_ground`] against each cell's boxes, so a slab under the feet is ground.
    pub fn on_ground_shaped<'a>(&self, boxes: impl Fn(Cell) -> Option<&'a [Box16]>) -> bool {
        let p = [self.pos[0], self.pos[1] - 2.0 * EPS, self.pos[2]];
        self.blocked_in(&boxes, p)
    }

    /// The cells the box overlaps at its current position: the cells [`Body::blocked`] tests,
    /// capped at [`MAX_OVERLAP`].
    pub fn overlapped(&self) -> Vec<Cell> {
        let (lo, hi) = self.lo_hi(self.pos);
        let a = lo.map(|v| v.floor() as i32);
        let b = hi.map(|v| v.floor() as i32);
        let mut out = Vec::new();
        for x in a[0]..=b[0] {
            for y in a[1]..=b[1] {
                for z in a[2]..=b[2] {
                    if out.len() == MAX_OVERLAP {
                        return out;
                    }
                    out.push([x, y, z]);
                }
            }
        }
        out
    }

    /// `solid`, except that a cell `soft` marks (a trunk, a solid plant cell) is open while the
    /// box overlaps it. A body that starts inside one (after a spawn, a portal arrival or a
    /// teleport) can walk out of it; once it has left, the cell blocks again. The overlap is
    /// taken when this is called, so use the result for one [`Body::travel`] and then call
    /// it again.
    pub fn escaping<'a, S, T>(&self, solid: S, soft: T) -> impl Fn(Cell) -> bool + use<'a, S, T>
    where
        S: Fn(Cell) -> bool + 'a,
        T: Fn(Cell) -> bool + 'a,
    {
        let inside = self.overlapped();
        move |c| solid(c) && !(soft(c) && inside.contains(&c))
    }

    /// The speed factor for the cells the box overlaps: the smallest `soft_factor` among them,
    /// 1.0 where none has one. Factors are clamped to 0.05..=1.0; a NaN or infinite one counts
    /// as 1.0, so bad data can't stop a player or hide a real factor.
    pub fn slow(&self, soft_factor: impl Fn(Cell) -> f32) -> f32 {
        self.overlapped().into_iter().fold(1.0, |m, c| {
            let f = soft_factor(c);
            m.min(if f.is_finite() { f.clamp(0.05, 1.0) } else { 1.0 })
        })
    }
}

/// The cells props block, beside the blocks. Built from the props in a zone, so the server and
/// the client (prediction) derive the same set from the same instances.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Occupancy {
    cells: BTreeSet<Cell>,
}

impl Occupancy {
    pub fn contains(&self, c: Cell) -> bool {
        self.cells.contains(&c)
    }

    pub fn len(&self) -> usize {
        self.cells.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// Blocks the cells of a prop at `at` (5 cm units), turned by `yaw` (15 degree steps).
    pub fn add_prop(&mut self, at: [i32; 3], yaw: u8, footprint: &[[i16; 2]], height: u8) {
        self.cells.extend(prop_footprint_cells(at, yaw, footprint, height));
    }

    /// Adds cells (the server's or a client's own, from data it already holds).
    pub fn extend(&mut self, cells: impl IntoIterator<Item = Cell>) {
        self.cells.extend(cells);
    }

    /// Removes cells; ones not present are ignored.
    pub fn remove_all(&mut self, cells: impl IntoIterator<Item = Cell>) {
        for c in cells {
            self.cells.remove(&c);
        }
    }
}

/// A prop's yaw (15 degree steps) to the nearest quarter turn; a half turn rounds up.
fn quarter_turns(yaw: u8) -> i32 {
    (((yaw % PROP_YAWS) as i32 + 3) / 6) % 4
}

/// `(x, z)` turned by `turns` quarter turns: each maps (x, z) to (z, -x), the same turn as a
/// rotation of +90 degrees about +y.
fn turned(x: i32, z: i32, turns: i32) -> (i32, i32) {
    (0..turns).fold((x, z), |(x, z), _| (z, -x))
}

/// The cells one prop blocks: its footprint, turned by `yaw` to the nearest quarter turn, and
/// `height` up from the block the pivot `at` is in ([`prop_cell`]).
///
/// The footprint and height are in a prop's half-metre cells (`vox-art` draws props on that
/// grid; see [`PROP_CELL_BLOCKS`]). The footprint is relative to the half-metre cell the pivot
/// is in, so a prop covers the same ground at any block size; each of its cells covers
/// [`PROP_CELL_BLOCKS`] × [`PROP_CELL_BLOCKS`] blocks, and its height that many blocks for each
/// half-metre. Cells that would overflow are left out (positions come from the network).
pub fn prop_footprint_cells(at: [i32; 3], yaw: u8, footprint: &[[i16; 2]], height: u8) -> Vec<Cell> {
    prop_layers(at, yaw, footprint, i32::from(height) * PROP_CELL_BLOCKS)
}

/// The blocks a prop's footprint covers in the layer its pivot stands in: what it rests on is
/// the layer below these, what it hangs from the layer above its top.
pub fn prop_base_cells(at: [i32; 3], yaw: u8, footprint: &[[i16; 2]]) -> Vec<Cell> {
    prop_layers(at, yaw, footprint, 1)
}

/// The block just behind the pivot's block, turned with the prop: a wall prop's pivot is its
/// back, so this is the wall.
pub fn prop_behind_cell(at: [i32; 3], yaw: u8) -> Option<Cell> {
    let pivot = prop_cell(at);
    let (x, z) = turned(0, 1, quarter_turns(yaw));
    Some([pivot[0].checked_add(x)?, pivot[1], pivot[2].checked_add(z)?])
}

/// The footprint's blocks in `layers` layers up from the pivot's block.
fn prop_layers(at: [i32; 3], yaw: u8, footprint: &[[i16; 2]], layers: i32) -> Vec<Cell> {
    let floor = prop_cell(at)[1];
    // the half-metre cell the pivot is in, along x and z
    let (hx, hz) = (at[0].div_euclid(PROP_UNITS_PER_CELL), at[2].div_euclid(PROP_UNITS_PER_CELL));
    let turns = quarter_turns(yaw);
    let n = PROP_CELL_BLOCKS;
    let mut out = Vec::with_capacity(footprint.len() * (n * n * layers.max(0)) as usize);
    for &[dx, dz] in footprint {
        let (x, z) = turned(i32::from(dx), i32::from(dz), turns);
        // the cell's first block along x and z
        let corner = |h: i32, d: i32| h.checked_add(d)?.checked_mul(n);
        let (Some(bx), Some(bz)) = (corner(hx, x), corner(hz, z)) else { continue };
        for k in 0..layers {
            let Some(cy) = floor.checked_add(k) else { break };
            for i in 0..n {
                for j in 0..n {
                    let (Some(cx), Some(cz)) = (bx.checked_add(i), bz.checked_add(j)) else { continue };
                    out.push([cx, cy, cz]);
                }
            }
        }
    }
    out
}

/// `blocks` with the props' cells added: a test for what a body is stopped by.
pub fn with_props<'a>(blocks: impl Fn(Cell) -> bool + 'a, props: &'a Occupancy) -> impl Fn(Cell) -> bool + 'a {
    move |c| blocks(c) || props.contains(c)
}

/// A horizontal push, in blocks a second, that moves `me` away from `other` when their boxes
/// overlap by more than `dead_zone` (blocks).
///
/// Positions are in blocks; `radius` is the sum of the two half widths, also in blocks. The push
/// is zero when the two are `radius - dead_zone` or more apart horizontally, more than a body's
/// height apart vertically, or when any input is not finite. Its size is `max_speed` times how
/// far inside that edge they are, over the width of the push band (`radius - dead_zone`): full
/// speed on top of each other, falling to zero at the edge, so it never jumps.
///
/// It is a velocity, not a constraint: add it to the walk (times the frame's time) and send the
/// result through [`Body::travel`], so solid cells and step-up still hold. Nothing it does can
/// pin a body, so two players can't trap each other with it. Exactly on top of each other the
/// two push apart along x: `tie` pushes along -x, and the other body (`tie` false) along +x,
/// so the same two positions always give the same answer. `height` is a body's height in blocks
/// ([`Player::height`]): bodies further apart vertically do not push.
pub fn push_apart(me: [f32; 3], other: [f32; 3], radius: f32, dead_zone: f32, max_speed: f32, tie: bool, height: f32) -> [f32; 2] {
    let finite = me.iter().chain(&other).all(|v| v.is_finite())
        && [radius, dead_zone, max_speed].iter().all(|v| v.is_finite());
    if !finite || radius <= 0.0 || max_speed <= 0.0 || (me[1] - other[1]).abs() > height {
        return [0.0, 0.0];
    }
    let (dx, dz) = (me[0] - other[0], me[2] - other[2]);
    let dist = (dx * dx + dz * dz).sqrt();
    if dist >= radius - dead_zone {
        return [0.0, 0.0];
    }
    let (ux, uz) = if dist < 1e-4 {
        (if tie { -1.0 } else { 1.0 }, 0.0)
    } else {
        (dx / dist, dz / dist)
    };
    // `band` is positive here: `dist` is below it, and it is checked above
    let band = radius - dead_zone;
    let speed = max_speed * ((band - dist) / band).clamp(0.0, 1.0);
    [ux * speed, uz * speed]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::{Facing, Hinge, Shape};
    use crate::world::{Bounds, World};

    #[test]
    fn a_player_is_the_same_in_metres_at_both_scales() {
        let (q, h) = (Player::at(Scale::Quarter), Player::at(Scale::Half));
        assert_eq!((q.half, q.height, q.eyes, q.step_up), (PLAYER_HALF, PLAYER_HEIGHT, EYES, STEP_UP));
        assert_eq!((h.half * 2.0, h.height * 2.0, h.eyes * 2.0, h.step_up * 2.0), (q.half, q.height, q.eyes, q.step_up));
        // half-metre blocks: a one-block step is walked up, a two-block one is not
        let step = |c: Cell| c[1] < 0 || (c[0] >= 2 && c[1] < 1);
        let mut b = h.body([0.5, 0.0, 0.5]);
        for _ in 0..30 {
            b.travel(step, [0.1, 0.0, 0.0], h.step_up);
        }
        assert!(b.pos[1] >= 1.0 && b.pos[0] > 2.0, "{:?}", b.pos);
        let wall = |c: Cell| c[1] < 0 || (c[0] >= 2 && c[1] < 2);
        let mut b = h.body([0.5, 0.0, 0.5]);
        for _ in 0..30 {
            b.travel(wall, [0.1, 0.0, 0.0], h.step_up);
        }
        assert!(b.pos[0] < 2.0, "{:?}", b.pos);
    }

    /// The blocks of the half-metre cell (`cx`, `cz`) for `height` half-metres up from layer 0.
    fn cell_blocks(cx: i32, cz: i32, height: i32) -> Vec<Cell> {
        let n = PROP_CELL_BLOCKS;
        let mut out = Vec::new();
        for y in 0..height * n {
            for x in cx * n..(cx + 1) * n {
                for z in cz * n..(cz + 1) * n {
                    out.push([x, y, z]);
                }
            }
        }
        out
    }

    #[test]
    fn prop_cells_turn_with_yaw() {
        let fp = [[0, 0], [1, 0]];
        let cells = |yaw| {
            let mut o = Occupancy::default();
            o.add_prop([0, 0, 0], yaw, &fp, 2);
            o
        };
        // each half-metre cell is PROP_CELL_BLOCKS blocks square and, per half-metre of height,
        // PROP_CELL_BLOCKS blocks tall
        let per_cell = (PROP_CELL_BLOCKS * PROP_CELL_BLOCKS * 2 * PROP_CELL_BLOCKS) as usize;
        let flat = cells(0);
        assert_eq!(flat.len(), 2 * per_cell);
        for c in cell_blocks(0, 0, 2).into_iter().chain(cell_blocks(1, 0, 2)) {
            assert!(flat.contains(c), "{c:?}");
        }
        // 6 steps of 15 degrees is a quarter turn: the cell at (1, 0) moves to (0, -1)
        let quarter = cells(6);
        assert_eq!(quarter.len(), 2 * per_cell);
        for c in cell_blocks(0, 0, 2).into_iter().chain(cell_blocks(0, -1, 2)) {
            assert!(quarter.contains(c), "{c:?}");
        }
        for c in cell_blocks(1, 0, 2) {
            assert!(!quarter.contains(c), "{c:?}");
        }
    }

    #[test]
    fn body_stops_against_a_prop_cell() {
        let mut props = Occupancy::default();
        // a prop whose footprint is the half-metre cell one over from the origin's: its blocks
        // start PROP_CELL_BLOCKS blocks along x
        props.add_prop([PROP_UNITS_PER_CELL, 0, 0], 0, &[[0, 0]], 2);
        let face = PROP_CELL_BLOCKS as f32;
        let none = |_: Cell| false;
        let solid = with_props(none, &props);
        let mut b = Body { pos: [0.5, 0.0, 0.5], half: PLAYER_HALF, height: PLAYER_HEIGHT };
        let c = b.travel(&solid, [3.0, 0.0, 0.0], 0.0);
        assert!(c.hit[0], "{c:?}");
        let stop = face - PLAYER_HALF;
        assert!(b.pos[0] > stop - 0.05 && b.pos[0] < stop + 0.01, "{:?}", b.pos);
    }

    fn world() -> World {
        let mut w = World::new(Bounds::default(), 4);
        for x in -10..10 {
            for z in -10..10 {
                w.set([x, -1, z], 1);
            }
        }
        // a one-high platform from x = 3, a three-high wall at z = 3
        for x in 3..10 {
            for z in -10..3 {
                w.set([x, 0, z], 1);
            }
        }
        for x in -10..10 {
            for y in 0..3 {
                w.set([x, y, 3], 1);
            }
        }
        w
    }

    fn player() -> Body {
        Body { pos: [0.5, 0.0, 0.5], half: 0.3, height: 3.6 }
    }

    #[test]
    fn falls_onto_the_floor() {
        let w = world();
        let mut b = player();
        b.pos[1] = 5.0;
        let c = b.travel(|p| w.solid(p), [0.0, -10.0, 0.0], 0.0);
        assert!(c.ground);
        assert!(b.pos[1].abs() < 0.01, "{:?}", b.pos);
        assert!(b.on_ground(|p| w.solid(p)));
    }

    #[test]
    fn walls_stop_and_slide() {
        let w = world();
        let mut b = player();
        let c = b.travel(|p| w.solid(p), [0.0, 0.0, 5.0], 1.0);
        assert!(c.hit[2]);
        assert!(b.pos[2] < 3.0 - 0.3 + 0.01 && b.pos[2] > 2.6, "{:?}", b.pos);
        // walking diagonally into the wall still moves along it
        let c = b.travel(|p| w.solid(p), [-1.0, 0.0, 1.0], 1.0);
        assert!(c.hit[2] && !c.hit[0]);
        assert!((b.pos[0] - -0.5).abs() < 1e-4);
    }

    #[test]
    fn steps_up_one_block() {
        let w = world();
        let mut b = player();
        let c = b.travel(|p| w.solid(p), [4.0, 0.0, 0.0], 1.05);
        assert!(c.stepped, "{c:?}");
        assert!(b.pos[0] > 4.0, "{:?}", b.pos);
        assert!((b.pos[1] - 1.0).abs() < 0.01, "{:?}", b.pos);
        // but not without step_up
        let mut b = player();
        b.travel(|p| w.solid(p), [4.0, 0.0, 0.0], 0.0);
        assert!(b.pos[0] < 3.0);
    }

    #[test]
    fn does_not_climb_walls() {
        let w = world();
        let mut b = player();
        b.travel(|p| w.solid(p), [0.0, 0.0, 5.0], 1.05);
        assert!(b.pos[1].abs() < 0.01);
        assert!(b.pos[2] < 3.0);
    }

    #[test]
    fn a_body_with_a_floor_built_under_its_feet_is_lifted_onto_it() {
        let mut w = world();
        let mut b = player();
        b.pos = [0.5, 0.0, 0.5];
        // a one-thick floor built through the body's feet, as a fill under the builder does
        for x in -3..=3 {
            for z in -3..=3 {
                w.set([x, 0, z], 1);
            }
        }
        assert!(b.blocked(&|c| w.solid(c), b.pos));
        assert!(b.pop_out(|c| cube(w.solid(c)), 8.0));
        assert!(!b.blocked(&|c| w.solid(c), b.pos));
        assert!(b.pos[1] >= 1.0 && b.pos[1] < 1.01, "{:?}", b.pos);
        // and it is no longer stuck: it can walk
        let c = b.travel(|p| w.solid(p), [1.0, 0.0, 0.0], 0.0);
        assert!(!c.hit[0] && b.pos[0] > 1.0, "{:?}", b.pos);
    }

    #[test]
    fn a_body_walled_in_with_no_room_above_stays_put() {
        let mut w = world();
        let mut b = player();
        b.pos = [0.5, 0.0, 0.5];
        for y in 0..40 {
            w.set([0, y, 0], 1);
        }
        let before = b.pos;
        assert!(!b.pop_out(|c| cube(w.solid(c)), 4.0));
        assert_eq!(b.pos, before);
    }

    #[test]
    fn head_bumps_ceiling() {
        let mut w = world();
        w.set([0, 4, 0], 1);
        let mut b = player();
        let c = b.travel(|p| w.solid(p), [0.0, 2.0, 0.0], 0.0);
        assert!(c.hit[1] && !c.ground);
        assert!(b.pos[1] + 3.6 <= 4.0 && b.pos[1] > 0.3, "{:?}", b.pos);
    }

    /// The floor: every cell below y 0 is a full cube.
    fn on_floor(c: Cell) -> bool {
        c[1] < 0
    }

    #[test]
    fn a_body_walks_onto_a_bottom_slab_without_a_jump() {
        // a bottom slab (y 0 to 0.5) in the cell at x 2, on the floor
        let slab = Shape::slab(false);
        let at = |c: Cell| -> Option<&[Box16]> {
            if c == [2, 0, 0] { Some(slab.boxes()) } else { cube(on_floor(c)) }
        };
        let mut b = Body { pos: [0.5, 0.0, 0.5], half: PLAYER_HALF, height: PLAYER_HEIGHT };
        let c = b.travel_shaped(at, [2.0, 0.0, 0.0], STEP_UP);
        assert!(c.stepped, "{c:?}");
        assert!(b.pos[0] > 2.4, "{:?}", b.pos);
        assert!((b.pos[1] - 0.5).abs() < 0.01, "{:?}", b.pos);
        assert!(b.on_ground_shaped(at));
        // without step-up the slab's side stops the body where it is drawn
        let mut b = Body { pos: [0.5, 0.0, 0.5], half: PLAYER_HALF, height: PLAYER_HEIGHT };
        let c = b.travel_shaped(at, [2.0, 0.0, 0.0], 0.0);
        assert!(c.hit[0], "{c:?}");
        assert!((b.pos[0] - (2.0 - PLAYER_HALF)).abs() < 0.01, "{:?}", b.pos);
    }

    #[test]
    fn a_body_walks_up_a_run_of_stairs() {
        // stairs rising toward +x: the stair in the cell at x k sits at height k, on full cubes,
        // so each step is half a block above the one before
        let stairs = Shape::stairs(Facing::West, false);
        let stair = stairs.boxes();
        let at = |c: Cell| -> Option<&[Box16]> {
            if on_floor(c) {
                return cube(true);
            }
            if c[2] != 0 || !(1..=4).contains(&c[0]) {
                return None;
            }
            if c[1] == c[0] {
                Some(stair)
            } else {
                cube(c[1] < c[0])
            }
        };
        // the body is 2.4 blocks wide, so it starts well short of the first stair
        let mut b = Body { pos: [-2.5, 0.0, 0.5], half: PLAYER_HALF, height: PLAYER_HEIGHT };
        let mut climbed = 0;
        for _ in 0..400 {
            if b.pos[0] > 3.5 {
                break;
            }
            climbed += usize::from(b.travel_shaped(at, [0.05, 0.0, 0.0], STEP_UP).stepped);
        }
        assert!(b.pos[0] > 3.5, "{:?}", b.pos);
        assert!(b.pos[1] > 3.0, "{:?}", b.pos);
        assert!(climbed >= 2, "{climbed}");
    }

    #[test]
    fn a_top_slab_stops_the_head_at_its_underside() {
        // a top slab (y 4.5 to 5) over the cell at x 0, z 0; the cells below it are air
        let ceiling = Shape::slab(true);
        let at = |c: Cell| -> Option<&[Box16]> {
            if c == [0, 4, 0] { Some(ceiling.boxes()) } else { cube(on_floor(c)) }
        };
        let mut b = Body { pos: [0.5, 0.0, 0.5], half: PLAYER_HALF, height: 3.6 };
        let c = b.travel_shaped(at, [0.0, 2.0, 0.0], 0.0);
        assert!(c.hit[1] && !c.ground, "{c:?}");
        // the slab's underside is at 4.5, so the head stops there, not at the cell's face at 4
        assert!(b.pos[1] + 3.6 <= 4.5 && b.pos[1] > 0.85, "{:?}", b.pos);
    }

    #[test]
    fn a_top_slab_with_less_room_than_the_body_blocks_walking_under_it() {
        // a top slab at y 3.5 to 4 over x 0 to 1: 3.5 blocks of room under it, less than the
        // body's 3.6, so the body cannot pass under it even by stepping up
        let ceiling = Shape::slab(true);
        let at = |c: Cell| -> Option<&[Box16]> {
            if c == [0, 3, 0] { Some(ceiling.boxes()) } else { cube(on_floor(c)) }
        };
        let mut b = Body { pos: [-2.5, 0.0, 0.5], half: PLAYER_HALF, height: 3.6 };
        let c = b.travel_shaped(at, [5.0, 0.0, 0.0], STEP_UP);
        assert!(c.hit[0], "{c:?}");
        assert!((b.pos[0] - (0.0 - PLAYER_HALF)).abs() < 0.01, "{:?}", b.pos);
    }

    #[test]
    fn a_fence_post_is_stepped_over_and_a_stack_of_three_stops_the_walk() {
        let post = Shape::fence_post();
        let pb = post.boxes();
        // one post in the cell at x 3, then a stack of three in the same column
        let single = |c: Cell| -> Option<&[Box16]> {
            if c == [3, 0, 0] { Some(pb) } else { cube(on_floor(c)) }
        };
        let stack = |c: Cell| -> Option<&[Box16]> {
            if c[0] == 3 && c[2] == 0 && (0..3).contains(&c[1]) {
                Some(pb)
            } else {
                cube(on_floor(c))
            }
        };
        // a post is one block (2.1 blocks of step-up clears it)
        let mut b = Body { pos: [0.5, 0.0, 0.5], half: PLAYER_HALF, height: PLAYER_HEIGHT };
        let c = b.travel_shaped(single, [6.0, 0.0, 0.0], STEP_UP);
        assert!(c.stepped, "{c:?}");
        assert!(b.pos[0] > 6.0, "{:?}", b.pos);
        assert!(b.pos[1] < 0.01, "{:?}", b.pos);
        // three posts stacked are 3 blocks tall, over the step-up: the body's side meets them
        let mut b = Body { pos: [0.5, 0.0, 0.5], half: PLAYER_HALF, height: PLAYER_HEIGHT };
        let c = b.travel_shaped(stack, [4.0, 0.0, 0.0], STEP_UP);
        assert!(c.hit[0] && !c.stepped, "{c:?}");
        let stop = 3.0 + 6.0 / 16.0 - PLAYER_HALF;
        assert!((b.pos[0] - stop).abs() < 0.01, "{:?}", b.pos);
        assert!(b.pos[1].abs() < 1e-6, "{:?}", b.pos);
    }

    /// Walks a body from z -1.5 to z 1.5 through the door cell at the origin, whose boxes are
    /// `door`. No step-up, so the door alone decides.
    fn walk_through(door: &[Box16]) -> (Body, Contact) {
        // a narrow body (0.3 blocks each side) so it fits in one cell beside the open panel
        let at = |c: Cell| -> Option<&[Box16]> {
            if c == [0, 0, 0] { Some(door) } else { cube(on_floor(c)) }
        };
        let mut b = Body { pos: [0.5, 0.0, -1.5], half: 0.3, height: PLAYER_HEIGHT };
        let c = b.travel_shaped(at, [0.0, 0.0, 3.0], 0.0);
        (b, c)
    }

    #[test]
    fn a_shut_door_blocks_its_thin_edge_and_an_open_one_lets_the_body_through() {
        // facing north, shut: the panel is the 3/16 at the north edge (z 0 to 3/16)
        let shut = Shape::door(Facing::North, Hinge::Low, false);
        let (b, c) = walk_through(shut.boxes());
        assert!(c.hit[2], "{c:?}");
        assert!(b.pos[2] < -0.29 && b.pos[2] > -0.31, "{:?}", b.pos);
        // open, it lies along the hinge's side (x 0 to 3/16): a body at the middle passes
        let open = Shape::door(Facing::North, Hinge::Low, true);
        let (b, c) = walk_through(open.boxes());
        assert!(!c.hit[2], "{c:?}");
        assert!((b.pos[2] - 1.5).abs() < 1e-3, "{:?}", b.pos);
    }

    #[test]
    fn occupancy_extend_and_remove() {
        let mut o = Occupancy::default();
        o.extend([[0, 0, 0], [1, 0, 0], [1, 0, 0]]);
        assert_eq!(o.len(), 2);
        assert!(o.contains([1, 0, 0]));
        o.remove_all([[1, 0, 0], [9, 9, 9]]);
        assert!(o.contains([0, 0, 0]) && !o.contains([1, 0, 0]));
        assert_eq!(o.len(), 1);
        o.remove_all([[0, 0, 0]]);
        assert!(o.is_empty());
    }

    #[test]
    fn overlapped_lists_the_cells_a_box_straddles() {
        // x 0.6 to 1.2 (cells 0 and 1), y 0 to 1.5 (cells 0 and 1), z 0.2 to 0.8 (cell 0)
        let b = Body { pos: [0.9, 0.0, 0.5], half: 0.3, height: 1.5 };
        let mut cells = b.overlapped();
        cells.sort();
        assert_eq!(cells, vec![[0, 0, 0], [0, 1, 0], [1, 0, 0], [1, 1, 0]]);
        let inside = Body { pos: [0.5, 0.0, 0.5], half: 0.3, height: 1.5 };
        assert_eq!(inside.overlapped(), vec![[0, 0, 0], [0, 1, 0]]);
        let huge = Body { pos: [0.0, 0.0, 0.0], half: 1.0e6, height: 1.0 };
        assert_eq!(huge.overlapped().len(), MAX_OVERLAP);
    }

    /// A trunk: one column of cells at x 0, z 0, three high, on a solid floor.
    fn trunk_column(c: Cell) -> bool {
        c[0] == 0 && c[2] == 0 && (0..3).contains(&c[1])
    }

    #[test]
    fn a_body_inside_a_trunk_walks_out_and_is_stopped_going_back() {
        let trunk = |c: Cell| trunk_column(c);
        let floor = |c: Cell| c[1] < 0;
        let solid = |c: Cell| trunk(c) || floor(c);
        let start = Body { pos: [0.5, 0.0, 0.5], half: PLAYER_HALF, height: PLAYER_HEIGHT };
        // without the escape rule the body stays where it is
        let mut stuck = start;
        stuck.travel(solid, [-2.0, 0.0, 0.0], 0.0);
        assert_eq!(stuck.pos[0], 0.5);
        // with it, the body walks out on the open side
        let mut b = start;
        let open = b.escaping(solid, trunk);
        b.travel(&open, [-2.0, 0.0, 0.0], 0.0);
        assert!(b.pos[0] < -1.2, "{:?}", b.pos);
        assert!(!b.blocked(&solid, b.pos));
        // once it has left, the trunk blocks it again
        let closed = b.escaping(solid, trunk);
        let c = b.travel(&closed, [3.0, 0.0, 0.0], 0.0);
        assert!(c.hit[0], "{c:?}");
        assert!(b.pos[0] < -1.19 && !b.blocked(&solid, b.pos), "{:?}", b.pos);
    }

    #[test]
    fn a_body_overlapping_two_trunk_cells_escapes() {
        // trunk at x 0 and 1, z 0, three high
        let trunk = |c: Cell| (0..=1).contains(&c[0]) && c[2] == 0 && (0..3).contains(&c[1]);
        let floor = |c: Cell| c[1] < 0;
        let solid = |c: Cell| trunk(c) || floor(c);
        let mut b = Body { pos: [0.9, 0.0, 0.5], half: 0.3, height: 1.5 };
        assert_eq!(b.overlapped().len(), 4);
        let open = b.escaping(solid, trunk);
        b.travel(&open, [-3.0, 0.0, 0.0], 0.0);
        assert!(b.pos[0] < -0.3 && !b.blocked(&solid, b.pos), "{:?}", b.pos);
        let closed = b.escaping(solid, trunk);
        b.travel(&closed, [5.0, 0.0, 0.0], 0.0);
        assert!(b.pos[0] < -0.29 && !b.blocked(&solid, b.pos), "{:?}", b.pos);
    }

    #[test]
    fn slow_takes_the_slowest_cell_the_box_overlaps() {
        // overlaps x 0 and 1, y 0 and 1, z 0
        let b = Body { pos: [0.9, 0.0, 0.5], half: 0.3, height: 1.5 };
        let crown = |c: Cell| if c == [1, 0, 0] { 0.45 } else { 1.0 };
        assert_eq!(b.slow(crown), 0.45);
        let several = |c: Cell| match c {
            [1, 0, 0] => 0.45,
            [0, 1, 0] => 0.7,
            _ => 1.0,
        };
        assert_eq!(b.slow(several), 0.45);
        assert_eq!(b.slow(|c| if c == [0, 1, 0] { 0.7 } else { 1.0 }), 0.7);
        // open ground, and a marked cell the box doesn't reach
        let far = Body { pos: [50.5, 0.0, 50.5], half: 0.3, height: 1.5 };
        assert_eq!(far.slow(crown), 1.0);
        assert_eq!(b.slow(|c| if c == [9, 9, 9] { 0.1 } else { 1.0 }), 1.0);
        // clamped to 0.05..=1.0
        assert_eq!(b.slow(|_| 0.01), 0.05);
        assert_eq!(b.slow(|_| 2.0), 1.0);
        // NaN and infinity count as 1.0 and don't hide a real factor
        assert_eq!(b.slow(|_| f32::NAN), 1.0);
        assert_eq!(b.slow(|_| f32::INFINITY), 1.0);
        let nan_first = |c: Cell| match c {
            [0, 0, 0] => f32::NAN,
            [1, 0, 0] => 0.45,
            _ => 1.0,
        };
        assert_eq!(b.slow(nan_first), 0.45);
    }

    #[test]
    fn push_is_zero_outside_the_radius_and_the_dead_zone() {
        let r = 2.0 * PLAYER_HALF;
        let dead = in_blocks(0.1);
        let speed = in_blocks(1.0);
        let v = |d: f32| push_apart([0.0, 0.0, 0.0], [d, 0.0, 0.0], r, dead, speed, true, PLAYER_HEIGHT);
        assert_eq!(v(r), [0.0, 0.0]);
        assert_eq!(v(r + 1.0), [0.0, 0.0]);
        // the dead zone: no push from radius - dead_zone out to the radius
        assert_eq!(v(r - dead), [0.0, 0.0]);
        assert_eq!(v(r - dead + 0.01), [0.0, 0.0]);
        // just inside the edge the push is small and grows from zero: no jump at the edge
        let band = r - dead;
        assert!((v(band - 0.01)[0] + speed * 0.01 / band).abs() < 1e-6);
        assert!(v(band - 1e-4)[0].abs() < speed * 1e-3);
    }

    #[test]
    fn push_points_away_and_is_capped() {
        let r = 2.0 * PLAYER_HALF;
        let dead = in_blocks(0.1);
        let speed = in_blocks(1.0);
        // the other body to +x: pushed to -x, by the speed at distance 1 across the band
        let band = r - dead;
        let [x, z] = push_apart([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], r, dead, speed, true, PLAYER_HEIGHT);
        assert!((x + speed * (band - 1.0) / band).abs() < 1e-5, "{x}");
        assert_eq!(z, 0.0);
        // diagonal: away along both
        let [x, z] = push_apart([0.0, 0.0, 0.0], [1.0, 0.0, 1.0], r, dead, speed, true, PLAYER_HEIGHT);
        assert!(x < 0.0 && z < 0.0 && (x - z).abs() < 1e-6, "{x} {z}");
        // on top of each other: the full speed, along -x for the tie-breaker and +x for the other,
        // the same every time
        let same = push_apart([3.0, 0.0, 3.0], [3.0, 0.0, 3.0], r, dead, speed, true, PLAYER_HEIGHT);
        assert_eq!(same, push_apart([3.0, 0.0, 3.0], [3.0, 0.0, 3.0], r, dead, speed, true, PLAYER_HEIGHT));
        assert!((same[0] + speed).abs() < 1e-6 && same[1] == 0.0, "{same:?}");
        let other = push_apart([3.0, 0.0, 3.0], [3.0, 0.0, 3.0], r, dead, speed, false, PLAYER_HEIGHT);
        assert!((other[0] - speed).abs() < 1e-6 && other[1] == 0.0, "{other:?}");
        // a sweep of distances never beats the cap
        for i in 0..100 {
            let d = i as f32 * 0.03;
            let [x, z] = push_apart([0.0, 0.0, 0.0], [d, 0.0, 0.0], r, 0.0, speed, true, PLAYER_HEIGHT);
            assert!(x.hypot(z) <= speed + 1e-6, "{d}");
        }
    }

    #[test]
    fn push_is_zero_for_a_body_above_or_below_and_for_non_finite_input() {
        let r = 2.0 * PLAYER_HALF;
        let dead = in_blocks(0.1);
        let speed = in_blocks(1.0);
        assert_eq!(push_apart([0.0, 0.0, 0.0], [0.5, PLAYER_HEIGHT * 1.01, 0.0], r, dead, speed, true, PLAYER_HEIGHT), [0.0, 0.0]);
        assert!(push_apart([0.0, 0.0, 0.0], [0.5, PLAYER_HEIGHT * 0.5, 0.0], r, dead, speed, true, PLAYER_HEIGHT)[0] < 0.0);
        assert_eq!(push_apart([f32::NAN, 0.0, 0.0], [0.5, 0.0, 0.0], r, dead, speed, true, PLAYER_HEIGHT), [0.0, 0.0]);
        assert_eq!(push_apart([0.0, 0.0, 0.0], [f32::INFINITY, 0.0, 0.0], r, dead, speed, true, PLAYER_HEIGHT), [0.0, 0.0]);
        assert_eq!(push_apart([0.0, 0.0, 0.0], [0.5, 0.0, 0.0], f32::NAN, dead, speed, true, PLAYER_HEIGHT), [0.0, 0.0]);
        assert_eq!(push_apart([0.0, 0.0, 0.0], [0.5, 0.0, 0.0], r, dead, f32::INFINITY, true, PLAYER_HEIGHT), [0.0, 0.0]);
    }

    /// xorshift64: a fixed sequence, so the test is the same on every run. In [0, 1).
    fn unit(state: &mut u64) -> f32 {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        (*state >> 40) as f32 / (1u64 << 24) as f32
    }

    #[test]
    fn a_push_never_traps_anyone() {
        // a corridor five blocks wide (z from -2 to 2), closed at its far end by a wall at x = 5;
        // the walls along it and the floor are solid
        let solid = |c: Cell| c[1] < 0 || c[2] == -3 || c[2] == 3 || (c[0] == 5 && (-3..=3).contains(&c[2]));
        let (dead, speed, dt) = (in_blocks(0.1), in_blocks(1.0), 0.05_f32);
        let mut state = 0x2545_F491_4F6C_DD1D_u64;
        for _ in 0..50 {
            let mut bodies = [0, 1].map(|_| {
                let x = -10.0 + unit(&mut state) * 13.5;
                let z = -0.8 + unit(&mut state) * 2.6;
                Body { pos: [x, 0.0, z], half: PLAYER_HALF, height: PLAYER_HEIGHT }
            });
            for _ in 0..200 {
                let before = bodies;
                for i in 0..2 {
                    // body 0 has the lower id, so it breaks a tie on top of body 1
                    let [vx, vz] = push_apart(before[i].pos, before[1 - i].pos, 2.0 * PLAYER_HALF, dead, speed, i == 0, PLAYER_HEIGHT);
                    bodies[i].travel(solid, [vx * dt, 0.0, vz * dt], STEP_UP);
                    assert!(!bodies[i].blocked(&solid, bodies[i].pos), "{:?}", bodies[i]);
                }
            }
            // each body can still walk a block in some horizontal direction
            for b in bodies {
                let free = [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]]
                    .iter()
                    .any(|d| {
                        let mut c = b;
                        c.travel(solid, *d, 0.0);
                        (c.pos[0] - b.pos[0]).hypot(c.pos[2] - b.pos[2]) >= 0.99
                    });
                assert!(free, "trapped: {b:?}");
            }
        }
    }
}
