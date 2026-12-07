//! Planet tiles' margins and borrowed ground: spans, rects, wrapping, reading a neighbour's rows (moved verbatim from world.rs, G2 B1).

use super::*;

pub(super) fn moved_by(p: [f32; 3], at: [i32; 3]) -> [f32; 3] {
    [p[0] + at[0] as f32, p[1] + at[1] as f32, p[2] + at[2] as f32]
}

/// The chunks at a planet tile's edge that a neighbour may send (its margin, ADR 0008 decision 7):
/// the four at each edge, 32 m, of the tile's own keys (which run -16..15 both ways). East is x
/// 12..15 and west -16..-13; south z 12..15 and north -16..-13. As (is x, lo, hi) for the margin facing
/// `d` (a step to a neighbour, as `EDGES`).
pub(super) fn margin_span(d: [i32; 2]) -> (bool, i32, i32) {
    match d {
        [1, 0] => (true, 12, 15),
        [-1, 0] => (true, -16, -13),
        [0, 1] => (false, 12, 15),
        _ => (false, -16, -13),
    }
}

/// Whether the point `p` (x and z, in a tile's own keys) lies in the margin facing `d`.
pub(super) fn in_margin(d: [i32; 2], p: [i64; 2]) -> bool {
    let (is_x, lo, hi) = margin_span(d);
    let v = if is_x { p[0] } else { p[1] };
    (i64::from(lo)..=i64::from(hi)).contains(&v)
}

/// Whether chunk `k` lies in a rectangle a neighbour asked for (`wants::holds` on its x and z).
pub(super) fn in_want(rect: [[i32; 2]; 2], k: ChunkKey) -> bool {
    wants::holds(rect, [k.0[0], k.0[2]])
}

/// Whether the point `p` (x and z, in a tile's own keys) lies in `rect` (`[[x_lo, x_hi], [z_lo, z_hi]]`,
/// both ends inclusive). Not `wants::holds`: `border_in` works in keys that may sit a planet's width
/// off the tile (`wrap`), which an `i32` key cannot carry.
pub(super) fn in_rect(rect: [[i32; 2]; 2], p: [i64; 2]) -> bool {
    (0..2).all(|ax| (i64::from(rect[ax][0])..=i64::from(rect[ax][1])).contains(&p[ax]))
}

/// The directions whose margins chunk `k` lies in (a corner chunk lies in two; none for a chunk
/// inside the tile).
pub(super) fn margin_dirs(k: ChunkKey) -> Vec<[i32; 2]> {
    vox_core::terrain::EDGES
        .iter()
        .map(|(_, d)| *d)
        .filter(|d| {
            let (is_x, lo, hi) = margin_span(*d);
            let v = if is_x { k.0[0] } else { k.0[2] };
            (lo..=hi).contains(&v)
        })
        .collect()
}

/// Chunk `k` of the tile at `at`, in map chunk coordinates: the tile's origin in chunks plus its own
/// key. Borders are sent and received in these (`neighbour::Border`).
pub(super) fn map_key(at: [i32; 2], k: ChunkKey) -> [i32; 3] {
    let c = vox_core::world::CHUNK;
    [at[0].saturating_mul(c).saturating_add(k.0[0]), k.0[1], at[1].saturating_mul(c).saturating_add(k.0[2])]
}

/// `v` taken to its nearest copy on a planet that wraps east to west every `span` blocks (in
/// `(-span/2, span/2]`), so a key across the wrap is next to the tile it belongs to.
pub(super) fn wrap(v: i64, span: i64) -> i64 {
    let m = v.rem_euclid(span);
    if m > span / 2 { m - span } else { m }
}

/// The chunks in `lo..=hi` on x (or z) of a neighbour's database, read-only, as border chunks in
/// map keys (its origin `at`), and then the chunks in `rect` (the neighbour's own keys, both ends
/// inclusive: what this tile asked it for, `want_step`), read the same way as `want_in` reads them.
/// A chunk in both is sent twice, and `border_in` takes it once. None when there is no file (a tile
/// never made, or on another host).
pub(super) fn read_margin(path: &std::path::Path, at: [i32; 2], is_x: bool, lo: i32, hi: i32, rect: Option<[[i32; 2]; 2]>) -> Result<Option<Vec<vox_core::neighbour::BorderChunk>>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let e = |e: rusqlite::Error| e.to_string();
    let db = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(e)?;
    // a writer in its commit holds the file for a moment; wait that out rather than fail the read
    // ("database is locked"). Two seconds at most, once a minute per neighbour, on the world thread
    db.busy_timeout(std::time::Duration::from_secs(2)).map_err(e)?;
    // the two statements differ only in the column, which is a constant here, never input
    let sql = if is_x {
        "SELECT x, y, z, version, data FROM chunks WHERE x BETWEEN ?1 AND ?2"
    } else {
        "SELECT x, y, z, version, data FROM chunks WHERE z BETWEEN ?1 AND ?2"
    };
    let mut out = border_rows(&db, at, sql, params![lo, hi])?;
    // the rectangle is what this tile itself asked for (`asked`, from its own views), so the read is
    // bounded by that, not by anything the neighbour sends; `border_in` applies the caps after it
    if let Some(r) = rect {
        let sql = "SELECT x, y, z, version, data FROM chunks WHERE x BETWEEN ?1 AND ?2 AND z BETWEEN ?3 AND ?4";
        out.extend(border_rows(&db, at, sql, params![r[0][0], r[0][1], r[1][0], r[1][1]])?);
    }
    Ok(Some(out))
}

/// The rows of `sql` (`x, y, z, version, data` of the `chunks` table) as border chunks in map keys
/// (`at` is the tile's origin). The statement is a constant; its parameters are `p`.
pub(super) fn border_rows(db: &rusqlite::Connection, at: [i32; 2], sql: &str, p: impl rusqlite::Params) -> Result<Vec<vox_core::neighbour::BorderChunk>, String> {
    let e = |e: rusqlite::Error| e.to_string();
    let mut q = db.prepare(sql).map_err(e)?;
    let rows = q
        .query_map(p, |r| Ok((r.get::<_, i32>(0)?, r.get::<_, i32>(1)?, r.get::<_, i32>(2)?, r.get::<_, u32>(3)?, r.get::<_, Vec<u8>>(4)?)))
        .map_err(e)?;
    let mut out = Vec::new();
    for row in rows {
        let (x, y, z, version, data) = row.map_err(e)?;
        let key = map_key(at, ChunkKey([x, y, z]));
        out.push(vox_core::neighbour::BorderChunk { key, version, data });
    }
    Ok(out)
}

/// Chunk `key` of a planet's tile, past the tile's own bounds: the ground the neighbouring tile makes
/// there (`Planet::chunk` takes keys past the tile and wraps east to west), with the places on that
/// neighbour laid over it, as the neighbour's own chunk has them. None where the chunk is empty, or
/// where the map has no tile (past its north or south edge).
pub(super) fn borrowed_chunk(cfg: &Config, neighbour_chunks: &HashMap<ChunkKey, Chunk>, key: ChunkKey) -> Option<Chunk> {
    use vox_core::{terrain::TILE, world::CHUNK};
    // a neighbour's edit (over a link or read from its database) is the ground there, even when it
    // is air (an empty chunk), so a chunk made again after a trim keeps it
    if let Some(c) = neighbour_chunks.get(&key) {
        return Some(c.clone());
    }
    let t = cfg.tile.as_ref()?;
    let planet = t.planet.as_ref()?;
    // a tile's own bounds are -512..512 blocks round its centre, so a chunk falls in the tile its
    // block's offset in whole tiles from this one takes it to
    let tile_offset = |k: i32| (i64::from(k) * i64::from(CHUNK) + i64::from(TILE) / 2).div_euclid(i64::from(TILE));
    let (dx, dz) = (tile_offset(key.0[0]), tile_offset(key.0[2]));
    let [w, h] = planet.size.map(i64::from);
    let ny = i64::from(t.at[1]) + dz;
    if !(0..h).contains(&ny) {
        return None;
    }
    let neighbour = [(i64::from(t.at[0]) + dx).rem_euclid(w) as i32, ny as i32];
    let mut chunk = planet.chunk(t.at, key, &cfg.palette);
    // a place reaches this chunk when its footprint and blend margin do, in this tile's blocks; the
    // neighbour's origin is `dx` and `dz` tiles from this one's. An overlay decodes the level's zones,
    // so a place that can't reach the chunk is left out
    let reaches = |s: &vox_core::planet::PlaceShape| {
        let ox = i64::from(s.at[0]) + dx * i64::from(TILE);
        let oz = i64::from(s.at[2]) + dz * i64::from(TILE);
        let m = i64::from(s.blend);
        let (x0, x1) = (ox + i64::from(s.lo[0]) - m, ox + i64::from(s.hi[0]) + m);
        let (z0, z1) = (oz + i64::from(s.lo[1]) - m, oz + i64::from(s.hi[1]) + m);
        let size = i64::from(CHUNK);
        let (cx, cz) = (i64::from(key.0[0]) * size, i64::from(key.0[2]) * size);
        cx < x1 && cx + size > x0 && cz < z1 && cz + size > z0
    };
    let here: Vec<_> = cfg.places.iter().filter(|(s, _)| s.tile == neighbour && reaches(s)).collect();
    if !here.is_empty() {
        // a scratch world of just this chunk: an overlay writes only the cells inside its bounds
        let lo = key.0.map(|v| v.saturating_mul(CHUNK));
        let hi = key.0.map(|v| v.saturating_add(1).saturating_mul(CHUNK));
        let mut w = World::new(Bounds { lo, hi }, cfg.palette.len() as u16);
        w.put_chunk(key, chunk);
        for (shape, level) in here {
            // the neighbour's origin is `dx` (`dz`) tiles from this tile's, in blocks
            let x = i64::from(shape.at[0]) + dx * i64::from(TILE);
            let z = i64::from(shape.at[2]) + dz * i64::from(TILE);
            let (Ok(x), Ok(z)) = (i32::try_from(x), i32::try_from(z)) else { continue };
            if let Err(err) = level.overlay(&mut w, &cfg.palette, [x, shape.at[1], z]) {
                tracing::info!("place {}: {err}", shape.name);
            }
        }
        chunk = w.chunk(key)?.clone();
    }
    (!chunk.is_empty()).then_some(chunk)
}
