//! The planet: a map of tiles that wraps east to west, with ice caps at its north and south ends
//! (ADR 0008 decision 2, `docs/design/planet.md`). This is the start of its generator. Layers,
//! in order:
//!
//! - [`Params`] and [`Planet::new`] (this file): the numbers, the map's size, and its coarse grid
//!   of cells;
//! - the continents (this file): low-frequency periodic noise, domain-warped, thresholded to the
//!   land share
//!   (the ice caps are laid over the end rows, land or sea, by the ground layer);
//! - `map` adds plates and mountains, erosion and rivers; `climate` adds the base climate
//!   (temperature, moisture, coast distance); later files add the ground.
//!
//! Generator 4 ([`Params::generator`], `docs/design/planet-tectonics.md`) gives the plates a crust
//! (`tectonics`: the continents lean onto continental plates; trenches, coastal ranges, island
//! arcs, collisions, mid-ocean ridges, rifts, transforms and hotspot chains along and inside them)
//! and carries the moisture on the prevailing winds (`winds`). Generator 3, the default, is
//! unchanged and pinned by the goldens below; generator 4 has its own pin.
//!
//! Coordinates. A tile is [`TILE`] (1,024) blocks across. Tile `(i, j)`'s block `(lx, lz)`, with
//! `lx, lz` in `-512..512`, is map block `(i * TILE + lx, j * TILE + lz)`, the atlas's
//! convention (`terrain`). A planet of `size[0] × size[1]` tiles is `W = size[0] * TILE` blocks
//! round, wrapping from east to west, and `H = size[1] * TILE` blocks from north to south, not
//! wrapping: the rows at each end are the ice caps. [`Planet::u_of`] and [`Planet::v_of`] map a
//! map x and z into `0..W` and `0..H`. A map cell is `k` tiles square (`cell` blocks); `k` is
//! chosen so the grid stays at most about 2,048 cells a side.
//!
//! Determinism. Integers only, no floats, with the same kind of hash and noise as `terrain`, so
//! the same seed and parameters give the same planet on every machine and in wasm. [`VERSION`]
//! pins the output: changing what a seed makes means raising it.

use serde::{Deserialize, Serialize};

use crate::biome;
use crate::terrain::{SEA, TILE, mix};
use crate::world::{CHUNK, ChunkKey};

#[cfg_attr(not(test), allow(dead_code))] // used by the carving bead (pgn.11)
mod arch;
#[cfg_attr(not(test), allow(dead_code))] // used by the cave carving bead (pgn.14)
mod caves;
#[cfg_attr(not(test), allow(dead_code))] // used by the cave beads (pgn.14, pgn.15)
mod carve;
mod chunk;
mod climate;
mod features;
mod ground;
mod landform;
mod map;
pub mod moons;
mod noise3;
#[cfg_attr(not(test), allow(dead_code))] // used by the river bead (pgn.8)
mod river;
pub mod settlements;
mod sky;
mod tectonics;
mod winds;

pub use chunk::Detail;
pub use tectonics::Border;
pub use ground::{Column, WaterKind};
pub use moons::{MoonSky, MoonSpec, moon_sky, tide_m, tide_range_m};
pub use sky::{Formula, PlanetWeather, Sky, atan2_deg, declination_deg, planet_time, sun_height, tri, wave};

/// Most places a planet can hold (see [`Planet::set_places`]).
const MAX_PLACES: usize = 64;
/// Widest a place's footprint may be, in blocks, along either side.
const MAX_FOOTPRINT: i64 = 4096;
/// Largest blend a place may ask for, in blocks.
const MAX_BLEND: i32 = 1024;
/// Most legacy tiles a planet may list (see [`Params::legacy`]).
const MAX_LEGACY: usize = 256;
/// The settings keys a planet's tile works out itself, which a planet's look never sets.
const TILE_OWN_KEYS: [&str; 4] = ["atlas", "planet", "relief", "biomes"];

/// The biome each biome of the table becomes on a planet with these swaps: itself, unless a pair
/// names it. An unknown name on either side is an error, so a typo in `planet.ron` is seen at once.
fn swap_table(pairs: &[(String, String)]) -> Result<Vec<crate::biome::BiomeId>, String> {
    let t = crate::biome::table();
    let mut out: Vec<crate::biome::BiomeId> = (0..t.biomes.len()).map(|i| i as crate::biome::BiomeId).collect();
    for (from, to) in pairs {
        let id = |n: &str| t.id(n).ok_or_else(|| format!("planet biome_swap: no biome \"{n}\" in data/biomes.json"));
        let (a, b) = (id(from)?, id(to)?);
        out[usize::from(a)] = b;
    }
    Ok(out)
}

/// Most biome pairs a planet may swap (see [`Params::biome_swap`]).
const MAX_BIOME_SWAP: usize = 32;
/// Most tiles a planet may list as having no settlements (see [`Params::settlement_skip`]).
const MAX_SETTLEMENT_SKIP: usize = 256;

/// How far a plate's crust moves the continents' noise under generator 4, in its units (the four
/// octaves add up to 15 × 65,536 at most).
const CRUST_LEAN: i64 = 100_000;

/// Pins what a seed and parameters make (see the module doc). Raise it when the output changes.
pub const VERSION: u32 = 3;

/// The planet's numbers, from `planet.ron` later on. Every field is a whole number;
/// [`Params::sane`] clamps each one to the range given here, so a file can't ask for anything
/// that overflows.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Params {
    /// Share of the map that is land, in thousandths (350 is 35%). Range 0..=1000.
    pub land_permille: u16,
    /// Number of tectonic plates. Range 1..=200.
    pub plates: u16,
    /// Height of the highest mountains above sea level, metres. Range 0..=9000.
    pub mountain_m: u16,
    /// Typical lowland height: the highest continent cell stands this many metres above sea
    /// level. Range 1..=2000.
    pub continent_m: u16,
    /// Deepest ocean below sea level, metres. Range 1..=11000.
    pub ocean_m: u16,
    /// Hydraulic erosion passes on the grid. Range 0..=200.
    pub erosion_passes: u16,
    /// Flow, in cells, that makes a river course. Range 1..=1000000.
    pub river_cells: u32,
    /// Tilt of the planet's axis, degrees (the sun and the seasons). Range 0..=90.
    pub tilt_deg: u16,
    /// Latitudes the map spans, in degrees, centred on the equator: the north edge is at
    /// +span/2 and the south edge at -span/2. Range 1..=180.
    pub lat_span_deg: u16,
    /// Tile rows of ice cap at each end of the map. Range 0..=1000.
    pub ice_rows: u16,
    /// Seconds in a planet day (the sky's clock, `sky`). The default is a day of 24 minutes, as
    /// `world:time:auto`. Range 10..=86400.
    pub day_s: u32,
    /// Days in a planet year (the seasons). Range 1..=3650.
    pub year_days: u32,
    /// Unix seconds when planet time is 0 (the default is 2027-01-01). Range 0..=32503680000.
    pub epoch: u64,
    /// Weather systems (highs and lows) across the map's width, per slot of their life. Range
    /// 3..=256.
    pub systems: u16,
    /// A weather system's life, in planet days. Range 1..=365.
    pub system_days: u16,
    /// Share of the lows that are storms, in thousandths. Range 0..=1000.
    pub storm_permille: u16,
    /// Strength of the new landforms (ridged crests, plateaus, valleys, arches), in thousandths.
    /// 0 keeps version 2's ground. Range 0..=1000.
    pub landform_permille: u16,
    /// Density of the cave network, in thousandths. 0 has no caves. Range 0..=1000.
    pub cave_permille: u16,
    /// Share of the lakes kept, in thousandths. 0 turns every lake back into dry basin. Range
    /// 0..=1000.
    pub lake_permille: u16,
    /// How many animals the ambient wildlife places, in thousandths. 0 has none. Range 0..=1000.
    pub wildlife_permille: u16,
    /// Tiles `[i, j]` made before the new ground, which keep version 2's shape (`features`).
    /// At most 256 entries kept: [`Planet::new`] drops those off the map first, then cuts the
    /// list to 256.
    pub legacy: Vec<[i32; 2]>,
    /// Blocks outside a legacy tile over which the new ground fades in. Range 0..=1024.
    pub legacy_blend: i32,
    /// Settlements' density, in thousandths: 1000 gives the densities of
    /// `docs/design/planet-settlements.md` section 1; 0 plans no settlements at all (the switch).
    /// Range 0..=1000.
    pub settlement_permille: u16,
    /// Tiles `[i, j]` that get no settlements. The host sets this at run time from the tiles made
    /// before settlements existed (`set_settlement_skip`), since a building must not be cut at a
    /// stored chunk. At most 256 entries: a longer list turns `settlement_permille` to 0 (see
    /// [`Params::sane`]).
    pub settlement_skip: Vec<[i32; 2]>,
    /// Added to the whole planet's temperature, in tenths of a degree C: a hot world (`+250`) or a
    /// cold one (`-400`). It moves the climate the weather reads and the biomes chosen. Range
    /// -600..=600; 0 is Home's climate.
    pub temp_offset_dc: i16,
    /// Biomes this planet has in place of Home's: each pair turns the biome the generator would
    /// choose (the first name) into another from `data/biomes.json` (the second), so a volcanic
    /// world has cinder fields where Home has meadows. Applied once, to the generator's choice; an
    /// unknown name refuses the planet ([`Planet::new`]). At most 32 pairs kept; empty is Home's.
    pub biome_swap: Vec<(String, String)>,
    /// The planet's moons (`moons`, docs/design/moons.md): their orbits, looks and tides. Empty
    /// (the default, and Home's) means no moons are modelled and the sea has no tide. At most
    /// [`moons::MAX_MOONS`] kept.
    pub moons: Vec<moons::MoonSpec>,
    /// The sun's own tide, centimetres at the sub-solar point. Range 0..=2000.
    pub sun_tide_cm: u16,
    /// Which generator makes the map: 3 (the default, Home's) or 4 (plates with continental and
    /// oceanic crust and their borders' landforms, hotspot chains, and moisture carried by the
    /// prevailing winds: `tectonics`, `winds`). Raising it changes what a seed makes, so a planet
    /// already played on keeps 3. Range 3..=4.
    pub generator: u16,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            land_permille: 350,
            plates: 10,
            mountain_m: 450,
            continent_m: 60,
            ocean_m: 100,
            erosion_passes: 12,
            river_cells: 60,
            tilt_deg: 23,
            lat_span_deg: 140,
            ice_rows: 3,
            day_s: 1440,
            year_days: 30,
            epoch: 1_798_761_600,
            systems: 6,
            system_days: 3,
            storm_permille: 150,
            landform_permille: 1000,
            cave_permille: 300,
            lake_permille: 1000,
            wildlife_permille: 1000,
            legacy: Vec::new(),
            legacy_blend: 512,
            // off until the switch is turned on in `data/worlds/home/planet.ron` (settlements D3c)
            settlement_permille: 0,
            settlement_skip: Vec::new(),
            temp_offset_dc: 0,
            biome_swap: Vec::new(),
            moons: Vec::new(),
            sun_tide_cm: 0,
            generator: 3,
        }
    }
}

impl Params {
    /// These parameters with every field clamped to its range (see the field docs).
    pub fn sane(self) -> Params {
        // a list too long to keep whole would leave some tiles without a skip, which could cut a
        // building at an edited chunk: so no list that long, and no settlements (see `set_settlement_skip`)
        let skip_too_long = self.settlement_skip.len() > MAX_SETTLEMENT_SKIP;
        Params {
            land_permille: self.land_permille.min(1000),
            plates: self.plates.clamp(1, 200),
            mountain_m: self.mountain_m.min(9000),
            continent_m: self.continent_m.clamp(1, 2000),
            ocean_m: self.ocean_m.clamp(1, 11_000),
            erosion_passes: self.erosion_passes.min(200),
            river_cells: self.river_cells.clamp(1, 1_000_000),
            tilt_deg: self.tilt_deg.min(90),
            lat_span_deg: self.lat_span_deg.clamp(1, 180),
            ice_rows: self.ice_rows.min(1000),
            day_s: self.day_s.clamp(10, 86_400),
            year_days: self.year_days.clamp(1, 3650),
            epoch: self.epoch.min(32_503_680_000),
            systems: self.systems.clamp(3, 256),
            system_days: self.system_days.clamp(1, 365),
            storm_permille: self.storm_permille.min(1000),
            landform_permille: self.landform_permille.min(1000),
            cave_permille: self.cave_permille.min(1000),
            lake_permille: self.lake_permille.min(1000),
            wildlife_permille: self.wildlife_permille.min(1000),
            legacy: self.legacy.into_iter().take(MAX_LEGACY).collect(),
            legacy_blend: self.legacy_blend.clamp(0, MAX_BLEND),
            settlement_permille: if skip_too_long { 0 } else { self.settlement_permille.min(1000) },
            settlement_skip: self.settlement_skip.into_iter().take(MAX_SETTLEMENT_SKIP).collect(),
            temp_offset_dc: self.temp_offset_dc.clamp(-600, 600),
            biome_swap: self.biome_swap.into_iter().take(MAX_BIOME_SWAP).collect(),
            moons: self.moons.into_iter().take(moons::MAX_MOONS).map(moons::MoonSpec::sane).collect(),
            sun_tide_cm: self.sun_tide_cm.min(2000),
            generator: self.generator.clamp(3, 4),
        }
    }
}

/// A planet's map: its size, its numbers, and the height of each coarse cell.
#[derive(Clone, Debug, PartialEq)]
pub struct Planet {
    pub seed: u64,
    /// The map is `size[0]` tiles east to west and `size[1]` tiles north to south.
    pub size: [i32; 2],
    /// The numbers, after [`Params::sane`].
    pub params: Params,
    /// Blocks per map cell (a square of `k` tiles).
    pub cell: i32,
    /// Cells east to west and north to south.
    pub grid: [usize; 2],
    /// The continent height of each cell in blocks, row-major (`cy * grid[0] + cx`).
    pub(crate) continent: Vec<i32>,
    /// The height of each cell after erosion, in blocks, raised to the filled surface (see
    /// `map`): every land cell has a strictly lower downstream.
    pub(crate) height: Vec<i32>,
    /// Each cell's downstream cell (its index), or `u32::MAX` for a sea cell or an edge row.
    pub(crate) down: Vec<u32>,
    /// How many cells drain through each cell, itself included.
    pub(crate) acc: Vec<u32>,
    /// Each cell's routed height before the last fill, in blocks (`map`): the bed a lake is
    /// measured from. Equal to `height` where no fill was added.
    pub(crate) bed: Vec<i32>,
    /// Each cell's lake, as an index into `lake_levels`, or `u32::MAX` for none (`map`).
    pub(crate) lake_of: Vec<u32>,
    /// Each lake's level in blocks: the lowest filled height among its cells (`map`).
    pub(crate) lake_levels: Vec<i32>,
    /// How hard each cell's plate border converges, 0..=1024 (0 away from a ridge).
    pub(crate) ridge: Vec<u16>,
    /// Each cell's base temperature in tenths of a degree C (`climate`): latitude, then height.
    pub(crate) temp: Vec<i16>,
    /// Each cell's base moisture, 0..=1000 (`climate`): sea cells are 1000.
    pub(crate) moist: Vec<u16>,
    /// Each cell's distance from the sea in cells, 0 on the sea, 65535 at most (`climate`).
    pub(crate) coast: Vec<u16>,
    /// Generator 4: each cell's plate (`tectonics`); empty under generator 3.
    pub(crate) plate_of: Vec<u16>,
    /// Generator 4: whether each plate is continental; empty under generator 3.
    pub(crate) continental: Vec<bool>,
    /// Generator 4: each cell's border kind (`tectonics::Border` as a `u8`); empty under
    /// generator 3.
    pub(crate) border: Vec<u8>,
    /// Generator 4: each cell's temperature away from the latitude and height rule, in tenths
    /// of a degree C (`winds`: the sea's mildness, the interiors' extremes); empty under
    /// generator 3, which reads as 0.
    pub(crate) temp_adj: Vec<i16>,
    /// The hand-made places set into the ground (see [`Planet::set_places`]). Not part of the
    /// goldens: an empty list leaves the generated ground as it is.
    places: Vec<PlaceShape>,
    /// Each place's biome, looked up once by `set_places` (`column` is the hot path).
    place_biomes: Vec<crate::biome::BiomeId>,
    /// The biome the generator's choice becomes, by its id ([`Params::biome_swap`]): every
    /// biome of the table, itself unless swapped.
    pub(crate) swap: Vec<crate::biome::BiomeId>,
    /// Settings every tile of this planet takes over the tile's own defaults (`terrain::Tile::
    /// settings`): its sky, weather, hotbar, damage and the like, from the planet folder's
    /// `world.ron` ([`Planet::set_look`]). Empty for Home, whose tiles keep the earth's sky.
    look: serde_json::Map<String, serde_json::Value>,
}

/// A hand-made place set into the generated ground (ADR 0008 decision 5, `docs/design/planet.md`,
/// "Places"). Its own origin `(0, 0, 0)` is at `at`, in its tile's blocks. Its footprint runs from
/// `lo` up to `hi` (exclusive) in its own x and z. Inside it the ground is flat at `at[1] + floor`;
/// round it the ground eases back to the generated ground over `blend` blocks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlaceShape {
    pub name: String,
    /// The tile the place stands in, `[i, j]`.
    pub tile: [i32; 2],
    /// Where the place's own origin is, in the tile's blocks.
    pub at: [i32; 3],
    /// The footprint's low corner in the place's own x and z.
    pub lo: [i32; 2],
    /// The footprint's high corner in the place's own x and z (exclusive).
    pub hi: [i32; 2],
    /// The top of the place's ground, in its own y (the yard: -1).
    pub floor: i32,
    /// Blocks out from the footprint's sides (a square margin: the distance is the larger of
    /// the x and z gaps) over which the ground eases back to the generated hills, 0..=1024.
    pub blend: i32,
    /// The biome inside the footprint, by name (for example "meadow").
    pub biome: String,
}

/// A value in 0..65536 for lattice point `(x, z)` of octave `o`: the same hash as `terrain`'s.
fn lattice(seed: u64, o: u32, x: i64, z: i64) -> i64 {
    let h = mix(seed
        ^ mix((x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ (z as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f)
            ^ u64::from(o) << 56));
    (h >> 48) as i64
}

/// The step nearest to `step` that divides `period` (1 always does). Ties go to the smaller.
fn divisor_near(step: i64, period: i64) -> i64 {
    let period = period.max(1);
    let step = step.clamp(1, period);
    if period % step == 0 {
        return step;
    }
    let mut d = 1;
    // terminates: `step - 1` is at least 1 here, and 1 divides everything
    loop {
        if step - d >= 1 && period % (step - d) == 0 {
            return step - d;
        }
        if step + d <= period && period % (step + d) == 0 {
            return step + d;
        }
        d += 1;
    }
}

/// Periodic smooth value noise at `(u, v)` with lattice spacing `step`, in 0..65536, whole
/// numbers only. It repeats exactly every `period` along `u`, because the lattice index is taken
/// modulo `period / step`. When `step` doesn't divide `period`, the nearest step that does is
/// used instead, so the period always closes.
pub(crate) fn wnoise(seed: u64, o: u32, u: i64, v: i64, step: i64, period: i64) -> i64 {
    let s = divisor_near(step, period);
    let n = period.max(1) / s;
    let (x0, z0) = (u.div_euclid(s), v.div_euclid(s));
    let (fx, fz) = (u.rem_euclid(s) * 1024 / s, v.rem_euclid(s) * 1024 / s);
    // smoothstep in 0..1024
    let ease = |t: i64| t * t * (3 * 1024 - 2 * t) / (1024 * 1024);
    let (ex, ez) = (ease(fx), ease(fz));
    let xa = x0.rem_euclid(n);
    let xb = (xa + 1) % n;
    let a = lattice(seed, o, xa, z0);
    let b = lattice(seed, o, xb, z0);
    let c = lattice(seed, o, xa, z0 + 1);
    let d = lattice(seed, o, xb, z0 + 1);
    let top = a + (b - a) * ex / 1024;
    let bottom = c + (d - c) * ex / 1024;
    top + (bottom - top) * ez / 1024
}

impl Planet {
    /// Builds the planet's map from a seed, its size in tiles and its numbers.
    ///
    /// Each side is 1 to 100,000 tiles. A cell is `k` tiles square, `k = ceil(longest side /
    /// 2048)` (at least 1), so both sides must be multiples of `k`.
    pub fn new(seed: u64, size: [i32; 2], params: Params) -> Result<Planet, String> {
        if size.iter().any(|s| !(1..=100_000).contains(s)) {
            return Err(format!(
                "planet size {}x{} tiles: each side must be 1 to 100000",
                size[0], size[1]
            ));
        }
        let longest = i64::from(size[0].max(size[1]));
        let k = ((longest + 2047) / 2048).max(1);
        if size.iter().any(|&s| i64::from(s) % k != 0) {
            return Err(format!(
                "planet size {}x{} tiles: cells here are {k} tiles square, so both sides must be multiples of {k}",
                size[0], size[1]
            ));
        }
        let cell = (k * i64::from(TILE)) as i32;
        let grid = [
            (i64::from(size[0]) / k) as usize,
            (i64::from(size[1]) / k) as usize,
        ];
        // a legacy tile off the map has no ground to keep. These go before `sane` cuts the list
        // to 256, so the on-map entries are the ones that count against that limit.
        let mut params = params;
        params
            .legacy
            .retain(|t| (0..size[0]).contains(&t[0]) && (0..size[1]).contains(&t[1]));
        params
            .settlement_skip
            .retain(|t| (0..size[0]).contains(&t[0]) && (0..size[1]).contains(&t[1]));
        let params = params.sane();
        let mut planet = Planet {
            seed,
            size,
            params,
            cell,
            grid,
            continent: Vec::new(),
            height: Vec::new(),
            down: Vec::new(),
            acc: Vec::new(),
            bed: Vec::new(),
            lake_of: Vec::new(),
            lake_levels: Vec::new(),
            ridge: Vec::new(),
            temp: Vec::new(),
            moist: Vec::new(),
            coast: Vec::new(),
            plate_of: Vec::new(),
            continental: Vec::new(),
            border: Vec::new(),
            temp_adj: Vec::new(),
            places: Vec::new(),
            place_biomes: Vec::new(),
            swap: Vec::new(),
            look: serde_json::Map::new(),
        };
        planet.swap = swap_table(&planet.params.biome_swap)?;
        if planet.params.generator >= 4 {
            planet.build_plates();
        }
        planet.continent = planet.build_continents();
        planet.build_map();
        planet.build_climate();
        if planet.params.generator >= 4 {
            planet.build_winds();
        }
        Ok(planet)
    }

    /// Sets the settings every tile of this planet takes (see the field `look`). The keys a tile
    /// must decide itself (`atlas`, `planet`, `relief`, `biomes`) are left out.
    pub fn set_look(&mut self, look: serde_json::Map<String, serde_json::Value>) {
        self.look = look.into_iter().filter(|(k, _)| !TILE_OWN_KEYS.contains(&k.as_str())).collect();
    }

    /// The settings every tile of this planet takes ([`Planet::set_look`]).
    pub fn look(&self) -> &serde_json::Map<String, serde_json::Value> {
        &self.look
    }

    /// Sets the places the ground is shaped by, replacing any set before. A list that breaks a
    /// limit is refused whole, and the planet keeps the places it had: more than 64 places; a
    /// blend outside 0..=1024; a footprint over 4096 blocks a side, or one with `lo` not below
    /// `hi`; a biome name the table doesn't have; a tile outside the map.
    pub fn set_places(&mut self, places: Vec<PlaceShape>) -> Result<(), String> {
        if places.len() > MAX_PLACES {
            return Err(format!("{} places: at most {MAX_PLACES}", places.len()));
        }
        for p in &places {
            if !(0..=MAX_BLEND).contains(&p.blend) {
                return Err(format!(
                    "place {}: blend {} is not in 0..={MAX_BLEND}",
                    p.name, p.blend
                ));
            }
            for a in 0..2 {
                if p.lo[a] >= p.hi[a] {
                    return Err(format!(
                        "place {}: lo {} is not below hi {}",
                        p.name, p.lo[a], p.hi[a]
                    ));
                }
                if i64::from(p.hi[a]) - i64::from(p.lo[a]) > MAX_FOOTPRINT {
                    return Err(format!(
                        "place {}: footprint {} to {} is over {MAX_FOOTPRINT} blocks a side",
                        p.name, p.lo[a], p.hi[a]
                    ));
                }
            }
            // the footprint and its margin must be under half the map round, so the copy of it
            // nearest a column is the one that reaches it
            let span = i64::from(p.hi[0]) - i64::from(p.lo[0]) + 2 * i64::from(p.blend);
            if span * 2 >= self.width() {
                return Err(format!("place {}: {span} blocks with its blend is over half the map's width", p.name));
            }
            if biome::table().id(&p.biome).is_none() {
                return Err(format!("place {}: no biome named {}", p.name, p.biome));
            }
            if p.tile[0] < 0
                || p.tile[0] >= self.size[0]
                || p.tile[1] < 0
                || p.tile[1] >= self.size[1]
            {
                return Err(format!(
                    "place {}: tile {},{} is outside the {}x{} map",
                    p.name, p.tile[0], p.tile[1], self.size[0], self.size[1]
                ));
            }
        }
        self.place_biomes = places.iter().map(|p| biome::table().id(&p.biome).unwrap_or(0)).collect();
        self.places = places;
        Ok(())
    }

    /// The places the ground is shaped by, in the order they were set.
    pub fn places(&self) -> &[PlaceShape] {
        &self.places
    }

    /// Sets the tiles with no settlements, as the host finds them at run time (section 5 of
    /// `docs/design/planet-settlements.md`). Tiles off the map are dropped, as `new` drops them from
    /// `legacy`. A list over 256 cannot be kept whole, so this planet makes no settlements at all
    /// (`settlement_permille` 0) and the error says so.
    pub fn set_settlement_skip(&mut self, mut tiles: Vec<[i32; 2]>) -> Result<(), String> {
        let (w, h) = (self.size[0], self.size[1]);
        tiles.retain(|t| (0..w).contains(&t[0]) && (0..h).contains(&t[1]));
        if tiles.len() > MAX_SETTLEMENT_SKIP {
            let n = tiles.len();
            self.params.settlement_permille = 0;
            self.params.settlement_skip = Vec::new();
            return Err(format!(
                "{n} tiles without settlements: at most {MAX_SETTLEMENT_SKIP}; this planet makes none"
            ));
        }
        self.params.settlement_skip = tiles;
        Ok(())
    }

    /// The map's width in blocks (`W`): it wraps at this.
    fn width(&self) -> i64 {
        i64::from(self.size[0]) * i64::from(TILE)
    }

    /// The map's height in blocks (`H`), north to south.
    fn height(&self) -> i64 {
        i64::from(self.size[1]) * i64::from(TILE)
    }

    /// Map x as a column of the wrapped map, `0..W`: the east edge of the last tile leads to the
    /// west edge of the first.
    pub fn u_of(&self, x: i32) -> i64 {
        (i64::from(x) + 512).rem_euclid(self.width())
    }

    /// Map z as a row of the map, `0..H`: clamped at the north and south ends (they don't wrap).
    pub fn v_of(&self, z: i32) -> i64 {
        (i64::from(z) + 512).clamp(0, self.height() - 1)
    }

    /// The cell that holds map column `(x, z)`: wrapping east to west, clamped north to south.
    pub fn cell_of(&self, x: i32, z: i32) -> (usize, usize) {
        let cell = i64::from(self.cell);
        let cx = ((self.u_of(x) / cell) as usize).min(self.grid[0] - 1);
        let cy = ((self.v_of(z) / cell) as usize).min(self.grid[1] - 1);
        (cx, cy)
    }

    /// The continent height of cell `(cx, cy)`, in blocks. Outside the grid it is sea level.
    pub fn continent_at_cell(&self, cx: usize, cy: usize) -> i32 {
        if cx >= self.grid[0] || cy >= self.grid[1] {
            return SEA;
        }
        self.continent[cy * self.grid[0] + cx]
    }

    /// The latitude of map row `z` in millidegrees: +span/2 at the north edge, -span/2 at the
    /// south edge, linear in between.
    pub fn latitude_mdeg(&self, z: i32) -> i32 {
        // half the span, in millidegrees
        let half = i64::from(self.params.lat_span_deg) * 500;
        let last = (self.height() - 1).max(1);
        let v = self.v_of(z);
        (half - v * 2 * half / last) as i32
    }

    /// The continent height of every cell: periodic fractal noise, domain-warped (the ice caps are laid over
    /// whatever is there, land or sea, by the ground layer),
    /// the sea line set so the land share is `land_permille`, then each side mapped linearly to
    /// its heights.
    fn build_continents(&self) -> Vec<i32> {
        let p = &self.params;
        let (w, h, cell) = (self.width(), self.height(), i64::from(self.cell));
        // four octaves, from a quarter of the map across down to a thirty-second, weighted 8, 4,
        // 2, 1; no octave's step is finer than one cell
        const WEIGHTS: [i64; 4] = [8, 4, 2, 1];

        let mut raw: Vec<i64> = Vec::with_capacity(self.grid[0] * self.grid[1]);
        for cy in 0..self.grid[1] {
            for cx in 0..self.grid[0] {
                // the cell's centre
                let u = cx as i64 * cell + cell / 2;
                let v = cy as i64 * cell + cell / 2;
                // Domain warp: the octaves are sampled at a point pushed by up to a sixteenth of
                // the map, so the continents get bays and necks, not round blobs. Only u wraps,
                // so v is clamped to the map rather than wrapped.
                let du = (wnoise(self.seed, 10, u, v, w / 8, w) - 32768) * (w / 16) / 32768;
                let dv = (wnoise(self.seed, 11, u, v, w / 8, w) - 32768) * (w / 16) / 32768;
                let (wu, wv) = (u + du, (v + dv).clamp(0, h - 1));
                let mut value: i64 = 0;
                for (j, weight) in WEIGHTS.iter().enumerate() {
                    let step = (w >> (j + 2)).max(cell);
                    value += *weight * wnoise(self.seed, j as u32, wu, wv, step, w);
                }
                raw.push(value);
            }
        }
        // generator 4: continental plates lift the noise and oceanic ones sink it, so the land
        // gathers on the continental plates (`tectonics`); the sea line below still keeps the land
        // share
        if p.generator >= 4 {
            for (value, lean) in raw.iter_mut().zip(self.crust_lean()) {
                *value += lean * CRUST_LEAN / 1024;
            }
        }

        // the sea line: the cell at this rank is the lowest land (ties count as land)
        let mut sorted = raw.clone();
        sorted.sort_unstable();
        let n = raw.len() as i64;
        let land_cells = (n * i64::from(p.land_permille) + 500) / 1000;
        let threshold = if land_cells == 0 {
            sorted[raw.len() - 1] + 1
        } else {
            sorted[(n - land_cells) as usize]
        };
        let (lo, hi) = (sorted[0], sorted[raw.len() - 1]);

        let sea = i64::from(SEA);
        let (land_low, land_high) = (sea + 4, sea + i64::from(p.continent_m) * 4);
        let (sea_high, sea_low) = (sea - 2, sea - i64::from(p.ocean_m) * 4);
        raw.iter()
            .map(|&value| {
                let height = if value >= threshold {
                    let span = (hi - threshold).max(1);
                    land_low + (value - threshold) * (land_high - land_low) / span
                } else {
                    let span = (threshold - lo).max(1);
                    sea_high - (threshold - value) * (sea_high - sea_low) / span
                };
                height as i32
            })
            .collect()
    }
}

/// The determinism check (see the module doc): seven hashes of the planet made from `seed` and
/// `size` with the default numbers, in this order: the continent heights; the map (heights after
/// erosion, downstream cells, flow); the climate (temperature, moisture, coast distance); the
/// ground of 256 × 256 sampled columns; the sky (`sky`) over 16 × 16 columns at three times; the
/// water of the same 256 × 256 columns ([`Planet::water_at`]); and the blocks of the
/// [`GOLDEN_CHUNKS`]. The default numbers are the new-feature defaults (version 3, switches on),
/// not version 2's: `golden` does not equal version 2's pinned values (`features::golden_equals_v2_golden`
/// pins those, the first five, with the switches at 0). They are the same folds the module tests
/// pin, so `tools/dev/wasm_golden.sh` can compare native with WebAssembly. Panics if `size` is not
/// a valid planet size (see [`Planet::new`]).
pub fn golden(seed: u64, size: [i32; 2]) -> [u64; 7] {
    golden_with(seed, size, &Params::default())
}

/// The chunks the golden's seventh hash folds, as `(tile, key)` on the golden planet (seed 7,
/// 64 × 32 tiles). Found by the search `golden_chunks_search` (ignored; run it by hand): some hold
/// caves, one a cave mouth, and some an arch. They are fixed, so a change to the chunk fill moves
/// the hash and not the list.
const GOLDEN_CHUNKS: [([i32; 2], [i32; 3]); 16] = [
    ([52, 0], [0, 6, 2]),
    ([46, 2], [4, 4, 0]),
    ([0, 0], [-8, -5, -16]),
    ([40, 0], [12, -3, -2]),
    ([16, 2], [4, -11, -2]),
    ([56, 2], [2, -3, 10]),
    ([34, 4], [-8, -10, -8]),
    ([10, 6], [-14, -10, -2]),
    ([52, 6], [-16, -2, -14]),
    ([36, 14], [8, 8, 2]),
    ([34, 20], [-12, 30, 6]),
    ([32, 22], [0, 29, -12]),
    ([50, 6], [-8, 13, 10]),
    ([32, 22], [-12, 23, 4]),
    ([32, 22], [8, 29, -12]),
    ([32, 22], [8, 30, 2]),
];

/// [`golden`] with the given numbers instead of the defaults, so a test can pin a planet with a
/// feature switched on. Panics if `size` is not a valid planet size (see [`Planet::new`]).
pub fn golden_with(seed: u64, size: [i32; 2], params: &Params) -> [u64; 7] {
    let p = Planet::new(seed, size, params.clone()).expect("golden: a valid planet size");
    let continent = p
        .continent
        .iter()
        .fold(0u64, |h, &c| mix(h.rotate_left(13) ^ (c as i64 as u64)));
    let mut map = 0u64;
    for &v in &p.height {
        map = mix(map.rotate_left(13) ^ (v as i64 as u64));
    }
    for &d in &p.down {
        map = mix(map.rotate_left(13) ^ u64::from(d));
    }
    for &a in &p.acc {
        map = mix(map.rotate_left(13) ^ u64::from(a));
    }
    let mut climate = 0u64;
    for &t in &p.temp {
        climate = mix(climate.rotate_left(13) ^ (i64::from(t) as u64));
    }
    for &m in &p.moist {
        climate = mix(climate.rotate_left(13) ^ u64::from(m));
    }
    for &c in &p.coast {
        climate = mix(climate.rotate_left(13) ^ u64::from(c));
    }
    let (w, span) = (p.width(), p.height());
    let mut column = 0u64;
    let mut water = 0u64;
    for b in 0..256i64 {
        for a in 0..256i64 {
            let (x, z) = ((a * w / 256 - 512) as i32, (b * span / 256 - 512) as i32);
            let c = p.column(x, z);
            for f in [
                i64::from(c.height),
                i64::from(c.water),
                i64::from(c.biome),
                i64::from(c.river),
                i64::from(c.ice),
            ] {
                column = mix(column.rotate_left(7) ^ f as u64);
            }
            // a dry column is all zeros; a wet one gives its kind (1 sea, 2 lake, 3 river), its
            // level and its flow
            let f = match p.water_at(x, z) {
                None => [0i64; 4],
                Some(wc) => [
                    match wc.kind {
                        WaterKind::Sea => 1,
                        WaterKind::Lake => 2,
                        WaterKind::River => 3,
                    },
                    i64::from(wc.level),
                    i64::from(wc.flow[0]),
                    i64::from(wc.flow[1]),
                ],
            };
            for v in f {
                water = mix(water.rotate_left(7) ^ v as u64);
            }
        }
    }
    let palette = golden_palette();
    let mut chunks = 0u64;
    for (tile, key) in GOLDEN_CHUNKS {
        let chunk = p.chunk(tile, ChunkKey(key), &palette);
        for ly in 0..CHUNK {
            for lz in 0..CHUNK {
                for lx in 0..CHUNK {
                    chunks = mix(chunks.rotate_left(7) ^ u64::from(chunk.get([lx, ly, lz])));
                }
            }
        }
    }
    [
        continent,
        map,
        climate,
        column,
        sky::golden_hash(p),
        water,
        chunks,
    ]
}

/// The palette the golden chunks are made with: water, snow, and every block name the biome table
/// gives, sorted without repeats, as the chunk tests make theirs. Its order fixes the ids the
/// chunk hash folds.
/// How many of `data/biomes.json`'s biomes, from the first, are Home's (meadow to deep ocean).
const HOME_BIOMES: usize = 15;

fn golden_palette() -> Vec<String> {
    let mut names = vec!["water".to_string(), "snow".to_string()];
    // Home's biomes only, the table's first fifteen: the biomes added after them are other planets'
    // (`Params::biome_swap`), and their blocks would move every id here and so the pin
    for b in biome::table().biomes.iter().take(HOME_BIOMES) {
        names.extend(b.ground.top.iter().cloned());
        names.push(b.ground.under.clone());
        names.push(b.ground.deep.clone());
    }
    names.sort();
    names.dedup();
    names
}

/// Version 2's ground: every new switch off. Tests that compare against version 2's rule (the
/// column rule, the arches, the ice cap) start from these, so a new switch cannot leak in.
#[cfg(test)]
fn v2_params() -> Params {
    Params {
        landform_permille: 0,
        cave_permille: 0,
        lake_permille: 0,
        wildlife_permille: 0,
        ..Params::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hash of every continent cell, in order.
    fn fold(continent: &[i32]) -> u64 {
        continent
            .iter()
            .fold(0u64, |h, &c| mix(h.rotate_left(13) ^ (c as i64 as u64)))
    }

    #[test]
    fn wnoise_repeats_every_period() {
        let period = 204_800; // 200 tiles
        for step in [1024, 512, 102_400, 64, 300, 7] {
            for v in (-5000i64..5000).step_by(977) {
                for u in (-300_000i64..300_000).step_by(4231) {
                    let a = wnoise(7, 1, u, v, step, period);
                    assert!((0..65536).contains(&a));
                    assert_eq!(
                        a,
                        wnoise(7, 1, u + period, v, step, period),
                        "step {step} u {u} v {v}"
                    );
                    assert_eq!(
                        a,
                        wnoise(7, 1, u - period, v, step, period),
                        "step {step} u {u} v {v}"
                    );
                }
            }
        }
    }

    #[test]
    fn bad_sizes_are_refused() {
        let p = Params::default();
        assert!(Planet::new(7, [0, 1], p.clone()).is_err());
        assert!(Planet::new(7, [1, 100_001], p.clone()).is_err());
        assert!(Planet::new(7, [4097, 1], p.clone()).is_err());
        assert!(Planet::new(7, [4096, 1], p.clone()).is_err());
        assert!(Planet::new(7, [4096, 2], p).is_ok());
    }

    #[test]
    fn land_share_and_build_time() {
        let started = std::time::Instant::now();
        let planet = Planet::new(7, [200, 200], Params::default()).unwrap();
        println!("Planet::new(7, [200, 200]) took {:?}", started.elapsed());
        let n = planet.continent.len() as i64;
        let land = planet.continent.iter().filter(|&&c| c > SEA).count() as i64;
        // within 0.03 of 0.35, in thousandths
        assert!(
            (land * 1000 - 350 * n).abs() < 30 * n,
            "land cells {land} of {n}"
        );
    }

    #[test]
    fn continents_are_pinned() {
        let planet = Planet::new(7, [64, 32], Params::default()).unwrap();
        let again = Planet::new(7, [64, 32], Params::default()).unwrap();
        assert_eq!(planet, again);
        let got = fold(&planet.continent);
        println!("golden continent hash (seed 7, 64x32 tiles): {got:#x}");
        // Pins today's output (VERSION 3). Changing the generator means raising VERSION and
        // this value together.
        const GOLDEN: u64 = 0x4f58_7a5b_2e2c_3d47;
        assert_eq!(got, GOLDEN);
    }

    #[test]
    fn golden_is_the_pinned_values() {
        // the same pins as the module tests: continent here, map in `map`, climate in
        // `climate`, column in `ground`, sky in `sky`; then the water and the chunks (pgn.25)
        assert_eq!(
            golden(7, [64, 32]),
            [
                0x4f58_7a5b_2e2c_3d47,
                0x9914_af72_f74c_80db,
                0x756d_bc82_a3e3_442f,
                0xb5be_3a0f_c3c7_ed77,
                sky::GOLDEN,
                0xc807_6ccc_1a22_1246,
                0xea8f_c104_bec3_861e,
            ]
        );
    }

    #[test]
    fn generator_4_golden_is_pinned() {
        // generator 4 (`tectonics`, `winds`): the continents, map, climate, ground and water
        // hashes. Changing what generator 4 makes means updating these, and only before a planet
        // made with it has been played on.
        let g = golden_with(
            7,
            [64, 32],
            &Params {
                generator: 4,
                ..Params::default()
            },
        );
        let pinned: [u64; 5] = [g[0], g[1], g[2], g[3], g[5]];
        assert_eq!(
            pinned,
            [
                0x1aca_f2c2_863b_1872,
                0xd86c_d7ac_3233_1507,
                0x8852_c859_2bae_6009,
                0x61c3_90a2_211f_4460,
                0x92df_186a_eee6_336d,
            ]
        );
    }

    /// The chunks `GOLDEN_CHUNKS` lists hold what their search said: some with caves (the planet
    /// with the cave switch at 0 differs there), one or more with a cave mouth, and some with an arch.
    #[test]
    fn golden_chunks_hold_caves_a_mouth_and_an_arch() {
        let p = Planet::new(7, [64, 32], Params::default()).unwrap();
        let q = Planet::new(
            7,
            [64, 32],
            Params {
                cave_permille: 0,
                ..Params::default()
            },
        )
        .unwrap();
        let palette = golden_palette();
        let (mut caves, mut mouths, mut arches) = (0, 0, 0);
        for (tile, key) in GOLDEN_CHUNKS {
            let [kx, ky, kz] = key;
            let (x0, y0, z0) = (
                tile[0] * TILE + kx * CHUNK,
                ky * CHUNK,
                tile[1] * TILE + kz * CHUNK,
            );
            if !p
                .arches_near(
                    [x0, y0, z0],
                    [x0 + CHUNK - 1, y0 + CHUNK - 1, z0 + CHUNK - 1],
                )
                .is_empty()
            {
                arches += 1;
            }
            let with = p.chunk(tile, ChunkKey(key), &palette);
            let without = q.chunk(tile, ChunkKey(key), &palette);
            if with != without {
                caves += 1;
            }
            for lz in 0..CHUNK {
                for lx in 0..CHUNK {
                    for ly in 0..CHUNK {
                        let cell = [lx, ly, lz];
                        if without.get(cell) != 0
                            && with.get(cell) == 0
                            && y0 + ly >= p.column(x0 + lx, z0 + lz).height - 2
                        {
                            mouths += 1;
                        }
                    }
                }
            }
        }
        assert!(caves >= 4, "{caves} chunks with caves");
        assert!(mouths >= 1, "no chunk with a cave mouth");
        assert!(arches >= 4, "{arches} chunks with an arch");
    }

    /// Finds the chunks `GOLDEN_CHUNKS` lists: a sweep of the golden planet's tiles and chunks,
    /// printing each chunk with caves (against the same planet with the cave switch at 0), one
    /// with a cave mouth (a carved cell at most 2 blocks under its column's top), and each arch.
    /// Slow, so it is ignored: `cargo test -p vox-core golden_chunks_search -- --ignored --nocapture`.
    #[test]
    #[ignore = "a search for GOLDEN_CHUNKS; run by hand"]
    fn golden_chunks_search() {
        let p = Planet::new(7, [64, 32], Params::default()).unwrap();
        let q = Planet::new(
            7,
            [64, 32],
            Params {
                cave_permille: 0,
                ..Params::default()
            },
        )
        .unwrap();
        let palette = golden_palette();
        let t = i64::from(TILE);
        for tj in (0..32).step_by(2) {
            for ti in (0..64).step_by(2) {
                for kz in (-16..16).step_by(2) {
                    for kx in (-16..16).step_by(2) {
                        // the chunks round the ground under this chunk column's middle
                        let mx = (i64::from(ti) * t + i64::from(kx) * 32 + 16) as i32;
                        let mz = (i64::from(tj) * t + i64::from(kz) * 32 + 16) as i32;
                        let ks = p.column(mx, mz).height.div_euclid(32);
                        for ky in ks - 3..=ks + 1 {
                            let key = ChunkKey([kx, ky, kz]);
                            let tile = [ti, tj];
                            let x0 = (i64::from(ti) * t + i64::from(kx) * 32) as i32;
                            let z0 = (i64::from(tj) * t + i64::from(kz) * 32) as i32;
                            let y0 = ky * 32;
                            let arch = !p
                                .arches_near([x0, y0, z0], [x0 + 31, y0 + 31, z0 + 31])
                                .is_empty();
                            let with = p.chunk(tile, key, &palette);
                            let without = q.chunk(tile, key, &palette);
                            let caves = with != without;
                            let mut mouth = false;
                            if caves {
                                'cells: for lz in 0..CHUNK {
                                    for lx in 0..CHUNK {
                                        let col = p.column(x0 + lx, z0 + lz);
                                        for ly in 0..CHUNK {
                                            let y = y0 + ly;
                                            let cell = [lx, ly, lz];
                                            if without.get(cell) != 0
                                                && with.get(cell) == 0
                                                && y >= col.height - 2
                                            {
                                                mouth = true;
                                                break 'cells;
                                            }
                                        }
                                    }
                                }
                            }
                            if arch || caves {
                                println!(
                                    "tile {tile:?} key {:?} arch {arch} caves {caves} mouth {mouth} empty {}",
                                    key.0,
                                    with.is_empty()
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn latitude_runs_from_north_to_south_edge() {
        let planet = Planet::new(7, [64, 32], Params::default()).unwrap();
        // the north edge is row v = 0 (z = -512); the south edge is the last row
        assert_eq!(planet.latitude_mdeg(-512), 70_000);
        let south = planet.height() as i32 - 512 - 1;
        assert_eq!(planet.latitude_mdeg(south), -70_000);
    }

    #[test]
    fn east_edge_wraps_to_west() {
        let planet = Planet::new(7, [64, 32], Params::default()).unwrap();
        assert_eq!(planet.u_of(-512), 0);
        assert_eq!(planet.u_of(-513), planet.width() - 1);
        assert_eq!(planet.cell_of(-512, -512), (0, 0));
        assert_eq!(
            planet.cell_of(-513, 100_000),
            (planet.grid[0] - 1, planet.grid[1] - 1)
        );
    }

    #[test]
    fn params_sane_clamps_the_new_fields() {
        let huge = Params {
            landform_permille: u16::MAX,
            cave_permille: u16::MAX,
            lake_permille: u16::MAX,
            wildlife_permille: u16::MAX,
            legacy: (0..257).map(|i| [i, 0]).collect(),
            legacy_blend: i32::MAX,
            ..Params::default()
        }
        .sane();
        assert_eq!(huge.landform_permille, 1000);
        assert_eq!(huge.cave_permille, 1000);
        assert_eq!(huge.lake_permille, 1000);
        assert_eq!(huge.wildlife_permille, 1000);
        assert_eq!(huge.legacy.len(), 256);
        assert_eq!(huge.legacy.last(), Some(&[255, 0]));
        assert_eq!(huge.legacy_blend, 1024);
        let negative = Params {
            legacy_blend: -5,
            ..Params::default()
        }
        .sane();
        assert_eq!(negative.legacy_blend, 0);
        // the defaults switch the new features on (procgen pgn.24); no legacy list
        let d = Params::default();
        let switches = (d.landform_permille, d.cave_permille, d.lake_permille, d.wildlife_permille);
        assert_eq!(switches, (1000, 300, 1000, 1000));
        assert!(d.legacy.is_empty());
        assert_eq!(d.legacy_blend, 512);
    }

    /// A planet's own biomes: every swapped biome is gone from its map and its swap is there, and
    /// an unknown name refuses the planet.
    #[test]
    fn biome_swap_replaces_biomes() {
        let swap = vec![("meadow".to_string(), "cinder".to_string()), ("forest".to_string(), "cinder".to_string())];
        let p = Planet::new(7, [16, 16], Params { biome_swap: swap, ..Params::default() }).unwrap();
        let t = crate::biome::table();
        let (meadow, forest, cinder) = (t.id("meadow").unwrap(), t.id("forest").unwrap(), t.id("cinder").unwrap());
        let mut seen_cinder = false;
        for x in (0..16 * TILE).step_by(97) {
            for z in (0..16 * TILE).step_by(89) {
                let b = p.column(x, z).biome;
                assert!(b != meadow && b != forest, "{x},{z}: a swapped biome is left");
                seen_cinder |= b == cinder;
            }
        }
        assert!(seen_cinder, "no cinder where Home has meadows and forests");
        let bad = Params { biome_swap: vec![("meadow".into(), "no_such".into())], ..Params::default() };
        assert!(Planet::new(7, [16, 16], bad).is_err());
    }

    /// The temperature offset moves the whole climate: a hotter planet is hotter everywhere.
    #[test]
    fn temp_offset_moves_the_climate() {
        let home = Planet::new(7, [16, 16], Params::default()).unwrap();
        let hot = Planet::new(7, [16, 16], Params { temp_offset_dc: 200, ..Params::default() }).unwrap();
        for cy in 0..home.grid[1] {
            for cx in 0..home.grid[0] {
                assert_eq!(hot.temperature_dc(cx, cy), home.temperature_dc(cx, cy) + 200, "cell {cx},{cy}");
            }
        }
    }

    /// A planet's look reaches its tiles' settings, over the defaults, but never the keys a tile
    /// works out itself.
    #[test]
    fn look_goes_into_tile_settings() {
        let mut p = Planet::new(7, [4, 4], Params::default()).unwrap();
        let look = serde_json::json!({"sky": "islands", "time": 0.0, "planet": "no", "atlas": 1, "relief": 2, "biomes": 3});
        p.set_look(look.as_object().unwrap().clone());
        let t = crate::terrain::Tile::of_planet("atlas-x-1-2", "x", std::sync::Arc::new(p)).unwrap();
        let s = t.settings();
        assert_eq!(s["sky"], "islands");
        assert_eq!(s["time"], 0.0);
        assert_eq!(s["atlas"]["tile"], serde_json::json!([1, 2]));
        assert_eq!(s["planet"]["seed"], 7);
        assert!(s["relief"].is_object() && s.get("biomes").is_none());
    }

    #[test]
    fn sane_clamps_huge_numbers() {
        let huge = Params {
            land_permille: u16::MAX,
            plates: u16::MAX,
            mountain_m: u16::MAX,
            continent_m: u16::MAX,
            ocean_m: u16::MAX,
            erosion_passes: u16::MAX,
            river_cells: u32::MAX,
            tilt_deg: u16::MAX,
            lat_span_deg: u16::MAX,
            ice_rows: u16::MAX,
            day_s: u32::MAX,
            year_days: u32::MAX,
            epoch: u64::MAX,
            systems: u16::MAX,
            system_days: u16::MAX,
            storm_permille: u16::MAX,
            landform_permille: u16::MAX,
            cave_permille: u16::MAX,
            lake_permille: u16::MAX,
            wildlife_permille: u16::MAX,
            legacy: (0..257).map(|i| [i, 0]).collect(),
            legacy_blend: i32::MAX,
            settlement_permille: u16::MAX,
            settlement_skip: (0..3).map(|i| [i, 0]).collect(),
            temp_offset_dc: i16::MAX,
            biome_swap: (0..40).map(|_| ("meadow".to_string(), "forest".to_string())).collect(),
            moons: vec![moons::MoonSpec::default(); 5],
            sun_tide_cm: u16::MAX,
            generator: u16::MAX,
        };
        let s = huge.sane();
        assert_eq!(s.temp_offset_dc, 600);
        assert_eq!(s.biome_swap.len(), MAX_BIOME_SWAP);
        assert_eq!(s.generator, 4);
        assert_eq!(s.settlement_permille, 1000);
        assert_eq!(s.settlement_skip.len(), 3);
        assert_eq!(s.moons.len(), moons::MAX_MOONS);
        assert_eq!(s.sun_tide_cm, 2000);
        assert_eq!(s.land_permille, 1000);
        assert_eq!(s.plates, 200);
        assert_eq!(s.mountain_m, 9000);
        assert_eq!(s.continent_m, 2000);
        assert_eq!(s.ocean_m, 11_000);
        assert_eq!(s.erosion_passes, 200);
        assert_eq!(s.river_cells, 1_000_000);
        assert_eq!(s.tilt_deg, 90);
        assert_eq!(s.lat_span_deg, 180);
        assert_eq!(s.ice_rows, 1000);
        assert_eq!(s.day_s, 86_400);
        assert_eq!(s.year_days, 3650);
        assert_eq!(s.epoch, 32_503_680_000);
        assert_eq!(s.systems, 256);
        assert_eq!(s.system_days, 365);
        assert_eq!(s.storm_permille, 1000);
        let tiny = Params { day_s: 0, year_days: 0, systems: 0, system_days: 0, ..Params::default() }.sane();
        assert_eq!((tiny.day_s, tiny.year_days, tiny.systems, tiny.system_days), (10, 1, 3, 1));
        assert_eq!(Params::default().clone().sane(), Params::default());
    }
}
