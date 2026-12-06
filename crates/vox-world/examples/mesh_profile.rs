//! A timed profile of chunk meshing: loads the game's levels, meshes every non-empty chunk the
//! way the client does (`client::chunks::spawn_chunk`), and prints tables of costs: timing,
//! geometry, the stage split (copy+remap+gather, `mesh_cells`, conversion) and sea and islands faces.
//!
//! Run with `cargo run --release -p vox-world --example mesh_profile`. `MESH_PROFILE_LEVELS=sea,void`
//! runs only the listed levels. Native only: it reads the
//! levels and tiles from disk and times with `std::time::Instant`. Each level is meshed once;
//! the Void's device-profile rows are subsets of that same run.
//! The light rows (after the parts table) mesh a synthetic light field, see `light_field`, with three
//! merge keys, and give the field's run-length size.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use bevy::math::IVec3;
use vox_core::{BLOCK_M, CHUNK, ChunkKey, World};
use vox_world::blocks;
use vox_world::files;

/// Levels in the order they are printed.
const LEVELS: [&str; 4] = ["sea", "islands", "void", "orbit"];
/// A level whose loading takes longer than this is skipped. (Checked once loading returns: a
/// load cannot be stopped part way.)
const LIMIT: Duration = Duration::from_secs(120);
/// The packed solid vertex (`into_packed_mesh`): position 12, material slot 4, face word 4 bytes, and
/// the light word (`ATTRIBUTE_BLOCK_LIGHT`) 4 bytes.
const PACKED_VERTEX_BYTES: usize = 24;
/// The standard vertex (`into_mesh`, used for glass, water and flames): position 12, normal 12,
/// UV 8, tangent 16, colour 16 bytes.
const STANDARD_VERTEX_BYTES: usize = 64;
const MIB: f64 = 1_048_576.0;
/// Bytes a cell takes in the cells list: `(IVec3, u16)`, padded to the alignment of its `IVec3`.
const CELL_BYTES: usize = std::mem::size_of::<(IVec3, u16)>();

/// What one chunk costs to mesh, as `spawn_chunk` does it. Parts are in the order
/// opaque, glass, water, flame.
#[derive(Clone, Copy)]
struct Chunked {
    key: ChunkKey,
    ms: f64,
    blocks: usize,
    faces: [usize; 4],
    verts: [usize; 4],
    idx: [usize; 4],
    /// parts with faces: one draw each if the chunk's parts were drawn one per material
    draws: usize,
    /// ms in the three stages: copy, remap and gather, `mesh_cells`, conversion into meshes
    stage: [f64; 3],
}

/// Copy the cube of `size` blocks from `lo` out of the world into `out`, in y, z, x order. The
/// loop shape is `View::copy_region`'s: each chunk is looked up once, not each block. The example
/// has no pending edits, so there is nothing to lay on top. Blocks in no loaded chunk are air.
fn copy_region(world: &World, lo: IVec3, size: i32, out: &mut Vec<u16>) {
    let n = size as usize;
    out.clear();
    out.resize(n * n * n, 0);
    let hi = lo + IVec3::splat(size);
    let k_lo = IVec3::from(ChunkKey::of(lo.to_array()).origin());
    for oy in (k_lo.y..hi.y).step_by(CHUNK as usize) {
        for oz in (k_lo.z..hi.z).step_by(CHUNK as usize) {
            for ox in (k_lo.x..hi.x).step_by(CHUNK as usize) {
                let k = ChunkKey::of([ox, oy, oz]);
                let Some(ch) = world.chunk(k) else { continue };
                let o = IVec3::from(k.origin());
                let a = lo.max(o);
                let b = hi.min(o + IVec3::splat(CHUNK));
                for y in a.y..b.y {
                    for z in a.z..b.z {
                        let row = ((y - lo.y) as usize * n + (z - lo.z) as usize) * n;
                        for x in a.x..b.x {
                            out[row + (x - lo.x) as usize] = ch.get([x, y, z]);
                        }
                    }
                }
            }
        }
    }
}

/// Mesh one chunk (a close copy of `spawn_chunk`'s stages: the client now folds the remap into one pass and feeds `mesh_cells` a lazy iterator, so the copy+remap+gather column here overstates its cost): copy the chunk and a block all round it into a
/// padded grid, remap it, gather the cells (its non-air blocks), `mesh_cells` with merge on, then
/// the mesh builds (the packed one for solid blocks, the standard one for the rest, and only
/// where there are faces). The Bevy mesh is built without an App: plain calls.
fn mesh_chunk(world: &World, key: ChunkKey, tables: &blocks::MeshTables, grid: &mut Vec<u16>) -> Chunked {
    let t = Instant::now();
    let o = IVec3::from(key.origin());
    let n = CHUNK;
    let side = (n + 2) as usize;
    let at = |l: IVec3| (l.y as usize * side + l.z as usize) * side + l.x as usize;
    // the example has no view remap (`w.local` in the client), so this is the identity; it is a
    // real pass over every cell so that its cost is counted
    let local = |b: u16| b;
    copy_region(world, o - 1, n + 2, grid);
    let mut cells = Vec::new();
    for y in -1..=n {
        for z in -1..=n {
            for x in -1..=n {
                let i = at(IVec3::new(x, y, z) + 1);
                let b = local(grid[i]);
                grid[i] = b;
                if b != 0 && (0..n).contains(&x) && (0..n).contains(&y) && (0..n).contains(&z) {
                    cells.push((o + IVec3::new(x, y, z), b));
                }
            }
        }
    }
    let blocks = cells.len();
    let t1 = Instant::now();
    let mut rec = Chunked { key, ms: 0.0, blocks, faces: [0; 4], verts: [0; 4], idx: [0; 4], draws: 0, stage: [0.0; 3] };
    if cells.is_empty() {
        // as in `spawn_chunk`, an empty chunk makes no meshes
        rec.stage[0] = (t1 - t).as_secs_f64() * 1000.0;
        rec.ms = rec.stage[0];
        return rec;
    }
    // inside the padded box the grid answers; outside it, the world does (as `spawn_chunk`'s `get`)
    let get = |p: IVec3| {
        let l = p - o + 1;
        if l.cmpge(IVec3::ZERO).all() && l.cmplt(IVec3::splat(n + 2)).all() {
            grid[at(l)]
        } else {
            world.get(p.to_array())
        }
    };
    let blocks::Meshes { opaque, glass, water, flame } = blocks::mesh_cells_with_tables(cells, get, |_| 0, tables, true);
    let t2 = Instant::now();
    for (i, part) in [&opaque, &glass, &water, &flame].into_iter().enumerate() {
        rec.faces[i] = part.faces();
        rec.verts[i] = part.pos.len();
        rec.idx[i] = part.idx.len();
        if part.faces() > 0 {
            rec.draws += 1;
        }
    }
    let t3 = Instant::now();
    if opaque.faces() > 0 {
        let aabb = opaque.bounds();
        std::hint::black_box((aabb, opaque.into_packed_mesh()));
    }
    for part in [glass, water, flame] {
        if part.faces() > 0 {
            std::hint::black_box(part.into_mesh());
        }
    }
    let t4 = Instant::now();
    rec.ms = (t4 - t).as_secs_f64() * 1000.0;
    let ms = |a: Instant, b: Instant| (b - a).as_secs_f64() * 1000.0;
    rec.stage = [ms(t, t1), ms(t1, t2), ms(t3, t4)];
    rec
}

/// The spawn height the server works out (`bins/vox-server/src/world.rs`): the top solid block
/// of the column at x 0, z 0 within the server's default bounds, plus one; 0 if there is none.
/// `World::ground` is not used: this world's bounds are everywhere, so it would scan
/// `i32::MIN..` from the top.
fn spawn_y(world: &World) -> i32 {
    let b = vox_core::Bounds::default();
    (b.lo[1]..b.hi[1]).rev().find(|&y| world.solid([0, y, 0])).map_or(0, |y| y + 1)
}

/// Whether a chunk's horizontal box touches the square of half-width `r` (blocks) round
/// (sx, sz).
fn touches_square(k: ChunkKey, sx: f32, sz: f32, r: f32) -> bool {
    let o = k.origin();
    let (x0, z0) = (o[0] as f32, o[2] as f32);
    let n = CHUNK as f32;
    x0 + n >= sx - r && x0 <= sx + r && z0 + n >= sz - r && z0 <= sz + r
}

// ---- the synthetic light field and its three merge keys (bead vox-lo1.6) ----

/// The merge keys the light rows compare. `Today` is the mesher's own key with no light in it: every
/// cell is in one group, so one `mesh_cells` call merges as it does now. `Full` and `Quant` sort the
/// cells into groups by light, one `mesh_cells` call a group, so faces merge only within a group.
/// A face's key is its cell's light, so that is a key on all 8 bits of light (`Full`), or on the top
/// two bits of each nibble (`Quant`). No merge crosses a group, because `mesh_cells` merges only the
/// faces of the cells it is given.
#[derive(Clone, Copy)]
enum Key {
    Today,
    Full,
    Quant,
}

const KEYS: [Key; 3] = [Key::Today, Key::Full, Key::Quant];
const KEY_NAMES: [&str; 3] = ["a today", "b full", "c quant"];
/// Cells in a chunk.
const CHUNK_CELLS: usize = (CHUNK * CHUNK * CHUNK) as usize;

/// The group a cell with light `light` (sky in the high nibble, block in the low) goes in, under `key`.
fn group(key: Key, light: u8) -> usize {
    match key {
        Key::Today => 0,
        Key::Full => light as usize,
        Key::Quant => ((light >> 6) * 4 + ((light & 15) >> 2)) as usize,
    }
}

/// SplitMix64's finaliser: a fixed hash, so the field is the same on every run.
fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The block-light point source of a chunk, if its key picks one: one chunk in eight, at a cell its
/// hash picks inside the chunk. Seeded from the chunk key alone, so it is the same on every run.
fn source_of(k: ChunkKey) -> Option<IVec3> {
    let o = IVec3::from(k.origin());
    let h = mix(mix(mix(o.x as u64) ^ o.y as u64) ^ o.z as u64);
    if !h.is_multiple_of(8) {
        return None;
    }
    let g = mix(h);
    Some(o + IVec3::new((g & 31) as i32, ((g >> 5) & 31) as i32, ((g >> 10) & 31) as i32))
}

/// The point sources that can reach a chunk's cells (15 blocks at most): those of the chunk and its
/// 26 neighbours that exist in the world.
fn sources_near(world: &World, k: ChunkKey) -> Vec<IVec3> {
    let o = IVec3::from(k.origin());
    let mut v = Vec::new();
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let nk = ChunkKey::of((o + IVec3::new(dx, dy, dz) * CHUNK).to_array());
                if world.chunk(nk).is_some() {
                    v.extend(source_of(nk));
                }
            }
        }
    }
    v
}

/// The highest non-air block of each column (x, z) of the level, as a block y. A column with none
/// is absent, and open to the sky.
fn column_tops(world: &World, keys: &[ChunkKey]) -> HashMap<(i32, i32), i32> {
    let mut tops = HashMap::new();
    for &k in keys {
        let Some(ch) = world.chunk(k) else { continue };
        let o = IVec3::from(k.origin());
        for z in 0..CHUNK {
            for x in 0..CHUNK {
                let top = (0..CHUNK).rev().find(|&y| ch.get([o.x + x, o.y + y, o.z + z]) != 0);
                if let Some(y) = top {
                    let t = tops.entry((o.x + x, o.z + z)).or_insert(i32::MIN);
                    *t = (*t).max(o.y + y);
                }
            }
        }
    }
    tops
}

/// The synthetic light of a chunk's cells, one byte a cell (sky high nibble, block low), in y, z, x
/// order (the order of its run-length code).
///
/// A stand-in for the real field, which is not built yet. It is fair to the real one in its shape:
/// bands, not noise. Real light falls by a fixed step a block, so faces break where its bands do;
/// a noisy field would break faces everywhere and overstate the cost. Sky is 15 in a column with no
/// block, and at or above the column's highest block, and falls by 1 a block below that, to 0. Block
/// light is 15 at a point source and falls by 1 a block in every direction (Manhattan distance), the
/// brightest source winning. The field is a function of the world and the chunk keys only.
fn light_field(world: &World, k: ChunkKey, tops: &HashMap<(i32, i32), i32>) -> Vec<u8> {
    let o = IVec3::from(k.origin());
    let near = sources_near(world, k);
    let mut out = vec![0u8; CHUNK_CELLS];
    for z in 0..CHUNK {
        for x in 0..CHUNK {
            let top = tops.get(&(o.x + x, o.z + z)).copied();
            for y in 0..CHUNK {
                let wy = o.y + y;
                let sky = match top {
                    None => 15,
                    Some(t) if wy >= t => 15,
                    Some(t) => (15 - (t - wy)).max(0),
                };
                let p = o + IVec3::new(x, y, z);
                let block = near.iter().map(|&s| 15 - (p - s).abs().element_sum()).max().unwrap_or(0).clamp(0, 15);
                out[((y * CHUNK + z) * CHUNK + x) as usize] = ((sky << 4) | block) as u8;
            }
        }
    }
    out
}

/// The size of a run-length code of a field: each run is one value byte and its length as a LEB128
/// varint. Returns the bytes and the number of runs.
fn rle_size(field: &[u8]) -> (usize, usize) {
    let (mut bytes, mut runs, mut i) = (0, 0, 0);
    while i < field.len() {
        let v = field[i];
        let mut j = i + 1;
        while j < field.len() && field[j] == v {
            j += 1;
        }
        let mut len = j - i;
        let mut varint = 1;
        while len >= 128 {
            len >>= 7;
            varint += 1;
        }
        bytes += 1 + varint;
        runs += 1;
        i = j;
    }
    (bytes, runs)
}

/// Faces and vertices of the four parts, summed over the `mesh_cells` calls of one key.
#[derive(Clone, Copy, Default)]
struct Built {
    faces: [usize; 4],
    verts: [usize; 4],
}

impl Built {
    /// Count one call's meshes and build them as `spawn_chunk` does, so the conversion is timed too.
    fn add(&mut self, m: blocks::Meshes) {
        let blocks::Meshes { opaque, glass, water, flame } = m;
        for (i, part) in [&opaque, &glass, &water, &flame].into_iter().enumerate() {
            self.faces[i] += part.faces();
            self.verts[i] += part.pos.len();
        }
        if opaque.faces() > 0 {
            let aabb = opaque.bounds();
            std::hint::black_box((aabb, opaque.into_packed_mesh()));
        }
        for part in [glass, water, flame] {
            if part.faces() > 0 {
                std::hint::black_box(part.into_mesh());
            }
        }
    }

    /// Vertex bytes, as `print_tables` counts them.
    fn vtx_bytes(&self) -> usize {
        self.verts[0] * PACKED_VERTEX_BYTES + (self.verts[1] + self.verts[2] + self.verts[3]) * STANDARD_VERTEX_BYTES
    }
}

/// One key on one chunk: its cells sorted into groups by light, then one `mesh_cells` call a
/// group. Timed with the sorting and the conversion, not the copy, which the keys share.
fn mesh_by_key(cells: &[(IVec3, u16)], field: &[u8], o: IVec3, key: Key, get: &dyn Fn(IVec3) -> u16, tables: &blocks::MeshTables) -> (f64, Built) {
    let t = Instant::now();
    let mut groups: Vec<Vec<(IVec3, u16)>> = vec![Vec::new(); 256];
    for &(p, b) in cells {
        let l = p - o;
        let light = field[((l.y * CHUNK + l.z) * CHUNK + l.x) as usize];
        groups[group(key, light)].push((p, b));
    }
    let mut built = Built::default();
    for g in groups.into_iter().filter(|g| !g.is_empty()) {
        built.add(blocks::mesh_cells_with_tables(g, get, |_| 0, tables, true));
    }
    (t.elapsed().as_secs_f64() * 1000.0, built)
}

/// The light numbers of one chunk: the field's code size and runs, and each key's timing and faces.
struct LightChunk {
    rle: (usize, usize),
    keys: [(f64, Built); 3],
}

/// The light numbers for chunk `k`: its cells from the same padded copy `mesh_chunk` makes (the copy
/// is not timed here), its synthetic field, then each key.
fn light_chunk(world: &World, k: ChunkKey, tables: &blocks::MeshTables, tops: &HashMap<(i32, i32), i32>, grid: &mut Vec<u16>) -> LightChunk {
    let o = IVec3::from(k.origin());
    let n = CHUNK;
    let side = (n + 2) as usize;
    let at = |l: IVec3| (l.y as usize * side + l.z as usize) * side + l.x as usize;
    copy_region(world, o - 1, n + 2, grid);
    let mut cells = Vec::new();
    for y in 0..n {
        for z in 0..n {
            for x in 0..n {
                let b = grid[at(IVec3::new(x, y, z) + 1)];
                if b != 0 {
                    cells.push((o + IVec3::new(x, y, z), b));
                }
            }
        }
    }
    let field = light_field(world, k, tops);
    let rle = rle_size(&field);
    let grid: &Vec<u16> = grid;
    let get = |p: IVec3| {
        let l = p - o + 1;
        if l.cmpge(IVec3::ZERO).all() && l.cmplt(IVec3::splat(n + 2)).all() {
            grid[at(l)]
        } else {
            world.get(p.to_array())
        }
    };
    let keys = KEYS.map(|key| mesh_by_key(&cells, &field, o, key, &get, tables));
    LightChunk { rle, keys }
}

/// Sums over a level's chunks for the light rows.
#[derive(Default)]
struct LightRow {
    level: &'static str,
    chunks: usize,
    rle_bytes: usize,
    rle_runs: usize,
    rle_max: usize,
    ms: [f64; 3],
    built: [Built; 3],
    /// chunks where today's key through the groups gives other faces than `mesh_cells` gave
    mismatch: usize,
}

impl LightRow {
    fn add(&mut self, c: &LightChunk, today: [usize; 4]) {
        self.chunks += 1;
        self.rle_bytes += c.rle.0;
        self.rle_runs += c.rle.1;
        self.rle_max = self.rle_max.max(c.rle.0);
        for i in 0..3 {
            let (ms, b) = c.keys[i];
            self.ms[i] += ms;
            for p in 0..4 {
                self.built[i].faces[p] += b.faces[p];
                self.built[i].verts[p] += b.verts[p];
            }
        }
        if c.keys[0].1.faces != today {
            self.mismatch += 1;
        }
    }
}

/// The light rows: per level and key, the means per chunk of opaque faces, all faces, vertex bytes
/// and ms, with the change against today's key.
fn print_light(rows: &[LightRow]) {
    println!("Light: a synthetic field (see `light_field`) through three merge keys. Means per chunk over the level's chunks.");
    println!("ms is the sorting, the meshing and the conversion, not the copy. change is against a (today's key).");
    println!("A face takes its own cell's light (the mesher keys faces by cell); a real face takes the air in front. Groups cost a mesh_cells call each.");
    println!(
        "{:<8} {:<8} {:>10} {:>8} {:>10} {:>8} {:>10} {:>8} {:>8} {:>8}",
        "level", "key", "op faces", "change", "all faces", "change", "vtx B", "change", "ms", "change"
    );
    for r in rows {
        let n = r.chunks.max(1) as f64;
        let vals: Vec<[f64; 4]> = (0..3)
            .map(|i| {
                let b = r.built[i];
                [b.faces[0] as f64 / n, b.faces.iter().sum::<usize>() as f64 / n, b.vtx_bytes() as f64 / n, r.ms[i] / n]
            })
            .collect();
        for i in 0..3 {
            let ch = |j: usize| {
                if i == 0 || vals[0][j] == 0.0 {
                    "-".to_string()
                } else {
                    format!("{:+.1}%", 100.0 * (vals[i][j] - vals[0][j]) / vals[0][j])
                }
            };
            println!(
                "{:<8} {:<8} {:>10.1} {:>8} {:>10.1} {:>8} {:>10.0} {:>8} {:>8.3} {:>8}",
                r.level,
                KEY_NAMES[i],
                vals[i][0],
                ch(0),
                vals[i][1],
                ch(1),
                vals[i][2],
                ch(2),
                vals[i][3],
                ch(3),
            );
        }
        println!("  check: today's key through the groups gives mesh_cells' faces on {} of {} chunks", r.chunks - r.mismatch, r.chunks);
    }
}

/// The light field's run-length size, per level: the total, and per chunk the mean, the largest and
/// the runs, against the dense `CHUNK_CELLS` bytes.
fn print_light_code(rows: &[LightRow]) {
    println!("Light field, run-length encoded: one byte a cell (sky high nibble, block low), each run one value byte and its length as a LEB128 varint. Dense is {CHUNK_CELLS} bytes a chunk.");
    println!("{:<8} {:>7} {:>10} {:>12} {:>12} {:>10} {:>9}", "level", "chunks", "total KiB", "mean B/chk", "max B/chk", "runs/chk", "% dense");
    for r in rows {
        let n = r.chunks.max(1) as f64;
        println!(
            "{:<8} {:>7} {:>10.1} {:>12.1} {:>12} {:>10.1} {:>9.2}",
            r.level,
            r.chunks,
            r.rle_bytes as f64 / 1024.0,
            r.rle_bytes as f64 / n,
            r.rle_max,
            r.rle_runs as f64 / n,
            100.0 * r.rle_bytes as f64 / (n * CHUNK_CELLS as f64),
        );
    }
}

/// Sums over a set of chunks. `ms` is sorted.
#[derive(Default)]
struct Stats {
    chunks: usize,
    blocks: usize,
    ms: Vec<f64>,
    faces: [usize; 4],
    verts: [usize; 4],
    idx: [usize; 4],
    draws: usize,
    stage: [f64; 3],
    max_blocks: usize,
}

fn stats<'a>(recs: impl Iterator<Item = &'a Chunked>) -> Stats {
    let mut s = Stats::default();
    for c in recs {
        s.chunks += 1;
        s.blocks += c.blocks;
        s.ms.push(c.ms);
        for i in 0..4 {
            s.faces[i] += c.faces[i];
            s.verts[i] += c.verts[i];
            s.idx[i] += c.idx[i];
        }
        s.draws += c.draws;
        for i in 0..3 {
            s.stage[i] += c.stage[i];
        }
        s.max_blocks = s.max_blocks.max(c.blocks);
    }
    s.ms.sort_by(f64::total_cmp);
    s
}

/// The value at quantile `q` of a sorted list (nearest rank), 0 for an empty list.
fn pct(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    sorted[((sorted.len() - 1) as f64 * q).round() as usize]
}

/// This process's peak resident size so far (VmHWM), in MB; `None` off Linux.
fn peak_mb() -> Option<f64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = s.lines().find(|l| l.starts_with("VmHWM:"))?;
    let kb: f64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb / 1024.0)
}

struct Row {
    level: &'static str,
    scope: &'static str,
    /// loading time and peak size: only on a level's whole-world row
    load: Option<f64>,
    peak: Option<f64>,
    st: Stats,
}

fn opt(v: Option<f64>, decimals: usize) -> String {
    match v {
        Some(x) => format!("{:.*}", decimals, x),
        None => "-".to_string(),
    }
}

fn print_tables(rows: &[Row]) {
    println!("Timing and memory. Per chunk: its cells, mesh_cells (merge), then the mesh builds.");
    println!(
        "{:<8} {:<6} {:>7} {:>7} {:>9} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8}",
        "level", "scope", "load s", "chunks", "blocks M", "mesh s", "mean ms", "p50 ms", "p95 ms", "max ms", "peak MB"
    );
    for r in rows {
        let s = &r.st;
        let mesh_ms: f64 = s.ms.iter().sum();
        let mean = if s.chunks > 0 { mesh_ms / s.chunks as f64 } else { 0.0 };
        println!(
            "{:<8} {:<6} {:>7} {:>7} {:>9.2} {:>8.2} {:>8.3} {:>8.3} {:>8.3} {:>8.3} {:>8}",
            r.level,
            r.scope,
            opt(r.load, 2),
            s.chunks,
            s.blocks as f64 / 1e6,
            mesh_ms / 1000.0,
            mean,
            pct(&s.ms, 0.5),
            pct(&s.ms, 0.95),
            s.ms.last().copied().unwrap_or(0.0),
            opt(r.peak, 1),
        );
    }
    println!();
    println!("Geometry (faces per part; vertices and indices summed over the four parts).");
    println!(
        "{:<8} {:<6} {:>9} {:>9} {:>9} {:>9} {:>11} {:>11} {:>8} {:>8} {:>7}",
        "level", "scope", "op faces", "gl faces", "wa faces", "fl faces", "vertices", "indices", "vtx MB", "idx MB", "draws"
    );
    for r in rows {
        let s = &r.st;
        let verts: usize = s.verts.iter().sum();
        let idx: usize = s.idx.iter().sum();
        let vtx_bytes = s.verts[0] * PACKED_VERTEX_BYTES + (s.verts[1] + s.verts[2] + s.verts[3]) * STANDARD_VERTEX_BYTES;
        println!(
            "{:<8} {:<6} {:>9} {:>9} {:>9} {:>9} {:>11} {:>11} {:>8.1} {:>8.1} {:>7}",
            r.level,
            r.scope,
            s.faces[0],
            s.faces[1],
            s.faces[2],
            s.faces[3],
            verts,
            idx,
            vtx_bytes as f64 / MIB,
            (idx * 4) as f64 / MIB,
            s.draws,
        );
    }
}

/// The stage split: per level (whole-world rows), the sum of each stage's ms, its share of the
/// summed per-chunk time, and the cells list's size (`CELL_BYTES` a cell, by length).
fn print_split(rows: &[Row]) {
    println!("Stage split (sum over all chunks, ms, and share of total)");
    println!(
        "{:<8} {:>20} {:>7} {:>13} {:>7} {:>13} {:>7} {:>11} {:>11} {:>9} {:>10}",
        "level", "copy+remap+gather ms", "share", "mesh_cells ms", "share", "conv ms", "share", "cells", "cells/chunk", "cells MB", "largest KB"
    );
    for r in rows.iter().filter(|r| r.scope == "all") {
        let s = &r.st;
        let total: f64 = s.ms.iter().sum();
        let share = |v: f64| if total > 0.0 { 100.0 * v / total } else { 0.0 };
        let per_chunk = if s.chunks > 0 { s.blocks as f64 / s.chunks as f64 } else { 0.0 };
        println!(
            "{:<8} {:>20.2} {:>6.1}% {:>13.2} {:>6.1}% {:>13.2} {:>6.1}% {:>11} {:>11.1} {:>9.2} {:>10.1}",
            r.level,
            s.stage[0],
            share(s.stage[0]),
            s.stage[1],
            share(s.stage[1]),
            s.stage[2],
            share(s.stage[2]),
            s.blocks,
            per_chunk,
            (s.blocks * CELL_BYTES) as f64 / MIB,
            (s.max_blocks * CELL_BYTES) as f64 / 1024.0,
        );
    }
}

/// Sea and islands: the mean faces per chunk of the opaque and water parts, and the vertex
/// bytes per face of each part (vertices x bytes a vertex, over faces; indices not counted).
fn print_parts(rows: &[Row]) {
    println!("Faces per chunk (mean over the level's chunks) and vertex bytes per face, sea and islands.");
    println!(
        "{:<8} {:>13} {:>13} {:>10} {:>10} {:>10} {:>10}",
        "level", "op faces/chk", "wa faces/chk", "op B/face", "gl B/face", "wa B/face", "fl B/face"
    );
    for r in rows.iter().filter(|r| r.scope == "all" && matches!(r.level, "sea" | "islands")) {
        let s = &r.st;
        let per_chunk = |v: usize| if s.chunks > 0 { v as f64 / s.chunks as f64 } else { 0.0 };
        let bytes_per_face = |i: usize| {
            if s.faces[i] == 0 {
                return "-".to_string();
            }
            let vb = if i == 0 { PACKED_VERTEX_BYTES } else { STANDARD_VERTEX_BYTES };
            format!("{:.1}", (s.verts[i] * vb) as f64 / s.faces[i] as f64)
        };
        println!(
            "{:<8} {:>13.1} {:>13.1} {:>10} {:>10} {:>10} {:>10}",
            r.level,
            per_chunk(s.faces[0]),
            per_chunk(s.faces[2]),
            bytes_per_face(0),
            bytes_per_face(1),
            bytes_per_face(2),
            bytes_per_face(3),
        );
    }
}

fn main() {
    let base = files::base();
    // the palette and atlas as the client builds them (a material's face needs no tile)
    let index = blocks::read_index(&base);
    let (pal, atlas) = blocks::load_palette_atlas(&base, &index).expect("data/blocks.json and its tiles");
    let rects = atlas.rects;
    // the tables mesh_cells reads, built once for every level (the client builds them once too)
    let tables = blocks::MeshTables::new(&pal, &rects, &index);

    println!("mesh_profile: block {} m, chunk {} blocks, levels from data/levels", BLOCK_M, CHUNK);
    // MESH_PROFILE_LEVELS=sea,void runs only those levels; unset or empty runs all of them
    let wanted: Vec<String> = std::env::var("MESH_PROFILE_LEVELS")
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    for w in &wanted {
        if !LEVELS.contains(&w.as_str()) {
            println!("unknown level in MESH_PROFILE_LEVELS: {w} (known: {})", LEVELS.join(", "));
        }
    }
    let mut rows: Vec<Row> = Vec::new();
    let mut light_rows: Vec<LightRow> = Vec::new();
    for name in LEVELS {
        if !wanted.is_empty() && !wanted.iter().any(|w| w == name) {
            continue;
        }
        let path = base.join("data/levels").join(format!("{name}.json"));
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                println!("skipped {name}: can't read {}: {e}", path.display());
                continue;
            }
        };
        let t0 = Instant::now();
        let world = match blocks::load_level_world(&text, &pal, None) {
            Ok(w) => w,
            Err(e) => {
                println!("skipped {name}: loading failed: {e}");
                continue;
            }
        };
        let load = t0.elapsed();
        if load > LIMIT {
            println!("skipped {name}: loading took {:.1} s, over {} s", load.as_secs_f64(), LIMIT.as_secs());
            continue;
        }
        let load_s = load.as_secs_f64();

        let mut grid = Vec::new();
        let keys = world.keys();
        let recs: Vec<Chunked> = keys.iter().map(|&k| mesh_chunk(&world, k, &tables, &mut grid)).collect();
        rows.push(Row { level: name, scope: "all", load: Some(load_s), peak: peak_mb(), st: stats(recs.iter()) });

        // the light rows: the same chunks with the synthetic field, through the three merge keys
        let tops = column_tops(&world, &keys);
        let mut lr = LightRow { level: name, ..Default::default() };
        for (i, &k) in keys.iter().enumerate() {
            let lc = light_chunk(&world, k, &tables, &tops, &mut grid);
            lr.add(&lc, recs[i].faces);
        }
        light_rows.push(lr);

        if name == "void" {
            // the device profiles: the desktop draws 128 m, the browser 64 m (vox-world detail.rs)
            let y = spawn_y(&world);
            println!("void spawn: block (0, {y}, 0); device rows are chunks within a square of half-width R m round it");
            let (sx, sz) = (0.5f32, 0.5f32);
            for (scope, metres) in [("128m", 128.0f32), ("64m", 64.0f32)] {
                let r = metres / BLOCK_M;
                let inside = recs.iter().filter(|c| touches_square(c.key, sx, sz, r));
                rows.push(Row { level: name, scope, load: None, peak: None, st: stats(inside) });
            }
        }
    }
    println!();
    print_tables(&rows);
    println!();
    print_split(&rows);
    println!();
    print_parts(&rows);
    println!();
    print_light(&light_rows);
    println!();
    print_light_code(&light_rows);
    println!();
    println!("Notes:");
    println!("- chunks = non-empty chunks meshed (World keeps no count of empty ones).");
    println!("- ms per chunk includes its padded copy, remap and cells gather; mesh s is the sum of those times.");
    println!("- vtx MB: opaque at {PACKED_VERTEX_BYTES} bytes a vertex, other parts at {STANDARD_VERTEX_BYTES}; idx MB at 4 bytes an index. MB is 2^20 bytes.");
    println!("- draws = chunks x parts with faces (one draw per material, if nothing were merged across chunks).");
    println!("- peak MB is VmHWM after the level: the process's peak so far, not the level's alone.");
    println!("- the built meshes are dropped after each chunk, as they would not be in the client.");
    println!("- copy+remap+gather is spawn_chunk's padded copy (34 blocks a side, looked up chunk by chunk), its identity remap over all 39,304 cells, and the cells gather; mesh_cells then reads the copy inside the padded box and World::get outside it.");
    println!("- cells MB is cells x {CELL_BYTES} bytes by the list's length, not its capacity. MB is 2^20 bytes; largest KB is 2^10 bytes.");
    println!("- stage shares are of the summed per-chunk time; the face count between mesh_cells and conversion is in that time but in no stage.");
}
