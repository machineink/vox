//! Cave ceilings: how high a cave may reach under each column of a chunk (`docs/design/procgen.md`,
//! section 2, "Ceiling and water").
//!
//! A column's ceiling is its height minus 12 blocks, so a cave keeps 12 blocks of rock under dry
//! ground. Water must never open into a cave or flood one, so the ceiling also drops under wet
//! ground. On an 8-block grid anchored to world coordinates, every probe column with `water >
//! height` within 24 blocks sets a ceiling to `bed - 8`, where `bed` is the lowest such probe's
//! height. A ceiling is never raised above `height - 12`: a dry column next to a higher lake keeps
//! its own roof, so a cave cannot break out of its side.
//!
//! The probes and the reach are measured from the column itself, in map coordinates, not from the
//! chunk. So a column's ceiling depends only on where it is, and the chunks either side of a face
//! agree. Integers only.
//!
//! Mouths (`mouth` below, section 2's "Mouths") are the only caves that reach the surface. A mouth
//! is a walk from a cave node up to the ground: its body runs under the roof like any cave, and its
//! tail (the last 36 blocks) may take the rock over the roof, up to the surface, but not past the
//! water rule of [`tail_roofs`].

use super::Planet;
use super::caves::{Segment, node, segments_near};
use super::features::FULL;
use crate::terrain::{SEA, TILE, mix};
use crate::world::{CHUNK, ChunkKey};

/// Columns in a chunk's footprint. Index `cz * CHUNK + cx`, `z` major, as the chunk's columns are.
const FOOT: usize = (CHUNK * CHUNK) as usize;

/// The rock kept under dry ground, in blocks: a cave's roof sits this far under the surface (see
/// [`ceilings`]). A mouth's tail does not keep it (see [`tail_roofs`]).
const ROOF: i64 = 12;

/// How far under the lowest column a cave may start, in blocks: the band's floor.
pub(super) const CAVE_DEPTH: i64 = 200;

/// The rock kept over a water column's bed, in blocks.
const WATER_ROOF: i64 = 8;

/// Spacing of the probe grid, in blocks. Anchored to world coordinates.
const PROBE: i64 = 8;

/// How far from a wet probe a ceiling drops, in blocks (measured on each axis).
const REACH: i64 = 24;

/// A probe that holds water: its map position and its bed (the column's height).
#[derive(Clone, Copy, Debug)]
struct Wet {
    x: i64,
    z: i64,
    bed: i64,
}

/// Map coordinate of block `local` in tile `t`, as `chunk.rs` takes it, without the clamp (the
/// caller clamps when it asks the planet).
fn at(t: i32, local: i64) -> i64 {
    i64::from(t) * i64::from(TILE) + local
}

/// Clamps a map coordinate to `i32`, as `chunk.rs` does for a key far outside the map.
fn to_i32(v: i64) -> i32 {
    v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// The probes in the box `lo..=hi` (map coordinates) that hold water. The grid starts at the
/// last multiple of 8 at or below `lo`, so every grid point in the box is listed, and a few past
/// its edge are harmless (each column filters them by distance).
fn wet_probes(planet: &Planet, lo: [i64; 2], hi: [i64; 2]) -> Vec<Wet> {
    let mut out = Vec::new();
    let zs = lo[1].div_euclid(PROBE)..=hi[1].div_euclid(PROBE);
    let xs = lo[0].div_euclid(PROBE)..=hi[0].div_euclid(PROBE);
    for k in zs {
        let z = k * PROBE;
        for j in xs.clone() {
            let x = j * PROBE;
            let c = planet.column(to_i32(x), to_i32(z));
            if c.water > c.height {
                out.push(Wet {
                    x,
                    z,
                    bed: i64::from(c.height),
                });
            }
        }
    }
    out
}

/// The roof of map column `(x, z)`: its height minus `lift`, lowered to `bed - 8` by the lowest
/// probe within 24 blocks that holds water. `wet` must hold every probe within reach of the column.
/// A cave's ceiling lifts by [`ROOF`]; a mouth's tail lifts by nothing (see [`tail_roofs`]).
fn ceiling_at(planet: &Planet, x: i64, z: i64, wet: &[Wet], lift: i64) -> i64 {
    let c = planet.column(to_i32(x), to_i32(z));
    let mut roof = i64::from(c.height) - lift;
    let bed = wet
        .iter()
        .filter(|w| (w.x - x).abs() <= REACH && (w.z - z).abs() <= REACH)
        .map(|w| w.bed)
        .min();
    if let Some(bed) = bed {
        roof = roof.min(bed - WATER_ROOF);
    }
    roof
}

/// The ceilings of chunk `key` of `tile`'s ground, `z` major (index `cz * CHUNK + cx`). Each is the
/// height of the chunk's column in blocks, the cave's highest reach there (see the module doc).
/// The y of `key` is not used: the ceiling is a column's, whatever the height of the chunk.
pub(super) fn ceilings(planet: &Planet, tile: [i32; 2], key: ChunkKey) -> [i64; FOOT] {
    roofs(planet, tile, key, ROOF)
}

/// The roofs of a mouth's tail in chunk `key`, laid out as [`ceilings`]. A tail may take the rock
/// over the cave roof, up to the surface, but the water rule still holds: a column near water keeps
/// the same `bed - 8` as a cave there, so the tail never opens into a river, lake or the sea.
pub(super) fn tail_roofs(planet: &Planet, tile: [i32; 2], key: ChunkKey) -> [i64; FOOT] {
    roofs(planet, tile, key, 0)
}

/// The roofs of chunk `key`: each column's height less `lift`, under the water rule (`ceiling_at`).
fn roofs(planet: &Planet, tile: [i32; 2], key: ChunkKey, lift: i64) -> [i64; FOOT] {
    let [kx, _, kz] = key.0;
    let ox = at(tile[0], i64::from(kx) * i64::from(CHUNK));
    let oz = at(tile[1], i64::from(kz) * i64::from(CHUNK));
    let span = i64::from(CHUNK) - 1;
    // every probe within reach of any column of the chunk
    let wet = wet_probes(
        planet,
        [ox - REACH, oz - REACH],
        [ox + span + REACH, oz + span + REACH],
    );
    let mut out = [0i64; FOOT];
    for cz in 0..CHUNK {
        for cx in 0..CHUNK {
            let i = (cz * CHUNK + cx) as usize;
            out[i] = ceiling_at(planet, ox + i64::from(cx), oz + i64::from(cz), &wet, lift);
        }
    }
    out
}

/// Cells in a chunk's mask: 32³.
const CELLS: usize = (CHUNK * CHUNK * CHUNK) as usize;

/// Whether global cell `g` is inside the rough sphere of radius `r` centred on `p`. The edge is
/// ragged: a hash of the cell's own position takes a radius's width off the squared radius, or
/// adds one, so a tunnel does not look turned on a lathe. The hash reads only the position, so
/// every chunk that holds `g` decides the same way. Cells outside the sphere's box are never
/// inside, which also keeps the squared distance small.
pub(super) fn inside(p: [i64; 3], r: i64, g: [i64; 3]) -> bool {
    if (0..3).any(|i| (g[i] - p[i]).abs() > r + 1) {
        return false;
    }
    let d2: i64 = (0..3).map(|i| (g[i] - p[i]) * (g[i] - p[i])).sum();
    let h = mix((g[0] as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (g[1] as u64).wrapping_mul(0x8cb9_2ba7_2f3d_8dd7)
        ^ (g[2] as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f));
    let rough = r * ((h % 3) as i64 - 1);
    d2 <= r * r + rough
}

/// Clears (marks) the cells of one rough sphere that fall in the chunk at `origin` and under the
/// ceilings. `ceilings` and `mask` are laid out as [`ceilings`] and [`stamp`] describe.
fn mark_sphere(mask: &mut [bool], ceilings: &[i64; FOOT], origin: [i64; 3], p: [i64; 3], r: i64) {
    let lo = |i: usize| (p[i] - r - 1).max(origin[i]);
    let hi = |i: usize| (p[i] + r + 1).min(origin[i] + i64::from(CHUNK) - 1);
    for y in lo(1)..=hi(1) {
        for z in lo(2)..=hi(2) {
            for x in lo(0)..=hi(0) {
                let (lx, ly, lz) = (x - origin[0], y - origin[1], z - origin[2]);
                let col = (lz * i64::from(CHUNK) + lx) as usize;
                if y > ceilings[col] || !inside(p, r, [x, y, z]) {
                    continue;
                }
                mask[((ly * i64::from(CHUNK) + lz) * i64::from(CHUNK) + lx) as usize] = true;
            }
        }
    }
}

/// The rock a chunk's caves remove: one flag per block of the chunk at `origin` (its low corner,
/// in map blocks), index `(ly * CHUNK + lz) * CHUNK + lx`, `true` where a cave is. A segment is
/// walked in steps of at most 2 blocks, and each step clears a sphere whose radius moves from
/// one end's to the other's. The walk runs over the whole segment, not the chunk, so the same
/// segment gives the same stamps in every chunk it crosses. Nothing above a column's ceiling is
/// marked. The chunk itself is not touched.
pub(super) fn stamp(segments: &[Segment], ceilings: &[i64; FOOT], origin: [i64; 3]) -> Vec<bool> {
    let mut mask = vec![false; CELLS];
    for s in segments {
        let a = [0, 1, 2].map(|i| i64::from(s.a[i]));
        let d = [0, 1, 2].map(|i| i64::from(s.b[i]) - a[i]);
        let span = d.iter().map(|v| v.abs()).max().unwrap_or(0);
        let steps = ((span + 1) / 2).max(1);
        for k in 0..=steps {
            let p = [0, 1, 2].map(|i| a[i] + d[i] * k / steps);
            let r = i64::from(s.ra) + (i64::from(s.rb) - i64::from(s.ra)) * k / steps;
            mark_sphere(&mut mask, ceilings, origin, p, r);
        }
    }
    mask
}

/// The cuts that can reach chunk `origin`'s box (its low corner, in map blocks), found once: the
/// cave segments with the mouth bodies (what `chunk.rs` stamps against [`ceilings`]), and the
/// mouth tails (what it stamps against [`tail_roofs`]).
pub(super) fn chunk_cuts(planet: &Planet, origin: [i64; 3]) -> (Vec<Segment>, Vec<Segment>) {
    let (lo, hi) = chunk_box(origin);
    let mouths = mouths_near(planet, lo, hi);
    let mut segments = segments_near(planet, lo, hi);
    segments.extend(mouths.iter().map(|m| m.body));
    let tails = mouths.iter().map(|m| m.tail).collect();
    (segments, tails)
}

/// Chunk `origin`'s box in map blocks, `lo..=hi`.
fn chunk_box(origin: [i64; 3]) -> ([i32; 3], [i32; 3]) {
    (
        origin.map(to_i32),
        origin.map(|v| to_i32(v + i64::from(CHUNK) - 1)),
    )
}

/// Salt for the mouth hashes, so they differ from the cave hashes of `caves.rs`.
const MOUTH_SALT: u64 = 0x2d8a_41f0_96c3_e75b;
/// One node in this many may have a mouth.
const MOUTH_ODDS: u64 = 6;
/// A mouth's walk takes steps of this many blocks along one axis.
const STEP: i64 = 8;
/// Most steps a mouth's walk takes: 96 blocks.
const MOUTH_STEPS: i64 = 12;
/// The height a walk of `MOUTH_STEPS` rises: one block per 3 blocks along it.
const RISE: i64 = STEP * MOUTH_STEPS / 3;
/// The first step the search looks at. On level ground no earlier step reaches the ground: a node
/// is at least 8 blocks under it, and steps 1 and 2 rise only 2 and 5 blocks. On a downhill walk
/// an earlier step may already stand above the ground; the search does not look at it, so such
/// a walk exits at a later step or not at all.
const FIRST_EXIT: i64 = 3;
/// The radius of a mouth at its exit, in blocks: small, so the water rule near the exit is easy
/// to hold.
const MOUTH_RADIUS: i64 = 3;
/// The last blocks of a mouth along its walk: its tail, which may reach the surface. 36, not 20:
/// the body's roof sits 12 blocks under the ground, and a shorter tail's foot stays above it, so
/// the walk is shut (`a_mouth_walk_is_open_air`).
const TAIL: i64 = 36;
/// The four horizontal directions a walk can take.
const DIRS: [[i64; 2]; 4] = [[1, 0], [0, 1], [-1, 0], [0, -1]];
/// The cave lattice's cell in blocks, as `caves.rs` has it (`CELL`). Nodes are found in these
/// cells.
const CELL: [i64; 3] = [128, 64, 128];
/// How far a segment reaches past its ends, as `caves.rs` has it (`REACH`).
const SEGMENT_REACH: i64 = 20;

/// A mouth: a tunnel from a cave node up to the ground (`docs/design/procgen.md`, section 2,
/// "Mouths"). Its walk is one straight line from `node` to `exit`, cut `TAIL` blocks short of the
/// exit: `body` runs from the node to the cut, `tail` from the cut to the exit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Mouth {
    /// The node it starts from, global blocks.
    pub node: [i32; 3],
    /// Where it leaves the ground, global blocks.
    pub exit: [i32; 3],
    pub body: Segment,
    pub tail: Segment,
}

/// A hash of cell `c` for one field of a mouth. As `caves.rs`, the x is wrapped by the map's width,
/// so a cell one width away gives the same answer.
fn cell_hash(planet: &Planet, c: [i64; 3], field: u64) -> u64 {
    let w = [c[0].rem_euclid(planet.width() / CELL[0]), c[1], c[2]];
    mix(planet.seed
        ^ MOUTH_SALT
        ^ mix((w[0] as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ (w[1] as u64).wrapping_mul(0x8cb9_2ba7_2f3d_8dd7)
            ^ (w[2] as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f)
            ^ (field << 48)))
}

/// `x` moved by whole maps of `width` to the copy nearest `near_to` (`ground.rs`'s `nearest`).
fn wrap_near(x: i64, near_to: i64, width: i64) -> i64 {
    let d = (x - near_to).rem_euclid(width);
    near_to + if d > width / 2 { d - width } else { d }
}

/// Whether map column `(x, z)` is reached by a place: inside its footprint or less than its blend
/// away. This repeats `ground.rs`'s `nearest_place` test, which is private to that module.
fn placed(planet: &Planet, x: i32, z: i32) -> bool {
    let (x, z, w) = (i64::from(x), i64::from(z), planet.width());
    let tile = i64::from(TILE);
    planet.places.iter().any(|place| {
        let ox = i64::from(place.tile[0]) * tile + i64::from(place.at[0]);
        let oz = i64::from(place.tile[1]) * tile + i64::from(place.at[2]);
        let (x0, x1) = (ox + i64::from(place.lo[0]), ox + i64::from(place.hi[0]) - 1);
        let (z0, z1) = (oz + i64::from(place.lo[1]), oz + i64::from(place.hi[1]) - 1);
        let xn = wrap_near(x, (x0 + x1) / 2, w);
        let d = (x0 - xn).max(xn - x1).max(z0 - z).max(z - z1).max(0);
        d == 0 || d < i64::from(place.blend)
    })
}

/// Whether the segment from `a` to `b`, grown by [`SEGMENT_REACH`], meets the box `lo..=hi`: the
/// test `caves.rs` makes for its own segments.
fn meets(a: [i32; 3], b: [i32; 3], lo: [i32; 3], hi: [i32; 3]) -> bool {
    (0..3).all(|i| {
        let s = i64::from(a[i].min(b[i])) - SEGMENT_REACH;
        let e = i64::from(a[i].max(b[i])) + SEGMENT_REACH;
        s <= i64::from(hi[i]) && e >= i64::from(lo[i])
    })
}

/// Whether node `at` has a link: a segment that starts or ends at it. A mouth needs one, so it
/// joins a network and not a lone cell.
fn linked(planet: &Planet, at: [i32; 3]) -> bool {
    segments_near(planet, at, at)
        .iter()
        .any(|s| s.a == at || s.b == at)
}

/// The mouth of cell `c`, if its node has one. The node is at full strength, linked, and 8 to 32
/// blocks under the ground. The walk goes one of four directions, rising 1 block per 3, until a
/// point stands at or above the ground (within 2 blocks). That exit must be dry, above the sea by
/// more than 4 blocks, clear of water probes within 24 blocks, and outside every place's reach.
fn mouth_of(planet: &Planet, c: [i64; 3]) -> Option<Mouth> {
    if !cell_hash(planet, c, 40).is_multiple_of(MOUTH_ODDS) {
        return None;
    }
    let n = node(planet, c);
    if planet.strength(n.at[0], n.at[2]) != FULL || !linked(planet, n.at) {
        return None;
    }
    let at = n.at.map(i64::from);
    let ground = i64::from(planet.column(n.at[0], n.at[2]).height);
    if !(8..=32).contains(&(ground - at[1])) {
        return None;
    }
    let [dx, dz] = DIRS[(cell_hash(planet, c, 41) % 4) as usize];
    // step `k` is `STEP * k` blocks along the direction and `STEP * k / 3` blocks up
    let step = |k: i64| {
        [
            at[0] + dx * STEP * k,
            at[1] + STEP * k / 3,
            at[2] + dz * STEP * k,
        ]
    };
    let (k, exit, h) = (FIRST_EXIT..=MOUTH_STEPS).find_map(|k| {
        let p = step(k);
        let h = i64::from(planet.column(to_i32(p[0]), to_i32(p[2])).height);
        (p[1] >= h).then_some((k, p, h))
    })?;
    if exit[1] - h > 2 || h <= i64::from(SEA) + 4 {
        return None;
    }
    let (x, z) = (exit[0], exit[2]);
    // the water rule (`ceiling_at`) must not lower the exit's roof: no probe within its reach
    if !wet_probes(planet, [x - REACH, z - REACH], [x + REACH, z + REACH]).is_empty() {
        return None;
    }
    // the exit column and its eight neighbours at 24 blocks: dry and not in a place
    for sz in [-1, 0, 1] {
        for sx in [-1, 0, 1] {
            let (qx, qz) = (to_i32(x + sx * REACH), to_i32(z + sz * REACH));
            if planet.water_at(qx, qz).is_some() || placed(planet, qx, qz) {
                return None;
            }
        }
    }
    if planet.strength(to_i32(x), to_i32(z)) != FULL {
        return None;
    }
    // the cut `TAIL` blocks short of the exit; the radius eases from the node's to the mouth's
    let len = STEP * k;
    // a walk no longer than the tail has no body to join, so it is dropped
    if len <= TAIL {
        return None;
    }
    let split = len - TAIL;
    let q = [at[0] + dx * split, at[1] + split / 3, at[2] + dz * split];
    // near water the body and the tail share a roof at the bed's `bed - 8`, under the cut's foot,
    // so the walk shuts (`a_mouth_walk_is_open_air`): such a mouth is not kept
    let lo = [at[0].min(q[0]) - REACH, at[2].min(q[2]) - REACH];
    let hi = [at[0].max(q[0]) + REACH, at[2].max(q[2]) + REACH];
    if !wet_probes(planet, lo, hi).is_empty() {
        return None;
    }
    let rq = i64::from(n.radius) + (MOUTH_RADIUS - i64::from(n.radius)) * split / len;
    // the body's roof is the ground at the cut less 12, and the tail's foot is `rq` under the cut:
    // they meet only if the ground stands at least 11 - rq over the cut. On a slope that rises
    // toward the exit the ground at the cut is lower, and the walk shuts (`a_mouth_walk_is_open_air`).
    let h_cut = i64::from(planet.column(to_i32(q[0]), to_i32(q[2])).height);
    if h_cut - q[1] < 11 - rq {
        return None;
    }
    let seg = |a: [i64; 3], b: [i64; 3], ra: i64, rb: i64| Segment {
        a: a.map(to_i32),
        b: b.map(to_i32),
        ra: ra as i32,
        rb: rb as i32,
    };
    Some(Mouth {
        node: n.at,
        exit: exit.map(to_i32),
        body: seg(at, q, i64::from(n.radius), rq),
        tail: seg(q, exit, rq, MOUTH_RADIUS),
    })
}

/// The mouths whose walk can reach the box `lo..=hi`. Empty with the cave switch at 0.
fn mouths_near(planet: &Planet, lo: [i32; 3], hi: [i32; 3]) -> Vec<Mouth> {
    let mut out = Vec::new();
    if planet.params.cave_permille == 0 {
        return out;
    }
    // A walk is at most 96 blocks long in x and z and rises at most 32 in y, so its node lies
    // within 96 + 20 of the box in x and z, and between 52 blocks below and 20 above it in y.
    let range = |axis: usize, back: i64, fwd: i64| {
        let s = CELL[axis];
        (i64::from(lo[axis]) - back).div_euclid(s)..=(i64::from(hi[axis]) + fwd).div_euclid(s)
    };
    let reach = STEP * MOUTH_STEPS + SEGMENT_REACH;
    let xs = range(0, reach, reach);
    let ys = range(1, RISE + SEGMENT_REACH, SEGMENT_REACH);
    let zs = range(2, reach, reach);
    for z in zs {
        for y in ys.clone() {
            for x in xs.clone() {
                if let Some(m) = mouth_of(planet, [x, y, z])
                    && meets(m.node, m.exit, lo, hi)
                {
                    out.push(m);
                }
            }
        }
    }
    out
}

/// The mouth tests (`cargo test carve::mouth`).
#[cfg(test)]
mod mouth {
    use super::*;
    use crate::planet::Params;

    /// The test planet: hills and lakes on, and caves at 300 per mille.
    fn planet() -> Planet {
        Planet::new(
            7,
            [200, 200],
            Params {
                landform_permille: 1000,
                lake_permille: 1000,
                cave_permille: 300,
                ..Params::default()
            },
        )
        .unwrap()
    }

    /// The mouths of an 8192-block square around the map's middle (on tile [0, 0]), from block
    /// height -64 to 512.
    fn found(p: &Planet) -> Vec<Mouth> {
        let (cx, cz) = ((p.width() / 2 - 512) as i32, (p.height() / 2 - 512) as i32);
        mouths_near(p, [cx - 4096, -64, cz - 4096], [cx + 4096, 512, cz + 4096])
    }

    /// The chunk key that holds block `(x, y, z)` on tile `[0, 0]`.
    fn key_of(x: i32, y: i32, z: i32) -> ChunkKey {
        ChunkKey([
            x.div_euclid(CHUNK),
            y.div_euclid(CHUNK),
            z.div_euclid(CHUNK),
        ])
    }

    /// The low corner of chunk `key` on tile `[0, 0]`, in map blocks.
    fn low(key: ChunkKey) -> [i64; 3] {
        key.0.map(|k| i64::from(k) * i64::from(CHUNK))
    }

    /// Index of local block `(lx, ly, lz)` in a chunk's mask.
    fn cell(lx: i64, ly: i64, lz: i64) -> usize {
        ((ly * i64::from(CHUNK) + lz) * i64::from(CHUNK) + lx) as usize
    }

    /// Chunk `key`'s mask as `chunk.rs` cuts it: the caves and mouth bodies under the roofs, and
    /// the mouth tails under theirs.
    fn full_mask(p: &Planet, key: ChunkKey) -> Vec<bool> {
        let o = low(key);
        let (segments, tails) = chunk_cuts(p, o);
        let mut mask = stamp(&segments, &ceilings(p, [0, 0], key), o);
        let open = stamp(&tails, &tail_roofs(p, [0, 0], key), o);
        for (m, v) in mask.iter_mut().zip(open) {
            *m |= v;
        }
        mask
    }

    #[test]
    fn a_mouth_opens_to_the_air() {
        let p = planet();
        let mouths = found(&p);
        assert!(
            mouths.len() >= 50,
            "{} mouths found, want at least 50",
            mouths.len()
        );
        for m in &mouths {
            let [x, _, z] = m.exit;
            let h = p.column(x, z).height;
            let key = key_of(x, h, z);
            let o = low(key);
            // the tail takes the exit column's surface block, so the mouth reaches the air
            let (_, tails) = chunk_cuts(&p, o);
            let mask = stamp(&tails, &tail_roofs(&p, [0, 0], key), o);
            let (lx, ly, lz) = (
                i64::from(x) - o[0],
                i64::from(h) - o[1],
                i64::from(z) - o[2],
            );
            assert!(mask[cell(lx, ly, lz)], "{m:?} does not open to the air");
        }
    }

    #[test]
    fn no_mouth_near_water() {
        let p = planet();
        let r = REACH as i32;
        for m in found(&p) {
            let [x, _, z] = m.exit;
            for dz in (-r..=r).step_by(2) {
                for dx in (-r..=r).step_by(2) {
                    assert!(
                        p.water_at(x + dx, z + dz).is_none(),
                        "water within 24 blocks of the exit of {m:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_mouth_joins_the_network() {
        let p = planet();
        for m in found(&p) {
            // one walk: node to the cut, the cut to the exit
            assert_eq!(m.body.a, m.node);
            assert_eq!(m.body.b, m.tail.a);
            assert_eq!(m.tail.b, m.exit);
            // and its node has a link (a segment that starts or ends there)
            assert!(linked(&p, m.node), "{m:?} starts at a node with no link");
        }
    }

    #[test]
    fn a_mouth_is_whole_in_every_chunk_it_crosses() {
        let p = planet();
        // a mouth whose tail reaches into a second chunk
        let m = found(&p)
            .into_iter()
            .find(|m| {
                key_of(m.tail.a[0], m.tail.a[1], m.tail.a[2])
                    != key_of(m.exit[0], m.exit[1], m.exit[2])
            })
            .expect("no mouth whose tail crosses a chunk");
        let (a, b) = (m.tail.a, m.tail.b);
        let grow = SEGMENT_REACH as i32;
        let lo = [0, 1, 2].map(|i| a[i].min(b[i]) - grow);
        let hi = [0, 1, 2].map(|i| a[i].max(b[i]) + grow);
        let (k0, k1) = (key_of(lo[0], lo[1], lo[2]), key_of(hi[0], hi[1], hi[2]));
        let mut keys = Vec::new();
        for kz in k0.0[2]..=k1.0[2] {
            for ky in k0.0[1]..=k1.0[1] {
                for kx in k0.0[0]..=k1.0[0] {
                    keys.push(ChunkKey([kx, ky, kz]));
                }
            }
        }
        // The reference: every chunk's segments together, cut by each chunk's own roofs. A chunk
        // whose own list missed a sphere that reaches it would differ from this.
        let mut all: Vec<Segment> = Vec::new();
        let mut tails: Vec<Segment> = Vec::new();
        for &k in &keys {
            let (segments, cut_tails) = chunk_cuts(&p, low(k));
            all.extend(segments);
            tails.extend(cut_tails);
        }
        let mut carved = 0;
        for &key in &keys {
            let o = low(key);
            let mut want = stamp(&all, &ceilings(&p, [0, 0], key), o);
            let open = stamp(&tails, &tail_roofs(&p, [0, 0], key), o);
            for (w, v) in want.iter_mut().zip(open) {
                *w |= v;
            }
            carved += want.iter().filter(|&&v| v).count();
            assert!(want == full_mask(&p, key), "chunk {:?} differs", key.0);
        }
        assert!(carved > 0, "the mouth carved nothing");
    }

    /// Whether mouth `m`'s own walk is open from its body to its tail: a 6-neighbour path through
    /// the cells its body and tail carve, under the roofs `chunk.rs` uses, joins the two. Only this
    /// mouth's segments count, so a gap at the cut is not filled by a cave nearby.
    fn walk_is_open(p: &Planet, m: &Mouth) -> bool {
        let lo = [0, 1, 2].map(|i| m.node[i].min(m.exit[i]) - 8);
        let hi = [0, 1, 2].map(|i| m.node[i].max(m.exit[i]) + 8);
        let size = [0, 1, 2].map(|i| (hi[i] - lo[i] + 1) as usize);
        let n = size[0] * size[1] * size[2];
        let (mut body, mut tail) = (vec![false; n], vec![false; n]);
        let (k0, k1) = (key_of(lo[0], lo[1], lo[2]), key_of(hi[0], hi[1], hi[2]));
        let c = CHUNK as usize;
        for kz in k0.0[2]..=k1.0[2] {
            for ky in k0.0[1]..=k1.0[1] {
                for kx in k0.0[0]..=k1.0[0] {
                    let key = ChunkKey([kx, ky, kz]);
                    let o = low(key);
                    let b = stamp(std::slice::from_ref(&m.body), &ceilings(p, [0, 0], key), o);
                    let t = stamp(
                        std::slice::from_ref(&m.tail),
                        &tail_roofs(p, [0, 0], key),
                        o,
                    );
                    for (i, (&bv, &tv)) in b.iter().zip(&t).enumerate() {
                        if !bv && !tv {
                            continue;
                        }
                        // the mask's index is (ly * CHUNK + lz) * CHUNK + lx
                        let l = [i % c, i / (c * c), (i / c) % c];
                        let g = [0, 1, 2].map(|a| o[a] + l[a] as i64);
                        if (0..3).any(|a| g[a] < i64::from(lo[a]) || g[a] > i64::from(hi[a])) {
                            continue;
                        }
                        let j = [0, 1, 2].map(|a| (g[a] - i64::from(lo[a])) as usize);
                        let j = (j[1] * size[2] + j[2]) * size[0] + j[0];
                        body[j] |= bv;
                        tail[j] |= tv;
                    }
                }
            }
        }
        let mut seen = body.clone();
        let mut stack: Vec<usize> = (0..n).filter(|&j| body[j]).collect();
        if stack.is_empty() {
            return false;
        }
        let dims = size.map(|v| v as isize);
        while let Some(j) = stack.pop() {
            if tail[j] {
                return true;
            }
            let x = j % size[0];
            let z = (j / size[0]) % size[2];
            let y = j / (size[0] * size[2]);
            let at = [x as isize, y as isize, z as isize];
            for a in 0..3 {
                for s in [-1isize, 1] {
                    let mut q = at;
                    q[a] += s;
                    if q[a] < 0 || q[a] >= dims[a] {
                        continue;
                    }
                    let k = ((q[1] * dims[2] + q[2]) * dims[0] + q[0]) as usize;
                    if (body[k] || tail[k]) && !seen[k] {
                        seen[k] = true;
                        stack.push(k);
                    }
                }
            }
        }
        false
    }

    #[test]
    fn a_mouth_walk_is_open_air() {
        let p = planet();
        let mouths = found(&p);
        let shut: Vec<Mouth> = mouths
            .iter()
            .filter(|m| !walk_is_open(&p, m))
            .copied()
            .collect();
        assert!(
            shut.is_empty(),
            "{} of {} mouths are shut between body and tail, first {:?}",
            shut.len(),
            mouths.len(),
            shut.first()
        );
    }
}

/// The ceiling tests (`cargo test carve::ceiling`).
#[cfg(test)]
mod ceiling {
    use super::*;
    use crate::planet::Params;
    use crate::planet::ground::WaterKind;

    /// The test planet: lakes and landforms on, as the lake tests use, so both kinds of water
    /// are on the map.
    fn planet() -> Planet {
        Planet::new(
            7,
            [200, 200],
            Params {
                landform_permille: 1000,
                lake_permille: 1000,
                ..Params::default()
            },
        )
        .unwrap()
    }

    /// Whether any column within 24 blocks of chunk `(ox, oz)`'s footprint holds water. Scanned
    /// every 4 blocks from a multiple of 8, so it sees every probe the grid has.
    fn water_within_reach(p: &Planet, ox: i32, oz: i32) -> bool {
        let (x0, z0) = (i64::from(ox) - REACH, i64::from(oz) - REACH);
        // the chunk's footprint and a reach on each side
        let end = i64::from(CHUNK) + 2 * REACH;
        (0..end)
            .step_by(4)
            .flat_map(|dz| (0..end).step_by(4).map(move |dx| (dx, dz)))
            .any(|(dx, dz)| {
                let (x, z) = ((x0 + dx) as i32, (z0 + dz) as i32);
                p.water_at(x, z).is_some()
            })
    }

    /// The map's middle, in block coordinates on tile `[0, 0]`. The corner of tile `[0, 0]` is
    /// polar sea, and the map is a whole number of tiles, so this is a chunk boundary.
    fn centre(p: &Planet) -> (i32, i32) {
        ((p.width() / 2 - 512) as i32, (p.height() / 2 - 512) as i32)
    }

    /// Grid points (multiples of 8) of `want` water on the map, looked for in the cells that hold
    /// a river or a lake, in row order: at most `limit` of them.
    fn water_points(p: &Planet, want: WaterKind, limit: usize) -> Vec<(i32, i32)> {
        let c = i64::from(p.cell);
        let mut out = Vec::new();
        for cy in 0..p.grid[1] {
            for cx in 0..p.grid[0] {
                let holds = match want {
                    WaterKind::River => p.is_river(cx, cy),
                    _ => p.lake_level(cx, cy).is_some(),
                };
                if !holds {
                    continue;
                }
                // map coordinates are the cell's blocks less 512 (`u_of`); 512 is a multiple of 8
                let (u0, v0) = (cx as i64 * c, cy as i64 * c);
                for v in (v0..v0 + c).step_by(8) {
                    for u in (u0..u0 + c).step_by(8) {
                        let (x, z) = ((u - 512) as i32, (v - 512) as i32);
                        if p.water_at(x, z).is_some_and(|w| w.kind == want) {
                            out.push((x, z));
                            if out.len() == limit {
                                return out;
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// The chunk key that holds block `(x, z)` on tile `[0, 0]`.
    fn key_of(x: i32, z: i32) -> ChunkKey {
        ChunkKey([x.div_euclid(CHUNK), 0, z.div_euclid(CHUNK)])
    }

    #[test]
    fn ceiling_is_height_minus_12_on_dry_land() {
        let p = planet();
        let mut checked = 0;
        let (k0x, k0z) = (centre(&p).0 / CHUNK, centre(&p).1 / CHUNK);
        for kz in k0z..k0z + 40 {
            for kx in k0x..k0x + 40 {
                let (ox, oz) = (kx * CHUNK, kz * CHUNK);
                if water_within_reach(&p, ox, oz) {
                    continue;
                }
                let roof = ceilings(&p, [0, 0], ChunkKey([kx, 0, kz]));
                for cz in 0..CHUNK {
                    for cx in 0..CHUNK {
                        let c = p.column(ox + cx, oz + cz);
                        let i = (cz * CHUNK + cx) as usize;
                        assert_eq!(roof[i], i64::from(c.height) - 12, "{c:?} at {cx},{cz}");
                    }
                }
                checked += 1;
            }
        }
        assert!(checked > 0, "no chunk away from water on the test planet");
    }

    /// The ceiling of map column `(x, z)` by the rule itself, read from `water_at` at each grid
    /// point within 24 blocks: its height minus 12, or the lowest such bed minus 8 if that is less.
    fn reference_roof(p: &Planet, x: i32, z: i32) -> i64 {
        let mut roof = i64::from(p.column(x, z).height) - 12;
        for pz in (z - 24..=z + 24).filter(|v| v.rem_euclid(8) == 0) {
            for px in (x - 24..=x + 24).filter(|v| v.rem_euclid(8) == 0) {
                if p.water_at(px, pz).is_some() {
                    roof = roof.min(i64::from(p.column(px, pz).height) - 8);
                }
            }
        }
        roof
    }

    #[test]
    fn ceiling_drops_near_a_river_and_a_lake() {
        let p = planet();
        for want in [WaterKind::River, WaterKind::Lake] {
            let points = water_points(&p, want, 5000);
            assert!(!points.is_empty(), "no {want:?} on the test planet");
            let mut dropped = false;
            // about 20 of the points, the first included, to keep the test quick
            for &(x, z) in points.iter().step_by(points.len() / 20 + 1) {
                let key = key_of(x, z);
                let roof = ceilings(&p, [0, 0], key);
                let (ox, oz) = (key.0[0] * CHUNK, key.0[2] * CHUNK);
                for cz in 0..CHUNK {
                    for cx in 0..CHUNK {
                        let (qx, qz) = (ox + cx, oz + cz);
                        let i = (cz * CHUNK + cx) as usize;
                        let rule = reference_roof(&p, qx, qz);
                        assert_eq!(roof[i], rule, "{want:?} at {x},{z}: column {qx},{qz}");
                        dropped |= rule < i64::from(p.column(qx, qz).height) - ROOF;
                    }
                }
            }
            // On this test planet no dry column near a lake is more than 4 blocks above the lake's
            // bed (over all the lake points), so the lake rule lowers none of them. The river
            // banks do rise that far, so the drop is seen there.
            if want == WaterKind::River {
                assert!(dropped, "no ceiling dropped under any river point");
            }
        }
    }

    #[test]
    fn ceiling_agrees_across_chunk_faces() {
        let p = planet();
        let (x, z) = water_points(&p, WaterKind::River, 1)[0];
        let a = key_of(x, z);
        let b = ChunkKey([a.0[0] + 1, 0, a.0[2]]);
        // The reference: each column's ceiling from only the probes within reach of that column.
        // Whatever chunk the column is made in, its ceiling must be this.
        let reference = |cx: i64, cz: i64| {
            let (qx, qz) = (cx, cz);
            let wet = wet_probes(&p, [qx - REACH, qz - REACH], [qx + REACH, qz + REACH]);
            ceiling_at(&p, qx, qz, &wet, ROOF)
        };
        for key in [a, b] {
            let roof = ceilings(&p, [0, 0], key);
            let (ox, oz) = (i64::from(key.0[0] * CHUNK), i64::from(key.0[2] * CHUNK));
            for cz in 0..i64::from(CHUNK) {
                for cx in 0..i64::from(CHUNK) {
                    let i = (cz * i64::from(CHUNK) + cx) as usize;
                    assert_eq!(
                        roof[i],
                        reference(ox + cx, oz + cz),
                        "chunk {:?} at {cx},{cz}",
                        key.0
                    );
                }
            }
        }
    }
}

/// The stamp tests (`cargo test carve::stamp`).
#[cfg(test)]
mod stamp {
    use super::*;
    use crate::planet::Params;
    use crate::planet::caves::segments_near;

    fn planet(cave_permille: u16) -> Planet {
        Planet::new(
            7,
            [200, 200],
            Params {
                cave_permille,
                ..Params::default()
            },
        )
        .unwrap()
    }

    /// The map's middle, in block coordinates on tile `[0, 0]`, a chunk boundary (as the ceiling
    /// tests take it).
    fn centre(p: &Planet) -> (i32, i32) {
        ((p.width() / 2 - 512) as i32, (p.height() / 2 - 512) as i32)
    }

    /// The low corner of chunk `key` on tile `[0, 0]`, in map blocks.
    fn origin(key: ChunkKey) -> [i64; 3] {
        key.0.map(|k| i64::from(k) * i64::from(CHUNK))
    }

    /// Index of local block `(lx, ly, lz)` in a chunk's mask.
    fn cell(lx: i64, ly: i64, lz: i64) -> usize {
        ((ly * i64::from(CHUNK) + lz) * i64::from(CHUNK) + lx) as usize
    }

    /// The mask of chunk `key` on tile `[0, 0]`, from the segments the planet's graph gives.
    fn chunk_mask(p: &Planet, key: ChunkKey) -> Vec<bool> {
        let o = origin(key);
        let lo = o.map(|v| v as i32);
        let hi = o.map(|v| v as i32 + CHUNK - 1);
        stamp(&segments_near(p, lo, hi), &ceilings(p, [0, 0], key), o)
    }

    /// Every sphere a segment walks through, by the same steps `stamp` takes, with no culling.
    fn walk(s: &Segment) -> Vec<([i64; 3], i64)> {
        let a = s.a.map(i64::from);
        let b = s.b.map(i64::from);
        let span = (0..3).map(|i| (b[i] - a[i]).abs()).max().unwrap();
        let n = ((span + 1) / 2).max(1);
        (0..=n)
            .map(|k| {
                let p = [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * k / n);
                let r = i64::from(s.ra) + (i64::from(s.rb) - i64::from(s.ra)) * k / n;
                (p, r)
            })
            .collect()
    }

    #[test]
    fn no_segments_carve_nothing() {
        assert!(stamp(&[], &[i64::MAX; FOOT], [0, 0, 0]).iter().all(|v| !v));
        // with the cave switch at 0 the graph gives no segments, so no chunk is carved
        let p = planet(0);
        let (cx, cz) = centre(&p);
        for ky in 0..6 {
            let key = ChunkKey([cx.div_euclid(CHUNK), ky, cz.div_euclid(CHUNK)]);
            assert!(chunk_mask(&p, key).iter().all(|v| !v), "chunk {:?}", key.0);
        }
    }

    #[test]
    fn nothing_is_carved_above_the_ceiling() {
        // a horizontal tunnel at y 20, with a ceiling of 14 over the whole chunk
        let s = Segment {
            a: [4, 20, 16],
            b: [28, 20, 16],
            ra: 6,
            rb: 6,
        };
        let open = stamp(&[s], &[i64::MAX; FOOT], [0, 0, 0]);
        let low = stamp(&[s], &[14; FOOT], [0, 0, 0]);
        let carved: Vec<usize> = (0..CELLS).filter(|&i| low[i]).collect();
        assert!(
            !carved.is_empty(),
            "the tunnel carved nothing under the ceiling"
        );
        assert!(carved.len() < open.iter().filter(|v| **v).count());
        for i in carved {
            let ly = i / (CHUNK * CHUNK) as usize;
            assert!(ly <= 14, "block at y {ly} is above the ceiling");
        }
        // and with the planet's own ceilings, every carved block is under its column's roof
        let p = planet(300);
        let (cx, cz) = centre(&p);
        let mut carved_any = false;
        for ky in -4..8 {
            for kz in cz.div_euclid(CHUNK) - 12..cz.div_euclid(CHUNK) + 12 {
                for kx in cx.div_euclid(CHUNK) - 12..cx.div_euclid(CHUNK) + 12 {
                    let key = ChunkKey([kx, ky, kz]);
                    let (o, roof) = (origin(key), ceilings(&p, [0, 0], key));
                    let mask = chunk_mask(&p, key);
                    for ly in 0..i64::from(CHUNK) {
                        for lz in 0..i64::from(CHUNK) {
                            for lx in 0..i64::from(CHUNK) {
                                if !mask[cell(lx, ly, lz)] {
                                    continue;
                                }
                                carved_any = true;
                                let col = (lz * i64::from(CHUNK) + lx) as usize;
                                assert!(
                                    o[1] + ly <= roof[col],
                                    "carved above the roof in {:?}",
                                    key.0
                                );
                            }
                        }
                    }
                }
            }
        }
        assert!(carved_any, "no cave on the test planet");
    }

    #[test]
    fn stamps_agree_across_faces() {
        let p = planet(300);
        let (cx, cz) = centre(&p);
        let (kx0, kz0) = (cx.div_euclid(CHUNK), cz.div_euclid(CHUNK));
        // a pair of neighbours with a cave crossing their shared face: carved on both sides in
        // one row of blocks
        let mut found = None;
        'search: for ky in -4..8 {
            for kz in kz0 - 12..kz0 + 12 {
                for kx in kx0 - 12..kx0 + 12 {
                    let (a, b) = (ChunkKey([kx, ky, kz]), ChunkKey([kx + 1, ky, kz]));
                    let (ma, mb) = (chunk_mask(&p, a), chunk_mask(&p, b));
                    let crosses = (0..i64::from(CHUNK)).any(|ly| {
                        (0..i64::from(CHUNK)).any(|lz| ma[cell(31, ly, lz)] && mb[cell(0, ly, lz)])
                    });
                    if crosses {
                        found = Some((a, b, ma, mb));
                        break 'search;
                    }
                }
            }
        }
        let (a, b, ma, mb) = found.expect("no cave crosses a chunk face on the test planet");
        // The reference: every block of both chunks, against every sphere of every segment near
        // the pair, with the ceiling of its column. The chunks must agree with it, and so with
        // each other across the face.
        let lo = origin(a).map(|v| v as i32);
        let hi = origin(b).map(|v| v as i32 + CHUNK - 1);
        let segs = segments_near(&p, lo, hi);
        let spheres: Vec<([i64; 3], i64)> = segs.iter().flat_map(walk).collect();
        for (key, mask) in [(a, ma), (b, mb)] {
            let (o, roof) = (origin(key), ceilings(&p, [0, 0], key));
            for ly in 0..i64::from(CHUNK) {
                for lz in 0..i64::from(CHUNK) {
                    for lx in 0..i64::from(CHUNK) {
                        let g = [o[0] + lx, o[1] + ly, o[2] + lz];
                        let col = (lz * i64::from(CHUNK) + lx) as usize;
                        let want =
                            g[1] <= roof[col] && spheres.iter().any(|&(q, r)| inside(q, r, g));
                        assert_eq!(mask[cell(lx, ly, lz)], want, "block {g:?} of {:?}", key.0);
                    }
                }
            }
        }
    }
}
