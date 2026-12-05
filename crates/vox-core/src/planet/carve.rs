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
use crate::terrain::TILE;
use crate::world::{CHUNK, ChunkKey};

/// Columns in a chunk's footprint. Index `cz * CHUNK + cx`, `z` major, as the chunk's columns are.
const FOOT: usize = (CHUNK * CHUNK) as usize;

/// The rock kept under dry ground, in blocks.
const ROOF: i64 = 12;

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

/// The ceiling tests (`cargo test carve::ceiling`). Stamping gets its own module later.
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
