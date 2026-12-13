//! The far rings the client draws beyond full detail (docs/design/far-field-octree.md): which
//! ring chunks to draw, and each one's cells filled from the far tiles held.
//!
//! A ring of level `L` is made of cells `2^L` blocks a side, read from the octree at depth
//! `10 - L` (level 1 is the finest, half a metre). A ring chunk is 32 × 32 × 32 of those cells,
//! so it spans `32 << L` blocks a side. Full detail is the server's sphere of chunks round the
//! camera (`radius_chunks`). Level 1 draws the cells within `2R` whose chunk is not drawn in full
//! detail: outside that sphere, or (in the client, [`plan_with`] and [`fill_with`]) inside it and
//! not yet meshed, so ground that has not arrived is drawn coarse rather than missing (the
//! handover). Levels 2 and up draw by distance alone. Near an
//! annulus edge two adjacent levels can both draw a location (each judges its own cell centre);
//! the renderer sinks each coarser ring a little (`far_rings::ring_drop`) so they do not z-fight.
//! This file is plain maths and data; the renderer turns a [`RingGrid`] into meshes.

use std::collections::HashSet;

use vox_core::octree::{self, MAX_DEPTH, TILE_BLOCKS, TileKey};
use vox_core::world::Cell;

use super::far::FarStore;
use vox_core::octree::Tile;

/// Where [`fill`] reads far tiles from: the store itself, or the tiles a ring chunk overlaps taken
/// away from it ([`TileSet`]) so the chunk can be filled and meshed on another thread.
pub trait TileSource {
    /// The tile held at `key`, if any.
    fn tile(&self, key: TileKey) -> Option<&Tile>;
}

impl TileSource for FarStore {
    fn tile(&self, key: TileKey) -> Option<&Tile> {
        self.get(key)
    }
}

/// The held tiles one ring chunk overlaps ([`TileSet::for_ring`]), shared with the store.
#[derive(Clone, Default)]
pub struct TileSet(Vec<(TileKey, std::sync::Arc<Tile>)>);

impl TileSet {
    /// The tiles of `store` that ring chunk `key` overlaps.
    pub fn for_ring(key: RingKey, store: &FarStore) -> TileSet {
        let mut out = Vec::new();
        any_tile(key.origin64(), i64::from(RingKey::span(key.level)), |k| {
            if let Some(t) = store.tile_arc(k) {
                out.push((k, t));
            }
            false
        });
        TileSet(out)
    }
}

impl TileSource for TileSet {
    fn tile(&self, key: TileKey) -> Option<&Tile> {
        self.0.iter().find(|(k, _)| *k == key).map(|(_, t)| &**t)
    }
}

/// The coarsest level drawn. Level 8 cells are 256 blocks a side; past it every level is 8.
pub const MAX_LEVEL: u8 = 8;
/// Cells along a ring chunk's side.
const SIDE: i32 = 32;
/// A grid's side: the chunk's cells and a border cell on each face (see [`RingGrid`]).
pub const GRID_SIDE: usize = SIDE as usize + 2;
/// The most ring chunks one [`plan`] returns.
pub const MAX_PLAN: usize = 16384;
/// The most blocks of height one plan looks at ([`plan_window`]): keeps the work the same in a tall
/// world as in a short one.
const PLAN_Y_SPAN: i64 = 4096;
/// Slack, in blocks, on the boundary test of [`touches_boundary`]: a ring chunk's cells can sit
/// up to a chunk away from its box, so an edge that close still counts.
const BOUNDARY_SLACK: f64 = 64.0;

/// The ring level that draws a location `d_blocks` from the camera, for a full-detail radius of
/// `radius_blocks` (`R`), by distance alone. Level 1 covers `[R, 2R)`, level 2 `[2R, 4R)`, level 3
/// `[4R, 8R)` and so on, up to level 8 (which takes everything farther); closer than `R` is `None`.
/// Level 1 also needs its cell to be outside the full-detail sphere, which this function cannot
/// see, so [`drawn_by`] applies that rule and a cell nearer than `R` can still be drawn by level 1.
/// NaN, a negative distance and a radius that is not positive give `None`.
pub fn level_at(d_blocks: f64, radius_blocks: f64) -> Option<u8> {
    let r = radius_blocks;
    if !(r > 0.0 && d_blocks >= r) {
        return None;
    }
    // Doubling in floats keeps the edges exact (each edge is R times a power of two), so this
    // agrees with the integer edges used by `plan`.
    let mut level = 1u8;
    let mut edge = 2.0 * r;
    while level < MAX_LEVEL && d_blocks >= edge {
        edge *= 2.0;
        level += 1;
    }
    Some(level)
}

/// One ring chunk: its level and its position in chunks of that level (`cell div span`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RingKey {
    pub level: u8,
    pub at: [i32; 3],
}

impl RingKey {
    /// The chunk's side in blocks at `level`: `32 << level`. Levels outside 1..=8 are clamped.
    pub fn span(level: u8) -> i32 {
        SIDE << level.clamp(1, MAX_LEVEL)
    }

    /// The chunk's lowest block (clamped to the i32 range at the very edge of the world).
    pub fn origin(self) -> Cell {
        self.origin64().map(|v| v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
    }

    /// The chunk that holds `cell` at `level`.
    pub fn of_cell(level: u8, cell: Cell) -> RingKey {
        let level = level.clamp(1, MAX_LEVEL);
        let s = Self::span(level);
        RingKey { level, at: cell.map(|c| c.div_euclid(s)) }
    }

    fn origin64(self) -> [i64; 3] {
        let s = i64::from(Self::span(self.level));
        self.at.map(|k| i64::from(k) * s)
    }
}

/// The ring chunks that could hold a cell drawn by their level, nearest first (by the distance
/// of each chunk's centre to the camera's cell centre), at most [`MAX_PLAN`].
///
/// `camera_chunk` is the chunk the camera is in and `radius_chunks` the full-detail radius in
/// chunks (`R = 32 × radius_chunks` blocks): a level-1 ring chunk is kept only if one of the chunks
/// it covers lies outside that sphere. A ring chunk is kept only if one of the tiles it overlaps
/// has blocks at its height: `tile_span` gives each tile's occupied `[lo, hi)` y range (or `None`
/// for a tile not held). `y_range_blocks` (`[lo, hi)`) is cut to [`PLAN_Y_SPAN`] blocks around
/// the camera. The levels are 1 to `rings` (at most 8). Outside `R << 8` nothing is planned, even
/// when `rings` is 8; a caller that wants the coarsest ring farther out would need a larger level.
///
/// The work is one pass over each level's box of chunks, so it grows with the number of ring
/// chunks in range, and the y range keeps that small.
pub fn plan(
    camera_cell: Cell,
    camera_chunk: [i32; 3],
    radius_chunks: u16,
    rings: u8,
    y_range_blocks: (i32, i32),
    tile_span: impl Fn(TileKey) -> Option<(i32, i32)>,
) -> Vec<RingKey> {
    let cam_chunk = camera_chunk.map(i64::from);
    let window = plan_window(camera_cell[1], y_range_blocks, None);
    plan_with(camera_cell, radius_chunks, rings, window, tile_span, |c| in_sphere(c, cam_chunk, radius_chunks))
}

/// The heights (`[lo, hi)`, blocks) a plan looks at: within the world's `y_range`, at most
/// [`PLAN_Y_SPAN`] blocks. With the ground's own range (`ground`, the far tiles' occupied heights,
/// `FarStore::occupied_range`) the window is that range, so the ground is planned however high the
/// camera is: from a fall's 2 km the coarsest ring that reaches the ground draws it, where a
/// window round the camera left the rings empty until 512 m (vox-cb6). A ground taller than the
/// span gets the span nearest the camera. Without it, the span is centred on the camera.
pub fn plan_window(camera_y: i32, y_range: (i32, i32), ground: Option<(i32, i32)>) -> (i32, i32) {
    let (lo, hi) = (i64::from(y_range.0), i64::from(y_range.1));
    let cam = i64::from(camera_y);
    let (lo, hi) = match ground {
        Some((g_lo, g_hi)) if g_lo < g_hi => {
            let (g_lo, g_hi) = (i64::from(g_lo).max(lo), i64::from(g_hi).min(hi));
            if g_hi - g_lo <= PLAN_Y_SPAN {
                (g_lo, g_hi)
            } else {
                // the span's start, held so the span stays inside the ground's range
                let start = (cam - PLAN_Y_SPAN / 2).clamp(g_lo, g_hi - PLAN_Y_SPAN);
                (start, start + PLAN_Y_SPAN)
            }
        }
        _ => (lo.max(cam - PLAN_Y_SPAN / 2), hi.min(cam + PLAN_Y_SPAN / 2)),
    };
    let fit = |v: i64| v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    (fit(lo), fit(hi))
}

/// [`plan`], with `full` saying which chunks are drawn in full detail (by chunk key) in place of
/// the sphere: a level-1 ring chunk is kept when one of its chunks is not. `window` is the heights
/// to plan, as they are (see [`plan_window`]); `plan` cuts the world's range round the camera. The client passes "inside
/// the sphere and meshed" (`far_rings`), so a chunk inside the sphere that has not arrived or not
/// been meshed yet is still drawn by the ring and the ground has no hole. `full` must say false for
/// every chunk outside the sphere: a ring draws level 1 no farther than `2R`.
pub fn plan_with(
    camera_cell: Cell,
    radius_chunks: u16,
    rings: u8,
    window: (i32, i32),
    tile_span: impl Fn(TileKey) -> Option<(i32, i32)>,
    full: impl Fn([i64; 3]) -> bool,
) -> Vec<RingKey> {
    let r_chunks = i64::from(radius_chunks);
    let r = r_chunks * i64::from(SIDE);
    let cam = camera_cell.map(i64::from);
    // (held to the span here too, so no caller can make the pass unbounded)
    let y_lo = i64::from(window.0);
    let y_hi = i64::from(window.1).min(y_lo.saturating_add(PLAN_Y_SPAN));
    if r == 0 || rings == 0 || y_lo >= y_hi {
        return Vec::new();
    }
    // Doubled coordinates: the camera's and the cells' centres are half-integers, so doubling
    // makes every distance an exact integer (no float edge cases at R or 2R).
    let cam2 = cam.map(|v| 2 * v + 1);
    let mut found: Vec<(i128, RingKey)> = Vec::new();
    for level in 1..=rings.min(MAX_LEVEL) {
        let s = i64::from(RingKey::span(level));
        // half a cell: from a cell's edge to its centre
        let half = 1i64 << (level - 1);
        // The doubled squared edges of the level's distance band. Level 1 has no inner edge: its
        // cells nearer than R are drawn when their chunk is outside the sphere (`drawn_by`).
        let inner2: i128 = if level == 1 { 0 } else { i128::from(2 * (r << (level - 1))) };
        let outer2 = i128::from(2 * (r << level));
        let lo = cam.map(|v| (v - (r << level)).div_euclid(s));
        let hi = cam.map(|v| (v + (r << level)).div_euclid(s));
        let y_first = lo[1].max(y_lo.div_euclid(s));
        let y_last = hi[1].min((y_hi - 1).div_euclid(s));
        for ix in lo[0]..=hi[0] {
            for iy in y_first..=y_last {
                for iz in lo[2]..=hi[2] {
                    let at = [ix, iy, iz];
                    let o = at.map(|k| k * s);
                    // Per axis, the squared distance of a cell centre is separable, so the
                    // farthest centre of the chunk is at an end of its centre range. The nearest
                    // is at the range's end or inside it (0 is a bound: the test stays
                    // conservative and never drops a chunk that holds a drawn cell).
                    let (far2, near2) = (0..3).fold((0i128, 0i128), |(f, n), a| {
                        let lo_c = 2 * (o[a] + half);
                        let hi_c = 2 * (o[a] + s - half);
                        let p = cam2[a];
                        let far = (lo_c - p).abs().max((hi_c - p).abs());
                        let near = if p < lo_c {
                            lo_c - p
                        } else if p > hi_c {
                            p - hi_c
                        } else {
                            0
                        };
                        (f + i128::from(far) * i128::from(far), n + i128::from(near) * i128::from(near))
                    });
                    // every cell inside the full-detail sphere (levels 2 and up), or every cell
                    // out past this annulus
                    if (level > 1 && far2 < inner2 * inner2) || near2 >= outer2 * outer2 {
                        continue;
                    }
                    if !occupied_here(o, s, &tile_span) {
                        continue;
                    }
                    if level == 1 && !any_chunk_not_full(o, &full) {
                        continue;
                    }
                    // the chunk's centre, doubled, against the camera's
                    let centre2: i128 = (0..3)
                        .map(|a| {
                            let d = i128::from(2 * o[a] + s - cam2[a]);
                            d * d
                        })
                        .sum();
                    found.push((centre2, RingKey { level, at: at.map(|k| k as i32) }));
                    // keep only the nearest so far, so the list never holds much more than the cap
                    if found.len() >= 2 * MAX_PLAN {
                        found.sort_unstable();
                        found.truncate(MAX_PLAN);
                    }
                }
            }
        }
    }
    found.sort_unstable();
    found.truncate(MAX_PLAN);
    found.into_iter().map(|(_, k)| k).collect()
}

/// One ring chunk's cells: [`GRID_SIDE`]³ block ids in `y, z, x` order (the order of the copy
/// `spawn_chunk` makes of a chunk). The chunk's cell `(x, y, z)`, each 0..32, is at
/// `((y + 1) * GRID_SIDE + (z + 1)) * GRID_SIDE + (x + 1)`. The outer layer is the border: it
/// is always 0 (air), so the faces at the chunk's edge close against it. A cell is 0 unless the
/// ring draws it. `drawn` counts the non-air cells inside the 32³.
pub struct RingGrid {
    pub cells: Vec<u16>,
    pub drawn: u32,
    /// The char level (0 to 3) of each ring-cell column of the chunk, index `z * 32 + x` (the column's
    /// place in the chunk, not in the padded grid). Empty when no mood layer entry touches the chunk,
    /// so most chunks carry none. See [`mood_columns`].
    pub mood: Vec<u8>,
    /// The chunks (in chunk keys) that hold at least one drawn cell, sorted, for a level-1 ring
    /// only (empty at coarser levels): the chunks whose full-detail meshes this ring stands in for,
    /// which `hide_far_chunks` keeps hidden while the ring is on screen. A level-1 ring chunk spans
    /// 2 x 2 x 2 chunks, so this is at most eight. Coarser rings draw no held chunk while the
    /// full-detail radius is 4 chunks or more (they start at `2R`, and chunks are held to `R + 2`).
    pub chunks: Vec<[i32; 3]>,
}

/// The chunk's cells at `key`'s level, from the far tiles held, as the server's block ids. A
/// cell is drawn when the ring draws it (see [`drawn_by`]) and `key.level <= rings`; any other
/// cell, and the border, is 0. The tiles are read no finer than `max_far_depth` (the device's
/// setting, `Detail::far_depth`): a node coarser than a cell fills every cell it covers. A level
/// outside 1..=`rings` (or 8) gives an empty grid.
pub fn fill(
    key: RingKey,
    camera_cell: Cell,
    camera_chunk: [i32; 3],
    radius_chunks: u16,
    rings: u8,
    max_far_depth: u8,
    store: &impl TileSource,
) -> RingGrid {
    let cam_chunk = camera_chunk.map(i64::from);
    fill_with(key, camera_cell, radius_chunks, rings, max_far_depth, store, &|c| in_sphere(c, cam_chunk, radius_chunks))
}

/// [`fill`], with `full` saying which chunks are drawn in full detail in place of the sphere (see
/// [`plan_with`]): level 1 draws the cells within `2R` whose chunk is not full.
pub fn fill_with(
    key: RingKey,
    camera_cell: Cell,
    radius_chunks: u16,
    rings: u8,
    max_far_depth: u8,
    store: &impl TileSource,
    full: &dyn Fn([i64; 3]) -> bool,
) -> RingGrid {
    let mut grid = RingGrid { cells: vec![0; GRID_SIDE * GRID_SIDE * GRID_SIDE], drawn: 0, mood: Vec::new(), chunks: Vec::new() };
    let level = key.level;
    if level == 0 || level > rings.min(MAX_LEVEL) {
        return grid;
    }
    let o = key.origin64();
    let s = i64::from(RingKey::span(level));
    let c = 1i64 << level;
    // the octree's depth for this level: 10 - L, so a node is one cell (size 2^L)
    let cell_depth = MAX_DEPTH + 1 - level;
    let camera = camera_cell.map(i64::from);
    let mut chunks: Vec<[i32; 3]> = Vec::new();
    // the chunk's own box, so a tile is walked only where the chunk is
    let lo: Cell = o.map(|v| v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32);
    let hi: Cell = std::array::from_fn(|a| (o[a] + s).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32);
    any_tile(o, s, |k| {
        let Some(tile) = store.tile(k) else { return false };
        let depth = cell_depth.min(max_far_depth).min(tile.depth_limit());
        tile.visit_region(depth, lo, hi, |at, size, block| {
            let at = at.map(i64::from);
            let size = i64::from(size);
            // the part of this node inside the chunk (nodes are aligned to cells, so the
            // steps below land on cell edges)
            let from: [i64; 3] = std::array::from_fn(|a| at[a].max(o[a]));
            let to: [i64; 3] = std::array::from_fn(|a| (at[a] + size).min(o[a] + s));
            if (0..3).any(|a| from[a] >= to[a]) {
                return;
            }
            let step = c as usize;
            for y in (from[1]..to[1]).step_by(step) {
                for z in (from[2]..to[2]).step_by(step) {
                    for x in (from[0]..to[0]).step_by(step) {
                        if drawn_by_with(level, [x, y, z], camera, radius_chunks, rings, full) {
                            let i = [x - o[0], y - o[1], z - o[2]].map(|v| (v / c) as usize + 1);
                            grid.cells[(i[1] * GRID_SIDE + i[2]) * GRID_SIDE + i[0]] = block;
                            grid.drawn += 1;
                            if level == 1 {
                                let k = [x, y, z].map(|v| v.div_euclid(i64::from(SIDE)) as i32);
                                if !chunks.contains(&k) {
                                    chunks.push(k);
                                }
                            }
                        }
                    }
                }
            }
        });
        false
    });
    grid.mood = mood_columns(key, store);
    chunks.sort_unstable();
    grid.chunks = chunks;
    grid
}

/// The char level of each ring-cell column of `key`'s chunk, from the mood layers of the far tiles
/// held (see [`RingGrid::mood`]). The work is the layers' entries, not the chunk's cells: each patch
/// (8 × 8 blocks) that overlaps the chunk raises the columns of the ring cells it covers to its level.
/// A ring cell is `2^level` blocks a side, so a level-1 patch covers 4 × 4 columns and a level-8 patch
/// is a corner of one column. Empty when no entry touches the chunk.
fn mood_columns(key: RingKey, store: &impl TileSource) -> Vec<u8> {
    let o = key.origin64();
    let s = i64::from(RingKey::span(key.level));
    let c = 1i64 << key.level;
    let side = i64::from(octree::PATCH_BLOCKS);
    let per_side = i64::from(octree::PATCHES_PER_SIDE);
    let mut out: Vec<u8> = Vec::new();
    any_tile(o, s, |k| {
        let Some(tile) = store.tile(k) else { return false };
        let t0 = octree::tile_origin(k).map(i64::from);
        for (patch, level) in tile.mood().iter() {
            let p = i64::from(patch);
            let px = t0[0] + (p % per_side) * side;
            let pz = t0[2] + (p / per_side) * side;
            // the part of the patch inside the chunk's box, in x and z (the layer has no y)
            let (x0, x1) = (px.max(o[0]), (px + side).min(o[0] + s));
            let (z0, z1) = (pz.max(o[2]), (pz + side).min(o[2] + s));
            if x0 >= x1 || z0 >= z1 {
                continue;
            }
            if out.is_empty() {
                out = vec![0; (SIDE * SIDE) as usize];
            }
            for cz in (z0 - o[2]) / c..=(z1 - 1 - o[2]) / c {
                for cx in (x0 - o[0]) / c..=(x1 - 1 - o[0]) / c {
                    let i = (cz * i64::from(SIDE) + cx) as usize;
                    out[i] = out[i].max(level);
                }
            }
        }
        false
    });
    out
}

/// The ring chunks among `keys` that overlap a changed tile, in `keys`' order.
pub fn dirty_rings(changed: &[TileKey], keys: &[RingKey]) -> Vec<RingKey> {
    if changed.is_empty() {
        return Vec::new();
    }
    let changed: HashSet<TileKey> = changed.iter().copied().collect();
    keys.iter()
        .copied()
        .filter(|k| any_tile(k.origin64(), i64::from(RingKey::span(k.level)), |t| changed.contains(&t)))
        .collect()
}

/// Whether a ring chunk whose distance band from either camera (`old_camera`, `new_camera`)
/// straddles a level edge needs its ring rebuilt. The edges are `R × 2^k` for `k` in 0..=`rings`
/// (`R` as in [`plan`]), and the band is the nearest and farthest distance from the camera's cell
/// centre to the chunk's box, each widened by [`BOUNDARY_SLACK`]. A chunk whose band lies wholly
/// between two edges does not change level when the camera moves between the two cameras.
pub fn touches_boundary(key: RingKey, old_camera: Cell, new_camera: Cell, radius_chunks: u16, rings: u8) -> bool {
    let r = f64::from(radius_chunks) * f64::from(SIDE);
    let edges: Vec<f64> = (0..=rings.min(MAX_LEVEL)).map(|k| r * 2f64.powi(i32::from(k))).collect();
    let s = f64::from(RingKey::span(key.level));
    let o = key.origin64().map(|v| v as f64);
    for cam in [old_camera, new_camera] {
        let p = cam.map(|v| f64::from(v) + 0.5);
        let (mut near2, mut far2) = (0f64, 0f64);
        for a in 0..3 {
            let (lo, hi) = (o[a], o[a] + s);
            let gap = (lo - p[a]).max(p[a] - hi).max(0.0);
            let far = (lo - p[a]).abs().max((hi - p[a]).abs());
            near2 += gap * gap;
            far2 += far * far;
        }
        let (dmin, dmax) = (near2.sqrt(), far2.sqrt());
        if edges.iter().any(|&b| dmin - BOUNDARY_SLACK <= b && b <= dmax + BOUNDARY_SLACK) {
            return true;
        }
    }
    false
}

/// Whether ring `level` draws the cell whose lowest block is `cell`, seen from `camera` (a block
/// cell) in the chunk `camera_chunk`. The distance is from the camera's cell centre to the cell's
/// centre. Level 1 draws a cell that is outside the full-detail sphere (`radius_chunks` chunks
/// round the camera) and within `2R`; the cells of a chunk inside the sphere are full detail.
/// Levels 2 and up draw by distance (see [`level_at`]). (The tests' form: the client fills with
/// [`fill_with`].)
#[cfg(test)]
fn drawn_by(level: u8, cell: [i64; 3], camera: [i64; 3], camera_chunk: [i64; 3], radius_chunks: u16, rings: u8) -> bool {
    drawn_by_with(level, cell, camera, radius_chunks, rings, &|c| in_sphere(c, camera_chunk, radius_chunks))
}

/// [`drawn_by`], with `full` in place of the sphere: level 1 draws a cell within `2R` whose chunk
/// is not drawn in full detail.
fn drawn_by_with(level: u8, cell: [i64; 3], camera: [i64; 3], radius_chunks: u16, rings: u8, full: &dyn Fn([i64; 3]) -> bool) -> bool {
    if level == 0 || level > rings {
        return false;
    }
    let half = f64::from(1u32 << level) / 2.0;
    let d2: f64 = (0..3)
        .map(|a| {
            let d = (cell[a] as f64 + half) - (camera[a] as f64 + 0.5);
            d * d
        })
        .sum();
    let r = f64::from(radius_chunks) * f64::from(SIDE);
    if level == 1 {
        let chunk = cell.map(|v| v.div_euclid(i64::from(SIDE)));
        return d2 < 4.0 * r * r && !full(chunk);
    }
    level_at(d2.sqrt(), r) == Some(level)
}

/// Whether the chunk `chunk` lies outside the full-detail sphere: more than `radius_chunks` chunks
/// from `cam_chunk`, measured as the squared chunk distance (the server's rule, `dist2 > r²`).
fn outside_sphere(chunk: [i64; 3], cam_chunk: [i64; 3], radius_chunks: u16) -> bool {
    dist2_chunks(chunk, cam_chunk) > i64::from(radius_chunks).pow(2)
}

/// The squared distance between two chunks, in chunks. Chunk keys are i32, so a difference fits
/// an i64; the square saturates rather than wrap.
fn dist2_chunks(a: [i64; 3], b: [i64; 3]) -> i64 {
    (0..3).fold(0i64, |s, i| {
        let d = a[i].saturating_sub(b[i]);
        s.saturating_add(d.saturating_mul(d))
    })
}

/// Whether `chunk` is inside the full-detail sphere round `cam_chunk`: the default "drawn in full
/// detail" of [`plan`] and [`fill`].
pub fn in_sphere(chunk: [i64; 3], cam_chunk: [i64; 3], radius_chunks: u16) -> bool {
    !outside_sphere(chunk, cam_chunk, radius_chunks)
}

/// The chunks (chunk keys) a level-1 ring chunk spans: 2 x 2 x 2.
pub fn level1_chunks(key: RingKey) -> [[i64; 3]; 8] {
    let base = key.origin64().map(|v| v.div_euclid(i64::from(SIDE)));
    std::array::from_fn(|i| {
        let i = i as i64;
        [base[0] + (i & 1), base[1] + ((i >> 1) & 1), base[2] + ((i >> 2) & 1)]
    })
}

/// Whether a level-1 ring chunk at `o` covers at least one chunk not drawn in full detail. A
/// level-1 ring chunk spans 2 × 2 × 2 chunks, and only cells in such a chunk are drawn.
fn any_chunk_not_full(o: [i64; 3], full: &impl Fn([i64; 3]) -> bool) -> bool {
    let key = RingKey { level: 1, at: o.map(|v| v.div_euclid(i64::from(RingKey::span(1))) as i32) };
    level1_chunks(key).iter().any(|c| !full(*c))
}

/// Whether the box `[o, o + s)` overlaps a tile whose blocks reach its height: the tile's occupied
/// y range (`tile_span`) meets `[o[1], o[1] + s)`. A tile not held has no range and does not count.
fn occupied_here<F: Fn(TileKey) -> Option<(i32, i32)>>(o: [i64; 3], s: i64, tile_span: &F) -> bool {
    any_tile(o, s, |k| tile_span(k).is_some_and(|(lo, hi)| i64::from(lo) < o[1] + s && o[1] < i64::from(hi)))
}

/// Calls `f` for each tile that the box `[o, o + s)` (on every axis, in blocks) overlaps, and
/// returns true as soon as one call does. Keys past [`octree::MAX_TILE_KEY`] are skipped, since
/// no tile is held there.
fn any_tile(o: [i64; 3], s: i64, mut f: impl FnMut(TileKey) -> bool) -> bool {
    let t = i64::from(TILE_BLOCKS);
    let max = i64::from(octree::MAX_TILE_KEY);
    let lo = o.map(|v| v.div_euclid(t));
    let hi = o.map(|v| (v + s - 1).div_euclid(t));
    for x in lo[0]..=hi[0] {
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                let k = [x, y, z];
                if k.iter().all(|v| v.abs() <= max) && f(k.map(|v| v as i32)) {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::{
        octree::{Classes, Tile},
        world::{Bounds, World},
    };

    const STONE: u16 = 3;
    const KINDS: u16 = 6;
    const BIG: usize = 1 << 30;

    /// The chunk that holds a cell (32 blocks a side).
    fn chunk_of(cell: Cell) -> [i32; 3] {
        cell.map(|v| v.div_euclid(SIDE))
    }

    /// Every tile is held, at every height.
    fn all_tiles(_: TileKey) -> Option<(i32, i32)> {
        Some((i32::MIN, i32::MAX))
    }

    /// A timing note, not a check (`cargo test -p vox-world --lib --release plan_with_cost -- --ignored --nocapture`):
    /// what one replan's `plan_with` costs at the Deck's detail (radius 24 chunks, 3 rings) over ground
    /// at every height, the cost a trip pays once in a frame.
    #[test]
    #[ignore]
    fn plan_with_cost_at_the_deck_profile() {
        let ground = |k: TileKey| (k[1] == 0).then_some((0, 64));
        let window = plan_window(40, (-(1 << 20), 1 << 20), Some((0, 64)));
        let t = std::time::Instant::now();
        let mut n = 0;
        for i in 0..20 {
            n = plan_with([16 + 4096 * i, 40, 16], 24, 3, window, ground, |_| false).len();
        }
        eprintln!("plan_with at the Deck profile: {n} rings, {:?} each", t.elapsed() / 20);
    }

    #[test]
    fn level_at_follows_the_annuli() {
        let r = 64.0;
        assert_eq!(level_at(0.0, r), None);
        assert_eq!(level_at(63.9, r), None, "inside full detail");
        assert_eq!(level_at(64.0, r), Some(1));
        assert_eq!(level_at(127.9, r), Some(1));
        assert_eq!(level_at(128.0, r), Some(2), "2R is level 2");
        assert_eq!(level_at(255.9, r), Some(2));
        assert_eq!(level_at(256.0, r), Some(3), "4R is level 3");
        assert_eq!(level_at(512.0, r), Some(4), "8R is level 4");
        assert_eq!(level_at(64.0 * 128.0, r), Some(8), "the cap");
        assert_eq!(level_at(1e12, r), Some(8));
        assert_eq!(level_at(f64::INFINITY, r), Some(8));
        assert_eq!(level_at(f64::NAN, r), None);
        assert_eq!(level_at(-1.0, r), None);
        assert_eq!(level_at(1e9, 0.0), None, "no radius, no rings");
    }

    #[test]
    fn ring_keys_round_trip_through_their_cells() {
        assert_eq!(RingKey::span(1), 64);
        assert_eq!(RingKey::span(8), 8192);
        assert_eq!(RingKey::of_cell(1, [-1, -64, -65]), RingKey { level: 1, at: [-1, -1, -2] });
        assert_eq!(RingKey::of_cell(1, [-1, -64, -65]).origin(), [-64, -64, -128]);
        for level in 1..=MAX_LEVEL {
            for cell in [[0, 0, 0], [63, -1, -64], [-65, 1000, -8193], [i32::MIN + 5, 7, i32::MAX - 3]] {
                let key = RingKey::of_cell(level, cell);
                assert_eq!(key.level, level);
                let s = i64::from(RingKey::span(level));
                for (o, c) in key.origin().iter().zip(cell) {
                    assert!(i64::from(*o) <= i64::from(c) && i64::from(c) < i64::from(*o) + s, "{cell:?} at level {level}");
                }
                assert_eq!(RingKey::of_cell(level, key.origin()), key);
            }
        }
    }

    /// The distance from the camera's cell centre to a chunk's centre.
    fn centre_distance(key: RingKey, camera: Cell) -> f64 {
        let s = f64::from(RingKey::span(key.level));
        let o = key.origin();
        (0..3)
            .map(|a| {
                let d = f64::from(o[a]) + s / 2.0 - (f64::from(camera[a]) + 0.5);
                d * d
            })
            .sum::<f64>()
            .sqrt()
    }

    #[test]
    fn plan_is_nearest_first_and_inside_the_y_range() {
        let cam = [10, 20, -30];
        let keys = plan(cam, chunk_of(cam), 2, 3, (0, 128), all_tiles);
        assert!(!keys.is_empty());
        let dists: Vec<f64> = keys.iter().map(|k| centre_distance(*k, cam)).collect();
        assert!(dists.windows(2).all(|w| w[0] <= w[1]), "nearest first");
        for k in &keys {
            let (o, s) = (k.origin()[1], RingKey::span(k.level));
            assert!(o < 128 && o + s > 0, "{k:?} is outside y 0..128");
        }
    }

    #[test]
    fn plan_is_capped() {
        let keys = plan([0, 0, 0], [0, 0, 0], 16, 8, (-(1 << 20), 1 << 20), all_tiles);
        assert_eq!(keys.len(), MAX_PLAN);
        let dists: Vec<f64> = keys.iter().map(|k| centre_distance(*k, [0, 0, 0])).collect();
        assert!(dists.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn the_window_is_the_ground_however_high_the_camera_is() {
        let world = (-(1 << 20), 1 << 20);
        // no ground known: 4096 blocks round the camera, as before
        assert_eq!(plan_window(8000, world, None), (8000 - 2048, 8000 + 2048));
        // the ground's range, whatever the camera's height (a fall's 2 km is 8000 blocks)
        assert_eq!(plan_window(8000, world, Some((-200, 400))), (-200, 400));
        assert_eq!(plan_window(0, world, Some((-200, 400))), (-200, 400));
        // held to the world's range
        assert_eq!(plan_window(0, (-64, 256), Some((-200, 400))), (-64, 256));
        // a ground taller than the span: the span nearest the camera, inside the ground
        assert_eq!(plan_window(100_000, world, Some((0, 10_000))), (10_000 - 4096, 10_000));
        assert_eq!(plan_window(-100_000, world, Some((0, 10_000))), (0, 4096));
        assert_eq!(plan_window(5000, world, Some((0, 10_000))), (5000 - 2048, 5000 + 2048));
        // an empty or inverted range is treated as unknown
        assert_eq!(plan_window(0, world, Some((5, 5))), (-2048, 2048));
        // the far ends of i32 do not overflow
        let (lo, hi) = plan_window(i32::MAX, (i32::MIN, i32::MAX), None);
        assert!(lo <= hi);
    }

    #[test]
    fn from_a_fall_s_height_the_coarse_ring_plans_the_ground_below() {
        // the ground: the tiles at y 0 hold blocks between y 0 and 64; the camera 400 m (1,600
        // blocks) and 2 km (8,000 blocks) above it
        let ground = |k: TileKey| (k[1] == 0).then_some((0, 64));
        for cam_y in [1600, 8000] {
            let cam = [16, cam_y, 16];
            let window = plan_window(cam_y, (-(1 << 20), 1 << 20), Some((0, 64)));
            let keys = plan_with(cam, 16, 4, window, ground, |_| false);
            assert!(!keys.is_empty(), "at {cam_y}: nothing planned");
            assert!(keys.iter().all(|k| k.origin()[1] < 64 && k.origin()[1] + RingKey::span(k.level) > 0), "at {cam_y}: only the ground's heights");
            // the camera's own window would have planned nothing this high
            let old = plan_window(cam_y, (-(1 << 20), 1 << 20), None);
            if cam_y > 2048 + 64 {
                assert!(plan_with(cam, 16, 4, old, ground, |_| false).is_empty(), "at {cam_y}");
            }
        }
        // from 2 km only the coarsest ring reaches the ground (16 x 32 x 2^4 = 8,192 blocks)
        let window = plan_window(8000, (-(1 << 20), 1 << 20), Some((0, 64)));
        let keys = plan_with([16, 8000, 16], 16, 4, window, ground, |_| false);
        assert!(keys.iter().all(|k| k.level == 4), "{:?}", keys.iter().map(|k| k.level).collect::<std::collections::BTreeSet<_>>());
    }

    #[test]
    fn plan_looks_at_4096_blocks_of_height_around_the_camera() {
        let cam = [0, 1000, 0];
        let keys = plan(cam, [0, 31, 0], 4, 3, (-(1 << 20), 1 << 20), all_tiles);
        assert!(!keys.is_empty());
        for k in &keys {
            let (lo, hi) = (k.origin()[1], k.origin()[1] + RingKey::span(k.level));
            assert!(lo < 1000 + 2048 && hi > 1000 - 2048, "{k:?} is outside the 4096 blocks around the camera");
        }
    }

    #[test]
    fn plan_skips_absent_tiles() {
        let keys = plan([0, 0, 0], [0, 0, 0], 2, 3, (-64, 256), |k| (k == [0, 0, 0]).then_some((i32::MIN, i32::MAX)));
        assert!(!keys.is_empty());
        for k in &keys {
            let (o, s) = (k.origin64(), i64::from(RingKey::span(k.level)));
            assert!(o.iter().all(|&v| v < 1024 && v + s > 0), "{k:?} is off tile 0");
        }
    }

    #[test]
    fn plan_skips_ring_chunks_above_the_blocks_of_their_tiles() {
        // Tile 0 holds blocks only at y 0..64. Ring chunks higher up, in reach of the camera and
        // over the tile, are not planned; the same plan with every tile held does plan them.
        let cam = [512, 16, 512];
        let only_low = |k: TileKey| (k == [0, 0, 0]).then_some((0, 64));
        let keys = plan(cam, chunk_of(cam), 8, 1, (-4096, 4096), only_low);
        assert!(!keys.is_empty());
        for k in &keys {
            let (lo, hi) = (k.origin()[1], k.origin()[1] + RingKey::span(k.level));
            assert!(lo < 64 && hi > 0, "{k:?} is above tile 0's blocks");
        }
        let everywhere = plan(cam, chunk_of(cam), 8, 1, (-4096, 4096), all_tiles);
        assert!(everywhere.iter().any(|k| k.origin()[1] >= 256), "the test has ring chunks above to skip");
    }

    #[test]
    fn plan_leaves_out_chunks_wholly_inside_full_detail() {
        let (r, cam) = (64.0, [0, 0, 0]);
        let keys = plan(cam, chunk_of(cam), 2, 3, (-512, 512), all_tiles);
        assert!(!keys.is_empty());
        for k in &keys {
            if k.level == 1 {
                // a level-1 chunk covers 2 × 2 × 2 chunks (64 blocks); one of them must be outside
                // the sphere (squared chunk distance over r² = 4)
                let base = k.origin().map(|v| v.div_euclid(SIDE));
                let outside = (0..8).any(|i| {
                    let c = [base[0] + (i & 1), base[1] + ((i >> 1) & 1), base[2] + ((i >> 2) & 1)];
                    c.iter().map(|&v| i64::from(v).pow(2)).sum::<i64>() > 4
                });
                assert!(outside, "{k:?} is wholly inside full detail");
                continue;
            }
            // the farthest cell centre of the chunk is at a corner of its centre range
            let s = RingKey::span(k.level);
            let h = f64::from(1u32 << k.level) / 2.0;
            let far2: f64 = k
                .origin()
                .iter()
                .zip(cam)
                .map(|(&o, c)| {
                    let p = f64::from(c) + 0.5;
                    let lo = f64::from(o) + h;
                    let hi = f64::from(o) + f64::from(s) - h;
                    let d = (lo - p).abs().max((hi - p).abs());
                    d * d
                })
                .sum();
            assert!(far2.sqrt() >= r, "{k:?} is wholly inside full detail");
        }
    }

    #[test]
    fn plan_has_every_chunk_that_draws_a_cell() {
        let (radius, rings, cam) = (2u16, 2u8, [5i64, 3, -7]);
        let cam_chunk = cam.map(|v| v.div_euclid(32) as i32);
        let keys = plan(cam.map(|v| v as i32), cam_chunk, radius, rings, (-64, 128), all_tiles);
        let cam_chunk = cam_chunk.map(i64::from);
        for level in 1..=rings {
            let s = i64::from(RingKey::span(level));
            let c = 1i64 << level;
            for ix in -4..=4 {
                for iy in -2..=2 {
                    for iz in -4..=4 {
                        let o = [ix * s, iy * s, iz * s];
                        // only chunks that overlap the y range can be drawn
                        if !(o[1] < 128 && o[1] + s > -64) {
                            continue;
                        }
                        let mut any = false;
                        'cells: for y in (o[1]..o[1] + s).step_by(c as usize) {
                            for z in (o[2]..o[2] + s).step_by(c as usize) {
                                for x in (o[0]..o[0] + s).step_by(c as usize) {
                                    if drawn_by(level, [x, y, z], cam, cam_chunk, radius, rings) {
                                        any = true;
                                        break 'cells;
                                    }
                                }
                            }
                        }
                        if any {
                            let key = RingKey { level, at: [ix as i32, iy as i32, iz as i32] };
                            assert!(keys.contains(&key), "{key:?} draws a cell but is not planned");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_cell_in_an_outside_chunk_nearer_than_r_is_drawn() {
        // R = 512 blocks (16 chunks). The camera is at its chunk's centre. The chunk at offset
        // (12, 11, 0) is outside the sphere (dist² 265 > 256), yet its corner cell is 499 blocks
        // away, nearer than R: level 1 draws it, and the chunk is planned.
        let (radius, cam) = (16u16, [16i32, 16, 16]);
        let cell = [384i64, 352, 16];
        // the cell's centre is 1 block on from its corner; the camera's is 0.5 on
        let d = ((cell[0] as f64 + 1.0 - 16.5).powi(2) + (cell[1] as f64 + 1.0 - 16.5).powi(2) + (cell[2] as f64 + 1.0 - 16.5).powi(2)).sqrt();
        assert!(d < 512.0, "{d}");
        let camera = cam.map(i64::from);
        assert!(drawn_by(1, cell, camera, [0, 0, 0], radius, 2));
        let keys = plan(cam, [0, 0, 0], radius, 2, (0, 1024), all_tiles);
        assert!(keys.contains(&RingKey::of_cell(1, [cell[0] as i32, cell[1] as i32, cell[2] as i32])));
    }

    #[test]
    fn a_cell_farther_than_r_inside_a_held_chunk_is_not_drawn() {
        // R = 32 blocks (1 chunk). The chunk at offset (1, 0, 0) is held (dist² 1 is not over 1),
        // so its cells are full detail even at 32.9 blocks: no ring draws them.
        let cam = [16i32, 16, 16];
        let camera = cam.map(i64::from);
        let far_in_held = [40i64, 0, 0];
        let d = ((far_in_held[0] as f64 + 1.0 - 16.5).powi(2) + (far_in_held[1] as f64 + 1.0 - 16.5).powi(2) + (far_in_held[2] as f64 + 1.0 - 16.5).powi(2)).sqrt();
        assert!(d > 32.0, "{d}");
        assert!(!drawn_by(1, far_in_held, camera, [0, 0, 0], 1, 2));
        // the same distance in an outside chunk (offset (2, 0, 0)) is drawn
        assert!(drawn_by(1, [64, 0, 0], camera, [0, 0, 0], 1, 2));
    }

    /// A stone slab `side` blocks square and `thick` deep, from the tile's floor, as a far tile in
    /// a store (one tile, the chunks of its bottom layer built).
    fn slab(side: i32, thick: i32) -> FarStore {
        let mut w = World::new(Bounds { lo: [-2048, -64, -2048], hi: [2048, 192, 2048] }, KINDS);
        for x in 0..side {
            for z in 0..side {
                for y in 0..thick {
                    w.set([x, y, z], STONE);
                }
            }
        }
        let tile = Tile::build([0, 0, 0], |k| w.chunk(k), 0..=0, &Classes::all_solid());
        let mut store = FarStore::default();
        store.ingest([0, 0, 0], 9, &tile.encode(9), KINDS, BIG).unwrap();
        store
    }

    /// A stone floor 128 blocks square and 4 deep, inside tile 0, as a far tile in a store.
    fn floor_store() -> FarStore {
        slab(128, 4)
    }

    #[test]
    fn fill_draws_the_floor_beyond_full_detail() {
        let store = floor_store();
        // R = 32 blocks (radius 1 chunk), the camera at its chunk's centre. The level-1 chunk
        // [0, 64)³ covers the chunks (0..2)³: (1, 0, 0) is inside the sphere (dist² 1), (1, 0, 1)
        // is outside (dist² 2).
        let g = fill(RingKey::of_cell(1, [0, 0, 0]), [16, 16, 16], [0, 0, 0], 1, 2, 9, &store);
        assert_eq!(g.cells.len(), GRID_SIDE * GRID_SIDE * GRID_SIDE);
        assert!(g.drawn > 0);
        for (i, &v) in g.cells.iter().enumerate() {
            let (x, z, y) = (i % GRID_SIDE, (i / GRID_SIDE) % GRID_SIDE, i / (GRID_SIDE * GRID_SIDE));
            let border = [x, y, z].iter().any(|&v| v == 0 || v == GRID_SIDE - 1);
            if border {
                assert_eq!(v, 0, "border cell {x},{y},{z}");
            }
        }
        // the cell at block (40, 0, 40) is in chunk (1, 0, 1), outside the sphere: stone, level 1
        let at = |x: usize, y: usize, z: usize| g.cells[(y * GRID_SIDE + z) * GRID_SIDE + x];
        assert_eq!(at(21, 1, 21), STONE);
        // the cell at block (40, 0, 0) is in the held chunk (1, 0, 0): full detail, not a ring
        assert_eq!(at(21, 1, 1), 0, "a held chunk's cell is not drawn by a ring");
        assert_eq!(at(1, 1, 1), 0, "the cell at the camera is inside full detail");
    }

    #[test]
    fn fill_draws_nothing_inside_full_detail() {
        let store = floor_store();
        let g = fill(RingKey::of_cell(1, [0, 0, 0]), [0, 0, 0], [0, 0, 0], 1, 2, 9, &store);
        for y in 0..SIDE {
            for z in 0..SIDE {
                for x in 0..SIDE {
                    // the cell's origin is 2 × its index and its centre 1 block on; the camera's is 0.5
                    let d = ((f64::from(x) * 2.0 + 0.5).powi(2) + (f64::from(y) * 2.0 + 0.5).powi(2) + (f64::from(z) * 2.0 + 0.5).powi(2)).sqrt();
                    if d < 32.0 {
                        let i = ((y as usize + 1) * GRID_SIDE + z as usize + 1) * GRID_SIDE + x as usize + 1;
                        assert_eq!(g.cells[i], 0, "cell {x},{y},{z} at {d}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_chunk_not_yet_shown_inside_the_sphere_is_drawn_by_the_ring_until_it_is() {
        let store = floor_store();
        let key = RingKey::of_cell(1, [0, 0, 0]);
        let at = |g: &RingGrid, x: usize, y: usize, z: usize| g.cells[(y * GRID_SIDE + z) * GRID_SIDE + x];
        // R = 32 blocks, camera in chunk (0, 0, 0): (1, 0, 0) is inside the sphere, (1, 0, 1) outside.
        // Every chunk inside shown: the sphere's own rule, and only the outside chunks are drawn
        let shown_all = |c: [i64; 3]| in_sphere(c, [0, 0, 0], 1);
        let g = fill_with(key, [16, 16, 16], 1, 2, 9, &store, &shown_all);
        assert_eq!(g.cells, fill(key, [16, 16, 16], [0, 0, 0], 1, 2, 9, &store).cells, "the same as the sphere");
        // block (40, 0, 8) is in chunk (1, 0, 0), inside: not drawn
        assert_eq!(at(&g, 21, 1, 5), 0);
        assert!(!g.chunks.contains(&[1, 0, 0]));
        assert!(g.chunks.contains(&[1, 0, 1]), "{:?}", g.chunks);
        // chunk (1, 0, 0) not shown yet: the ring draws it, and says so
        let waiting = |c: [i64; 3]| in_sphere(c, [0, 0, 0], 1) && c != [1, 0, 0];
        let g = fill_with(key, [16, 16, 16], 1, 2, 9, &store, &waiting);
        assert_eq!(at(&g, 21, 1, 5), STONE);
        assert!(g.chunks.contains(&[1, 0, 0]));
        assert!(g.chunks.windows(2).all(|p| p[0] < p[1]), "sorted, each once: {:?}", g.chunks);
        // coarser rings record no chunks: they never draw a held one at these radii
        let g2 = fill_with(RingKey::of_cell(2, [0, 0, 0]), [16, 16, 16], 1, 2, 9, &store, &waiting);
        assert!(g2.chunks.is_empty());
    }

    #[test]
    fn plan_keeps_a_ring_inside_the_sphere_while_one_of_its_chunks_is_not_shown() {
        // radius 4 chunks: the level-1 ring chunk at the camera is wholly inside the sphere
        let cam = [16, 16, 16];
        let inner = RingKey::of_cell(1, [0, 0, 0]);
        let shown_all = |c: [i64; 3]| in_sphere(c, [0, 0, 0], 4);
        assert!(!plan_with(cam, 4, 2, (-512, 512), all_tiles, shown_all).contains(&inner));
        let waiting = |c: [i64; 3]| in_sphere(c, [0, 0, 0], 4) && c != [1, 1, 1];
        assert!(plan_with(cam, 4, 2, (-512, 512), all_tiles, waiting).contains(&inner));
        // the eight chunks a level-1 ring chunk spans
        let c = level1_chunks(RingKey { level: 1, at: [-1, 0, 2] });
        assert_eq!(c[0], [-2, 0, 4]);
        assert_eq!(c[7], [-1, 1, 5]);
        assert_eq!(c.iter().collect::<std::collections::HashSet<_>>().len(), 8);
    }

    #[test]
    fn fill_at_a_coarser_far_depth_draws_the_same_cells() {
        // The slab is 16 blocks thick and 64 square, so every 16-block node the depth-6 read uses
        // is whole: the coarser read gives exactly the cells the finest read does.
        let store = slab(64, 16);
        let key = RingKey::of_cell(1, [0, 0, 0]);
        let fine = fill(key, [16, 16, 16], [0, 0, 0], 1, 2, 9, &store);
        let coarse = fill(key, [16, 16, 16], [0, 0, 0], 1, 2, 6, &store);
        assert!(fine.drawn > 0);
        assert_eq!(coarse.drawn, fine.drawn);
        assert!(coarse.cells == fine.cells);
        let at = |x: usize, y: usize, z: usize| coarse.cells[(y * GRID_SIDE + z) * GRID_SIDE + x];
        assert_eq!(at(21, 1, 21), STONE, "block (40, 0, 40)");
        assert_eq!(at(21, 8, 21), STONE, "block (40, 14, 40), the slab's top layer");
        assert_eq!(at(21, 9, 21), 0, "block (40, 16, 40) is above the slab");
    }

    #[test]
    fn fill_draws_nothing_above_the_rings() {
        let store = floor_store();
        let g = fill(RingKey::of_cell(2, [0, 0, 0]), [0, 0, 0], [0, 0, 0], 1, 1, 9, &store);
        assert_eq!(g.drawn, 0);
        assert!(g.cells.iter().all(|&v| v == 0));
    }

    #[test]
    fn a_location_is_drawn_by_at_most_two_adjacent_rings() {
        // `drawn_by`, the predicate `fill` uses, on random block corners (each level reads the
        // corner as the lowest block of its own cell). Two levels can both draw a corner only at
        // an annulus edge, where each judges its own cell centre; they are always adjacent levels.
        // `ring_drop` puts the finer one over the coarser where they overlap.
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let cam_chunk = [0i64; 3];
        for radius in [1u16, 2, 16] {
            let camera = [16i64, 16, 16];
            for _ in 0..10_000 {
                let cell = [0; 3].map(|_| (next() % 4096) as i64 - 2048);
                let levels: Vec<u8> = (1..=MAX_LEVEL).filter(|&l| drawn_by(l, cell, camera, cam_chunk, radius, MAX_LEVEL)).collect();
                assert!(levels.len() <= 2, "{cell:?} from radius {radius} is drawn by levels {levels:?}");
                if let [a, b] = levels[..] {
                    assert_eq!(b, a + 1, "{cell:?} from radius {radius} is drawn by levels {levels:?}");
                }
            }
        }
    }

    #[test]
    fn dirty_rings_are_those_over_a_changed_tile() {
        let keys = [RingKey::of_cell(1, [0, 0, 0]), RingKey::of_cell(1, [1024, 0, 0]), RingKey::of_cell(8, [0, 0, 0])];
        assert_eq!(dirty_rings(&[[1, 0, 0]], &keys), vec![keys[1], keys[2]]);
        assert_eq!(dirty_rings(&[[0, 0, 0]], &keys), vec![keys[0], keys[2]]);
        assert_eq!(dirty_rings(&[[5, 5, 5]], &keys), vec![keys[2]], "one big chunk spans many tiles");
        assert_eq!(dirty_rings(&[[9, 9, 9]], &keys), Vec::<RingKey>::new());
        assert_eq!(dirty_rings(&[], &keys), Vec::<RingKey>::new());
    }

    #[test]
    fn a_ring_chunk_far_from_every_edge_does_not_touch_one() {
        // R = 64 (2 chunks), edges 64, 128, 256. The chunk at x 640..704 is 640 blocks out.
        let key = RingKey { level: 1, at: [10, 0, 0] };
        assert!(!touches_boundary(key, [0, 0, 0], [0, 0, 0], 2, 2));
        assert!(!touches_boundary(key, [0, 0, 0], [8, 0, 8], 2, 2));
    }

    #[test]
    fn a_ring_chunk_on_an_edge_touches_it_from_either_camera() {
        // The chunk at x 256..320 has its nearest point 255 blocks from the camera: the edge 256.
        let key = RingKey { level: 1, at: [4, 0, 0] };
        assert!(touches_boundary(key, [0, 0, 0], [0, 0, 0], 2, 2));
        // from far away the chunk is far from every edge; the new camera brings it onto one
        assert!(touches_boundary(key, [5000, 0, 0], [0, 0, 0], 2, 2));
    }

    /// A stone floor 128 blocks square and 16 deep in tile 0, its patch at blocks (40, 40) (patch
    /// 645) at char level `level`, as a far tile in a store.
    fn charred_floor(level: u8) -> FarStore {
        let mut w = World::new(Bounds { lo: [-2048, -64, -2048], hi: [2048, 192, 2048] }, KINDS);
        for x in 0..128 {
            for z in 0..128 {
                for y in 0..16 {
                    w.set([x, y, z], STONE);
                }
            }
        }
        let mut tile = Tile::build([0, 0, 0], |k| w.chunk(k), 0..=0, &Classes::all_solid());
        assert!(tile.mood_mut().set(645, level), "patch 645 is blocks (40, 40)");
        let mut store = FarStore::default();
        store.ingest([0, 0, 0], 9, &tile.encode(9), KINDS, BIG).unwrap();
        store
    }

    #[test]
    fn far_mood_fills_the_columns_of_a_charred_patch_at_level_one() {
        for level in 1..=3u8 {
            let store = charred_floor(level);
            // level 1: the chunk [0, 64)³, and the patch (blocks 40..48) is ring columns 20..24 of it
            let g = fill(RingKey::of_cell(1, [0, 0, 0]), [16, 16, 16], [0, 0, 0], 1, 2, 9, &store);
            assert_eq!(g.mood.len(), 32 * 32, "a chunk the layer touches has a column table");
            for z in 0..32 {
                for x in 0..32 {
                    let want = if (20..24).contains(&x) && (20..24).contains(&z) { level } else { 0 };
                    assert_eq!(g.mood[z * 32 + x], want, "column {x},{z} at level 1, patch level {level}");
                }
            }
            // a chunk the layer does not touch has no table at all
            let far = fill(RingKey::of_cell(1, [128, 0, 0]), [16, 16, 16], [0, 0, 0], 1, 2, 9, &store);
            assert!(far.mood.is_empty(), "no layer entry touches [128, 192)");
        }
    }

    #[test]
    fn far_mood_fills_the_columns_of_a_charred_patch_at_level_three() {
        for level in 1..=3u8 {
            let store = charred_floor(level);
            // level 3: a ring cell is 8 blocks, so the patch is the one column (5, 5) of the chunk
            // [0, 256)³. The camera is 160 blocks off in -x, so the cells at x 40 are about 205 blocks
            // away: level 3's band is [128, 256).
            let g = fill(RingKey::of_cell(3, [0, 0, 0]), [-160, 16, 16], [-5, 0, 0], 1, 3, 9, &store);
            assert!(g.drawn > 0, "the floor is drawn at level 3");
            for z in 0..32 {
                for x in 0..32 {
                    let want = if x == 5 && z == 5 { level } else { 0 };
                    assert_eq!(g.mood[z * 32 + x], want, "column {x},{z} at level 3, patch level {level}");
                }
            }
        }
    }
}
