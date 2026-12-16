//! Settlements on the planet: farmsteads (a house and a well), cabins and ruins, planned for each
//! tile from hashes and the ground's heights (`docs/design/planet-settlements.md`, sections 1, 2,
//! 4 and 5). This file is the plan only: where each site stands, its footprint, its pad level,
//! its door side and its seed. The recipes that build its blocks are in `recipes.rs` (D3b), and
//! the chunk pass that levels the pad and stamps the building comes after that (D3c).
//!
//! Everything is a pure function of the seed, the tile and the planet's numbers. Integers only, so
//! every machine, and wasm, plans the same sites. The switch is `Params::settlement_permille`: 0
//! plans nothing, and 1000 gives the densities in section 1. A tile listed in
//! `Params::settlement_skip` or `Params::legacy` plans nothing, because a building cut at a
//! stored chunk would not match its ground (section 5).

use std::cell::RefCell;
use std::rc::Rc;

use super::{Params, PlaceShape, Planet};
use crate::biome::{self, BiomeId};
use crate::terrain::{SEA, TILE, mix};

mod recipes;
// generator 5: the roles as data, and villages and towns placed by the land (step 8)
pub mod villages;
// the chunk pass: the pads and the buildings (D3c), read by `chunk.rs`
pub(super) mod write;

pub use recipes::build;

/// Every site's pad and blend lie at least this many blocks inside its tile, so a site belongs
/// to one tile and no chunk needs its neighbour's plan.
pub const MARGIN: i32 = 32;
/// Blocks round the pad over which the ground eases back to the natural ground.
pub const BLEND: i32 = 12;
/// Blocks round the footprint that the pad takes in, levelled to the site's median height.
pub const APRON: i32 = 2;
/// The step, in blocks, of the samples that check the ground under a pad.
const LATTICE: i32 = 4;
/// The ring of ground sampled round a pad, in blocks.
const RING: i32 = 8;
/// How far a sampled height may sit from the median, in blocks (2 m).
const MAX_SPREAD: i32 = 8;
/// A tile is cut into this many cells a side, one candidate point each.
const CELLS: i32 = 4;
/// Most blocks a site reaches from its centre (its footprint, pad, blend, and a farmstead's well:
/// half a house (22), then 2 × (apron + blend) and half a well, then the well's own pad and blend,
/// 76 in all), so a candidate's centre is kept this far in from its cell's edges and sites in
/// neighbouring cells never overlap.
const REACH: i32 = 80;
/// Cells in a tile.
const CELL_COUNT: usize = (CELLS * CELLS) as usize;

/// A cabin's footprint, in blocks (x, z).
pub const CABIN: [i32; 2] = [24, 20];
/// A well's footprint, in blocks (x, z).
pub const WELL: [i32; 2] = [12, 12];
/// A house's or a ruin's width (x) is `HOUSE_W` plus 2 to 12 blocks, and its depth (z) is
/// `HOUSE_D` plus 2 to 8: the 32 to 44 by 24 to 32 of section 1. Sizes are even, so a footprint
/// splits evenly about its centre.
const HOUSE_W: i32 = 32;
const HOUSE_D: i32 = 24;

/// Chances per tile in thousandths, at `settlement_permille` 1000 (section 1). A farmstead is
/// one roll. The cabin and ruin rolls take the first threshold they fall under: two below the
/// `_TWO` value, one below the `_ONE` value (cumulative), else none.
const FARMSTEAD: u64 = 700;
const CABIN_TWO: u64 = 150;
const CABIN_ONE: u64 = 550;
const RUIN_TWO: u64 = 50;
const RUIN_ONE: u64 = 400;

// The tags of the hash draws: one per use, so no two draws share a stream.
const T_FARM: u64 = 1;
const T_CABIN: u64 = 2;
const T_RUIN: u64 = 3;
const T_CELL: u64 = 4;
const T_JITTER_X: u64 = 5;
const T_JITTER_Z: u64 = 6;
const T_HOUSE_W: u64 = 7;
const T_HOUSE_D: u64 = 8;
const T_SIDE: u64 = 9;
const T_DOOR: u64 = 10;
const T_SEED: u64 = 11;

/// What a site is. A farmstead is a `House` and a `Well` beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    House,
    Cabin,
    Ruin,
    Well,
}

/// One planned site. The footprint is in map blocks (the atlas's convention: tile `(i, j)` covers
/// `i * TILE - 512 .. i * TILE + 512` in x, and the same in z).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    pub kind: Kind,
    /// The tile the site is in, `[i, j]`.
    pub tile: [i32; 2],
    /// The footprint's low corner, inclusive, in map blocks.
    pub min: [i32; 2],
    /// The footprint's high corner, exclusive, in map blocks.
    pub max: [i32; 2],
    /// The level the pad is cut to: the median of the sampled ground, in map blocks.
    pub pad_y: i32,
    /// The side the door is on, 0 east, 1 west, 2 south, 3 north.
    pub door: u8,
    /// The site's own hash, for the parts of its recipe that vary (size within a range, window
    /// spacing, decay).
    pub seed: u64,
}

/// A hash of the planet's seed, the tile, a tag and a number: the stream of one draw.
fn draw(seed: u64, tile: [i32; 2], tag: u64, n: u64) -> u64 {
    // the two indices in one word; they are tile indices, so never negative on the map
    let t = (u64::from(tile[0] as u32) << 32) | u64::from(tile[1] as u32);
    mix(seed ^ mix(t ^ mix(tag ^ mix(n))))
}

/// The low corner of a tile in map blocks: `(i * TILE - 512, j * TILE - 512)`.
fn tile_lo(tile: [i32; 2]) -> [i32; 2] {
    [tile[0] * TILE - TILE / 2, tile[1] * TILE - TILE / 2]
}

/// The biomes with these names, from the table. A name the table lacks is left out; a test checks
/// that none is.
fn named(names: &[&str]) -> Vec<BiomeId> {
    names.iter().filter_map(|n| biome::table().id(n)).collect()
}

/// How many of a kind a tile gets from its roll: two below `two`, one below `one`, else none.
fn count(roll: u64, two: u64, one: u64) -> usize {
    if roll < two {
        2
    } else if roll < one {
        1
    } else {
        0
    }
}

/// A candidate: its order in the tile (its hash), its cell, and its centre in map blocks.
type Cand = (u64, usize, [i32; 2]);

/// The tile's candidates, in hash order: one point in each cell, jittered inside it and kept
/// `REACH` blocks from the cell's edges.
fn candidates(seed: u64, tile: [i32; 2]) -> Vec<Cand> {
    let lo = tile_lo(tile);
    let cell = TILE / CELLS;
    let span = (cell - 2 * REACH) as u64;
    let mut cands: Vec<Cand> = (0..CELLS * CELLS)
        .map(|c| {
            let (cx, cz, n) = (c % CELLS, c / CELLS, c as u64);
            let x = lo[0] + cx * cell + REACH + (draw(seed, tile, T_JITTER_X, n) % span) as i32;
            let z = lo[1] + cz * cell + REACH + (draw(seed, tile, T_JITTER_Z, n) % span) as i32;
            (draw(seed, tile, T_CELL, n), c as usize, [x, z])
        })
        .collect();
    cands.sort_unstable();
    cands
}

/// The first candidate, in order, that is not taken and that `make` accepts. Takes it.
fn first(
    cands: &[Cand],
    taken: &mut [bool],
    mut make: impl FnMut(usize, [i32; 2]) -> Option<Vec<Site>>,
) -> Option<Vec<Site>> {
    for &(_, cell, centre) in cands {
        if taken[cell] {
            continue;
        }
        if let Some(sites) = make(cell, centre) {
            taken[cell] = true;
            return Some(sites);
        }
    }
    None
}

/// What one tile's plan works with.
struct Plan<'a> {
    planet: &'a Planet,
    tile: [i32; 2],
    /// Biomes no site stands on: sea, deep ocean, beach, ice cap, space and ash wastes.
    refused: Vec<BiomeId>,
    /// `refused` and tundra and alpine, which take cabins and ruins only.
    house_refused: Vec<BiomeId>,
}

impl Plan<'_> {
    /// The footprint size of a kind in a cell.
    fn size_of(&self, kind: Kind, cell: usize) -> [i32; 2] {
        let (seed, tile, n) = (self.planet.seed, self.tile, cell as u64);
        match kind {
            Kind::Cabin => CABIN,
            Kind::Well => WELL,
            Kind::House | Kind::Ruin => [
                HOUSE_W + 2 * (draw(seed, tile, T_HOUSE_W, n) % 7) as i32,
                HOUSE_D + 2 * (draw(seed, tile, T_HOUSE_D, n) % 5) as i32,
            ],
        }
    }

    /// One site of a kind centred on `centre`, if its footprint fits.
    fn site(&self, kind: Kind, cell: usize, centre: [i32; 2], size: [i32; 2], refused: &[BiomeId]) -> Option<Site> {
        let min = [centre[0] - size[0] / 2, centre[1] - size[1] / 2];
        let max = [min[0] + size[0], min[1] + size[1]];
        let pad_y = self.fits(min, max, refused)?;
        let (seed, n) = (self.planet.seed, cell as u64 * 8 + kind as u64);
        Some(Site {
            kind,
            tile: self.tile,
            min,
            max,
            pad_y,
            door: (draw(seed, self.tile, T_DOOR, n) % 4) as u8,
            seed: draw(seed, self.tile, T_SEED, n),
        })
    }

    /// A cabin or a ruin, as one site.
    fn single(&self, kind: Kind, cell: usize, centre: [i32; 2]) -> Option<Vec<Site>> {
        let size = self.size_of(kind, cell);
        Some(vec![self.site(kind, cell, centre, size, &self.refused)?])
    }

    /// A farmstead: a house on the candidate and a well beside it, on the side the cell's hash
    /// gives. The well's pad sits just outside the house's blend, so the two never share ground.
    fn farmstead(&self, cell: usize, centre: [i32; 2]) -> Option<Vec<Site>> {
        let size = self.size_of(Kind::House, cell);
        let house = self.site(Kind::House, cell, centre, size, &self.house_refused)?;
        let side = draw(self.planet.seed, self.tile, T_SIDE, cell as u64) % 4;
        let half = if side < 2 { size[0] / 2 } else { size[1] / 2 };
        // the well's pad and blend start where the house's blend ends: its centre is the house's
        // half-width, the house's blend, the well's own blend and apron, and half the well
        let offset = half + 2 * (APRON + BLEND) + WELL[0] / 2;
        let dir = match side {
            0 => [offset, 0],
            1 => [-offset, 0],
            2 => [0, offset],
            _ => [0, -offset],
        };
        let well_at = [centre[0] + dir[0], centre[1] + dir[1]];
        let well = self.site(Kind::Well, cell, well_at, WELL, &self.house_refused)?;
        Some(vec![house, well])
    }

    /// The pad's level, if a site with footprint `min..max` may stand here (section 2), else
    /// `None`. The pad and blend must be inside the margin, clear of every place's reach and every
    /// legacy tile's reach, and the ground under the pad and its ring must be dry, above the sea,
    /// in an allowed biome, and within `MAX_SPREAD` of the median.
    fn fits(&self, min: [i32; 2], max: [i32; 2], refused: &[BiomeId]) -> Option<i32> {
        let planet = self.planet;
        let lo = tile_lo(self.tile);
        let reach = APRON + BLEND;
        for a in 0..2 {
            if min[a] - reach < lo[a] + MARGIN || max[a] + reach > lo[a] + TILE - MARGIN {
                return None;
            }
        }
        let (pmin, pmax) = ([min[0] - reach, min[1] - reach], [max[0] + reach, max[1] + reach]);
        if near_place(planet, pmin, pmax) || near_legacy(planet, pmin, pmax) {
            return None;
        }
        let (smin, smax) = (
            [min[0] - APRON - RING, min[1] - APRON - RING],
            [max[0] + APRON + RING, max[1] + APRON + RING],
        );
        let mut heights = Vec::new();
        for x in (smin[0]..smax[0]).step_by(LATTICE as usize) {
            for z in (smin[1]..smax[1]).step_by(LATTICE as usize) {
                let col = planet.column(x, z);
                if col.river || col.height <= SEA || refused.contains(&col.biome) || planet.water_at(x, z).is_some() {
                    return None;
                }
                heights.push(col.height);
            }
        }
        heights.sort_unstable();
        let median = heights[heights.len() / 2];
        if heights.iter().any(|&h| (h - median).abs() > MAX_SPREAD) {
            return None;
        }
        Some(median)
    }
}

/// Whether the box `min..max` (exclusive) meets the rectangle `x` by `z` (each half-open), in
/// any copy of it across the east-west wrap.
fn meets(w: i64, min: [i32; 2], max: [i32; 2], x: (i64, i64), z: (i64, i64)) -> bool {
    let (x0, x1) = (i64::from(min[0]), i64::from(max[0]));
    let (z0, z1) = (i64::from(min[1]), i64::from(max[1]));
    [-w, 0, w]
        .into_iter()
        .any(|k| x0 < x.1 + k && x.0 + k < x1 && z0 < z.1 && z.0 < z1)
}

/// Whether the box `min..max` meets a place's reach: its footprint with its blend round it.
/// A column is reached when its distance from the footprint is under the blend, or it is inside
/// (`ground`'s rule, `d == 0 || d < blend`). That region is a rectangle, so this is exact.
fn near_place(planet: &Planet, min: [i32; 2], max: [i32; 2]) -> bool {
    let (w, t) = (planet.width(), i64::from(TILE));
    planet.places().iter().any(|p: &PlaceShape| {
        let b = i64::from(p.blend.max(1));
        let ox = i64::from(p.tile[0]) * t + i64::from(p.at[0]);
        let oz = i64::from(p.tile[1]) * t + i64::from(p.at[2]);
        let x = (ox + i64::from(p.lo[0]) - b + 1, ox + i64::from(p.hi[0]) - 1 + b);
        let z = (oz + i64::from(p.lo[1]) - b + 1, oz + i64::from(p.hi[1]) - 1 + b);
        meets(w, min, max, x, z)
    })
}

/// Whether the box `min..max` meets the ground a legacy tile keeps (`features`): a column is
/// under full strength when its distance from the tile is under the legacy blend, or it is inside
/// (`ramp` is full at the blend and under it below). A blend of 0 leaves only the tile itself.
fn near_legacy(planet: &Planet, min: [i32; 2], max: [i32; 2]) -> bool {
    let (w, t) = (planet.width(), i64::from(TILE));
    let b = i64::from(planet.params.legacy_blend.max(1));
    planet.params.legacy.iter().any(|&[ti, tj]| {
        let (ax, az) = (i64::from(ti) * t - t / 2, i64::from(tj) * t - t / 2);
        let x = (ax - b + 1, ax + t - 1 + b);
        let z = (az - b + 1, az + t - 1 + b);
        meets(w, min, max, x, z)
    })
}

/// The sites of tile `tile`, in order: farmsteads first, then cabins, then ruins. Empty when the
/// switch is 0, the tile is off the map, or the tile is in `settlement_skip` or `legacy`. A site
/// that finds no suitable ground is dropped (section 2). Measured by the ignored test `plan_timing`
/// at about 0.04 ms a tile in release (the design's budget is 1 to 2 ms).
pub fn plan(planet: &Planet, tile: [i32; 2]) -> Vec<Site> {
    let p = &planet.params;
    let [i, j] = tile;
    let [w, h] = planet.size;
    if p.settlement_permille == 0
        || !(0..w).contains(&i)
        || !(0..h).contains(&j)
        || p.legacy.contains(&tile)
        || p.settlement_skip.contains(&tile)
    {
        return Vec::new();
    }
    let seed = planet.seed;
    let scale = |chance: u64| chance * u64::from(p.settlement_permille) / 1000;
    // generator 5 reads the chances from the planet's vocabulary; the others keep the constants
    let v = &p.vocabulary;
    let (farm_c, cabin_2, cabin_1, ruin_2, ruin_1) = if p.generator >= 5 {
        (u64::from(v.farmstead), u64::from(v.cabin_two), u64::from(v.cabin_one), u64::from(v.ruin_two), u64::from(v.ruin_one))
    } else {
        (FARMSTEAD, CABIN_TWO, CABIN_ONE, RUIN_TWO, RUIN_ONE)
    };
    let farm = draw(seed, tile, T_FARM, 0) % 1000 < scale(farm_c);
    let cabins = count(draw(seed, tile, T_CABIN, 0) % 1000, scale(cabin_2), scale(cabin_1));
    let ruins = count(draw(seed, tile, T_RUIN, 0) % 1000, scale(ruin_2), scale(ruin_1));

    let ctx = Plan {
        planet,
        tile,
        refused: named(&["sea", "deep_ocean", "beach", "ice_cap", "space", "ash_wastes"]),
        house_refused: named(&[
            "sea", "deep_ocean", "beach", "ice_cap", "space", "ash_wastes", "tundra", "alpine",
        ]),
    };
    let cands = candidates(seed, tile);
    let mut taken = [false; CELL_COUNT];
    let mut out = Vec::new();
    if farm {
        out.extend(first(&cands, &mut taken, |c, at| ctx.farmstead(c, at)).unwrap_or_default());
    }
    for _ in 0..cabins {
        out.extend(first(&cands, &mut taken, |c, at| ctx.single(Kind::Cabin, c, at)).unwrap_or_default());
    }
    for _ in 0..ruins {
        out.extend(first(&cands, &mut taken, |c, at| ctx.single(Kind::Ruin, c, at)).unwrap_or_default());
    }
    out
}

/// How many recent plans a thread keeps. The plants and the ground cover of one chunk ask about a
/// few tiles again and again, so a few plans cover them.
const RECENT: usize = 8;

/// What a cached plan is kept under: the planet's identity and the tile.
type Key = ((u64, [i32; 2], u64), [i32; 2]);

thread_local! {
    /// The last plans made on this thread, newest last. Thread-local, so it needs no lock and no
    /// clock, and it is wasm-safe (wasm runs one thread).
    static RECENT_PLANS: RefCell<Vec<(Key, Rc<Vec<Site>>)>> = const { RefCell::new(Vec::new()) };
}

/// The identity a plan is cached under: the planet's seed and size, and a hash of every number and
/// place its plan reads (the terrain's numbers, the settlement switch and skip list, the legacy
/// tiles and the places). The destructuring below names every field, so a field added to `Params`
/// or `PlaceShape` does not build until it is hashed here.
fn identity(planet: &Planet) -> (u64, [i32; 2], u64) {
    let Params {
        land_permille,
        plates,
        mountain_m,
        continent_m,
        ocean_m,
        erosion_passes,
        river_cells,
        tilt_deg,
        lat_span_deg,
        ice_rows,
        day_s,
        year_days,
        epoch,
        systems,
        system_days,
        storm_permille,
        landform_permille,
        cave_permille,
        lake_permille,
        wildlife_permille,
        legacy,
        legacy_blend,
        settlement_permille,
        settlement_skip,
        temp_offset_dc,
        biome_swap,
        // the sky's, not the ground's: moons, tides and the station place nothing, so they are not hashed
        moons: _,
        sun_tide_cm: _,
        station: _,
        generator,
        // templates are stamped by their own layer and settle nothing here, so they are not hashed
        sites: _,
        cities: _,
        // a doorway is an entity the tile's open puts; it places nothing
        entrances: _,
        vocabulary,
        village_skip,
    } = &planet.params;
    let mut h = mix(planet.seed ^ 0x5E77_71E5);
    let mut put = |v: u64| h = mix(h ^ v);
    // only a planet past generator 3 hashes it, so the planets made before it keep their identity
    if *generator != 3 {
        put(0x6E4E_0000 ^ u64::from(*generator));
    }
    // generator 5's roles are numbers the plan reads; the other generators never read them
    if *generator >= 5 {
        for v in [vocabulary.farmstead, vocabulary.cabin_two, vocabulary.cabin_one, vocabulary.ruin_two, vocabulary.ruin_one] {
            put(u64::from(v));
        }
        put(village_skip.len() as u64);
        for t in village_skip {
            put(t[0] as u64);
            put(t[1] as u64);
        }
        put(vocabulary.places.len() as u64);
        for r in &vocabulary.places {
            for b in r.refuse.iter().chain([&r.rules]).flat_map(|s| s.bytes().chain([0])) {
                put(u64::from(b));
            }
            for v in [u64::from(r.permille), r.size[0] as u64, r.size[1] as u64, r.layout as u64, r.spread as u64, r.water as u64] {
                put(v);
            }
            for b in r.name.bytes().chain(r.pool.bytes()) {
                put(u64::from(b));
            }
        }
    }
    for v in [
        u64::from(*land_permille),
        u64::from(*plates),
        u64::from(*mountain_m),
        u64::from(*continent_m),
        u64::from(*ocean_m),
        u64::from(*erosion_passes),
        u64::from(*river_cells),
        u64::from(*tilt_deg),
        u64::from(*lat_span_deg),
        u64::from(*ice_rows),
        u64::from(*day_s),
        u64::from(*year_days),
        *epoch,
        u64::from(*systems),
        u64::from(*system_days),
        u64::from(*storm_permille),
        u64::from(*landform_permille),
        u64::from(*cave_permille),
        u64::from(*lake_permille),
        u64::from(*wildlife_permille),
        *legacy_blend as u64,
        u64::from(*settlement_permille),
    ] {
        put(v);
    }
    // the look knobs are hashed only when set, so Home and the planets made before them keep their
    // identity; the swaps change which biome a site's land is, so they are part of it
    if *temp_offset_dc != 0 || !biome_swap.is_empty() {
        put(0x7E3F_0000 ^ (*temp_offset_dc as u64));
        put(biome_swap.len() as u64);
    }
    for (a, b) in biome_swap {
        for name in [a, b] {
            put(name.len() as u64);
            for byte in name.bytes() {
                put(u64::from(byte));
            }
        }
    }
    // a list's length first, so two lists cannot run together into one another
    for list in [legacy, settlement_skip] {
        put(list.len() as u64);
        for t in list {
            put(t[0] as u64);
            put(t[1] as u64);
        }
    }
    put(planet.places().len() as u64);
    for p in planet.places() {
        let PlaceShape { name, tile, at, lo, hi, floor, blend, biome } = p;
        put(name.len() as u64);
        for b in name.bytes().chain(biome.bytes()) {
            put(u64::from(b));
        }
        for v in [tile[0], tile[1], at[0], at[1], at[2], lo[0], lo[1], hi[0], hi[1], *floor, *blend] {
            put(v as u64);
        }
    }
    (planet.seed, planet.size, h)
}

/// [`plan`], kept: the last [`RECENT`] plans on this thread come back without planning again. Keyed
/// by the planet's identity and the tile, so another planet, or this one with other numbers or
/// places, never gets a plan it did not make. `plan` itself stays pure.
pub fn plan_cached(planet: &Planet, tile: [i32; 2]) -> Rc<Vec<Site>> {
    let key = (identity(planet), tile);
    RECENT_PLANS.with(|recent| {
        let mut recent = recent.borrow_mut();
        if let Some((_, sites)) = recent.iter().find(|(k, _)| *k == key) {
            return sites.clone();
        }
        let sites = Rc::new(plan(planet, tile));
        if recent.len() == RECENT {
            recent.remove(0);
        }
        recent.push((key, sites.clone()));
        sites
    })
}

/// Whether map column `(x, z)` lies in a site's pad and its blend: the place a site's ground is
/// changed. A caller that places plants or ground cover asks this (`Source::in_settlement`). It
/// reads the column's tile's plan through [`plan_cached`], so a column costs a lookup once its
/// tile is planned.
pub fn in_settlement(planet: &Planet, x: i32, z: i32) -> bool {
    let (u, v) = (planet.u_of(x), planet.v_of(z));
    let t = i64::from(TILE);
    // the column's tile, and the column in the tile's map blocks (the wrap and the north and
    // south clamp as `Planet::u_of` and `Planet::v_of` give them)
    let tile = [(u / t) as i32, (v / t) as i32];
    let (mx, mz) = ((u - i64::from(TILE / 2)) as i32, (v - i64::from(TILE / 2)) as i32);
    let r = APRON + BLEND;
    plan_cached(planet, tile).iter().any(|s| {
        (s.min[0] - r..s.max[0] + r).contains(&mx) && (s.min[1] - r..s.max[1] + r).contains(&mz)
    }) || villages::contains(planet, tile, mx, mz)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet::Params;

    /// The home planet's numbers (seed 7, 200 by 200 tiles) with the settlement switch at `permille`.
    fn home(permille: u16) -> Planet {
        Planet::new(7, [200, 200], Params { settlement_permille: permille, ..Params::default() }).unwrap()
    }

    /// Tiles spread over the home map's land rows: 20 by 20.
    fn sample_tiles() -> Vec<[i32; 2]> {
        (0..20).flat_map(|b| (0..20).map(move |a| [5 + 10 * a, 10 + 9 * b])).collect()
    }

    /// Every column of a box `min..max` (exclusive), as `(x, z)`.
    fn columns(min: [i32; 2], max: [i32; 2]) -> impl Iterator<Item = (i32, i32)> {
        (min[0]..max[0]).flat_map(move |x| (min[1]..max[1]).map(move |z| (x, z)))
    }

    /// A site's pad and blend, as a box: the footprint with the apron and the blend round it.
    fn pad_and_blend(s: &Site) -> ([i32; 2], [i32; 2]) {
        let r = APRON + BLEND;
        ([s.min[0] - r, s.min[1] - r], [s.max[0] + r, s.max[1] + r])
    }

    #[test]
    fn the_names_the_plan_refuses_are_in_the_table() {
        assert_eq!(named(&["sea", "deep_ocean", "beach", "ice_cap", "space", "ash_wastes"]).len(), 6);
        assert_eq!(named(&["tundra", "alpine"]).len(), 2);
    }

    #[test]
    fn permille_zero_plans_nothing() {
        let off = home(0);
        assert!(sample_tiles().iter().all(|&t| plan(&off, t).is_empty()));
        let on = home(1000);
        assert!(sample_tiles().iter().any(|&t| !plan(&on, t).is_empty()));
    }

    #[test]
    fn the_plan_is_deterministic() {
        let (a, b) = (home(1000), home(1000));
        for t in sample_tiles().into_iter().take(60) {
            assert_eq!(plan(&a, t), plan(&b, t), "tile {t:?}");
            assert_eq!(plan(&a, t), plan(&a, t), "tile {t:?} again");
        }
    }

    #[test]
    fn sites_stay_inside_the_margin_and_do_not_overlap() {
        let planet = home(1000);
        let mut seen = 0;
        for t in sample_tiles() {
            let lo = tile_lo(t);
            let sites = plan(&planet, t);
            for (k, s) in sites.iter().enumerate() {
                seen += 1;
                assert_eq!(s.tile, t);
                assert!(s.min[0] < s.max[0] && s.min[1] < s.max[1]);
                let (pmin, pmax) = pad_and_blend(s);
                for a in 0..2 {
                    assert!(pmin[a] >= lo[a] + MARGIN, "tile {t:?} site {k}: {pmin:?}");
                    assert!(pmax[a] <= lo[a] + TILE - MARGIN, "tile {t:?} site {k}: {pmax:?}");
                }
                assert!((0..4).contains(&s.door));
                // no two sites of a tile share a pad or a blend
                for o in &sites[k + 1..] {
                    let (qmin, qmax) = pad_and_blend(o);
                    let apart = (0..2).any(|a| pmax[a] <= qmin[a] || qmax[a] <= pmin[a]);
                    assert!(apart, "tile {t:?}: {s:?} and {o:?} overlap");
                }
            }
        }
        assert!(seen > 100, "only {seen} sites in the sample");
    }

    #[test]
    fn a_pad_is_dry_land_above_the_sea() {
        let planet = home(1000);
        let mut checked = 0;
        for t in sample_tiles().into_iter().take(120) {
            for s in plan(&planet, t) {
                let (pmin, pmax) = (
                    [s.min[0] - APRON, s.min[1] - APRON],
                    [s.max[0] + APRON, s.max[1] + APRON],
                );
                for (x, z) in columns(pmin, pmax) {
                    let col = planet.column(x, z);
                    assert!(planet.water_at(x, z).is_none(), "water under {s:?} at {x},{z}");
                    assert!(col.height > SEA && !col.river, "{s:?} at {x},{z}");
                }
                checked += 1;
            }
        }
        assert!(checked > 50, "{checked} pads checked");
    }

    #[test]
    fn no_pad_or_blend_is_inside_a_places_reach() {
        let mut planet = home(1000);
        // a place in tile (155, 10), where the land has sites: a 128-block footprint with a
        // 64-block blend, set over the farmstead the plan finds there without it
        let (tile, at) = ([155, 10], [-100, 0, -400]);
        planet
            .set_places(vec![PlaceShape {
                name: "square".into(),
                tile,
                at,
                lo: [-64, -64],
                hi: [64, 64],
                floor: 0,
                blend: 64,
                biome: "meadow".into(),
            }])
            .unwrap();
        let (ox, oz) = (tile[0] * TILE + at[0], tile[1] * TILE + at[2]);
        let mut near = 0;
        for tj in 8..13 {
            for ti in 153..158 {
                for s in plan(&planet, [ti, tj]) {
                    let (pmin, pmax) = pad_and_blend(&s);
                    for (x, z) in columns(pmin, pmax) {
                        // distance from the footprint, as the ground measures it
                        let dx = (ox - 64 - x).max(x - (ox + 63)).max(0);
                        let dz = (oz - 64 - z).max(z - (oz + 63)).max(0);
                        assert!(dx.max(dz) >= 64, "{s:?} at {x},{z} is in the place's reach");
                        near += 1;
                    }
                }
            }
        }
        assert!(near > 0, "no site near the place to check");
    }

    #[test]
    fn a_skip_listed_or_legacy_tile_plans_nothing() {
        let base = home(1000);
        let t = sample_tiles().into_iter().find(|&t| !plan(&base, t).is_empty()).expect("a tile with sites");
        let skipped = Planet::new(
            7,
            [200, 200],
            Params { settlement_permille: 1000, settlement_skip: vec![t], ..Params::default() },
        )
        .unwrap();
        assert!(plan(&skipped, t).is_empty());
        let legacy = Planet::new(
            7,
            [200, 200],
            Params { settlement_permille: 1000, legacy: vec![t], ..Params::default() },
        )
        .unwrap();
        assert!(plan(&legacy, t).is_empty());
        // a tile off the map, or a list that names it, is no different
        assert!(plan(&base, [-1, 0]).is_empty());
        assert!(plan(&base, [200, 0]).is_empty());
    }

    #[test]
    fn no_pad_or_blend_is_inside_a_legacy_tiles_blend() {
        // a legacy tile with land beside it: the sites of its neighbours keep out of its blend
        // (full strength only), and the legacy tile itself has none
        let mut checked = 0;
        for t in sample_tiles().into_iter().take(40) {
            let legacy = Planet::new(
                7,
                [200, 200],
                Params { settlement_permille: 1000, legacy: vec![t], ..Params::default() },
            )
            .unwrap();
            assert!(plan(&legacy, t).is_empty());
            for n in [[t[0] + 1, t[1]], [t[0] - 1, t[1]], [t[0], t[1] + 1], [t[0], t[1] - 1]] {
                for s in plan(&legacy, n) {
                    let (pmin, pmax) = pad_and_blend(&s);
                    for (x, z) in columns(pmin, pmax) {
                        assert_eq!(legacy.strength(x, z), 1024, "{s:?} at {x},{z} is in the legacy blend");
                    }
                    checked += 1;
                }
            }
            if checked > 0 {
                break;
            }
        }
        assert!(checked > 0, "no site beside a legacy tile in the sample");
        println!("settlements: {checked} sites beside a legacy tile, all clear of its blend");
    }

    #[test]
    fn farmsteads_come_on_a_share_of_the_land() {
        let planet = home(1000);
        let ice = biome::table().id("ice_cap");
        let (mut land, mut farms) = (0, 0);
        for t in sample_tiles() {
            let c = planet.column(t[0] * TILE, t[1] * TILE);
            if c.height <= SEA || Some(c.biome) == ice {
                continue;
            }
            land += 1;
            if plan(&planet, t).iter().any(|s| s.kind == Kind::House) {
                farms += 1;
            }
        }
        println!("settlements: {farms} of {land} land tiles have a farmstead");
        assert!(land >= 100, "{land} land tiles in the sample");
        assert!(farms * 10 >= land * 3 && farms * 10 <= land * 9, "{farms} of {land}");
    }

    #[test]
    fn a_farmstead_has_its_well_beside_the_house() {
        let planet = home(1000);
        let mut pairs = 0;
        for t in sample_tiles() {
            let sites = plan(&planet, t);
            for h in sites.iter().filter(|s| s.kind == Kind::House) {
                let well = sites.iter().find(|w| w.kind == Kind::Well).expect("a house with its well");
                // the well is beside the house: its footprint is outside the house's, along one axis
                let apart = well.min[0] >= h.max[0] || well.max[0] <= h.min[0] || well.min[1] >= h.max[1] || well.max[1] <= h.min[1];
                assert!(apart, "tile {t:?}: {h:?} and {well:?} overlap");
                pairs += 1;
            }
        }
        assert!(pairs > 0);
    }

    #[test]
    fn in_settlement_agrees_with_the_plan_across_the_wrap() {
        let planet = home(1000);
        let width = planet.size[0] * TILE;
        let mut checked = 0;
        for t in [[0, 50], [199, 50], [0, 120], [199, 120]] {
            for s in plan(&planet, t) {
                let cx = (s.min[0] + s.max[0]) / 2;
                let cz = (s.min[1] + s.max[1]) / 2;
                assert!(in_settlement(&planet, cx, cz), "{s:?}");
                assert!(in_settlement(&planet, cx + width, cz), "{s:?} east copy");
                assert!(in_settlement(&planet, cx - width, cz), "{s:?} west copy");
                assert!(!in_settlement(&planet, cx, -2000), "{s:?} off the map");
                checked += 1;
            }
        }
        assert!(checked > 0);
    }

    #[test]
    fn the_skip_list_takes_at_most_256_and_then_turns_settlements_off() {
        let mut planet = home(1000);
        let t = sample_tiles().into_iter().find(|&t| !plan(&planet, t).is_empty()).expect("a tile with sites");
        let many: Vec<[i32; 2]> = (0..257).map(|i| [i % 200, i / 200]).collect();
        assert!(planet.set_settlement_skip(many).is_err());
        assert_eq!(planet.params.settlement_permille, 0);
        assert!(plan(&planet, t).is_empty());
        let mut ok = home(1000);
        let few: Vec<[i32; 2]> = (0..256).map(|i| [i % 200, i / 200]).collect();
        assert!(ok.set_settlement_skip(few).is_ok());
        assert_eq!(ok.params.settlement_permille, 1000);
        assert_eq!(ok.params.settlement_skip.len(), 256);
    }

    #[test]
    fn sane_turns_settlements_off_for_a_list_of_257() {
        let long: Vec<[i32; 2]> = (0..257).map(|i| [i, 0]).collect();
        let s = Params { settlement_permille: 1000, settlement_skip: long, ..Params::default() }.sane();
        assert_eq!(s.settlement_permille, 0);
        assert_eq!(s.settlement_skip.len(), 256);
        let short = Params { settlement_permille: 2000, settlement_skip: vec![[1, 2]], ..Params::default() }.sane();
        assert_eq!(short.settlement_permille, 1000);
        assert_eq!(short.settlement_skip, vec![[1, 2]]);
    }

    #[test]
    fn the_cache_gives_the_plan_and_keys_on_the_planet() {
        let planet = home(1000);
        let tiles = sample_tiles();
        for &t in tiles.iter().take(60) {
            assert_eq!(*plan_cached(&planet, t), plan(&planet, t), "tile {t:?}");
            assert_eq!(*plan_cached(&planet, t), plan(&planet, t), "tile {t:?} again");
        }
        let t = tiles.iter().copied().find(|&t| !plan(&planet, t).is_empty()).expect("a tile with sites");
        // the same seed and size with no settlements is not given this planet's plan
        assert!(plan_cached(&home(0), t).is_empty());
        assert!(!plan_cached(&planet, t).is_empty());
        // nor is this planet with a place set over its first site
        let s = plan(&planet, t)[0].clone();
        let (cx, cz) = ((s.min[0] + s.max[0]) / 2, (s.min[1] + s.max[1]) / 2);
        let mut placed = planet.clone();
        let lo = [cx - t[0] * TILE - 100, cz - t[1] * TILE - 100];
        placed
            .set_places(vec![PlaceShape {
                name: "over".into(),
                tile: t,
                at: [0, 0, 0],
                lo,
                hi: [lo[0] + 200, lo[1] + 200],
                floor: 0,
                blend: 0,
                biome: "meadow".into(),
            }])
            .unwrap();
        assert_eq!(*plan_cached(&placed, t), plan(&placed, t));
        assert_ne!(plan(&placed, t), plan(&planet, t), "the place must change the plan");
        assert_eq!(*plan_cached(&planet, t), plan(&planet, t), "the first planet's plan is still its own");
    }

    /// How long a plan takes: printed, not asserted (the budget is 1 to 2 ms a tile).
    #[test]
    #[ignore = "timing; run by hand: cargo test -p vox-core settlements::tests::plan_timing -- --ignored --nocapture"]
    fn plan_timing() {
        let planet = home(1000);
        let tiles = sample_tiles();
        let started = std::time::Instant::now();
        let mut sites = 0;
        for &t in &tiles {
            sites += plan(&planet, t).len();
        }
        let each = started.elapsed().as_secs_f64() * 1000.0 / tiles.len() as f64;
        println!("settlements::plan: {each:.3} ms a tile, {sites} sites in {} tiles", tiles.len());
    }
}
