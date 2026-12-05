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

use super::Planet;
use super::caves::{Segment, segments_near};
use crate::terrain::{TILE, mix};
use crate::world::{CHUNK, ChunkKey};

/// Columns in a chunk's footprint. Index `cz * CHUNK + cx`, `z` major, as the chunk's columns are.
const FOOT: usize = (CHUNK * CHUNK) as usize;

/// The rock kept under dry ground, in blocks. `chunk.rs` reads it to find the cave band.
pub(super) const ROOF: i64 = 12;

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

/// The ceiling of map column `(x, z)`: its height minus 12, lowered to `bed - 8` by the lowest
/// probe within 24 blocks that holds water. `wet` must hold every probe within reach of the column.
fn ceiling_at(planet: &Planet, x: i64, z: i64, wet: &[Wet]) -> i64 {
    let c = planet.column(to_i32(x), to_i32(z));
    let mut roof = i64::from(c.height) - ROOF;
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
            out[i] = ceiling_at(planet, ox + i64::from(cx), oz + i64::from(cz), &wet);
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

/// The cave segments that can reach chunk `origin`'s box (its low corner, in map blocks): what
/// `chunk.rs` stamps into the chunk. pgn.16 adds the mouths here, so `chunk.rs` keeps its one call.
pub(super) fn chunk_segments(planet: &Planet, origin: [i64; 3]) -> Vec<Segment> {
    let lo = origin.map(to_i32);
    let hi = origin.map(|v| to_i32(v + i64::from(CHUNK) - 1));
    segments_near(planet, lo, hi)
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
            ceiling_at(&p, qx, qz, &wet)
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
