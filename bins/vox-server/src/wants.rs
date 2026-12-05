//! The rectangles of chunks a planet tile asks its neighbour for (docs/design/planet-edges.md,
//! *Edits anywhere in a neighbour's view*; bead E4b). Pure maths, no world state: the receiver
//! turns its viewers' squares into one rectangle (E4c), the sender checks the rectangle it is
//! sent (E4d).
//!
//! Two layouts appear here, and they are not the same:
//!
//! - Inside this module a rectangle is per axis, `[[x_lo, x_hi], [z_lo, z_hi]]`, both ends
//!   inclusive, as `Interest::reach_in` gives them. Chunk keys are a tile's own keys (-16..=15
//!   on each axis) or map keys (the tile's origin in chunks plus its own key; `world::map_key`).
//! - On the wire (`neighbour::Want`) a rectangle is the two corners `[lo, hi]`, each `[x, z]`.
//!   [`sane`] reads that layout; nothing else here does.
//!
//! Map keys are not wrapped: a tile's origin is `at × 32`. Only x wraps, across a planet's
//! east-west seam, and [`from_map`] wraps it the way `world::wrap` does.

// `world.rs` (E4c) calls the rest; `sane` is E4d's and until then only the tests call it
#![allow(dead_code)]

use vox_core::{neighbour::MAX_WANT_SPAN, terrain::{EDGES, Tile}};

/// Chunks in a tile along each axis (a tile is 1024 blocks, a chunk 32).
const TILE_CHUNKS: i32 = 32;

/// Chunks a rectangle's edges are rounded out to, so a walking viewer does not send a new one
/// at every step.
pub const ROUND: i32 = 8;

/// The rectangle `[[x_lo, x_hi], [z_lo, z_hi]]` of a neighbour's tile in this tile's own keys,
/// for the neighbour `d` tiles away (`d` one of the `EDGES` steps, or 0 for this tile itself).
pub fn region_of(d: [i32; 2]) -> [[i32; 2]; 2] {
    let axis = |v: i32| [v * TILE_CHUNKS - TILE_CHUNKS / 2, v * TILE_CHUNKS + TILE_CHUNKS / 2 - 1];
    [axis(d[0]), axis(d[1])]
}

/// `rect` with each edge moved out to a multiple of `n` (its low end down, its high end up to
/// the last chunk before a multiple), so it covers `rect` and only steps in `n`s.
pub fn round_out(rect: [[i32; 2]; 2], n: i32) -> [[i32; 2]; 2] {
    let n = i64::from(n.max(1));
    rect.map(|[lo, hi]| {
        let lo = i64::from(lo).div_euclid(n) * n;
        // the ceiling of (hi + 1) / n, times n, less one
        let hi = (i64::from(hi) + 1 + n - 1).div_euclid(n) * n - 1;
        [sat(lo), sat(hi)]
    })
}

/// `rect` cut to `region`; `None` when nothing is left. A rectangle cut to a tile's region is at
/// most 32 chunks across, so a view wider than a tile is limited by the tile.
pub fn clamp(rect: [[i32; 2]; 2], region: [[i32; 2]; 2]) -> Option<[[i32; 2]; 2]> {
    let cut = [0, 1].map(|a| [rect[a][0].max(region[a][0]), rect[a][1].min(region[a][1])]);
    cut.iter().all(|[lo, hi]| lo <= hi).then_some(cut)
}

/// The smallest rectangle holding both `a` and `b`.
pub fn union(a: [[i32; 2]; 2], b: [[i32; 2]; 2]) -> [[i32; 2]; 2] {
    [0, 1].map(|ax| [a[ax][0].min(b[ax][0]), a[ax][1].max(b[ax][1])])
}

/// Whether the chunk at x and z `key` lies in `rect`.
pub fn holds(rect: [[i32; 2]; 2], key: [i32; 2]) -> bool {
    (0..2).all(|ax| (rect[ax][0]..=rect[ax][1]).contains(&key[ax]))
}

/// `rect` in a tile's own keys, moved to map keys: the tile at `at` (its index on the planet)
/// has its origin at `at × 32` chunks.
pub fn to_map(rect: [[i32; 2]; 2], at: [i32; 2]) -> [[i32; 2]; 2] {
    let origin = at.map(|v| i64::from(v) * i64::from(TILE_CHUNKS));
    [0, 1].map(|ax| [sat(i64::from(rect[ax][0]) + origin[ax]), sat(i64::from(rect[ax][1]) + origin[ax])])
}

/// `rect` in map keys, moved to a tile's own keys (`to_map` backwards). On a planet
/// (`tiles_wide` is its width in tiles) each x end is taken to its nearest copy across the wrap,
/// so a rectangle that crosses the seam lands next to the tile it belongs to. z does not wrap.
pub fn from_map(rect: [[i32; 2]; 2], at: [i32; 2], tiles_wide: Option<i32>) -> [[i32; 2]; 2] {
    let origin = at.map(|v| i64::from(v) * i64::from(TILE_CHUNKS));
    let span = tiles_wide.map(|w| i64::from(w) * i64::from(TILE_CHUNKS));
    let own = |ax: usize, v: i32| {
        let v = i64::from(v) - origin[ax];
        match (ax, span) {
            (0, Some(span)) => wrap(v, span),
            _ => v,
        }
    };
    [0, 1].map(|ax| [sat(own(ax, rect[ax][0])), sat(own(ax, rect[ax][1]))])
}

/// The receiver's check of a `Want` that arrived at `me` from the tile `sender` (its index on the
/// planet): the rectangle, in this tile's own keys, at most 32 × 32 chunks. `None` when the
/// rectangle is missing or malformed (an end below the other, or wider than
/// [`MAX_WANT_SPAN`]), when `sender` is not the tile across one of this tile's edges, or when
/// nothing of the rectangle lies in this tile. A `Want` with no rectangle clears one; the caller
/// tells that case apart by `want.rect`.
pub fn sane(want: &vox_core::neighbour::Want, sender: [i32; 2], me: &Tile) -> Option<[[i32; 2]; 2]> {
    let [lo, hi] = want.rect?;
    // the wire's corners to per-axis ends
    let rect = [[lo[0], hi[0]], [lo[1], hi[1]]];
    let span_ok = rect.iter().all(|[a, b]| *a <= *b && i64::from(*b) - i64::from(*a) < i64::from(MAX_WANT_SPAN));
    if !span_ok {
        return None;
    }
    let neighbour = EDGES.iter().any(|(_, d)| me.next(*d).is_some_and(|n| n.at == sender));
    if !neighbour {
        return None;
    }
    let wide = me.planet.as_ref().map(|_| me.size[0]);
    let own = from_map(rect, me.at, wide);
    clamp(own, region_of([0, 0]))
}

/// `v` taken to its nearest copy on a planet `span` chunks round (in `(-span/2, span/2]`). The
/// same rule as `world::wrap`, which is private to that file.
fn wrap(v: i64, span: i64) -> i64 {
    let m = v.rem_euclid(span);
    if m > span / 2 { m - span } else { m }
}

/// An `i64` as an `i32`, saturated at the ends (a rectangle from the wire is already small; this
/// keeps the arithmetic from wrapping if it is not).
fn sat(v: i64) -> i32 {
    v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use vox_core::{
        neighbour::Want,
        planet::{Params, Planet},
        terrain::tile_id,
    };

    fn planet_tile(at: [i32; 2]) -> Tile {
        let planet = Arc::new(Planet::new(7, [4, 3], Params::default()).unwrap());
        Tile::of_planet(&tile_id("earth", at), "earth", planet).unwrap()
    }

    fn want(from: [i32; 2], rect: Option<[[i32; 2]; 2]>) -> Want {
        Want { from, rect }
    }

    #[test]
    fn want_rectangles() {
        // a neighbour's tile in this tile's keys: east is x 16..=47, west -48..=-17, south z 16..=47
        assert_eq!(region_of([1, 0]), [[16, 47], [-16, 15]]);
        assert_eq!(region_of([-1, 0]), [[-48, -17], [-16, 15]]);
        assert_eq!(region_of([0, 1]), [[-16, 15], [16, 47]]);
        assert_eq!(region_of([0, 0]), [[-16, 15], [-16, 15]]);

        // rounding: out to a multiple of 8 on each end, and aligned edges stay put
        assert_eq!(round_out([[17, 20], [-3, -2]], ROUND), [[16, 23], [-8, -1]]);
        assert_eq!(round_out([[8, 15], [0, 7]], ROUND), [[8, 15], [0, 7]]);
        assert_eq!(round_out([[-1, 0], [9, 9]], ROUND), [[-8, 7], [8, 15]]);

        // clamping to a tile's region: a wide rectangle comes back at most 32 chunks across
        let own = region_of([0, 0]);
        let wide = round_out([[-100, 100], [-100, 100]], ROUND);
        let cut = clamp(wide, own).unwrap();
        assert_eq!(cut, own);
        assert!(cut.iter().all(|[lo, hi]| hi - lo < 32));
        assert_eq!(clamp([[60, 70], [0, 1]], own), None, "nothing left in the tile");
        assert_eq!(clamp([[16, 23], [-8, -1]], region_of([1, 0])), Some([[16, 23], [-8, -1]]));

        // union is the bounding box
        assert_eq!(union([[0, 3], [0, 3]], [[2, 9], [-4, 1]]), [[0, 9], [-4, 3]]);
        assert!(holds([[0, 3], [0, 3]], [3, 3]));
        assert!(!holds([[0, 3], [0, 3]], [4, 0]));

        // map keys: tile [3, 1]'s own keys to map and back
        assert_eq!(to_map(own, [3, 1]), [[80, 111], [16, 47]]);
        assert_eq!(from_map([[80, 111], [16, 47]], [3, 1], Some(4)), own);
        assert_eq!(from_map([[80, 111], [16, 47]], [3, 1], None), own, "no wrap is needed here");
        // across the wrap: tile [3, 1] seen from tile [0, 1] (map x -48..=-17 is tile -1, which is tile 3)
        assert_eq!(from_map([[-48, -17], [16, 47]], [3, 1], Some(4)), own);
        // without a planet nothing wraps
        assert_eq!(from_map([[-48, -17], [16, 47]], [3, 1], None), [[-144, -113], [-16, 15]]);
    }

    #[test]
    fn a_want_is_checked_by_the_receiver() {
        let me = planet_tile([1, 1]);
        // tile [0, 1] (west of us) asks for the chunks of our own tile x -16..=-12, z -16..=15,
        // in map keys (our origin is 32 chunks east and 32 south: map x 16..=20, z 16..=47)
        let ok = want([0, 1], Some([[16, 16], [20, 47]]));
        assert_eq!(sane(&ok, [0, 1], &me), Some([[-16, -12], [-16, 15]]));
        // a clear is not a rectangle
        assert_eq!(sane(&want([0, 1], None), [0, 1], &me), None);
        // a sender that is not across an edge: diagonal, or two tiles away
        assert_eq!(sane(&ok, [0, 0], &me), None);
        assert_eq!(sane(&ok, [3, 1], &me), None, "not our neighbour");
        // an end below the other, and a rectangle wider than 32 chunks
        assert_eq!(sane(&want([0, 1], Some([[20, 16], [16, 47]])), [0, 1], &me), None);
        assert_eq!(sane(&want([0, 1], Some([[16, 16], [80, 47]])), [0, 1], &me), None);
        // a rectangle outside our tile
        assert_eq!(sane(&want([0, 1], Some([[200, 16], [210, 47]])), [0, 1], &me), None);
        // across the wrap: tile [3, 1] is west of tile [0, 1]. Tile [3, 1] asks east of its own tile
        // (its keys x 16..=47, map x 112..=143), which is our whole tile across the seam
        let edge = planet_tile([0, 1]);
        let across = want([3, 1], Some([[112, 16], [143, 47]]));
        assert_eq!(sane(&across, [3, 1], &edge), Some([[-16, 15], [-16, 15]]));
        // and a plain atlas, with no wrap: tile [0, 1] of a 4 × 3 atlas, asked by its east neighbour
        let plain = Tile::from_id("atlas-earth-0-1", "earth", 7, [4, 3]).unwrap();
        assert_eq!(sane(&want([1, 1], Some([[16, 16], [20, 47]])), [1, 1], &plain), None, "x 16..20 is past this tile's east edge");
        assert_eq!(sane(&want([1, 1], Some([[-16, 16], [-12, 47]])), [1, 1], &plain), Some([[-16, -12], [-16, 15]]));
    }
}
