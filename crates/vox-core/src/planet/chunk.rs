//! One chunk of a planet tile's ground, made from the map's columns when it is needed (ADR 0008
//! decisions 2 and 4; `docs/design/planet.md`, "Blocks"). A tile's ground is not stored: the map
//! gives each column's height, water and biome, and the blocks of a chunk follow from those by the
//! rules `terrain::fill` uses for a flat tile. Only edits are kept ("Storage: edits only"), so the
//! world server and the edge view can each make any chunk of a tile and agree on it.
//!
//! For each column, with `h` its height and `w` its water top: the top block at `h`, the biome's
//! under block for `under_m` below it, its deep block below that; above `h` up to `w`, water, or
//! snow where the column is an ice cap (an ice sheet); air above `w`.
//!
//! Steep ground shows rock (`docs/design/procgen.md`, section 1): a column whose height differs by
//! more than 2 blocks from an edge neighbour's has the biome's deep block as its top, so a cliff
//! reads as stone. It applies only with `landform_permille` above 0 and the column's legacy strength
//! at full, so a tile made before the release keeps its grass.
//!
//! Arches are carved after the columns (`docs/design/procgen.md`, section 1): the air of each
//! opening in `arch.rs` is cut from the chunk's blocks. Each block is tested on its own position, so
//! the chunks either side of a face cut the same cells.
//!
//! Caves are stamped after the arches, in chunks whose y range meets the cave band (`carve.rs`,
//! section 2): the rock of each stamped sphere under its column's ceiling is cut out.

use super::arch::Arch;
use super::carve;
use super::features::FULL;
use super::{Column, Planet};
use crate::biome;
use crate::terrain::{TILE, mix};
use crate::world::{CHUNK, Chunk, ChunkKey, World};

/// Caves below this depth under the surface are left out of a far chunk (procgen.md, Decisions,
/// "Far field"): a far tile is seen from afar, and nothing that deep shows through the ground.
const FAR_CAVE_DEPTH: i64 = 24;

/// How much of the ground a fill makes. `Full` is what a player's own chunks get. `Far` is what the
/// far field is built from (`Planet::fill_with`): it skips the caves deeper than 24 blocks, and
/// keeps everything else the same, so far and full agree above that depth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    Full,
    Far,
}

/// The palette ids of the ground's blocks, looked up once per palette. A name the palette lacks
/// is `None`: that block is left out, as `terrain::fill` leaves it out. Id = position + 1; 0 is air.
struct Blocks {
    /// Per biome id.
    biomes: Vec<BiomeBlocks>,
    water: Option<u16>,
    snow: Option<u16>,
}

struct BiomeBlocks {
    /// The top blocks; a column with more than one picks one by hash.
    tops: Vec<Option<u16>>,
    under: Option<u16>,
    /// How deep `under` goes, in blocks.
    depth: i32,
    deep: Option<u16>,
}

impl Blocks {
    fn new(palette: &[String]) -> Blocks {
        let id = |name: &str| palette.iter().position(|n| n == name).map(|i| i as u16 + 1);
        Blocks {
            biomes: biome::table()
                .biomes
                .iter()
                .map(|b| BiomeBlocks {
                    tops: b.ground.top.iter().map(|n| id(n)).collect(),
                    under: id(&b.ground.under),
                    depth: crate::whole_blocks(b.ground.under_m),
                    deep: id(&b.ground.deep),
                })
                .collect(),
            water: id("water"),
            snow: id("snow"),
        }
    }
}

/// One column's ground, ready to fill: where its layers stop and which blocks they are.
#[derive(Clone, Copy)]
struct Layers {
    /// The top solid block's height.
    height: i64,
    /// The water's top; equal to `height` when there is no water.
    water: i64,
    ice: bool,
    top: Option<u16>,
    under: Option<u16>,
    depth: i32,
    deep: Option<u16>,
}

/// Map x (or z) of block `local` in tile `t`, where `local` is tile-local as [`Planet::column`]
/// takes it. Clamped to `i32`, so a key far outside the map gives an edge column, not an overflow.
fn map_coord(t: i32, local: i64) -> i32 {
    (i64::from(t) * i64::from(TILE) + local).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// The chunk keys along one axis that overlap blocks `lo..hi`, first and last. None when the
/// range is empty.
fn key_span(lo: i32, hi: i32) -> Option<(i32, i32)> {
    if hi <= lo {
        return None;
    }
    let last = (i64::from(hi) - 1).div_euclid(i64::from(CHUNK));
    Some((lo.div_euclid(CHUNK), last as i32))
}

/// How far a column's height may differ from an edge neighbour's before it is steep, in blocks.
const STEEP_BLOCKS: i64 = 2;

/// The layers of one column at map position `(mx, mz)`. A `steep` column shows the deep block as
/// its top (see the module doc).
fn layers(seed: u64, mx: i32, mz: i32, col: &Column, steep: bool, blocks: &Blocks) -> Layers {
    let b = &blocks.biomes[usize::from(col.biome)];
    // a biome with several tops picks one per column, by the same hash `terrain::fill` uses
    let pick = mix(seed ^ ((mx as u64) << 32) ^ (mz as u64)) % b.tops.len().max(1) as u64;
    let top = if steep {
        b.deep
    } else {
        b.tops.get(pick as usize).copied().flatten()
    };
    Layers {
        height: i64::from(col.height),
        water: i64::from(col.water),
        ice: col.ice,
        top,
        under: b.under,
        depth: b.depth,
        deep: b.deep,
    }
}

/// The blocks of chunk `key`, from the layers of its 32 × 32 columns (`cols`, `z` major).
fn fill_chunk(key: ChunkKey, cols: &[Layers], blocks: &Blocks) -> Chunk {
    // i64: a key from outside the map can be far up or down, and its y must not overflow
    let y0 = i64::from(key.0[1]) * i64::from(CHUNK);
    // Fast path: when every column is deep (below its under-layer) through this whole chunk, and
    // they all name the same deep block, the chunk is that block throughout. Most of a tile is
    // like this, so it is made without a cell-by-cell pass.
    let top_y = y0 + i64::from(CHUNK) - 1;
    let deep = cols.first().and_then(|l| l.deep);
    if !cols.is_empty()
        && cols
            .iter()
            .all(|l| l.deep == deep && top_y < l.height - i64::from(l.depth))
    {
        return Chunk::filled(deep.unwrap_or(0));
    }
    let mut out = Chunk::default();
    for cz in 0..CHUNK {
        for cx in 0..CHUNK {
            let l = cols[(cz * CHUNK + cx) as usize];
            for cy in 0..CHUNK {
                let y = y0 + i64::from(cy);
                let block = if y <= l.height {
                    if y == l.height {
                        l.top
                    } else if y >= l.height - i64::from(l.depth) {
                        l.under
                    } else {
                        l.deep
                    }
                } else if y <= l.water {
                    // an ice sheet: the water's top is snow, not water
                    if l.ice && y == l.water {
                        blocks.snow
                    } else {
                        blocks.water
                    }
                } else {
                    None
                };
                // the cell is given in chunk-local coordinates; `Chunk::set` takes them as they are
                if let Some(b) = block {
                    out.set([cx, cy, cz], b);
                }
            }
        }
    }
    out
}

/// Cuts the openings of `arches` that meet chunk `key` of `tile` out of `chunk`: air in each
/// opening's ellipse. The positions are map coordinates, as the columns' are, and an opening's box
/// is clipped to the chunk before any block is tested.
fn carve_arches(tile: [i32; 2], key: ChunkKey, arches: &[Arch], chunk: &mut Chunk) {
    let [kx, ky, kz] = key.0;
    let origin = [
        i64::from(map_coord(tile[0], i64::from(kx) * i64::from(CHUNK))),
        i64::from(ky) * i64::from(CHUNK),
        i64::from(map_coord(tile[1], i64::from(kz) * i64::from(CHUNK))),
    ];
    for arch in arches {
        let (low, high) = arch.bounds();
        // the chunk-local range of the opening's box; it misses the chunk when one axis is empty
        let mut range = [(0i64, 0i64); 3];
        let mut misses = false;
        for i in 0..3 {
            let lo = (i64::from(low[i]) - origin[i]).max(0);
            let hi = (i64::from(high[i]) - origin[i]).min(i64::from(CHUNK) - 1);
            misses |= lo > hi;
            range[i] = (lo, hi);
        }
        if misses {
            continue;
        }
        for cy in range[1].0..=range[1].1 {
            for cz in range[2].0..=range[2].1 {
                for cx in range[0].0..=range[0].1 {
                    // inside the opening's box, so the position fits in i32
                    let (x, y, z) = (origin[0] + cx, origin[1] + cy, origin[2] + cz);
                    if arch.contains(x as i32, y as i32, z as i32) {
                        chunk.set([cx as i32, cy as i32, cz as i32], 0);
                    }
                }
            }
        }
    }
}

/// Whether chunk `key` may hold cave: its y range meets the band from the lowest column's
/// `height - CAVE_DEPTH` up to the highest column's surface (a mouth's tail reaches it; procgen.md
/// section 2).
/// A chunk outside the band, such as the deep stone, skips the cave work and keeps the fast path.
/// This is only a quick skip: `carve_caves` applies each column's own floor, so a cell's answer
/// does not depend on which chunk holds it.
fn cave_candidate(key: ChunkKey, cols: &[Layers]) -> bool {
    let (Some(low), Some(high)) = (
        cols.iter().map(|l| l.height).min(),
        cols.iter().map(|l| l.height).max(),
    ) else {
        return false;
    };
    let y0 = i64::from(key.0[1]) * i64::from(CHUNK);
    let y1 = y0 + i64::from(CHUNK) - 1;
    y0 <= high && y1 >= low - carve::CAVE_DEPTH
}

/// Cuts the caves that meet chunk `key` of `tile` out of `chunk`: the rock inside each stamped
/// sphere, under its column's ceiling and over its column's floor (`height - CAVE_DEPTH`), and
/// the mouth tails under their surface roofs (`carve::tail_roofs`). The graph and the ceilings are
/// read in map coordinates, so the chunks either side of a face cut the same cells. Off with the
/// cave switch at 0, and skipped for a chunk outside the cave band.
fn carve_caves(
    planet: &Planet,
    tile: [i32; 2],
    key: ChunkKey,
    cols: &[Layers],
    chunk: &mut Chunk,
    detail: Detail,
) {
    if planet.params.cave_permille == 0 || !cave_candidate(key, cols) {
        return;
    }
    // the depth a cave may reach under its column's surface: all of it for a full chunk, and the
    // far field's depth for a far one (the cut below it is never made, so both agree above it)
    let depth = match detail {
        Detail::Full => carve::CAVE_DEPTH,
        Detail::Far => FAR_CAVE_DEPTH,
    };
    let [kx, ky, kz] = key.0;
    // unclamped, unlike `carve_arches`' origin: the cave code works in map blocks as they are and
    // clamps only where it asks the planet (`to_i32`, `ceilings`)
    let origin = [
        i64::from(tile[0]) * i64::from(TILE) + i64::from(kx) * i64::from(CHUNK),
        i64::from(ky) * i64::from(CHUNK),
        i64::from(tile[1]) * i64::from(TILE) + i64::from(kz) * i64::from(CHUNK),
    ];
    let (segments, tails) = carve::chunk_cuts(planet, origin);
    if segments.is_empty() && tails.is_empty() {
        return;
    }
    let roof = carve::ceilings(planet, tile, key);
    let mut mask = carve::stamp(&segments, &roof, origin);
    if !tails.is_empty() {
        let open = carve::stamp(&tails, &carve::tail_roofs(planet, tile, key), origin);
        for (m, o) in mask.iter_mut().zip(open) {
            *m |= o;
        }
    }
    for ly in 0..CHUNK {
        // this row's y in the world; the floor is the cell's own column's, so the same cell is
        // kept or carved whichever chunk holds it
        let y = origin[1] + i64::from(ly);
        for lz in 0..CHUNK {
            for lx in 0..CHUNK {
                let col = (lz * CHUNK + lx) as usize;
                if mask[((ly * CHUNK + lz) * CHUNK + lx) as usize]
                    && y >= cols[col].height - depth
                {
                    chunk.set([lx, ly, lz], 0);
                }
            }
        }
    }
}

impl Planet {
    /// The openings that meet chunk column `(kx, kz)` of `tile`, at any height. Empty with the
    /// landform switch at 0 (`arches_near` says so), so the default ground costs nothing here.
    fn chunk_arches(&self, tile: [i32; 2], kx: i32, kz: i32) -> Vec<Arch> {
        let x0 = map_coord(tile[0], i64::from(kx) * i64::from(CHUNK));
        let z0 = map_coord(tile[1], i64::from(kz) * i64::from(CHUNK));
        let x1 = map_coord(
            tile[0],
            i64::from(kx) * i64::from(CHUNK) + i64::from(CHUNK) - 1,
        );
        let z1 = map_coord(
            tile[1],
            i64::from(kz) * i64::from(CHUNK) + i64::from(CHUNK) - 1,
        );
        self.arches_near([x0, i32::MIN, z0], [x1, i32::MAX, z1])
    }

    /// The layers of the 32 × 32 columns of chunk column `(kx, kz)` of `tile`, `z` major. The
    /// columns are read from a 34 × 34 ring (one column round the chunk column), so each column's
    /// edge neighbours are at hand for the steep-ground rule.
    fn chunk_column(&self, tile: [i32; 2], kx: i32, kz: i32, blocks: &Blocks) -> Vec<Layers> {
        // the rock rule is off for a planet with no landforms: then no ring is read and each
        // column is taken alone, so the default path costs what it did before the rule
        let rock = self.params.landform_permille > 0;
        let side = (CHUNK + 2) as usize;
        let mut ring = Vec::new();
        if rock {
            ring.reserve_exact(side * side);
            for rz in 0..CHUNK + 2 {
                for rx in 0..CHUNK + 2 {
                    let mx = map_coord(
                        tile[0],
                        i64::from(kx) * i64::from(CHUNK) + i64::from(rx) - 1,
                    );
                    let mz = map_coord(
                        tile[1],
                        i64::from(kz) * i64::from(CHUNK) + i64::from(rz) - 1,
                    );
                    ring.push(self.column(mx, mz));
                }
            }
        }
        let mut out = Vec::with_capacity((CHUNK * CHUNK) as usize);
        for cz in 0..CHUNK {
            for cx in 0..CHUNK {
                let mx = map_coord(tile[0], i64::from(kx) * i64::from(CHUNK) + i64::from(cx));
                let mz = map_coord(tile[1], i64::from(kz) * i64::from(CHUNK) + i64::from(cz));
                // the ring's index of this column, one in from the ring's corner
                let i = (cz as usize + 1) * side + cx as usize + 1;
                let centre = if rock { ring[i] } else { self.column(mx, mz) };
                let steep =
                    rock && [i - 1, i + 1, i - side, i + side].iter().any(|&n| {
                        (i64::from(ring[n].height) - i64::from(centre.height)).abs() > STEEP_BLOCKS
                    }) && self.strength(mx, mz) == FULL;
                // hashed on the wrapped column (as `column` itself is), so the same ground gets
                // the same top whichever tile, or lap of the map, it is reached from
                out.push(layers(
                    self.seed,
                    self.u_of(mx) as i32,
                    mz,
                    &centre,
                    steep,
                    blocks,
                ));
            }
        }
        out
    }

    /// Chunk `key` of tile `tile`'s ground: its blocks as the columns give them (see the module
    /// doc). Blocks are looked up by name in `palette`; a name it lacks is left out. Empty where
    /// the chunk is above the ground and the water.
    pub fn chunk(&self, tile: [i32; 2], key: ChunkKey, palette: &[String]) -> Chunk {
        let blocks = Blocks::new(palette);
        let cols = self.chunk_column(tile, key.0[0], key.0[2], &blocks);
        let mut chunk = fill_chunk(key, &cols, &blocks);
        carve_arches(
            tile,
            key,
            &self.chunk_arches(tile, key.0[0], key.0[2]),
            &mut chunk,
        );
        carve_caves(self, tile, key, &cols, &mut chunk, Detail::Full);
        chunk
    }

    /// Puts the chunks of `tile`'s ground that overlap `world.bounds` into `world`, skipping any
    /// that are empty (full detail; see [`Planet::fill_with`]).
    pub fn fill(&self, world: &mut World, tile: [i32; 2], palette: &[String]) {
        self.fill_with(world, tile, palette, Detail::Full);
    }

    /// [`Planet::fill`] at a given `detail`. Each chunk replaces what the world had there, so call it
    /// on a world with no edits in those chunks. The columns of a chunk column are made once and
    /// shared by every chunk of it, and a chunk column's chunks above its highest block are not made.
    pub fn fill_with(&self, world: &mut World, tile: [i32; 2], palette: &[String], detail: Detail) {
        let b = world.bounds;
        let (Some((kx0, kx1)), Some((kz0, kz1)), Some((ky0, _))) = (
            key_span(b.lo[0], b.hi[0]),
            key_span(b.lo[2], b.hi[2]),
            key_span(b.lo[1], b.hi[1]),
        ) else {
            return;
        };
        let blocks = Blocks::new(palette);
        let top_bound = i64::from(b.hi[1]) - 1;
        for kz in kz0..=kz1 {
            for kx in kx0..=kx1 {
                let cols = self.chunk_column(tile, kx, kz, &blocks);
                let arches = self.chunk_arches(tile, kx, kz);
                let top = cols
                    .iter()
                    .map(|l| l.height.max(l.water))
                    .max()
                    .unwrap_or(i64::MIN);
                let top = top.min(top_bound);
                if top < i64::from(b.lo[1]) {
                    continue;
                }
                let ky1 = top.div_euclid(i64::from(CHUNK)) as i32;
                for ky in ky0..=ky1 {
                    let key = ChunkKey([kx, ky, kz]);
                    let mut chunk = fill_chunk(key, &cols, &blocks);
                    carve_arches(tile, key, &arches, &mut chunk);
                    carve_caves(self, tile, key, &cols, &mut chunk, detail);
                    if !chunk.is_empty() {
                        world.put_chunk(key, chunk);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::Params;
    use crate::world::Bounds;
    use std::collections::HashMap;

    /// A palette with every block name the biome table uses, plus water and snow, sorted.
    fn palette() -> Vec<String> {
        let mut names = vec!["water".to_string(), "snow".to_string()];
        for b in &biome::table().biomes {
            names.extend(b.ground.top.iter().cloned());
            names.push(b.ground.under.clone());
            names.push(b.ground.deep.clone());
        }
        names.sort();
        names.dedup();
        names
    }

    /// A column that is deep through the whole chunk (below its under-layer, with the same deep block).
    fn deep_column(deep: Option<u16>) -> Layers {
        Layers {
            height: 1000,
            water: 1000,
            ice: false,
            top: Some(1),
            under: Some(2),
            depth: 3,
            deep,
        }
    }

    /// Every cell of `a` and `b` is the same block.
    fn same_cells(a: &Chunk, b: &Chunk) -> bool {
        (0..CHUNK)
            .all(|y| (0..CHUNK).all(|z| (0..CHUNK).all(|x| a.get([x, y, z]) == b.get([x, y, z]))))
    }

    #[test]
    fn a_deep_stone_chunk_is_the_same_as_one_made_cell_by_cell() {
        let blocks = Blocks {
            biomes: Vec::new(),
            water: None,
            snow: None,
        };
        // chunk 0 is y 0..31: under every column's ground (its deep layer starts 997 down)
        let cols = vec![deep_column(Some(3)); (CHUNK * CHUNK) as usize];
        let fast = fill_chunk(ChunkKey([0, 0, 0]), &cols, &blocks);
        let mut slow = Chunk::default();
        for y in 0..CHUNK {
            for z in 0..CHUNK {
                for x in 0..CHUNK {
                    slow.set([x, y, z], 3);
                }
            }
        }
        assert!(same_cells(&fast, &slow));
        assert_eq!(fast.is_empty(), slow.is_empty());
        // one column that names no deep block breaks the run: the chunk is made cell by cell, and
        // that column is air
        let mut mixed = cols.clone();
        mixed[5] = deep_column(None);
        let made = fill_chunk(ChunkKey([0, 0, 0]), &mixed, &blocks);
        assert_eq!(made.get([5, 0, 0]), 0);
        assert_eq!(made.get([6, 0, 0]), 3);
    }

    #[test]
    fn filled_zero_is_empty_and_filled_stone_is_solid() {
        assert!(Chunk::filled(0).is_empty());
        let stone = Chunk::filled(3);
        assert!(!stone.is_empty());
        assert_eq!(stone.get([31, 31, 31]), 3);
    }

    fn ids_of(palette: &[String]) -> HashMap<&str, u16> {
        palette
            .iter()
            .enumerate()
            .map(|(i, n)| (n.as_str(), i as u16 + 1))
            .collect()
    }

    /// One cell by the rules, one column at a time: the column at map `(mx, mz)` gives the
    /// layers, names come from the palette, and a name it lacks is air.
    fn expected(
        planet: &Planet,
        ids: &HashMap<&str, u16>,
        mx: i32,
        mz: i32,
        col: &Column,
        y: i32,
    ) -> u16 {
        let id = |name: &str| ids.get(name).copied().unwrap_or(0);
        let g = &biome::table().biomes[usize::from(col.biome)].ground;
        let (h, w) = (col.height, col.water);
        if y <= h {
            if y == h {
                let pick = mix(planet.seed ^ ((planet.u_of(mx) as i32 as u64) << 32) ^ (mz as u64))
                    % g.top.len().max(1) as u64;
                g.top.get(pick as usize).map_or(0, |n| id(n))
            } else if y >= h - crate::whole_blocks(g.under_m) {
                id(&g.under)
            } else {
                id(&g.deep)
            }
        } else if y <= w {
            if col.ice && y == w {
                id("snow")
            } else {
                id("water")
            }
        } else {
            0
        }
    }

    /// The east edge of the last tile and the west edge of the first are the same ground.
    #[test]
    fn chunks_agree_across_the_wrap() {
        let planet = Planet::new(7, [64, 32], Params::default()).unwrap();
        let pal = palette();
        for (ky, kz) in [(0, 0), (-1, 3), (1, -5)] {
            let east = planet.chunk([64, 10], ChunkKey([-16, ky, kz]), &pal);
            let west = planet.chunk([0, 10], ChunkKey([-16, ky, kz]), &pal);
            assert!(east == west, "a lap of the map later, the same chunk");
            let last = planet.chunk([63, 10], ChunkKey([16, ky, kz]), &pal);
            let first = planet.chunk([0, 10], ChunkKey([-16, ky, kz]), &pal);
            assert!(last == first, "tile 63's x 512.. is tile 0's x -512..");
        }
    }

    #[test]
    fn chunk_matches_column_by_column() {
        // The column rule's own test, so the version 2 switches are off. Caves are carved after
        // the column rule and are checked in `caves`; rock and arches need their own oracle.
        let planet = Planet::new(7, [64, 32], crate::planet::v2_params()).unwrap();
        let pal = palette();
        let ids = ids_of(&pal);
        let tile = [3, 5];
        // a 2 × 2 block of chunk columns at the tile's corner: 64 × 64 map columns
        let cols: Vec<Column> = (0..64)
            .flat_map(|lz| (0..64).map(move |lx| (lx, lz)))
            .map(|(lx, lz)| planet.column(map_coord(tile[0], lx), map_coord(tile[1], lz)))
            .collect();
        let top = cols.iter().map(|c| c.height.max(c.water)).max().unwrap();
        let (ky_lo, ky_hi) = ((-256i32).div_euclid(CHUNK), top.div_euclid(CHUNK));
        let mut solid = 0usize;
        for kz in 0..2 {
            for kx in 0..2 {
                for ky in ky_lo..=ky_hi {
                    let chunk = planet.chunk(tile, ChunkKey([kx, ky, kz]), &pal);
                    for cz in 0..CHUNK {
                        for cx in 0..CHUNK {
                            let (lx, lz) = (kx * CHUNK + cx, kz * CHUNK + cz);
                            let col = cols[(lz * 64 + lx) as usize];
                            let (mx, mz) =
                                (map_coord(tile[0], lx.into()), map_coord(tile[1], lz.into()));
                            for cy in 0..CHUNK {
                                let y = ky * CHUNK + cy;
                                let want = expected(&planet, &ids, mx, mz, &col, y);
                                let got = chunk.get([cx, cy, cz]);
                                assert_eq!(
                                    got,
                                    want,
                                    "column ({mx}, {y}, {mz}) of chunk {:?}",
                                    [kx, ky, kz]
                                );
                                solid += usize::from(got != 0);
                            }
                        }
                    }
                }
            }
        }
        assert!(solid > 0, "the window holds no ground at all");
    }

    #[test]
    fn fill_matches_chunk_per_key() {
        let planet = Planet::new(7, [64, 32], Params::default()).unwrap();
        let pal = palette();
        let tile = [3, 5];
        let bounds = Bounds {
            lo: [-64, -256, -64],
            hi: [64, 512, 64],
        };
        let mut world = World::new(bounds, 1000);
        planet.fill(&mut world, tile, &pal);
        let mut any = false;
        for kz in -2..=1 {
            for kx in -2..=1 {
                for ky in -8..=15 {
                    let key = ChunkKey([kx, ky, kz]);
                    let want = planet.chunk(tile, key, &pal);
                    let got = world.chunk(key).cloned().unwrap_or_default();
                    assert!(want == got, "chunk {:?} differs from fill", key.0);
                    any |= !want.is_empty();
                }
            }
        }
        assert!(any, "the window holds no ground at all");
    }

    /// Steep by the rule's own words: the height differs by more than 2 blocks from an edge
    /// neighbour's. The test's oracle, written apart from `chunk_column`.
    fn steep_by_hand(planet: &Planet, mx: i32, mz: i32) -> bool {
        let h = planet.column(mx, mz).height;
        [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .any(|(dx, dz)| (planet.column(mx + dx, mz + dz).height - h).abs() > 2)
    }

    /// Every cell of the chunks over the 64 × 64 window at tile-local `origin` in `tile` equals
    /// the rule `expected` gives, which is version 2's (no rock). Returns how many of the window's
    /// columns are steep, so the caller knows the window was a real test. The window must lie in
    /// `tile` (both coordinates of `origin` a multiple of `CHUNK` in `0..=960`).
    fn window_is_v2(planet: &Planet, tile: [i32; 2], origin: [i64; 2]) -> usize {
        let pal = palette();
        let ids = ids_of(&pal);
        let at = |lx: i64, lz: i64| {
            (
                map_coord(tile[0], origin[0] + lx),
                map_coord(tile[1], origin[1] + lz),
            )
        };
        let cols: Vec<Column> = (0..64)
            .flat_map(|lz| (0..64).map(move |lx| (lx, lz)))
            .map(|(lx, lz)| {
                let (mx, mz) = at(lx, lz);
                planet.column(mx, mz)
            })
            .collect();
        let top = cols.iter().map(|c| c.height.max(c.water)).max().unwrap();
        let (ky_lo, ky_hi) = ((-256i32).div_euclid(CHUNK), top.div_euclid(CHUNK));
        // the origin is a whole number of chunk columns, so the window's chunks are whole chunks
        let (ox, oz) = (origin[0] as i32 / CHUNK, origin[1] as i32 / CHUNK);
        for kz in 0..2 {
            for kx in 0..2 {
                for ky in ky_lo..=ky_hi {
                    let key = [ox + kx, ky, oz + kz];
                    let chunk = planet.chunk(tile, ChunkKey(key), &pal);
                    for cz in 0..CHUNK {
                        for cx in 0..CHUNK {
                            let (lx, lz) = (kx * CHUNK + cx, kz * CHUNK + cz);
                            let col = cols[(lz * 64 + lx) as usize];
                            let (mx, mz) = at(lx.into(), lz.into());
                            for cy in 0..CHUNK {
                                let y = ky * CHUNK + cy;
                                let want = expected(planet, &ids, mx, mz, &col, y);
                                assert_eq!(
                                    chunk.get([cx, cy, cz]),
                                    want,
                                    "column ({mx}, {y}, {mz}) of chunk {key:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
        (0..64)
            .flat_map(|lz| (0..64).map(move |lx| (lx, lz)))
            .filter(|&(lx, lz)| {
                let (mx, mz) = at(lx, lz);
                steep_by_hand(planet, mx, mz)
            })
            .count()
    }

    #[test]
    fn steep_columns_show_rock() {
        let planet = Planet::new(
            7,
            [64, 32],
            Params {
                landform_permille: 1000,
                ..Params::default()
            },
        )
        .unwrap();
        let pal = palette();
        let ids = ids_of(&pal);
        let mut chunks: HashMap<([i32; 2], [i32; 3]), Chunk> = HashMap::new();
        let mut steep = 0usize;
        // steep columns whose deep block is not one of their biome's tops, so the rule changes
        // the top; a steep column of any other kind would pass with the rule off
        let mut visible = 0usize;
        // Steep columns are rare (under one column in a hundred with the switch on), so these
        // tiles were found by a scan, and each has one in its first 64 × 64 corner.
        for tile in [[49, 3], [49, 2], [48, 4]] {
            for kz in 0..2 {
                for kx in 0..2 {
                    for lz in 0..CHUNK {
                        for lx in 0..CHUNK {
                            let (mx, mz) = (
                                map_coord(tile[0], i64::from(kx * CHUNK + lx)),
                                map_coord(tile[1], i64::from(kz * CHUNK + lz)),
                            );
                            let col = planet.column(mx, mz);
                            // the top block is at the column's height, in the chunk that holds it
                            let ky = col.height.div_euclid(CHUNK);
                            let key = [kx, ky, kz];
                            let chunk = chunks
                                .entry((tile, key))
                                .or_insert_with(|| planet.chunk(tile, ChunkKey(key), &pal));
                            let cy = col.height.rem_euclid(CHUNK);
                            let got = chunk.get([lx, cy, lz]);
                            if !steep_by_hand(&planet, mx, mz) {
                                // a flat column keeps the top its biome gives it
                                assert_eq!(
                                    got,
                                    expected(&planet, &ids, mx, mz, &col, col.height),
                                    "flat column ({mx}, {}, {mz}) keeps its normal top",
                                    col.height
                                );
                                continue;
                            }
                            let ground = &biome::table().biomes[usize::from(col.biome)].ground;
                            assert_eq!(
                                got,
                                ids[ground.deep.as_str()],
                                "steep column ({mx}, {}, {mz}) shows its deep block",
                                col.height
                            );
                            if !ground.top.contains(&ground.deep) {
                                visible += 1;
                            }
                            steep += 1;
                        }
                    }
                }
            }
        }
        assert!(steep > 0, "no steep columns in the windows");
        assert!(
            visible > 0,
            "every steep column's deep block is one of its biome's tops, so the rule is not seen"
        );
    }

    #[test]
    fn steep_columns_unchanged_with_the_switch_at_0() {
        let planet = Planet::new(7, [64, 32], crate::planet::v2_params()).unwrap();
        // tile 42, 1's steep columns are on its west edge, at local z 496..500
        let steep = window_is_v2(&planet, [42, 1], [0, 480]);
        assert!(steep > 0, "the window has no steep columns to test");
    }

    #[test]
    fn steep_columns_unchanged_inside_a_legacy_tile() {
        let planet = Planet::new(
            7,
            [64, 32],
            Params {
                landform_permille: 1000,
                legacy: vec![[42, 1]],
                ..Params::default()
            },
        )
        .unwrap();
        let steep = window_is_v2(&planet, [42, 1], [0, 480]);
        assert!(steep > 0, "the legacy window has no steep columns to test");
    }

    /// The chunk keys of `tile` that overlap the map box `lo..=hi` (`[x, y, z]`, inclusive).
    fn keys_over(tile: [i32; 2], lo: [i32; 3], hi: [i32; 3]) -> Vec<ChunkKey> {
        let local = |m: i32, t: i32| m - t * TILE;
        let (Some((x0, x1)), Some((y0, y1)), Some((z0, z1))) = (
            key_span(local(lo[0], tile[0]), local(hi[0], tile[0]) + 1),
            key_span(lo[1], hi[1] + 1),
            key_span(local(lo[2], tile[1]), local(hi[2], tile[1]) + 1),
        ) else {
            return Vec::new();
        };
        let mut keys = Vec::new();
        for kz in z0..=z1 {
            for ky in y0..=y1 {
                for kx in x0..=x1 {
                    keys.push(ChunkKey([kx, ky, kz]));
                }
            }
        }
        keys
    }

    /// The first opening of the test map (the one `arch.rs`'s tests use), and its tile.
    fn first_arch(planet: &Planet) -> (Arch, [i32; 2]) {
        let (w, h) = (planet.width() as i32, planet.height() as i32);
        let found = planet.arches_near([-512, -4096, -512], [w - 513, 1 << 20, h - 513]);
        let a = *found.first().expect("an arch on the test map");
        (a, [a.x.div_euclid(TILE), a.z.div_euclid(TILE)])
    }

    /// An opening crosses chunk faces, and the chunks either side of each face cut the same cells:
    /// every chunk over its box is the ground with the opening's blocks taken out.
    #[test]
    fn arch_chunks_agree_across_faces() {
        let planet = Planet::new(
            7,
            [64, 32],
            Params {
                landform_permille: 1000,
                cave_permille: 0,
                ..Params::default()
            },
        )
        .unwrap();
        let pal = palette();
        let blocks = Blocks::new(&pal);
        let (a, tile) = first_arch(&planet);
        let (lo, hi) = a.bounds();
        let keys = keys_over(tile, lo, hi);
        assert!(
            keys.len() > 1,
            "the opening lies in one chunk: no face to test"
        );
        let arches = planet.arches_near(lo, hi);
        let mut cut = 0usize;
        for key in keys {
            let cols = planet.chunk_column(tile, key.0[0], key.0[2], &blocks);
            let ground = fill_chunk(key, &cols, &blocks);
            let got = planet.chunk(tile, key, &pal);
            for cy in 0..CHUNK {
                for cz in 0..CHUNK {
                    for cx in 0..CHUNK {
                        let x = map_coord(
                            tile[0],
                            i64::from(key.0[0]) * i64::from(CHUNK) + i64::from(cx),
                        );
                        let z = map_coord(
                            tile[1],
                            i64::from(key.0[2]) * i64::from(CHUNK) + i64::from(cz),
                        );
                        let y = key.0[1] * CHUNK + cy;
                        let open = arches.iter().any(|b| b.contains(x, y, z));
                        let base = ground.get([cx, cy, cz]);
                        let want = if open { 0 } else { base };
                        assert_eq!(
                            got.get([cx, cy, cz]),
                            want,
                            "block ({x}, {y}, {z}) of {key:?}"
                        );
                        cut += usize::from(open && base != 0);
                    }
                }
            }
        }
        assert!(cut > 0, "the opening cuts no rock");
    }

    /// With the landform switch at 0 the opening's chunks are version 2's ground: nothing is cut.
    #[test]
    fn arch_switch_at_0_equals_version_2() {
        let on = Planet::new(
            7,
            [64, 32],
            Params {
                landform_permille: 1000,
                ..Params::default()
            },
        )
        .unwrap();
        let (a, tile) = first_arch(&on);
        let (lo, hi) = a.bounds();
        let off = Planet::new(7, [64, 32], crate::planet::v2_params()).unwrap();
        let pal = palette();
        let ids = ids_of(&pal);
        for key in keys_over(tile, lo, hi) {
            let chunk = off.chunk(tile, key, &pal);
            for cy in 0..CHUNK {
                for cz in 0..CHUNK {
                    for cx in 0..CHUNK {
                        let mx = map_coord(
                            tile[0],
                            i64::from(key.0[0]) * i64::from(CHUNK) + i64::from(cx),
                        );
                        let mz = map_coord(
                            tile[1],
                            i64::from(key.0[2]) * i64::from(CHUNK) + i64::from(cz),
                        );
                        let y = key.0[1] * CHUNK + cy;
                        let col = off.column(mx, mz);
                        assert_eq!(
                            chunk.get([cx, cy, cz]),
                            expected(&off, &ids, mx, mz, &col, y),
                            "column ({mx}, {y}, {mz}) of {key:?}"
                        );
                    }
                }
            }
        }
    }

    /// For the 32 × 32 corner of each tile in `tiles`, which must all be ice cap: the block on the
    /// top of each column is snow, whether the top is water (an ice sheet) or ground. Returns how
    /// many columns had water and how many had ground on top.
    fn snow_on_top(planet: &Planet, tiles: impl Iterator<Item = [i32; 2]>) -> (usize, usize) {
        let pal = palette();
        let snow = ids_of(&pal)["snow"];
        let (mut on_water, mut on_ground) = (0, 0);
        for tile in tiles {
            let mut chunks: HashMap<i32, Chunk> = HashMap::new();
            for lz in 0..CHUNK {
                for lx in 0..CHUNK {
                    let col =
                        planet.column(map_coord(tile[0], lx.into()), map_coord(tile[1], lz.into()));
                    assert!(
                        col.ice,
                        "column ({lx}, {lz}) of tile {tile:?} is not an ice cap"
                    );
                    let top = col.height.max(col.water);
                    let ky = top.div_euclid(CHUNK);
                    let chunk = chunks
                        .entry(ky)
                        .or_insert_with(|| planet.chunk(tile, ChunkKey([0, ky, 0]), &pal));
                    assert_eq!(
                        chunk.get([lx, top, lz]),
                        snow,
                        "no snow on top of column ({lx}, {lz}) of tile {tile:?}"
                    );
                    if col.water > col.height {
                        on_water += 1;
                    } else {
                        on_ground += 1;
                    }
                }
            }
        }
        (on_water, on_ground)
    }

    #[test]
    fn ice_cap_has_snow_on_top() {
        // Seed 7's north cap (tile row 0, `ice_rows` 3 tiles deep) is all sea: snow on the water.
        let planet = Planet::new(7, [64, 32], crate::planet::v2_params()).unwrap();
        let (on_water, _) = snow_on_top(&planet, (0..64).map(|i| [i, 0]));
        assert!(on_water > 0, "no ice-cap column with water in tile row 0");
        // With the cap over the whole map, land is ice too: snow on the ground.
        let all_ice = Params {
            ice_rows: 1000,
            ..crate::planet::v2_params()
        };
        let planet = Planet::new(7, [64, 32], all_ice).unwrap();
        let (on_water, on_ground) = snow_on_top(
            &planet,
            (0..64)
                .step_by(5)
                .flat_map(|i| (0..32).step_by(4).map(move |j| [i, j])),
        );
        assert!(
            on_water > 0 && on_ground > 0,
            "water {on_water}, ground {on_ground}: need both"
        );
    }

    /// How long `chunk` takes for 100 surface chunks, in release. Run by hand:
    /// `cargo test -p vox-core planet::chunk::tests::timing --release -- --ignored --nocapture`.
    #[test]
    #[ignore = "timing only; run in release"]
    fn timing_surface_chunks() {
        let planet = Planet::new(7, [64, 32], Params::default()).unwrap();
        let pal = palette();
        let tile = [3, 5];
        let mut keys = Vec::new();
        for kz in 0..10 {
            for kx in 0..10 {
                let col = planet.column(
                    map_coord(tile[0], i64::from(kx) * 32),
                    map_coord(tile[1], i64::from(kz) * 32),
                );
                keys.push(ChunkKey([kx, col.height.div_euclid(CHUNK), kz]));
            }
        }
        let start = std::time::Instant::now();
        let mut solid = 0usize;
        for key in &keys {
            let c = planet.chunk(tile, *key, &pal);
            solid += usize::from(!c.is_empty());
            std::hint::black_box(&c);
        }
        let took = start.elapsed();
        println!(
            "chunk(): {} surface chunks ({solid} with blocks) in {took:?}",
            keys.len()
        );
    }
}

/// Caves carved into chunks (`docs/design/procgen.md`, section 2). The rock a cave takes is the
/// difference between a planet with caves and the same planet with the cave switch at 0.
#[cfg(test)]
mod carve_chunks {
    use super::*;
    use crate::planet::Params;
    use crate::planet::caves::Segment;
    use crate::planet::ground::WaterKind;
    use crate::world::Bounds;
    use std::collections::HashMap;

    /// A palette with every block name the biome table uses, plus water and snow, sorted.
    fn palette() -> Vec<String> {
        let mut names = vec!["water".to_string(), "snow".to_string()];
        for b in &biome::table().biomes {
            names.extend(b.ground.top.iter().cloned());
            names.push(b.ground.under.clone());
            names.push(b.ground.deep.clone());
        }
        names.sort();
        names.dedup();
        names
    }

    /// The test planet with caves, and the same planet with the cave switch at 0. Lakes and
    /// landforms are on, so both kinds of water and the arches are there.
    fn pair() -> (Planet, Planet) {
        let make = |cave_permille| {
            Planet::new(
                7,
                [200, 200],
                Params {
                    landform_permille: 1000,
                    lake_permille: 1000,
                    cave_permille,
                    ..Params::default()
                },
            )
            .unwrap()
        };
        (make(300), make(0))
    }

    /// The map's middle, in block coordinates on tile `[0, 0]`: a chunk corner.
    fn centre(p: &Planet) -> (i32, i32) {
        ((p.width() / 2 - 512) as i32, (p.height() / 2 - 512) as i32)
    }

    /// The world of `planet`'s ground over the chunk-aligned box `lo..hi` (blocks), on tile `[0, 0]`.
    fn world_over(planet: &Planet, lo: [i32; 3], hi: [i32; 3]) -> World {
        let mut world = World::new(Bounds { lo, hi }, 1000);
        planet.fill(&mut world, [0, 0], &palette());
        world
    }

    /// Whether block `g` is carved: solid ground that the cave world leaves as air.
    fn carved(ground: &World, caves: &World, g: [i32; 3]) -> bool {
        ground.get(g) != 0 && caves.get(g) == 0
    }

    /// The spheres a segment is stamped with, in `stamp`'s steps. No culling: the reference.
    fn sphere_steps(s: &Segment) -> Vec<([i64; 3], i64)> {
        let a = s.a.map(i64::from);
        let b = s.b.map(i64::from);
        let span = (0..3).map(|i| (b[i] - a[i]).abs()).max().unwrap_or(0);
        let n = ((span + 1) / 2).max(1);
        (0..=n)
            .map(|k| {
                let p = [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * k / n);
                let r = i64::from(s.ra) + (i64::from(s.rb) - i64::from(s.ra)) * k / n;
                (p, r)
            })
            .collect()
    }

    /// The six face neighbours of a block.
    const FACES: [[i32; 3]; 6] = [
        [1, 0, 0],
        [-1, 0, 0],
        [0, 1, 0],
        [0, -1, 0],
        [0, 0, 1],
        [0, 0, -1],
    ];

    /// Whether block `n` is generated water: above its column's ground, under the column's water
    /// top.
    fn is_water(p: &Planet, n: [i32; 3]) -> bool {
        p.water_at(n[0], n[2])
            .is_some_and(|w| n[1] > p.column(n[0], n[2]).height && n[1] <= w.level)
    }

    /// Grid points (block x, z) where the water is of `want`, in cell order, at most `limit`. A
    /// point is looked for in each cell that holds such water, on an 8-block grid.
    fn water_points(p: &Planet, want: WaterKind, limit: usize) -> Vec<(i32, i32)> {
        let cell = i64::from(p.cell);
        let mut out = Vec::new();
        for cy in 0..p.grid[1] {
            for cx in 0..p.grid[0] {
                let holds = match want {
                    WaterKind::River => p.is_river(cx, cy),
                    WaterKind::Lake => p.lake_level(cx, cy).is_some(),
                    WaterKind::Sea => true,
                };
                if !holds {
                    continue;
                }
                let (u0, v0) = (cx as i64 * cell, cy as i64 * cell);
                for v in (v0..v0 + cell).step_by(8) {
                    for u in (u0..u0 + cell).step_by(8) {
                        let (x, z) = ((u - 512) as i32, (v - 512) as i32);
                        // a sea point must have dry land within 24 blocks, so it is a coast
                        let coast = want != WaterKind::Sea
                            || [(24, 0), (-24, 0), (0, 24), (0, -24)]
                                .iter()
                                .any(|&(dx, dz)| {
                                    let c = p.column(x + dx, z + dz);
                                    c.water <= c.height
                                });
                        if coast && p.water_at(x, z).is_some_and(|w| w.kind == want) {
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

    /// A cave crossing a chunk face cuts the same blocks on both sides: the chunks either side of
    /// the face agree with the rule applied to the whole row of blocks at once. Four faces are
    /// checked, each where carving reaches one side of the face (so a chunk the other side skips
    /// shows up). The rule includes each column's floor, `height - CAVE_DEPTH`.
    #[test]
    fn cave_chunks_agree_across_faces() {
        let (caves_p, ground_p) = pair();
        let (cx, cz) = centre(&caves_p);
        let lo = [cx - 256, -256, cz - 256];
        let hi = [cx + 256, 512, cz + 256];
        let caves = world_over(&caves_p, lo, hi);
        let ground = world_over(&ground_p, lo, hi);
        let mut faces = Vec::new();
        'search: for ay in (lo[1]..hi[1]).step_by(32) {
            for az in (lo[2]..hi[2] - 32).step_by(32) {
                for ax in (lo[0]..hi[0] - 32).step_by(32) {
                    let touches = (0..32).any(|ly| {
                        (0..32).any(|lz| {
                            carved(&ground, &caves, [ax + 31, ay + ly, az + lz])
                                || carved(&ground, &caves, [ax + 32, ay + ly, az + lz])
                        })
                    });
                    if touches {
                        faces.push([ax, ay, az]);
                        if faces.len() == 4 {
                            break 'search;
                        }
                    }
                }
            }
        }
        assert!(
            !faces.is_empty(),
            "no cave meets a chunk face in the test window"
        );
        for [ax, ay, az] in faces {
            check_face(&caves_p, &ground, &caves, [ax, ay, az]);
        }
    }

    /// The 64 × 32 × 32 box from `[ax, ay, az]` checked block by block against the rule: a block
    /// is cut when a sphere of the cuts that reach the box holds it, under its column's ceiling (a
    /// mouth's tail under its tail roof) and over its column's floor.
    fn check_face(caves_p: &Planet, ground: &World, caves: &World, [ax, ay, az]: [i32; 3]) {
        // The reference: every block of the two chunks against every sphere of the cuts that
        // reach them, under the roof of its column (each chunk's roofs, read once). The cuts come
        // from `chunk_cuts`, so the mouths are in the reference too. The window is whole chunks.
        let mut bodies: Vec<([i64; 3], i64)> = Vec::new();
        let mut tails: Vec<([i64; 3], i64)> = Vec::new();
        for kz in az.div_euclid(CHUNK)..=(az + 31).div_euclid(CHUNK) {
            for ky in ay.div_euclid(CHUNK)..=(ay + 31).div_euclid(CHUNK) {
                for kx in ax.div_euclid(CHUNK)..=(ax + 63).div_euclid(CHUNK) {
                    let origin = [kx, ky, kz].map(|k| i64::from(k) * i64::from(CHUNK));
                    let (segments, cut_tails) = carve::chunk_cuts(caves_p, origin);
                    bodies.extend(segments.iter().flat_map(sphere_steps));
                    tails.extend(cut_tails.iter().flat_map(sphere_steps));
                }
            }
        }
        // per chunk column: the roofs, the tail roofs and the floors (`z` major, as the chunk's
        // columns are)
        type Columns = ([i64; 1024], [i64; 1024], [i64; 1024]);
        let mut roofs: HashMap<(i32, i32), Columns> = HashMap::new();
        for x in ax..ax + 64 {
            for y in ay..ay + 32 {
                for z in az..az + 32 {
                    let g = [x, y, z];
                    let key = (x.div_euclid(CHUNK), z.div_euclid(CHUNK));
                    let (roof, tail_roof, floor) = roofs.entry(key).or_insert_with(|| {
                        let floor: [i64; 1024] = std::array::from_fn(|i| {
                            let fx = key.0 * CHUNK + (i as i32) % CHUNK;
                            let fz = key.1 * CHUNK + (i as i32) / CHUNK;
                            i64::from(caves_p.column(fx, fz).height) - carve::CAVE_DEPTH
                        });
                        let chunk = ChunkKey([key.0, 0, key.1]);
                        (
                            carve::ceilings(caves_p, [0, 0], chunk),
                            carve::tail_roofs(caves_p, [0, 0], chunk),
                            floor,
                        )
                    });
                    let col = ((z - key.1 * CHUNK) * CHUNK + (x - key.0 * CHUNK)) as usize;
                    let gi = g.map(i64::from);
                    let cut = gi[1] >= floor[col]
                        && ((gi[1] <= roof[col]
                            && bodies.iter().any(|&(q, r)| carve::inside(q, r, gi)))
                            || (gi[1] <= tail_roof[col]
                                && tails.iter().any(|&(q, r)| carve::inside(q, r, gi))));
                    let want = if cut { 0 } else { ground.get(g) };
                    assert_eq!(caves.get(g), want, "block {g:?}");
                }
            }
        }
    }

    /// No carved block touches generated water (the ceiling rule, `carve.rs`), over the chunks
    /// around a river, a lake and a coast.
    #[test]
    fn no_cave_cell_touches_water() {
        let (caves_p, ground_p) = pair();
        for want in [WaterKind::River, WaterKind::Lake, WaterKind::Sea] {
            let points = water_points(&caves_p, want, 3);
            assert!(!points.is_empty(), "no {want:?} on the test planet");
            // carved blocks near this kind of water, over its points
            let mut carved_near = 0usize;
            for (wx, wz) in points {
                let h = caves_p.column(wx, wz).height;
                let (kx0, kx1) = ((wx - 64).div_euclid(CHUNK), (wx + 64).div_euclid(CHUNK));
                let (kz0, kz1) = ((wz - 64).div_euclid(CHUNK), (wz + 64).div_euclid(CHUNK));
                let lo = [
                    kx0 * CHUNK,
                    (h - 264).div_euclid(CHUNK) * CHUNK,
                    kz0 * CHUNK,
                ];
                let hi = [
                    (kx1 + 1) * CHUNK,
                    (h + 96).div_euclid(CHUNK) * CHUNK + CHUNK,
                    (kz1 + 1) * CHUNK,
                ];
                let caves = world_over(&caves_p, lo, hi);
                let ground = world_over(&ground_p, lo, hi);
                for ky in lo[1].div_euclid(CHUNK)..hi[1].div_euclid(CHUNK) {
                    for kz in kz0..=kz1 {
                        for kx in kx0..=kx1 {
                            let key = ChunkKey([kx, ky, kz]);
                            // a chunk the caves left alone holds no carved block
                            if caves.chunk(key) == ground.chunk(key) {
                                continue;
                            }
                            let o = [kx * CHUNK, ky * CHUNK, kz * CHUNK];
                            for ly in 0..CHUNK {
                                for lz in 0..CHUNK {
                                    for lx in 0..CHUNK {
                                        let g = [o[0] + lx, o[1] + ly, o[2] + lz];
                                        if !carved(&ground, &caves, g) {
                                            continue;
                                        }
                                        carved_near += 1;
                                        for d in FACES {
                                            let n = [g[0] + d[0], g[1] + d[1], g[2] + d[2]];
                                            assert!(
                                                !is_water(&caves_p, n),
                                                "cave block {g:?} touches water at {n:?} ({want:?})"
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            assert!(
                carved_near > 0,
                "no cave near {want:?} water on the test planet"
            );
        }
    }

    /// With the cave switch at 0 a chunk is the columns and the arches and nothing more: the cave
    /// pass changes no block, so the ground is version 2's.
    #[test]
    fn cave_permille_zero_equals_version_2() {
        let (_, ground_p) = pair();
        let pal = palette();
        let blocks = Blocks::new(&pal);
        let tile = [0, 0];
        let (cx, cz) = centre(&ground_p);
        let (kx0, kz0) = (cx.div_euclid(CHUNK), cz.div_euclid(CHUNK));
        let mut solid = 0usize;
        for kz in kz0 - 2..kz0 + 2 {
            for kx in kx0 - 2..kx0 + 2 {
                let cols = ground_p.chunk_column(tile, kx, kz, &blocks);
                let arches = ground_p.chunk_arches(tile, kx, kz);
                for ky in -8..16 {
                    let key = ChunkKey([kx, ky, kz]);
                    let mut want = fill_chunk(key, &cols, &blocks);
                    carve_arches(tile, key, &arches, &mut want);
                    let got = ground_p.chunk(tile, key, &pal);
                    assert!(
                        got == want,
                        "chunk {:?} changed by the cave pass with the switch at 0",
                        key.0
                    );
                    solid += usize::from(!got.is_empty());
                }
            }
        }
        assert!(solid > 0, "no ground in the window");
    }

    /// A chunk below the cave band (under every column's `height - 200`) skips the cave work and
    /// is one deep block, made by the fast path.
    #[test]
    fn a_deep_chunk_keeps_the_fast_path() {
        let (caves_p, ground_p) = pair();
        let pal = palette();
        let blocks = Blocks::new(&pal);
        let tile = [3, 5];
        let mut checked = 0;
        for kz in 0..2 {
            for kx in 0..2 {
                let cols = caves_p.chunk_column(tile, kx, kz, &blocks);
                let lowest = cols.iter().map(|l| l.height).min().unwrap_or(0);
                // the chunk whose top lies under the band's floor (`lowest - CAVE_DEPTH`)
                let ky =
                    (lowest - carve::CAVE_DEPTH - i64::from(CHUNK)).div_euclid(i64::from(CHUNK));
                let key = ChunkKey([kx, ky as i32, kz]);
                assert!(
                    !cave_candidate(key, &cols),
                    "{:?} is in the cave band",
                    key.0
                );
                assert!(
                    cols.iter().all(|l| l.deep == cols[0].deep),
                    "the columns name different deep blocks"
                );
                let got = caves_p.chunk(tile, key, &pal);
                let stone = got.get([0, 0, 0]);
                assert!(
                    stone != 0 && got == Chunk::filled(stone),
                    "{:?} is not one block",
                    key.0
                );
                assert!(
                    got == ground_p.chunk(tile, key, &pal),
                    "{:?} differs from no caves",
                    key.0
                );
                checked += 1;
            }
        }
        assert_eq!(checked, 4);
    }

    /// The far fill and the full fill agree in every block at or above `height - 24` under each
    /// column's surface, and differ somewhere deeper: the far skip is in use.
    #[test]
    fn fill_far_agrees_above_24_under_the_surface() {
        let (caves_p, _) = pair();
        let (cx, cz) = centre(&caves_p);
        let lo = [cx - 256, -256, cz - 256];
        let hi = [cx + 256, 512, cz + 256];
        let mut full = World::new(Bounds { lo, hi }, 1000);
        caves_p.fill_with(&mut full, [0, 0], &palette(), Detail::Full);
        let mut far = World::new(Bounds { lo, hi }, 1000);
        caves_p.fill_with(&mut far, [0, 0], &palette(), Detail::Far);
        let mut deeper = 0;
        for z in lo[2]..hi[2] {
            for x in lo[0]..hi[0] {
                let height = i64::from(caves_p.column(x, z).height);
                for y in lo[1]..hi[1] {
                    let (f, n) = (full.get([x, y, z]), far.get([x, y, z]));
                    if i64::from(y) >= height - FAR_CAVE_DEPTH {
                        assert_eq!(f, n, "block {:?} is above the far depth", [x, y, z]);
                    } else if f != n {
                        deeper += 1;
                    }
                }
            }
        }
        assert!(deeper > 0, "no cave deeper than 24 in the window: the far skip did nothing");
    }

    /// With the cave switch at 0 there is nothing to skip: the far fill is the full fill, chunk
    /// for chunk.
    #[test]
    fn fill_far_is_full_with_the_cave_switch_at_0() {
        let (_, ground_p) = pair();
        let (cx, cz) = centre(&ground_p);
        let lo = [cx - 64, -64, cz - 64];
        let hi = [cx + 64, 320, cz + 64];
        let mut full = World::new(Bounds { lo, hi }, 1000);
        ground_p.fill_with(&mut full, [0, 0], &palette(), Detail::Full);
        let mut far = World::new(Bounds { lo, hi }, 1000);
        ground_p.fill_with(&mut far, [0, 0], &palette(), Detail::Far);
        let span = |a: i32, b: i32| a.div_euclid(CHUNK)..=(b - 1).div_euclid(CHUNK);
        let mut made = 0;
        for kz in span(lo[2], hi[2]) {
            for ky in span(lo[1], hi[1]) {
                for kx in span(lo[0], hi[0]) {
                    let key = ChunkKey([kx, ky, kz]);
                    assert_eq!(full.chunk(key), far.chunk(key), "chunk {:?}", key.0);
                    made += usize::from(full.chunk(key).is_some());
                }
            }
        }
        assert!(made > 0, "no ground in the window");
    }

    /// How long `chunk` takes for the cave band's chunks, in release. Run by hand:
    /// `cargo test -p vox-core carve_chunks::timing --release -- --ignored --nocapture`.
    #[test]
    #[ignore = "timing only; run in release"]
    fn timing_cave_chunks() {
        let (caves_p, _) = pair();
        let pal = palette();
        let blocks = Blocks::new(&pal);
        let tile = [0, 0];
        let (cx, cz) = centre(&caves_p);
        let mut keys = Vec::new();
        for kz in cz / CHUNK - 4..cz / CHUNK + 4 {
            for kx in cx / CHUNK - 4..cx / CHUNK + 4 {
                let cols = caves_p.chunk_column(tile, kx, kz, &blocks);
                let top = cols.iter().map(|l| l.height).max().unwrap_or(0);
                let lo = (top - carve::CAVE_DEPTH).div_euclid(i64::from(CHUNK));
                // the band runs to the highest surface: a mouth's tail reaches it
                let hi = top.div_euclid(i64::from(CHUNK));
                for ky in lo..=hi {
                    keys.push(ChunkKey([kx, ky as i32, kz]));
                }
            }
        }
        let start = std::time::Instant::now();
        for key in &keys {
            let c = caves_p.chunk(tile, *key, &pal);
            std::hint::black_box(&c);
        }
        let took = start.elapsed();
        println!(
            "chunk(): {} cave-band chunks in {took:?} ({:.3} ms each)",
            keys.len(),
            took.as_secs_f64() * 1e3 / keys.len().max(1) as f64
        );
    }
}
