//! Building far tiles off the world thread: the job, the planet's rows and top, empty tiles and a column at a time (moved verbatim from world.rs, G2 B2).

use super::*;

/// What a far tile column's build needs, cloned from the world before its thread starts
/// (`start_far_build`). One job makes every tile it is given, all in one (x, z) column, so the
/// planet is filled once for the column and not once per tile.
pub(super) struct FarJob {
    /// the tiles to make, none empty, in the order they are handed back
    pub(super) keys: Vec<TileKey>,
    /// the (x, z) of every tile in `keys`
    pub(super) column: [i32; 2],
    /// the planet the tiles are made from, and the planet tile they are seen from (`at`), whose
    /// frame the far tiles' boxes are in
    pub(super) planet: std::sync::Arc<vox_core::planet::Planet>,
    pub(super) at: [i32; 2],
    /// the box the scratch world covers (`column_scratch`)
    pub(super) scratch: Bounds,
    /// the world's own chunks in `scratch` inside its bounds (an absent one is air)
    pub(super) own: Vec<(ChunkKey, Chunk)>,
    pub(super) places: Vec<(vox_core::planet::PlaceShape, std::sync::Arc<vox_format::level::Level>)>,
    pub(super) palette: Vec<String>,
    pub(super) classes: vox_core::octree::Classes,
    pub(super) chunk_y: std::ops::RangeInclusive<i32>,
    /// the host's far-tile cache and each tile's key in it, aligned with `keys`: None where the tile may
    /// not be cached (no cache, or an edit lies under it, see `far::CacheKey::new`)
    pub(super) cache: Vec<Option<(far::FarCache, far::CacheKey)>>,
}

#[cfg(test)]
thread_local! {
    /// Tiles `build_far_column` built on this thread, not served from the cache. The cache tests count
    /// them; a column's build runs on the calling thread, so each test sees only its own.
    pub(super) static FAR_TILES_BUILT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The map's rows in a planet tile's frame, as z from `north` up to `south` (exclusive). The map does
/// not wrap north and south (`planet::v_of` clamps them to its edge rows), so no far tile past them
/// is ground: the scratch box is cut to these rows.
pub(super) fn planet_rows(size: [i32; 2], at: [i32; 2]) -> (i32, i32) {
    let tile = vox_core::terrain::TILE;
    (-tile / 2 - at[1] * tile, size[1] * tile - tile / 2 - at[1] * tile)
}

/// The highest block the planet's ground or water can reach, in its own frame. The ground's clamp
/// (`planet::ground`) is the usual top, but a place is laid at its own floor whatever the clamp, so
/// the top of a place counts too.
pub(super) fn planet_top(planet: &vox_core::planet::Planet) -> i64 {
    let p = &planet.params;
    let clamp = i64::from(vox_core::terrain::SEA) + (i64::from(p.mountain_m) + i64::from(p.continent_m)) * 4 + 64;
    planet.places().iter().map(|s| i64::from(s.at[1]) + i64::from(s.floor)).fold(clamp, i64::max)
}

/// Whether far tile `key` is empty for sure, so it is inserted without being built: it lies wholly
/// above the planet's highest ground (`planet_top`), wholly below the world's floor or above its top,
/// or no row of the map reaches its z.
pub(super) fn far_tile_is_empty(planet: &vox_core::planet::Planet, at: [i32; 2], bounds: Bounds, key: TileKey) -> bool {
    let lo = vox_core::octree::tile_origin(key).map(i64::from);
    let hi = lo.map(|v| v + i64::from(vox_core::octree::TILE_BLOCKS));
    let (north, south) = planet_rows(planet.size, at);
    let above_ground = lo[1] > planet_top(planet);
    let outside_y = hi[1] <= i64::from(bounds.lo[1]) || lo[1] >= i64::from(bounds.hi[1]);
    let no_rows = hi[2] <= i64::from(north) || lo[2] >= i64::from(south);
    above_ground || outside_y || no_rows
}

/// The box of a column's scratch world: the column's x and z (of its first key), cut to the map's
/// rows, and the y of its tiles together, cut to the world's height.
pub(super) fn column_scratch(planet: &vox_core::planet::Planet, at: [i32; 2], keys: &[TileKey], bounds: Bounds) -> Bounds {
    use vox_core::octree::{TILE_BLOCKS, tile_origin};
    let origin = tile_origin(keys[0]);
    let (north, south) = planet_rows(planet.size, at);
    let y_lo = keys.iter().map(|k| tile_origin(*k)[1]).min().unwrap_or(bounds.lo[1]);
    let y_hi = keys.iter().map(|k| tile_origin(*k)[1].saturating_add(TILE_BLOCKS)).max().unwrap_or(bounds.hi[1]);
    Bounds {
        lo: [origin[0], y_lo.max(bounds.lo[1]), origin[2].max(north)],
        hi: [
            origin[0].saturating_add(TILE_BLOCKS),
            y_hi.min(bounds.hi[1]),
            origin[2].saturating_add(TILE_BLOCKS).min(south),
        ],
    }
}

/// Makes the far tiles of `job`, one after another, each handed to `done` as it is made. The ground
/// is made once over the scratch box: the planet's ground (the planet wraps east to west, so any x is
/// ground), the places that reach the box laid over it as their own tile has them, then the world's
/// own chunks. The same as `Tile::build` over a world filled that way, which the edge test checks.
/// Each tile is handed over as its encodings (`far::encode_tile`): its tree is dropped here, since a
/// tile past the world's bounds is held without one.
pub(super) fn build_far_column(job: FarJob, mut done: impl FnMut(TileKey, far::Encodings)) {
    use vox_core::terrain::TILE;
    // a tile the host's cache holds is handed over as it is, so the planet is filled only for the rest
    let mut todo = Vec::new();
    for (i, &key) in job.keys.iter().enumerate() {
        match job.cache.get(i).and_then(Option::as_ref) {
            Some((cache, ck)) => match cache.get(ck) {
                Some(made) => done(key, (*made).clone()),
                None => todo.push(i),
            },
            None => todo.push(i),
        }
    }
    if todo.is_empty() {
        return;
    }
    let mut scratch = World::new(job.scratch, job.palette.len() as u16);
    // far tiles skip the deep caves (`Detail::Far`): no far tile shows them
    job.planet.fill_with(&mut scratch, job.at, &job.palette, vox_core::planet::Detail::Far);
    // a far tile's box is 1024 blocks in the tile's own frame, which the planet's tiles (1024 wide,
    // 512 blocks off, see `borrowed_chunk`) reach at offsets kx and kx + 1, and likewise in z
    let [w, h] = job.planet.size;
    let [kx, kz] = job.column;
    for dz in [kz, kz + 1] {
        for dx in [kx, kx + 1] {
            let neighbour = [(job.at[0] + dx).rem_euclid(w), job.at[1] + dz];
            if !(0..h).contains(&neighbour[1]) {
                continue;
            }
            for (shape, level) in job.places.iter().filter(|(s, _)| s.tile == neighbour) {
                let at = [shape.at[0] + dx * TILE, shape.at[1], shape.at[2] + dz * TILE];
                if let Err(err) = level.overlay(&mut scratch, &job.palette, at) {
                    tracing::info!("place {}: {err}", shape.name);
                }
            }
        }
    }
    for (k, c) in job.own {
        scratch.put_chunk(k, c);
    }
    for i in todo {
        let key = job.keys[i];
        let tile = vox_core::octree::Tile::build(key, |k| scratch.chunk(k), job.chunk_y.clone(), &job.classes);
        let made = far::encode_tile(&tile);
        #[cfg(test)]
        FAR_TILES_BUILT.with(|n| n.set(n.get() + 1));
        if let Some((cache, ck)) = job.cache.get(i).and_then(Option::as_ref) {
            cache.put(ck.clone(), made.clone());
        }
        done(key, made);
    }
}
