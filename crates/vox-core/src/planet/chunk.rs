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
#[cfg(test)]
use super::settlements::write as settle;
use super::{Column, Planet};
use crate::biome;
use crate::terrain::{TILE, mix};
use crate::world::{CHUNK, Chunk, ChunkKey, World};

/// Caves below this depth under the surface are left out of a far chunk (procgen.md, Decisions,
/// "Far field"): a far tile is seen from afar, and nothing that deep shows through the ground.
pub(super) const FAR_CAVE_DEPTH: i64 = 24;

pub use crate::generator::Detail;

/// The palette ids of the ground's blocks, looked up once per palette. A name the palette lacks
/// is `None`: that block is left out, as `terrain::fill` leaves it out. Id = position + 1; 0 is air.
pub(super) struct Blocks {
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
    pub(super) fn new(palette: &[String]) -> Blocks {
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
pub(super) struct Layers {
    /// The top solid block's height.
    pub(super) height: i64,
    /// The water's top; equal to `height` when there is no water.
    pub(super) water: i64,
    ice: bool,
    top: Option<u16>,
    under: Option<u16>,
    depth: i32,
    deep: Option<u16>,
}

/// Map x (or z) of block `local` in tile `t`, where `local` is tile-local as [`Planet::column`]
/// takes it. Clamped to `i32`, so a key far outside the map gives an edge column, not an overflow.
pub(super) fn map_coord(t: i32, local: i64) -> i32 {
    (i64::from(t) * i64::from(TILE) + local).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// The chunk keys along one axis that overlap blocks `lo..hi`, first and last. None when the
/// range is empty.
#[cfg(test)]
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
pub(super) fn fill_chunk(key: ChunkKey, cols: &[Layers], blocks: &Blocks) -> Chunk {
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
pub(super) fn carve_arches(tile: [i32; 2], key: ChunkKey, arches: &[Arch], chunk: &mut Chunk) {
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
pub(super) fn carve_caves(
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
    pub(super) fn chunk_arches(&self, tile: [i32; 2], kx: i32, kz: i32) -> Vec<Arch> {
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
    #[cfg(test)]
    pub(super) fn chunk_column(&self, tile: [i32; 2], kx: i32, kz: i32, blocks: &Blocks) -> Vec<Layers> {
        // the pads and buildings that reach this chunk column and its ring, from the tiles that own
        // its columns (a chunk column can lie in a neighbour tile; none at a switch of 0)
        let x0 = i64::from(map_coord(tile[0], i64::from(kx) * i64::from(CHUNK)));
        let z0 = i64::from(map_coord(tile[1], i64::from(kz) * i64::from(CHUNK)));
        let sites = settle::near(self, x0 - 1, x0 + i64::from(CHUNK) + 1, z0 - 1, z0 + i64::from(CHUNK) + 1);
        self.chunk_column_with(
            tile,
            kx,
            kz,
            blocks,
            |mx, mz, col| settle::pad_column(&sites, mx, mz, col),
            |mx, mz| settle::in_pad(&sites, mx, mz),
        )
    }

    /// [`Planet::chunk_column`] with the pads given as functions: `pad` lays them into a column
    /// and `in_pad` says whether a column is in one itself. The layers pass the claims their
    /// structure layers made (`generator::Footprints`); `chunk_column` passes the settlements' own.
    pub(super) fn chunk_column_with(
        &self,
        tile: [i32; 2],
        kx: i32,
        kz: i32,
        blocks: &Blocks,
        pad: impl Fn(i32, i32, Column) -> Column,
        in_pad: impl Fn(i32, i32) -> bool,
    ) -> Vec<Layers> {
        // the rock rule is off for a planet with no landforms: then no ring is read and each
        // column is taken alone, so the default path costs what it did before the rule
        let rock = self.params.landform_permille > 0;
        let side = (CHUNK + 2) as usize;
        let mut ring = Vec::new();
        if rock {
            ring.reserve_exact(side * side);
            for rz in 0..CHUNK + 2 {
                for rx in 0..CHUNK + 2 {
                    let mx = map_coord(tile[0], i64::from(kx) * i64::from(CHUNK) + i64::from(rx) - 1);
                    let mz = map_coord(tile[1], i64::from(kz) * i64::from(CHUNK) + i64::from(rz) - 1);
                    ring.push(pad(mx, mz, self.column(mx, mz)));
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
                let centre = if rock { ring[i] } else { pad(mx, mz, self.column(mx, mz)) };
                let steep = rock
                    && !in_pad(mx, mz)
                    && [i - 1, i + 1, i - side, i + side]
                        .iter()
                        .any(|&n| (i64::from(ring[n].height) - i64::from(centre.height)).abs() > STEEP_BLOCKS)
                    && self.strength(mx, mz) == FULL;
                // hashed on the wrapped column (as `column` itself is), so the same ground gets
                // the same top whichever tile, or lap of the map, it is reached from
                out.push(layers(self.seed, self.u_of(mx) as i32, mz, &centre, steep, blocks));
            }
        }
        out
    }

    /// Chunk `key` of tile `tile`'s ground: its blocks as the columns give them (see the module
    /// doc). Blocks are looked up by name in `palette`; a name it lacks is left out. Empty where
    /// the chunk is above the ground and the water.
    pub fn chunk(&self, tile: [i32; 2], key: ChunkKey, palette: &[String]) -> Chunk {
        self.layers_for(tile, palette, Detail::Full).chunk(key)
    }

    /// [`Planet::chunk`] as it was before the layers (`generator`), kept for the test that the
    /// layered path gives the same blocks.
    #[cfg(test)]
    pub(super) fn chunk_direct(&self, tile: [i32; 2], key: ChunkKey, palette: &[String]) -> Chunk {
        let blocks = Blocks::new(palette);
        let cols = self.chunk_column(tile, key.0[0], key.0[2], &blocks);
        let mut chunk = fill_chunk(key, &cols, &blocks);
        settle::stamp_chunk(self, tile, palette, key, &mut chunk);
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
        self.layers_for(tile, palette, detail).fill(world);
    }

    /// [`Planet::fill_with`] as it was before the layers, kept for the test that the layered path
    /// gives the same blocks.
    #[cfg(test)]
    pub(super) fn fill_direct(&self, world: &mut World, tile: [i32; 2], palette: &[String], detail: Detail) {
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
                let built = settle::built(self, tile, palette, kx, kz);
                let top = cols
                    .iter()
                    .map(|l| l.height.max(l.water))
                    .max()
                    .unwrap_or(i64::MIN)
                    .max(built.top);
                let top = top.min(top_bound);
                if top < i64::from(b.lo[1]) {
                    continue;
                }
                let ky1 = top.div_euclid(i64::from(CHUNK)) as i32;
                for ky in ky0..=ky1 {
                    let key = ChunkKey([kx, ky, kz]);
                    let mut chunk = fill_chunk(key, &cols, &blocks);
                    settle::stamp(&built, tile, key, &mut chunk);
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
mod tests;

#[cfg(test)]
mod carve_chunks;
