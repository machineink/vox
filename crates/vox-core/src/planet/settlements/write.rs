//! The settlements' part of a planet chunk (`docs/design/planet-settlements.md`, sections 2 and 4,
//! D3c). A site levels the ground under it: the pad is the footprint plus `APRON`, at the site's pad
//! level, and the blend eases back to the natural ground over `BLEND` blocks by the places'
//! smoothstep (`ground::ease`). The site's building is then stamped over the chunk's blocks.
//! `chunk.rs` calls these from `chunk_column`, `chunk` and `fill_with`, so a chunk made alone and a
//! chunk made in a fill agree.
//!
//! A chunk can lie in a neighbour tile (a borrowed chunk, or a far tile's box), so a column is read
//! against the sites of the tile that owns it. `near` gathers the sites of every tile a rectangle
//! of map columns touches, moved into the caller's map frame. A site's pad stays inside its own
//! tile's margin (`MARGIN`), so only the owner's sites reach a column, and the answer is the same
//! as the owner alone gives.
//!
//! A building's cells are built once per site and kept in a small per-thread cache (`cells_of`),
//! bucketed by the chunk each cell falls in. A chunk looks up its own bucket in each site whose y
//! range meets it. With `Params::settlement_permille` at 0, or with no sites near, every function
//! here does nothing and the chunk is what it was.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::{APRON, BLEND, Site, build, identity, plan_cached};
use crate::biome;
use crate::planet::chunk::map_coord;
use crate::generator::{Claim, GroundPolicy, SurroundMode};
#[cfg(test)]
use crate::planet::ground::ease;
#[cfg(test)]
use crate::planet::Column;
use crate::planet::Planet;
use crate::terrain::TILE;
use crate::world::{CHUNK, Chunk, ChunkKey};

/// How far a site's pad and blend reach past its footprint.
const REACH: i32 = APRON + BLEND;

/// How many sites' cells a thread keeps. A fill works on one tile and its neighbours, a few sites
/// at a time, so this holds a fill's working set.
const CELLS_KEPT: usize = 16;

/// A site as a chunk column sees it: its footprint and pad in the caller's map frame (which may run
/// past the map's east or west edge), and where it is planned.
pub(in crate::planet) struct Near {
    pub(in crate::planet) site: Site,
    /// The site's index in its own tile's plan (`plan_cached`).
    index: usize,
    /// The shift from the site's own tile's frame to the caller's. The planet wraps east to west,
    /// so this is a whole number of tiles in x and zero in z.
    shift: i64,
}

/// The sites that can reach map columns `[x0, x1) × [z0, z1)` (map blocks, in `map_coord`'s
/// frame), each moved into that frame. A site reaches a column within `REACH` of its footprint.
/// Each tile the rectangle touches is planned once (`plan_cached`). Empty with the switch at 0,
/// which also skips the hashing of the planet's identity.
pub(in crate::planet) fn near(planet: &Planet, x0: i64, x1: i64, z0: i64, z1: i64) -> Vec<Near> {
    let mut out = Vec::new();
    if planet.params.settlement_permille == 0 {
        return out;
    }
    let (t, r, half) = (i64::from(TILE), i64::from(REACH), i64::from(TILE) / 2);
    let [w, h] = planet.size.map(i64::from);
    // tile `i` covers map blocks `i * TILE - 512 .. i * TILE + 512`. `i` may run past the map's east
    // or west edge: it stands for tile `i` modulo the width, shifted by whole widths, as `u_of` wraps
    let (i0, i1) = (
        (x0 - r + half).div_euclid(t),
        (x1 + r - 1 + half).div_euclid(t),
    );
    let (j0, j1) = (
        (z0 - r + half).div_euclid(t),
        (z1 + r - 1 + half).div_euclid(t),
    );
    for j in j0.max(0)..=j1.min(h - 1) {
        for i in i0..=i1 {
            let own = i.rem_euclid(w);
            let shift = (i - own) * t;
            for (index, site) in plan_cached(planet, [own as i32, j as i32])
                .iter()
                .enumerate()
            {
                let sx0 = i64::from(site.min[0]) + shift - r;
                let sx1 = i64::from(site.max[0]) + shift + r;
                let (sz0, sz1) = (i64::from(site.min[1]) - r, i64::from(site.max[1]) + r);
                if sx0 < x1 && x0 < sx1 && sz0 < z1 && z0 < sz1 {
                    let mut moved = site.clone();
                    moved.min[0] = (i64::from(moved.min[0]) + shift) as i32;
                    moved.max[0] = (i64::from(moved.max[0]) + shift) as i32;
                    out.push(Near {
                        site: moved,
                        index,
                        shift,
                    });
                }
            }
        }
    }
    out
}

/// How far map column `(mx, mz)` is from a site's pad: 0 in the pad (footprint plus `APRON`), else
/// the distance from its edge in blocks, and `None` from `BLEND` out. The distance is the larger
/// of the two axes' distances, as `ground.rs` measures a place's blend.
#[cfg(test)]
fn reach(site: &Site, mx: i32, mz: i32) -> Option<i64> {
    let (mx, mz) = (i64::from(mx), i64::from(mz));
    let apron = i64::from(APRON);
    let x0 = i64::from(site.min[0]) - apron;
    let x1 = i64::from(site.max[0]) + apron - 1;
    let z0 = i64::from(site.min[1]) - apron;
    let z1 = i64::from(site.max[1]) + apron - 1;
    let d = (x0 - mx).max(mx - x1).max(z0 - mz).max(mz - z1).max(0);
    (d < i64::from(BLEND)).then_some(d)
}

/// The claims of the sites that can reach map columns `[x0, x1) × [z0, z1)`, in the order `near`
/// gives them: each site's footprint with a `Pad` at its level, an apron of `APRON` and a blend
/// of `BLEND` (`generator::Claim`). The ground layer shapes its columns from these, and dress
/// layers stay out of the footprints.
pub(in crate::planet) fn claims(planet: &Planet, x0: i64, x1: i64, z0: i64, z1: i64) -> Vec<Claim> {
    near(planet, x0, x1, z0, z1)
        .iter()
        .map(|n| Claim {
            min: n.site.min.map(i64::from),
            max: n.site.max.map(i64::from),
            apron: i64::from(APRON),
            blend: i64::from(BLEND),
            level: i64::from(n.site.pad_y),
            policy: GroundPolicy::Pad,
            mode: SurroundMode::Blend,
        })
        .collect()
}

/// The site whose pad or blend reaches column `(mx, mz)` nearest, with its distance. A tie goes to
/// the first in order, so the answer does not depend on how the sites were found.
#[cfg(test)]
fn nearest(sites: &[Near], mx: i32, mz: i32) -> Option<(&Site, i64)> {
    let mut best: Option<(&Site, i64)> = None;
    for near in sites {
        if let Some(d) = reach(&near.site, mx, mz).filter(|&d| best.is_none_or(|(_, bd)| d < bd)) {
            best = Some((&near.site, d));
        }
    }
    best
}

/// `col` with the pads of `sites` laid into map column `(mx, mz)`. A pad column takes its site's
/// pad level and is dry: `plan` refuses wet sites, so there is no water to keep. A blend column
/// eases from the pad level to its own height, and keeps its water where that lies above the new
/// height, as a place does (`ground.rs`). A column no site reaches is returned as it is.
#[cfg(test)]
pub(in crate::planet) fn pad_column(sites: &[Near], mx: i32, mz: i32, col: Column) -> Column {
    let Some((site, d)) = nearest(sites, mx, mz) else {
        return col;
    };
    let pad = i64::from(site.pad_y);
    let height = pad + (i64::from(col.height) - pad) * ease(d * 1024 / i64::from(BLEND)) / 1024;
    let wet = d > 0 && col.water > col.height && i64::from(col.water) > height;
    Column {
        height: height as i32,
        water: if wet { col.water } else { height as i32 },
        ..col
    }
}

/// Whether map column `(mx, mz)` is in a pad itself, not its blend. A pad column is never steep
/// (section 2 of the design): the steep-rock rule skips it.
#[cfg(test)]
pub(in crate::planet) fn in_pad(sites: &[Near], mx: i32, mz: i32) -> bool {
    nearest(sites, mx, mz).is_some_and(|(_, d)| d == 0)
}

/// Each palette name's id, as `chunk.rs` gives them (position + 1, 0 is air). A repeated name keeps
/// its first id, as `Blocks::new` does.
fn palette_ids(palette: &[String]) -> HashMap<String, u16> {
    let mut ids = HashMap::new();
    for (i, name) in palette.iter().enumerate() {
        ids.entry(name.clone()).or_insert(i as u16 + 1);
    }
    ids
}

/// The biome name a site's recipe is built on: the biome of its centre column. The plan takes a
/// site on one biome's ground, so the centre stands for the whole footprint.
fn site_biome(planet: &Planet, site: &Site) -> &'static str {
    let (cx, cz) = (
        (site.min[0] + site.max[0]).div_euclid(2),
        (site.min[1] + site.max[1]).div_euclid(2),
    );
    biome::table().get(planet.column(cx, cz).biome).id.as_str()
}

/// One site's cells, in its own tile's frame (the frame of `Site.min`), bucketed by the chunk each
/// cell falls in. The chunk key is in that frame too, so it is the same whichever tile asks.
struct Cells {
    /// The lowest and highest cell's y. A chunk outside that band has nothing from the site.
    low: i64,
    top: i64,
    /// Each chunk's cells: a cell's position in its chunk, and its block name.
    by_chunk: HashMap<ChunkKey, Vec<([i32; 3], String)>>,
}

impl Cells {
    fn of(planet: &Planet, site: &Site) -> Cells {
        let mut cells = Cells {
            low: i64::MAX,
            top: i64::MIN,
            by_chunk: HashMap::new(),
        };
        for (p, name) in build(site, site_biome(planet, site), site.pad_y) {
            let p = p.map(i64::from);
            cells.low = cells.low.min(p[1]);
            cells.top = cells.top.max(p[1]);
            let key = ChunkKey(p.map(|v| v.div_euclid(i64::from(CHUNK)) as i32));
            let local = p.map(|v| v.rem_euclid(i64::from(CHUNK)) as i32);
            cells.by_chunk.entry(key).or_default().push((local, name));
        }
        cells
    }
}

/// What a cached site's cells are kept under: the planet's identity, the site's tile and its index
/// in that tile's plan.
type CellsKey = ((u64, [i32; 2], u64), [i32; 2], usize);

thread_local! {
    /// The cells of the last sites on this thread, newest last. Thread-local like the plans, so it
    /// needs no lock, and it is wasm-safe.
    static SITE_CELLS: RefCell<Vec<(CellsKey, Rc<Cells>)>> = const { RefCell::new(Vec::new()) };
}

/// The cells of site `index` of `tile`'s plan, built once and kept for the last `CELLS_KEPT` sites.
/// Keyed by the planet's identity, as `plan_cached` keys its plans, so another planet or other
/// numbers never get cells they did not make.
fn cells_of(planet: &Planet, tile: [i32; 2], index: usize) -> Rc<Cells> {
    let key = (identity(planet), tile, index);
    SITE_CELLS.with(|kept| {
        let mut kept = kept.borrow_mut();
        if let Some(at) = kept.iter().position(|(k, _)| *k == key) {
            let hit = kept.remove(at);
            let cells = hit.1.clone();
            kept.push(hit);
            return cells;
        }
        let site = plan_cached(planet, tile)[index].clone();
        let cells = Rc::new(Cells::of(planet, &site));
        if kept.len() == CELLS_KEPT {
            kept.remove(0);
        }
        kept.push((key, cells.clone()));
        cells
    })
}

/// The stamped blocks of one chunk column: the cells of each site that reaches it, with the shift
/// from that site's frame, the palette's ids, and the highest cell's y (`i64::MIN` for none).
/// Built once per chunk column, then each of its chunks looks up its own cells in each site.
pub(in crate::planet) struct Stamp {
    sites: Vec<(Rc<Cells>, i64)>,
    /// Owned (not borrowed from the palette) so a stamp can be kept in a column's plan.
    ids: HashMap<String, u16>,
    /// The highest cell's y. `fill_with` makes the chunks up to it, so a building above the
    /// ground is not cut off.
    pub(in crate::planet) top: i64,
}

impl Stamp {
    fn none() -> Stamp {
        Stamp {
            sites: Vec::new(),
            ids: HashMap::new(),
            top: i64::MIN,
        }
    }
}

/// The buildings chunk column `(kx, kz)` of `tile` can reach, as a `Stamp`. A site is taken only
/// when its footprint meets the chunk column's columns, so most chunk columns build nothing. A
/// name the palette lacks is left out, as `chunk.rs` leaves out a block it cannot name.
pub(in crate::planet) fn built(
    planet: &Planet,
    tile: [i32; 2],
    palette: &[String],
    kx: i32,
    kz: i32,
) -> Stamp {
    let mut out = Stamp::none();
    // the chunk column's map columns: `[x0, x1)` by `[z0, z1)`
    let x0 = i64::from(map_coord(tile[0], i64::from(kx) * i64::from(CHUNK)));
    let z0 = i64::from(map_coord(tile[1], i64::from(kz) * i64::from(CHUNK)));
    let (x1, z1) = (x0 + i64::from(CHUNK), z0 + i64::from(CHUNK));
    for found in near(planet, x0, x1, z0, z1) {
        let s = &found.site;
        let meets = i64::from(s.min[0]) < x1
            && i64::from(s.max[0]) > x0
            && i64::from(s.min[1]) < z1
            && i64::from(s.max[1]) > z0;
        if !meets {
            continue;
        }
        let cells = cells_of(planet, s.tile, found.index);
        if cells.by_chunk.is_empty() {
            continue;
        }
        out.top = out.top.max(cells.top);
        out.sites.push((cells, found.shift));
    }
    if !out.sites.is_empty() {
        out.ids = palette_ids(palette);
    }
    out
}

/// Stamps the cells of `stamp` that fall in chunk `key` of `tile` into `chunk`. The chunk's own
/// key in each site's frame is its key here less the site's shift, so a building that lies in a
/// neighbour tile is stamped where it is on the map.
pub(in crate::planet) fn stamp(stamp: &Stamp, tile: [i32; 2], key: ChunkKey, chunk: &mut Chunk) {
    let [kx, ky, kz] = key.0;
    let chunk_len = i64::from(CHUNK);
    let y0 = i64::from(ky) * chunk_len;
    // the chunk's column in the map frame: `map_coord` is a whole number of chunks, so this is exact
    let cx = i64::from(map_coord(tile[0], i64::from(kx) * chunk_len)).div_euclid(chunk_len);
    let cz = i64::from(map_coord(tile[1], i64::from(kz) * chunk_len)).div_euclid(chunk_len);
    for (cells, shift) in &stamp.sites {
        // a site whose cells lie wholly above or below this chunk is skipped without a lookup
        if y0 > cells.top || y0 + chunk_len <= cells.low {
            continue;
        }
        let own = ChunkKey([(cx - shift / chunk_len) as i32, ky, cz as i32]);
        let Some(list) = cells.by_chunk.get(&own) else {
            continue;
        };
        for (local, name) in list {
            if let Some(&id) = stamp.ids.get(name.as_str()) {
                chunk.set(*local, id);
            }
        }
    }
}

/// Stamps the buildings of chunk `key` of `tile` into `chunk`: the key's chunk column is built,
/// then stamped. `Planet::chunk` calls this; `fill_with` keeps the column's `Stamp` for all its
/// chunks instead.
#[cfg(test)]
pub(in crate::planet) fn stamp_chunk(
    planet: &Planet,
    tile: [i32; 2],
    palette: &[String],
    key: ChunkKey,
    chunk: &mut Chunk,
) {
    let [kx, _, kz] = key.0;
    stamp(&built(planet, tile, palette, kx, kz), tile, key, chunk);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::chunk::FAR_CAVE_DEPTH;
    use crate::planet::settlements::Kind;
    use crate::planet::{Detail, Params};
    use crate::terrain::{TILE, mix};
    use crate::world::{Bounds, World};
    use std::time::Instant;

    /// Margin round a site in x and z, so a chunk window holds its pad's blend.
    const MARGIN: i32 = 32;
    /// Heights round the pad in a chunk window: the chunks from `-256` up to the pad plus this.
    const HEIGHTS: i32 = 96;
    /// The window's hash, pinned: a change to the pad, the blend, a recipe, the palette or the
    /// ground moves it. Printed by `site_window_hash_is_pinned` when it does.
    const SITE_WINDOW_HASH: u64 = 0x9d4076ba3794238a;

    /// The home planet's numbers (`data/worlds/home/planet.ron`: the generator's defaults, the
    /// yard's legacy tile, and the switch on). The planet has no places set, so the sites are the
    /// generator's own; the places could refuse some (`plan`).
    fn home() -> Planet {
        let params = Params {
            settlement_permille: 1000,
            legacy: vec![[39, 154]],
            ..Params::default()
        };
        Planet::new(7, [200, 200], params).unwrap()
    }

    /// Tiles spread over the home map's land rows, as the settlements' own tests sample them.
    fn sample_tiles() -> Vec<[i32; 2]> {
        (0..20)
            .flat_map(|b| (0..20).map(move |a| [5 + 10 * a, 10 + 9 * b]))
            .collect()
    }

    /// The first site, in sample order, that `want` accepts, with its tile.
    fn first_site(planet: &Planet, want: impl Fn(&Site) -> bool) -> ([i32; 2], Site) {
        for tile in sample_tiles() {
            if let Some(site) = plan_cached(planet, tile).iter().find(|s| want(s)) {
                return (tile, site.clone());
            }
        }
        panic!("the sample holds no such site");
    }

    /// The ground's block names (as `chunk.rs`'s palette has them) and every name the sample's
    /// sites build, sorted and unique: each cell of a site has an id.
    fn palette(planet: &Planet) -> Vec<String> {
        let mut names = vec!["water".to_string(), "snow".to_string()];
        for b in &biome::table().biomes {
            names.extend(b.ground.top.iter().cloned());
            names.push(b.ground.under.clone());
            names.push(b.ground.deep.clone());
        }
        for tile in sample_tiles() {
            for site in plan_cached(planet, tile).iter() {
                for (_, name) in build(site, site_biome(planet, site), site.pad_y) {
                    names.push(name);
                }
            }
        }
        names.sort();
        names.dedup();
        names
    }

    /// The chunk window of a site, tile-local as `fill_with` takes it: its footprint and a margin
    /// in x and z, from the bottom of the ground to the pad plus `HEIGHTS`. Returns the bounds and
    /// every chunk key in them.
    fn window(tile: [i32; 2], site: &Site) -> (Bounds, Vec<ChunkKey>) {
        let (ox, oz) = (tile[0] * TILE, tile[1] * TILE);
        let lo = [site.min[0] - ox - MARGIN, -256, site.min[1] - oz - MARGIN];
        let hi = [
            site.max[0] - ox + MARGIN,
            site.pad_y + HEIGHTS,
            site.max[1] - oz + MARGIN,
        ];
        let mut keys = Vec::new();
        for kz in lo[2].div_euclid(CHUNK)..=(hi[2] - 1).div_euclid(CHUNK) {
            for ky in lo[1].div_euclid(CHUNK)..=(hi[1] - 1).div_euclid(CHUNK) {
                for kx in lo[0].div_euclid(CHUNK)..=(hi[0] - 1).div_euclid(CHUNK) {
                    keys.push(ChunkKey([kx, ky, kz]));
                }
            }
        }
        (Bounds { lo, hi }, keys)
    }

    /// The block id at map position `p` of `tile`, read from its chunk (made by `Planet::chunk`,
    /// kept in `chunks` so each chunk is made once).
    fn block_at(
        planet: &Planet,
        tile: [i32; 2],
        pal: &[String],
        chunks: &mut HashMap<[i32; 3], Chunk>,
        p: [i32; 3],
    ) -> u16 {
        let local = [p[0] - tile[0] * TILE, p[1], p[2] - tile[1] * TILE];
        let key = local.map(|v| v.div_euclid(CHUNK));
        let chunk = chunks
            .entry(key)
            .or_insert_with(|| planet.chunk(tile, ChunkKey(key), pal));
        chunk.get(local.map(|v| v.rem_euclid(CHUNK)))
    }

    /// The highest pad-levelled ground of chunk column `(kx, kz)` of `tile`: the greatest height
    /// of its 32 × 32 columns, as `chunk_column` takes them.
    fn column_top(planet: &Planet, tile: [i32; 2], sites: &[Near], kx: i32, kz: i32) -> i64 {
        let x0 = map_coord(tile[0], i64::from(kx) * i64::from(CHUNK));
        let z0 = map_coord(tile[1], i64::from(kz) * i64::from(CHUNK));
        (0..CHUNK)
            .flat_map(|z| (0..CHUNK).map(move |x| (x0 + x, z0 + z)))
            .map(|(x, z)| i64::from(pad_column(sites, x, z, planet.column(x, z)).height))
            .max()
            .unwrap_or(i64::MIN)
    }

    /// The sites that reach the tile-local columns `lo..hi` of `tile`, as `near` gives them in the
    /// map frame that `column_top` and the pad tests read.
    fn near_of(planet: &Planet, tile: [i32; 2], lo: [i32; 2], hi: [i32; 2]) -> Vec<Near> {
        let (ox, oz) = (tile[0] * TILE, tile[1] * TILE);
        let (x0, x1) = (i64::from(lo[0] + ox), i64::from(hi[0] + ox));
        let (z0, z1) = (i64::from(lo[1] + oz), i64::from(hi[1] + oz));
        near(planet, x0, x1, z0, z1)
    }

    /// One number for a chunk window: each non-empty block, by its position and its block name.
    fn window_hash(planet: &Planet, tile: [i32; 2], pal: &[String], keys: &[ChunkKey]) -> u64 {
        let names: Vec<u64> = pal
            .iter()
            .map(|n| n.bytes().fold(0x5eed, |a, b| mix(a ^ u64::from(b))))
            .collect();
        let mut h = 0u64;
        for &key in keys {
            let chunk = planet.chunk(tile, key, pal);
            for z in 0..CHUNK {
                for y in 0..CHUNK {
                    for x in 0..CHUNK {
                        let id = chunk.get([x, y, z]);
                        if id == 0 {
                            continue;
                        }
                        let p = [
                            key.0[0] * CHUNK + x,
                            key.0[1] * CHUNK + y,
                            key.0[2] * CHUNK + z,
                        ];
                        let pos = p.iter().fold(0x9e37_79b9, |a, &v| mix(a ^ v as u64));
                        h = mix(h.rotate_left(1) ^ pos ^ names[usize::from(id) - 1]);
                    }
                }
            }
        }
        h
    }

    #[test]
    fn chunks_of_a_site_equal_what_the_fill_writes_there() {
        let planet = home();
        let (tile, site) = first_site(&planet, |_| true);
        let pal = palette(&planet);
        let (bounds, keys) = window(tile, &site);
        let mut world = World::new(bounds, 1000);
        planet.fill(&mut world, tile, &pal);
        let mut any = false;
        for key in keys {
            let want = planet.chunk(tile, key, &pal);
            let got = world.chunk(key).cloned().unwrap_or_default();
            assert!(
                want == got,
                "chunk {:?} of a site differs from the fill",
                key.0
            );
            any |= !want.is_empty();
        }
        assert!(any, "the site's window holds no blocks");
    }

    #[test]
    fn a_house_is_in_the_chunks_and_its_door_is_open() {
        let planet = home();
        let (tile, site) = first_site(&planet, |s| s.kind == Kind::House);
        let pal = palette(&planet);
        let cells = build(&site, site_biome(&planet, &site), site.pad_y);
        assert!(cells.len() > 10, "a house is more than ten cells");
        let mut chunks = HashMap::new();
        let n = cells.len();
        for i in 0..10 {
            let (p, name) = &cells[i * (n - 1) / 9];
            let want = pal.iter().position(|x| x == name).unwrap() as u16 + 1;
            let got = block_at(&planet, tile, &pal, &mut chunks, *p);
            assert_eq!(got, want, "house cell {p:?} ({name}) is in the chunk");
        }
        // The door is cut through the wall on its side, at the middle of the wall, two blocks up
        // from the pad (the recipe's door: `door_cut`, eight high from the floor, inset by the
        // eaves). Its outer cell is air.
        let (w, d) = (site.max[0] - site.min[0], site.max[1] - site.min[1]);
        let y = site.pad_y + 2;
        let door = match site.door % 4 {
            0 => [site.max[0] - 3, y, site.min[1] + d / 2],
            1 => [site.min[0] + 2, y, site.min[1] + d / 2],
            2 => [site.min[0] + w / 2, y, site.max[1] - 3],
            _ => [site.min[0] + w / 2, y, site.min[1] + 2],
        };
        assert_eq!(
            block_at(&planet, tile, &pal, &mut chunks, door),
            0,
            "the door is open"
        );
    }

    #[test]
    fn the_pad_levels_the_footprint_and_apron_and_eases_out() {
        let planet = home();
        let (tile, site) = first_site(&planet, |_| true);
        let (ox, oz) = (tile[0] * TILE, tile[1] * TILE);
        let sites = near_of(
            &planet,
            tile,
            [site.min[0] - ox - 64, site.min[1] - oz - 64],
            [site.max[0] - ox + 64, site.max[1] - oz + 64],
        );
        let apron = APRON;
        for mx in site.min[0] - apron..site.max[0] + apron {
            for mz in site.min[1] - apron..site.max[1] + apron {
                let natural = planet.column(mx, mz);
                let col = pad_column(&sites, mx, mz, natural);
                assert_eq!(
                    col.height, site.pad_y,
                    "pad column ({mx}, {mz}) is levelled"
                );
                assert!(col.water <= col.height, "pad column ({mx}, {mz}) is dry");
                assert!(!in_pad(&[], mx, mz), "no site, no pad");
            }
        }
        // a column one block out of the apron eases between the pad and its natural height
        for (mx, mz) in [
            (site.min[0] - apron - 1, site.min[1]),
            (site.max[0] + apron, site.min[1] + 1),
        ] {
            let natural = i64::from(planet.column(mx, mz).height);
            let pad = i64::from(site.pad_y);
            let h = i64::from(pad_column(&sites, mx, mz, planet.column(mx, mz)).height);
            assert!(
                h >= pad.min(natural) && h <= pad.max(natural),
                "({mx}, {mz}) eases: {h}"
            );
        }
    }

    #[test]
    fn site_cells_stay_in_their_footprint() {
        // `built` picks the sites a chunk column can reach by their footprints, so every cell must lie
        // in one; a cell out of it would be missed by a chunk column that holds it.
        let planet = home();
        let mut checked = 0;
        for tile in sample_tiles() {
            for site in plan_cached(&planet, tile).iter() {
                for (p, _) in build(site, site_biome(&planet, site), site.pad_y) {
                    assert!(
                        p[0] >= site.min[0] && p[0] < site.max[0],
                        "{p:?} is in x of {site:?}"
                    );
                    assert!(
                        p[2] >= site.min[1] && p[2] < site.max[1],
                        "{p:?} is in z of {site:?}"
                    );
                    assert!(p[1] > site.pad_y, "{p:?} is above the pad");
                    checked += 1;
                }
            }
        }
        assert!(checked > 0, "the sample builds at least one cell");
    }

    #[test]
    fn far_equals_full_above_the_far_cave_depth() {
        let planet = home();
        let (tile, site) = first_site(&planet, |_| true);
        let pal = palette(&planet);
        let (bounds, keys) = window(tile, &site);
        let mut full = World::new(bounds, 1000);
        planet.fill_with(&mut full, tile, &pal, Detail::Full);
        let mut far = World::new(bounds, 1000);
        planet.fill_with(&mut far, tile, &pal, Detail::Far);
        let sites = near_of(
            &planet,
            tile,
            [bounds.lo[0], bounds.lo[2]],
            [bounds.hi[0], bounds.hi[2]],
        );
        let mut compared = 0;
        for key in keys {
            // the far fill cuts no cave deeper than `FAR_CAVE_DEPTH` under the surface, so above
            // `top - FAR_CAVE_DEPTH` of the chunk column's highest ground the two fills agree
            let top = column_top(&planet, tile, &sites, key.0[0], key.0[2]);
            if i64::from(key.0[1]) * i64::from(CHUNK) < top - FAR_CAVE_DEPTH {
                continue;
            }
            compared += 1;
            let a = far.chunk(key).cloned().unwrap_or_default();
            let b = full.chunk(key).cloned().unwrap_or_default();
            assert!(
                a == b,
                "far chunk {:?} differs from full above the cave depth",
                key.0
            );
        }
        assert!(compared > 0, "no chunk is above the cave depth");
    }

    #[test]
    fn site_window_hash_is_pinned() {
        let planet = home();
        let (tile, site) = first_site(&planet, |_| true);
        let pal = palette(&planet);
        let (_, keys) = window(tile, &site);
        let h = window_hash(&planet, tile, &pal, &keys);
        println!(
            "site window hash: {h:#x} (tile {tile:?}, site {:?} at {}, {} keys)",
            site.kind,
            site.pad_y,
            keys.len()
        );
        assert_eq!(
            h, SITE_WINDOW_HASH,
            "the site's window changed; if that is intended, pin {h:#x}"
        );
    }

    #[test]
    fn a_chunk_over_a_site_is_the_same_from_the_tile_that_owns_it_or_its_neighbour() {
        let planet = home();
        let (owner, site) = first_site(&planet, |_| true);
        let east = [owner[0] + 1, owner[1]];
        assert!(
            east[0] < planet.size[0],
            "the site's tile has a neighbour to the east"
        );
        let pal = palette(&planet);
        let (_, keys) = window(owner, &site);
        let mut any = false;
        for key in keys {
            // the same chunk named from the east tile: its x is a tile (`TILE / CHUNK` chunks) less
            let from_east = ChunkKey([key.0[0] - TILE / CHUNK, key.0[1], key.0[2]]);
            let want = planet.chunk(owner, key, &pal);
            let got = planet.chunk(east, from_east, &pal);
            assert!(
                want == got,
                "chunk {:?} of {owner:?} differs made from {east:?}",
                key.0
            );
            any |= !want.is_empty();
        }
        assert!(any, "the site's window holds no blocks");
    }

    #[test]
    fn a_far_box_across_the_edge_holds_the_site_cells() {
        let planet = home();
        let (owner, site) = first_site(&planet, |_| true);
        let east = [owner[0] + 1, owner[1]];
        let pal = palette(&planet);
        let (ox, oz) = (east[0] * TILE, east[1] * TILE);
        // from 16 blocks west of the site, over the edge the two tiles share, to 64 blocks past it
        // (in `east`'s own frame that edge is at x = -512)
        let lo = [site.min[0] - 16 - ox, -256, site.min[1] - 16 - oz];
        let hi = [-TILE / 2 + 64, site.pad_y + HEIGHTS, site.max[1] + 16 - oz];
        let mut world = World::new(Bounds { lo, hi }, 1000);
        planet.fill_with(&mut world, east, &pal, Detail::Far);
        let mut checked = 0;
        for (p, name) in build(&site, site_biome(&planet, &site), site.pad_y) {
            let local = [p[0] - ox, p[1], p[2] - oz];
            assert!(
                (0..3).all(|a| (lo[a]..hi[a]).contains(&local[a])),
                "cell {p:?} is in the box"
            );
            let want = pal.iter().position(|x| *x == name).unwrap() as u16 + 1;
            let key = ChunkKey(local.map(|v| v.div_euclid(CHUNK)));
            let got = world
                .chunk(key)
                .map_or(0, |c| c.get(local.map(|v| v.rem_euclid(CHUNK))));
            assert_eq!(
                got, want,
                "cell {p:?} ({name}) of {owner:?} is in the box made from {east:?}"
            );
            checked += 1;
        }
        assert!(checked > 10, "a site has more than ten cells");
    }

    #[test]
    #[ignore]
    fn timing_a_tile_with_sites() {
        let planet = home();
        let (tile, site) = first_site(&planet, |_| true);
        let pal = palette(&planet);
        let centre = [
            (site.min[0] + site.max[0]) / 2 - tile[0] * TILE,
            (site.min[1] + site.max[1]) / 2 - tile[1] * TILE,
        ];
        let (kx, kz) = (centre[0].div_euclid(CHUNK), centre[1].div_euclid(CHUNK));
        let t = Instant::now();
        let _ = built(&planet, tile, &pal, kx, kz);
        let cold_ms = t.elapsed().as_secs_f64() * 1000.0;
        let n = 20;
        let t = Instant::now();
        for _ in 0..n {
            let _ = built(&planet, tile, &pal, kx, kz);
        }
        let warm_ms = t.elapsed().as_secs_f64() * 1000.0 / f64::from(n);
        // one whole tile, from the bottom of the ground to 256 blocks up, as a far tile and a
        // player's chunks are made
        let bounds = Bounds {
            lo: [-512, -256, -512],
            hi: [512, 256, 512],
        };
        let mut far = World::new(bounds, 1000);
        let t = Instant::now();
        planet.fill_with(&mut far, tile, &pal, Detail::Far);
        let far_ms = t.elapsed().as_secs_f64() * 1000.0;
        let mut full = World::new(bounds, 1000);
        let t = Instant::now();
        planet.fill_with(&mut full, tile, &pal, Detail::Full);
        let full_ms = t.elapsed().as_secs_f64() * 1000.0;
        // the same tile with the switch at 0: what the ground alone costs, so the buildings' share shows
        let plain = Planet::new(
            7,
            [200, 200],
            Params {
                legacy: vec![[39, 154]],
                ..Params::default()
            },
        )
        .unwrap();
        let mut ground = World::new(bounds, 1000);
        let t = Instant::now();
        plain.fill_with(&mut ground, tile, &pal, Detail::Full);
        let ground_ms = t.elapsed().as_secs_f64() * 1000.0;
        println!(
            "tile {tile:?}: a {:?} site's column built {cold_ms:.3} ms cold, {warm_ms:.3} ms cached; \
             whole-tile fill_with Full {full_ms:.1} ms (Far {far_ms:.1} ms); the same tile with no \
             settlements {ground_ms:.1} ms",
            site.kind
        );
    }
}
