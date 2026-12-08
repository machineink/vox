//! Biomes: which kind of place a column of a world is (`docs/design/biomes.md`).
//!
//! The biomes themselves are data, `data/biomes.json`, compiled in here ([`table`]) so the server
//! and every client read the same table: a biome's ground, how it shapes the height field, how
//! it shifts the weather, how it tints the air, what grows there.
//!
//! On generated ground (an atlas) the biome comes from the map: two slow fields, temperature
//! and moisture, warped so borders wind, choose a land biome ([`land`]); a third field's peaks
//! make ash wastes; below the sea it's the sea, along the water line the beach ([`at`]).
//! Heights are blended across borders from the land biomes at the corners of a 16 m grid
//! ([`weights`]), so a dune field runs down into a meadow instead of stepping. A hand-built
//! world names one biome for all of it (its settings' `"biome"`; painted areas come later).
//!
//! Like `terrain`: integer noise and a fixed hash, and only exactly rounded `f32` arithmetic
//! (`+ - * /`, no transcendental functions), so the same seed gives the same biomes on every
//! machine, natively and in wasm. Changing the choice or the table changes every generated
//! world, so [`VERSION`] pins it and a world's settings record the version it was made with.

use std::fmt;
use std::sync::{Arc, Mutex, OnceLock};

use serde::Deserialize;

use crate::planet::{Formula, Params, Planet, PlanetWeather, WaterKind};
use crate::terrain::{SEA, TILE, noise};

/// The biome map this build makes. A world whose settings ask for another version still gets
/// its biomes' look and plants, but its ground was made by that other version.
pub const VERSION: u32 = 1;

/// A biome's index in the [`table`].
pub type BiomeId = u8;

/// The grid heights are blended over, blocks (16 m).
pub const BLEND: i32 = 64;

#[derive(Debug, Clone, Deserialize)]
pub struct Ground {
    /// the top block, by name; with more than one, each column picks one
    pub top: Vec<String>,
    pub under: String,
    /// how deep the `under` block goes, m
    pub under_m: f32,
    pub deep: String,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Shape {
    /// how strongly the shared height field's ups and downs show (1: as is)
    pub scale: f32,
    /// lifted by this much, m
    pub base_m: f32,
    /// dunes on top, up to this high, m
    pub dunes_m: f32,
    /// pulled this far (0-1) towards just above the water line: swamps
    pub flatten: f32,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Shift {
    /// °C added to the air where you stand
    pub temperature: f32,
    /// added to the relative humidity (0-1)
    pub humidity: f32,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Look {
    /// multiplies the haze's colour
    pub fog: [f32; 3],
    /// multiplies the sky's colours
    pub sky: [f32; 3],
    /// multiplies the sunlight
    pub light: f32,
    /// multiplies how far you can see through the haze
    pub haze: f32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Biome {
    pub id: String,
    pub name: String,
    pub ground: Ground,
    pub shape: Shape,
    pub climate: Shift,
    pub look: Look,
    /// tree and shrub species (`vox-art`'s grow) and how many per 100 m²
    pub plants: Vec<(String, f32)>,
    /// small plants and how many per m²
    pub cover: Vec<(String, f32)>,
    /// animals (`wildlife`, by species name) and how many a 64 m cell has at full
    /// `wildlife_permille`; none when the key is absent
    #[serde(default)]
    pub fauna: Vec<(String, f32)>,
    /// walking speed on its natural ground (its `ground.top` blocks), as a factor
    pub speed: f32,
    /// gravity anywhere in it, as a factor (space is light)
    #[serde(default = "one")]
    pub gravity: f32,
    /// its ambience: a loop in `assets/sounds/ambience/<name>.wav`, or none (silence)
    #[serde(default)]
    pub sound: Option<String>,
}

fn one() -> f32 {
    1.0
}

/// How a biome changes moving through it: a walking speed factor and a gravity factor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rules {
    pub speed: f32,
    pub gravity: f32,
}

impl Default for Rules {
    fn default() -> Self {
        Rules { speed: 1.0, gravity: 1.0 }
    }
}

/// The rules for someone standing in `biome` on a block named `ground` (`None` in the air):
/// slowed only on the biome's own natural ground, so a road through the desert is walked at
/// full speed; gravity everywhere in it. Kept within 0.2-1 (speed) and 0.1-1 (gravity), so data
/// can't make anyone faster or heavier than the server's move checks allow for.
pub fn rules(biome: BiomeId, ground: Option<&str>) -> Rules {
    let b = table().get(biome);
    let natural = ground.is_some_and(|g| b.ground.top.iter().any(|t| t == g));
    Rules {
        speed: if natural { b.speed.clamp(0.2, 1.0) } else { 1.0 },
        gravity: b.gravity.clamp(0.1, 1.0),
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Table {
    pub version: u32,
    pub biomes: Vec<Biome>,
}

impl Table {
    /// A biome by its id (`"tundra"`).
    pub fn id(&self, name: &str) -> Option<BiomeId> {
        self.biomes.iter().position(|b| b.id == name).and_then(|i| BiomeId::try_from(i).ok())
    }

    pub fn get(&self, id: BiomeId) -> &Biome {
        &self.biomes[usize::from(id).min(self.biomes.len() - 1)]
    }
}

/// The biomes, from `data/biomes.json` (compiled in).
pub fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let t: Table = serde_json::from_str(include_str!("../../../data/biomes.json")).expect("data/biomes.json parses");
        assert!(!t.biomes.is_empty() && t.biomes.len() <= 64, "data/biomes.json: 1 to 64 biomes");
        t
    })
}

/// The ids the map itself uses, looked up once.
struct Ids {
    meadow: BiomeId,
    forest: BiomeId,
    desert: BiomeId,
    tundra: BiomeId,
    swamp: BiomeId,
    ash: BiomeId,
    beach: BiomeId,
    sea: BiomeId,
}

fn ids() -> &'static Ids {
    static IDS: OnceLock<Ids> = OnceLock::new();
    IDS.get_or_init(|| {
        let t = table();
        let id = |n: &str| t.id(n).unwrap_or_else(|| panic!("data/biomes.json has no {n}"));
        Ids {
            meadow: id("meadow"),
            forest: id("forest"),
            desert: id("desert"),
            tundra: id("tundra"),
            swamp: id("swamp"),
            ash: id("ash_wastes"),
            beach: id("beach"),
            sea: id("sea"),
        }
    })
}

/// Swamps only where the land is this low (blocks above the sea: 6 m); wet land higher up is forest.
const SWAMP_ABOVE_SEA: i32 = 24;

// salts keep the biome fields apart from the height field's octaves (0-2) and each other
const TEMP: u32 = 20;
const WET: u32 = 21;
const FIRE: u32 = 22;
const WARP: u32 = 23;
const JAG: u32 = 24;

/// The land biome the climate gives at atlas block `(x, z)`, ignoring the sea.
pub fn land(seed: u64, x: i32, z: i32) -> BiomeId {
    let i = ids();
    // warp: borders wind instead of following the noise's lattice (up to 48 m either way)
    let wx = x.saturating_add(((noise(seed, WARP, x, z, 512) - 32768) * 192 / 32768) as i32);
    let wz = z.saturating_add(((noise(seed, WARP + 8, x, z, 512) - 32768) * 192 / 32768) as i32);
    // 0..1024 each: broad (1 km lattice) with some smaller swings (256 m)
    let field = |o: u32| ((noise(seed, o, wx, wz, 4096) * 3 + noise(seed, o + 4, wx, wz, 1024)) / 256) as i32;
    let (t, m) = (field(TEMP), field(WET));
    let fire = (noise(seed, FIRE, wx, wz, 2048) / 64) as i32;
    if fire > 890 && t > 480 {
        i.ash
    } else if t < 300 {
        i.tundra
    } else if t > 650 && m < 430 {
        i.desert
    } else if t > 560 && m > 640 && crate::terrain::base_height(seed, x, z) < SEA + SWAMP_ABOVE_SEA {
        // swamps are lowlands: flattening a hilltop towards the water line would dig a pit
        i.swamp
    } else if m > 520 {
        i.forest
    } else {
        i.meadow
    }
}

/// The land biomes at the four corners of `(x, z)`'s 16 m cell, and how much of each (out of
/// 1024, bilinear): what heights are blended from.
pub fn weights(seed: u64, x: i32, z: i32) -> [(BiomeId, i32); 4] {
    let (cx, cz) = (x.div_euclid(BLEND), z.div_euclid(BLEND));
    let (fx, fz) = (x.rem_euclid(BLEND) * 1024 / BLEND, z.rem_euclid(BLEND) * 1024 / BLEND);
    let at = |i: i32, j: i32| land(seed, (cx + i).saturating_mul(BLEND), (cz + j).saturating_mul(BLEND));
    [
        (at(0, 0), (1024 - fx) * (1024 - fz) / 1024),
        (at(1, 0), fx * (1024 - fz) / 1024),
        (at(0, 1), (1024 - fx) * fz / 1024),
        (at(1, 1), fx * fz / 1024),
    ]
}

/// A height (blocks, from the shared field) as biome `b` shapes it at `(x, z)`.
pub fn shape(seed: u64, b: BiomeId, h: i32, x: i32, z: i32) -> i32 {
    let s = table().get(b).shape;
    let mut v = SEA as f32 + (h - SEA) as f32 * s.scale + s.base_m / crate::BLOCK_M;
    if s.dunes_m > 0.0 {
        // dunes: long ridges, sharper at the crest
        let n = noise(seed, JAG, x, z, 128) as f32 / 65536.0;
        v += (1.0 - (2.0 * n - 1.0).abs()).powi(2) * s.dunes_m / crate::BLOCK_M;
    }
    if s.flatten > 0.0 {
        v += ((SEA + 1) as f32 - v) * s.flatten;
    }
    v.round() as i32
}

/// The biome of atlas column `(x, z)` whose ground is at height `h` (blocks): the sea below the
/// water, the beach along it (except a swamp's shore), else the land biome, with a ragged edge (each column looks a few
/// metres off, by a hash, so borders aren't straight lines on the 4 m grid).
pub fn at(seed: u64, x: i32, z: i32, h: i32) -> BiomeId {
    let i = ids();
    if h < SEA {
        return i.sea;
    }
    let j = crate::terrain::mix(seed ^ 0xB10E ^ (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (z as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F));
    let dx = (j & 31) as i32 - 16;
    let dz = ((j >> 8) & 31) as i32 - 16;
    let l = land(seed, x.saturating_add(dx), z.saturating_add(dz));
    // a swamp's shore is mud and reeds, not a beach (and a swamp lies just above the water)
    if h <= SEA + crate::whole_blocks(0.75) && l != i.swamp {
        return i.beach;
    }
    l
}

/// Where a world's biomes come from, read from its settings: a planet's tile (its `"planet"`
/// block, with the tile's corner from `"atlas"`: ADR 0008), a generated map (an atlas tile's
/// `"biomes": {"seed", "origin", "version"}`), or one biome for the whole world (`"biome"`).
#[derive(Clone)]
pub enum Source {
    Map { seed: u64, origin: [i32; 2] },
    /// The planet's own ground and biomes; `origin` is the tile's corner in the planet's blocks.
    /// `sky` is the planet's weather, made once with the planet in [`planet_for`]: the one place
    /// that makes it, so a global simulation can replace it there (ADR 0008 decision 11).
    Planet { planet: Arc<Planet>, origin: [i32; 2], sky: Arc<dyn PlanetWeather> },
    One(BiomeId),
}

// Two sources are equal when they name the same map. A planet is made from its seed, size and
// parameters alone (`planet_for` sets nothing else on it, and its `sky` is made from the planet),
// so those decide it: comparing whole maps every frame, as the plants do, would cost far more than
// this.
impl PartialEq for Source {
    fn eq(&self, other: &Source) -> bool {
        match (self, other) {
            (Source::Map { seed: a, origin: o }, Source::Map { seed: b, origin: p }) => a == b && o == p,
            (Source::Planet { planet: a, origin: o, .. }, Source::Planet { planet: b, origin: p, .. }) => {
                o == p && (Arc::ptr_eq(a, b) || (a.seed == b.seed && a.size == b.size && a.params == b.params && a.places() == b.places()))
            }
            (Source::One(a), Source::One(b)) => a == b,
            _ => false,
        }
    }
}

// the planet's map is too big to print; its seed, size and the tile's corner tell sources apart
impl fmt::Debug for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Source::Map { seed, origin } => f.debug_struct("Map").field("seed", seed).field("origin", origin).finish(),
            Source::Planet { planet, origin, .. } => {
                f.debug_struct("Planet").field("seed", &planet.seed).field("size", &planet.size).field("origin", origin).finish()
            }
            Source::One(b) => f.debug_tuple("One").field(b).finish(),
        }
    }
}

impl Source {
    pub fn from_settings(v: &serde_json::Value) -> Option<Source> {
        // a planet's tile first: its settings have no "biomes" block
        if let Some(p) = v.get("planet") {
            return planet_source(p, v);
        }
        if let Some(m) = v.get("biomes") {
            let seed = m.get("seed")?.as_u64()?;
            let o = m.get("origin")?.as_array()?;
            let origin = [i32::try_from(o.first()?.as_i64()?).ok()?, i32::try_from(o.get(1)?.as_i64()?).ok()?];
            return Some(Source::Map { seed, origin });
        }
        table().id(v.get("biome")?.as_str()?).map(Source::One)
    }

    /// The biome at world column `(x, z)`, given the ground's height there (blocks).
    pub fn at(&self, x: i32, z: i32, h: i32) -> BiomeId {
        match self {
            Source::One(b) => *b,
            Source::Map { seed, origin } => at(*seed, origin[0].saturating_add(x), origin[1].saturating_add(z), h),
            // the planet knows its own ground, so the height it was given is not needed
            Source::Planet { planet, origin, .. } => planet.column(origin[0].saturating_add(x), origin[1].saturating_add(z)).biome,
        }
    }

    /// Whether world column `(x, z)` lies in one of a planet's place footprints. Its ground is the
    /// place's floor, not the biome's, so no plant grows there (`plants::place_cell`). The footprint
    /// is taken across the east-west wrap, as the planet's own ground takes it.
    pub fn in_place(&self, x: i32, z: i32) -> bool {
        let Source::Planet { planet, origin, .. } = self else { return false };
        let (x, z) = (i64::from(origin[0].saturating_add(x)), i64::from(origin[1].saturating_add(z)));
        let (tile, width) = (i64::from(TILE), i64::from(planet.size[0]) * i64::from(TILE));
        planet.places().iter().any(|p| {
            let (ox, oz) = (i64::from(p.tile[0]) * tile + i64::from(p.at[0]), i64::from(p.tile[1]) * tile + i64::from(p.at[2]));
            let (x0, x1) = (ox + i64::from(p.lo[0]), ox + i64::from(p.hi[0]) - 1);
            let (z0, z1) = (oz + i64::from(p.lo[1]), oz + i64::from(p.hi[1]) - 1);
            // the copy of the footprint nearest the column
            let mid = (x0 + x1) / 2;
            let d = (x - mid).rem_euclid(width);
            let xn = mid + if d > width / 2 { d - width } else { d };
            (x0..=x1).contains(&xn) && (z0..=z1).contains(&z)
        })
    }

    /// Whether world column `(x, z)` lies in a site's pad or blend on a planet: the ground there is
    /// levelled for a house, so no plant or ground cover grows there (`plants::place_cell`,
    /// `cover::cover_in_cell`). False for every other source, and for a planet with no settlements.
    pub fn in_settlement(&self, x: i32, z: i32) -> bool {
        let Source::Planet { planet, origin, .. } = self else { return false };
        crate::planet::settlements::in_settlement(planet, origin[0].saturating_add(x), origin[1].saturating_add(z))
    }

    /// The generated ground's height at world column `(x, z)`, where there is a map.
    pub fn height(&self, x: i32, z: i32) -> Option<i32> {
        match self {
            Source::One(_) => None,
            Source::Map { seed, origin } => Some(crate::terrain::height(*seed, origin[0].saturating_add(x), origin[1].saturating_add(z))),
            Source::Planet { planet, origin, .. } => Some(planet.column(origin[0].saturating_add(x), origin[1].saturating_add(z)).height),
        }
    }
}

/// Largest planet a client builds, in tiles a side. Real planets are 200 x 200 for now; building
/// one bigger would freeze a browser for many seconds, so the settings' planet is refused. Raising
/// this needs the build off the main thread.
const MAX_PLANET_SIDE: i32 = 1024;
/// Most erosion passes a client runs on a planet's map (the same reason as [`MAX_PLANET_SIDE`]).
const MAX_PLANET_EROSION: u16 = 50;

/// Whether a client refuses to build a planet of this size and these numbers (see [`MAX_PLANET_SIDE`]).
fn too_big_for_a_client(size: [i32; 2], params: &Params) -> bool {
    size.iter().any(|&s| s > MAX_PLANET_SIDE) || params.erosion_passes > MAX_PLANET_EROSION
}

/// The planet a `"planet"` settings block names, on the tile `"atlas"` names. A version other
/// than [`crate::planet::VERSION`] gives none: its biomes would be another version's. So does a
/// planet over [`MAX_PLANET_SIDE`] or [`MAX_PLANET_EROSION`]: the settings come from the network.
fn planet_source(p: &serde_json::Value, v: &serde_json::Value) -> Option<Source> {
    if p.get("version")?.as_u64()? != u64::from(crate::planet::VERSION) {
        return None;
    }
    let seed = p.get("seed")?.as_u64()?;
    let size = pair(p.get("size")?)?;
    let params: Params = serde_json::from_value(p.get("params")?.clone()).ok()?;
    if too_big_for_a_client(size, &params) {
        return None;
    }
    // places are optional (older settings had none); a list that doesn't read or set gives none
    let places: Vec<crate::planet::PlaceShape> = p.get("places").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
    let (planet, sky) = planet_for(seed, size, params, places)?;
    let tile = pair(v.get("atlas")?.get("tile")?)?;
    let origin = [tile[0].checked_mul(TILE)?, tile[1].checked_mul(TILE)?];
    Some(Source::Planet { planet, origin, sky })
}

/// The planet a world hangs over (an orbit station): its map and weather, and the tile it is
/// over (`over`, in blocks: the tile's corner), read from a `"planet_below"` settings block.
#[derive(Clone)]
pub struct PlanetBelow {
    pub planet: Arc<Planet>,
    pub sky: Arc<dyn PlanetWeather>,
    pub over: [i32; 2],
}

impl Source {
    /// The planet a tile of it hangs over, for a sky that draws that planet's map from high above
    /// the tile: the tile itself is what it is over (`over` is its corner). None unless it is a
    /// planet's.
    pub fn planet_below(&self) -> Option<PlanetBelow> {
        let Source::Planet { planet, origin, sky } = self else { return None };
        Some(PlanetBelow { planet: planet.clone(), sky: sky.clone(), over: *origin })
    }
}

/// The planet under a world, from its settings' `"planet_below": {"seed", "size", "version",
/// "over": [tile x, tile z]}` (and optional `"params"`, the generator's own defaults when left out).
/// None when there is none, or when this build would refuse the planet (a version other than
/// [`crate::planet::VERSION`], or too big for a client: the settings come from the network).
pub fn planet_below(settings: &serde_json::Value) -> Option<PlanetBelow> {
    let p = settings.get("planet_below")?;
    if p.get("version")?.as_u64()? != u64::from(crate::planet::VERSION) {
        return None;
    }
    let seed = p.get("seed")?.as_u64()?;
    let size = pair(p.get("size")?)?;
    let params: Params = match p.get("params") {
        Some(v) => serde_json::from_value(v.clone()).ok()?,
        None => Params::default(),
    };
    if too_big_for_a_client(size, &params) {
        return None;
    }
    let tile = pair(p.get("over")?)?;
    let over = [tile[0].checked_mul(TILE)?, tile[1].checked_mul(TILE)?];
    // no places: only the natural ground is read from above, so the places' shapes don't matter
    let (planet, sky) = planet_for(seed, size, params, Vec::new())?;
    Some(PlanetBelow { planet, sky, over })
}

/// `[a, b]` as two whole numbers.
fn pair(v: &serde_json::Value) -> Option<[i32; 2]> {
    let a = v.as_array()?;
    Some([i32::try_from(a.first()?.as_i64()?).ok()?, i32::try_from(a.get(1)?.as_i64()?).ok()?])
}

/// The planet made last, with its key (seed, size, parameters as JSON), and its sky. Settings come
/// again on every world change, and building a planet takes tens of milliseconds, so the last one
/// is kept.
type PlanetKey = (u64, [i32; 2], String, String);
type Made = (Arc<Planet>, Arc<dyn PlanetWeather>);
static PLANET: Mutex<Option<(PlanetKey, Made)>> = Mutex::new(None);

/// The planet and its weather ([`Formula`], the planet's own sky) for these numbers. The sky is
/// made here, once with the planet, and every [`Source::Planet`] carries it.
fn planet_for(seed: u64, size: [i32; 2], params: Params, places: Vec<crate::planet::PlaceShape>) -> Option<Made> {
    let key = (seed, size, serde_json::to_string(&params).ok()?, serde_json::to_string(&places).ok()?);
    let mut last = PLANET.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, made)) = last.as_ref().filter(|(k, _)| *k == key) {
        return Some(made.clone());
    }
    let mut planet = Planet::new(seed, size, params).ok()?;
    if planet.set_places(places).is_err() {
        // a list the planet refuses (from the network: untrusted) shapes nothing
        planet.set_places(Vec::new()).ok()?;
    }
    let planet = Arc::new(planet);
    let sky: Arc<dyn PlanetWeather> = Arc::new(Formula { planet: planet.clone() });
    let made = (planet, sky);
    *last = Some((key, made.clone()));
    Some(made)
}

/// A world's biomes as everyone sees them: where they come from ([`Source`]), with the painted
/// biomes over it (`entity::BiomePaint`, in entity order: a later one wins where they overlap).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lookup {
    pub source: Option<Source>,
    /// each painting's corner and size (cells) and its biome, oldest first
    pub paint: Vec<([i32; 2], [u16; 2], BiomeId)>,
}

impl Lookup {
    /// The painted biomes from a world's entities, oldest first. One naming a biome this build
    /// doesn't know is left out.
    pub fn set_paint<'a>(&mut self, paints: impl IntoIterator<Item = &'a crate::entity::BiomePaint>) {
        self.paint = paints.into_iter().filter_map(|b| table().id(&b.biome).map(|id| (b.at, b.size, id))).collect();
    }

    /// Does the world have biomes anywhere (a source, or something painted)?
    pub fn any(&self) -> bool {
        self.source.is_some() || !self.paint.is_empty()
    }

    /// The painted biome covering column `(x, z)`, if any: the newest one there.
    pub fn painted(&self, x: i32, z: i32) -> Option<BiomeId> {
        let (cx, cz) = (x.div_euclid(CELL), z.div_euclid(CELL));
        self.paint
            .iter()
            .rev()
            .find(|(at, size, _)| (at[0]..at[0] + i32::from(size[0])).contains(&cx) && (at[1]..at[1] + i32::from(size[1])).contains(&cz))
            .map(|(_, _, b)| *b)
    }

    /// The biome at column `(x, z)` whose ground is at `h`: painted, else the source's.
    pub fn at(&self, x: i32, z: i32, h: i32) -> Option<BiomeId> {
        self.painted(x, z).or_else(|| self.source.as_ref().map(|s| s.at(x, z, h)))
    }

    /// The generated ground's height there, where the world has a map.
    pub fn height(&self, x: i32, z: i32) -> Option<i32> {
        self.source.as_ref().and_then(|s| s.height(x, z))
    }
}

/// A plant rooted in a 4 m cell: which species (`vox-art`'s name), where in the cell (blocks
/// from its corner), and a seed to grow it from. Deterministic, so every client grows the same.
#[derive(Debug, Clone, PartialEq)]
pub struct Rooted {
    pub species: String,
    pub at: [i32; 2],
    pub seed: u64,
}

/// The plant cell size, blocks (4 m).
pub const CELL: i32 = 16;

/// How far (blocks) a river's or lake's water raises a cell's plant density (`bank_boost`).
pub const BANK_BLOCKS: i32 = 24;
/// The density multiplier of a bank cell: the most `bank_boost` gives, so `plant_boosted` is
/// first tried with it (a cell that roots nothing at this multiple roots nothing at any).
pub const BANK_BOOST: f32 = 2.0;

/// Whether column `(x, z)` is river or lake water (not the sea). Only a planet has water to
/// ask; any other source has none. The sea is not water here: its kelp and coral keep their
/// density, and a plant rooted in it is not stopped by this.
pub fn in_fresh_water(src: &Lookup, x: i32, z: i32) -> bool {
    let Some(Source::Planet { planet, origin, .. }) = &src.source else {
        return false;
    };
    let (px, pz) = (origin[0].saturating_add(x), origin[1].saturating_add(z));
    planet.water_at(px, pz).is_some_and(|w| w.kind != WaterKind::Sea)
}

/// The density multiplier for the cell whose middle is column `(x, z)`: 0 in a river or lake,
/// [`BANK_BOOST`] within [`BANK_BLOCKS`] of one, else 1. Only a planet has water to probe.
/// The probes sit every 8 blocks, so the test sees water at least about 8 blocks across, and a
/// narrower channel only if a probe lands on it. A miss means a cell next to a thin stream gets
/// no boost; it does not put a plant in the water (`place_cell` refuses a root in fresh water).
pub fn bank_boost(src: &Lookup, x: i32, z: i32) -> f32 {
    let Some(Source::Planet { planet, origin, .. }) = &src.source else {
        return 1.0;
    };
    let (px, pz) = (origin[0].saturating_add(x), origin[1].saturating_add(z));
    let fresh = |wx: i32, wz: i32| planet.water_at(wx, wz).is_some_and(|w| w.kind != WaterKind::Sea);
    if fresh(px, pz) {
        return 0.0;
    }
    let r = BANK_BLOCKS;
    let near = (-r..=r)
        .step_by(8)
        .flat_map(|dz| (-r..=r).step_by(8).map(move |dx| (dx, dz)))
        .filter(|(dx, dz)| dx * dx + dz * dz <= r * r)
        .any(|(dx, dz)| fresh(px.saturating_add(dx), pz.saturating_add(dz)));
    if near { BANK_BOOST } else { 1.0 }
}

/// The tree or shrub (if any) rooted in world cell `(cx, cz)` of `biome`, for a world whose
/// plants are seeded by `seed`. Densities are per 100 m²; a 4 m cell is 16 m², so a density of
/// 2 roots a tree in about a third of the cells.
pub fn plant(seed: u64, biome: BiomeId, cx: i32, cz: i32) -> Option<Rooted> {
    plant_boosted(seed, biome, cx, cz, 1.0)
}

/// [`plant`] with every density times `boost` (0 roots nothing; a bank's cell gets [`BANK_BOOST`]).
/// At a boost of 1 it is `plant`, to the bit.
pub fn plant_boosted(seed: u64, biome: BiomeId, cx: i32, cz: i32, boost: f32) -> Option<Rooted> {
    let b = table().get(biome);
    let h = crate::terrain::mix(seed ^ 0x9_1A47 ^ (cx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (cz as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F));
    // a number in 0..1 from the hash, and a second one for the species
    let u = (h >> 40) as f32 / (1u64 << 24) as f32;
    let total: f32 = b.plants.iter().map(|(_, d)| d * 0.16 * boost).sum();
    if total <= 0.0 || u >= total.min(0.9) {
        return None;
    }
    let mut pick = u / total.min(0.9) * total;
    let species = b.plants.iter().find(|(_, d)| {
        pick -= d * 0.16 * boost;
        pick < 0.0
    })?;
    let at = [2 + ((h >> 8) & 0xF) as i32 % (CELL - 4), 2 + ((h >> 16) & 0xF) as i32 % (CELL - 4)];
    Some(Rooted { species: species.0.clone(), at, seed: crate::terrain::mix(h ^ 0x5EED) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_has_what_the_map_needs() {
        let t = table();
        assert_eq!(t.version, VERSION);
        for n in ["meadow", "forest", "desert", "tundra", "swamp", "ash_wastes", "beach", "sea", "space"] {
            assert!(t.id(n).is_some(), "{n}");
        }
        let _ = ids();
        // every block a biome names is a real block
        let blocks = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json")).unwrap();
        for b in &t.biomes {
            for name in b.ground.top.iter().chain([&b.ground.under, &b.ground.deep]) {
                assert!(blocks.contains(&format!("\"{name}\"")), "{}: no block {name}", b.id);
            }
        }
    }

    #[test]
    fn the_same_seed_the_same_biomes_and_every_land_biome_turns_up() {
        let mut seen = std::collections::BTreeSet::new();
        for i in 0..4000 {
            let (x, z) = (i * 397 % 60_000, i * 811 % 60_000);
            let b = land(7, x, z);
            assert_eq!(b, land(7, x, z));
            seen.insert(b);
        }
        let i = ids();
        for b in [i.meadow, i.forest, i.desert, i.tundra, i.swamp, i.ash] {
            assert!(seen.contains(&b), "{} never turns up", table().get(b).id);
        }
        // and they change with the seed
        assert!((0..400).any(|k| land(7, k * 997, k * 311) != land(8, k * 997, k * 311)));
    }

    const GOLDEN: [&str; 12] =
        ["tundra", "meadow", "meadow", "tundra", "ash_wastes", "forest", "desert", "meadow", "forest", "meadow", "ash_wastes", "meadow"];

    #[test]
    fn golden() {
        // pins the map: these change only if the biome function or table changes (bump VERSION)
        let got: Vec<&str> = (0..12).map(|k| table().get(land(7, k * 5003 - 20_000, k * 3001 - 9_000)).id.as_str()).collect();
        assert_eq!(got, GOLDEN);
    }

    #[test]
    fn biomes_are_tens_to_hundreds_of_metres_across() {
        // walk a line and measure the runs of one land biome
        let mut runs = Vec::new();
        let mut run = 0;
        let mut last = land(7, 0, 5000);
        for x in (0..200_000).step_by(16) {
            let b = land(7, x, 5000);
            if b == last {
                run += 16;
            } else {
                runs.push(run);
                run = 16;
                last = b;
            }
        }
        let mean = runs.iter().sum::<i32>() as f32 / runs.len().max(1) as f32 * crate::BLOCK_M;
        assert!((60.0..1500.0).contains(&mean), "mean run {mean} m over {} runs", runs.len());
    }

    #[test]
    fn weights_add_up_and_follow_the_corners() {
        for (x, z) in [(0, 0), (31, 17), (-200, 99), (63, 63), (64, 0)] {
            let w = weights(3, x, z);
            let total: i32 = w.iter().map(|(_, k)| k).sum();
            assert!((1020..=1024).contains(&total), "{x},{z}: {total}");
        }
        // on a grid point it's all that corner's biome
        let w = weights(3, 128, 256);
        assert_eq!(w[0], (land(3, 128, 256), 1024));
    }

    #[test]
    fn sea_and_beach_follow_the_height() {
        let i = ids();
        assert_eq!(at(1, 0, 0, SEA - 3), i.sea);
        assert_eq!(at(1, 0, 0, SEA + 1), i.beach);
        assert_ne!(at(1, 0, 0, SEA + 40), i.beach);
    }

    #[test]
    fn rules_slow_you_on_natural_ground_only() {
        let t = table();
        let desert = t.id("desert").unwrap();
        assert!(rules(desert, Some("sand")).speed < 1.0);
        assert_eq!(rules(desert, Some("cobblestone")).speed, 1.0);
        assert_eq!(rules(desert, None).speed, 1.0);
        let space = t.id("space").unwrap();
        assert!(rules(space, None).gravity < 0.5);
        assert_eq!(rules(t.id("meadow").unwrap(), Some("grass")), Rules::default());
        for b in 0..t.biomes.len() as BiomeId {
            let r = rules(b, Some(&t.get(b).ground.top[0]));
            assert!((0.2..=1.0).contains(&r.speed) && (0.1..=1.0).contains(&r.gravity));
        }
    }

    #[test]
    fn a_biome_without_fauna_loads() {
        // the key is optional: a biome written before it existed has no animals
        let old = r#"{"version": 1, "biomes": [{
            "id": "old", "name": "Old",
            "ground": {"top": ["grass"], "under": "dirt", "under_m": 1.5, "deep": "stone"},
            "shape": {"scale": 1.0, "base_m": 0.0, "dunes_m": 0.0, "flatten": 0.0},
            "climate": {"temperature": 0.0, "humidity": 0.0},
            "look": {"fog": [1.0, 1.0, 1.0], "sky": [1.0, 1.0, 1.0], "light": 1.0, "haze": 1.0},
            "plants": [], "cover": [], "speed": 1.0, "sound": null, "gravity": 1.0}]}"#;
        let t: Table = serde_json::from_str(old).unwrap();
        assert!(t.biomes[0].fauna.is_empty());
        // the shipped table: none in space, and some biomes have animals
        assert!(table().get(table().id("space").unwrap()).fauna.is_empty());
        assert!(table().biomes.iter().any(|b| !b.fauna.is_empty()));
    }

    #[test]
    fn paint_overrides_and_the_newest_wins() {
        use crate::entity::{BiomePaint, Component};
        let t = table();
        let mut l = Lookup { source: Some(Source::One(t.id("meadow").unwrap())), paint: vec![] };
        let desert = BiomePaint { at: [0, 0], size: [4, 4], biome: "desert".into() };
        let snow = BiomePaint { at: [2, 2], size: [4, 4], biome: "tundra".into() };
        l.set_paint([&desert, &snow]);
        assert_eq!(l.at(5, 5, 40), t.id("desert"));
        // cell (2, 2) is blocks 32..48: under both, the tundra (newer) wins
        assert_eq!(l.at(40, 40, 40), t.id("tundra"));
        assert_eq!(l.at(-1, 5, 40), t.id("meadow"));
        assert!(Lookup::default().at(0, 0, 0).is_none());
        // the entity's own checks
        assert!(Component::BiomePaint(desert.clone()).validate().is_ok());
        assert!(Component::BiomePaint(BiomePaint { biome: "lava sea".into(), ..desert.clone() }).validate().is_err());
        assert!(Component::BiomePaint(BiomePaint { size: [0, 3], ..desert.clone() }).validate().is_err());
        assert!(Component::BiomePaint(BiomePaint { size: [65, 3], ..desert.clone() }).validate().is_err());
        assert!(Component::BiomePaint(BiomePaint { at: [i32::MAX, 0], ..desert.clone() }).validate().is_err());
        assert!(desert.covers(63, 0) && !desert.covers(64, 0) && !desert.covers(-1, 0));
        // rescaled to blocks half the size, the same ground is twice as many cells
        let r = crate::rescale::component(&Component::BiomePaint(snow), 2);
        assert_eq!(r, Component::BiomePaint(BiomePaint { at: [4, 4], size: [8, 8], biome: "tundra".into() }));
    }

    #[test]
    fn sources_from_settings() {
        let t = table();
        let map = serde_json::json!({ "biomes": { "seed": 9, "origin": [1024, -2048], "version": VERSION } });
        assert_eq!(Source::from_settings(&map), Some(Source::Map { seed: 9, origin: [1024, -2048] }));
        let one = serde_json::json!({ "biome": "space" });
        assert_eq!(Source::from_settings(&one), Some(Source::One(t.id("space").unwrap())));
        assert_eq!(Source::from_settings(&serde_json::json!({ "biome": "nowhere" })), None);
        assert_eq!(Source::from_settings(&serde_json::json!({})), None);
    }

    #[test]
    fn a_planet_tile_gives_the_planets_biomes() {
        use crate::planet::{Params, Planet};
        use crate::terrain::{Tile, tile_id};
        let planet = Arc::new(Planet::new(7, [4, 3], Params::default()).unwrap());
        let tile = Tile::of_planet(&tile_id("earth", [1, 2]), "earth", planet.clone()).unwrap();
        let s = tile.settings();
        let src = Source::from_settings(&s).expect("a planet tile has a source");
        let (x, z) = (17, -40);
        let column = planet.column(TILE + x, 2 * TILE + z);
        assert_eq!(src.at(x, z, 0), column.biome);
        // the planet knows its ground: the height the caller gives doesn't change the biome
        assert_eq!(src.at(x, z, 500), column.biome);
        assert_eq!(src.height(x, z), Some(column.height));
        // another version's planet gives no source at all
        let mut old = s.clone();
        old["planet"]["version"] = serde_json::json!(crate::planet::VERSION + 1);
        assert_eq!(Source::from_settings(&old), None);
        // the same settings again give the planet already made, not a new one
        let again = Source::from_settings(&s).unwrap();
        match (&src, &again) {
            (Source::Planet { planet: a, .. }, Source::Planet { planet: b, .. }) => assert!(Arc::ptr_eq(a, b)),
            _ => panic!("expected planet sources"),
        }
        assert_eq!(src, again);
    }

    #[test]
    fn a_planet_too_big_for_a_client_is_refused() {
        use crate::planet::Params;
        let with_passes = |passes: u16| Params { erosion_passes: passes, ..Params::default() };
        // the limits themselves are allowed; one more side, or one more pass, is too big
        assert!(!too_big_for_a_client([1024, 1024], &with_passes(50)));
        assert!(too_big_for_a_client([1025, 1], &with_passes(50)));
        assert!(too_big_for_a_client([1, 1025], &with_passes(12)));
        assert!(too_big_for_a_client([4, 3], &with_passes(51)));
        // and the settings give none (these are refused before any planet is made, so the
        // planet kept for the other tests stays as it is)
        let settings = |size: [i32; 2], passes: u16| {
            let params = serde_json::to_value(with_passes(passes)).unwrap();
            serde_json::json!({
                "atlas": { "tile": [0, 0] },
                "planet": { "seed": 7, "size": size, "version": crate::planet::VERSION, "params": params },
            })
        };
        assert_eq!(Source::from_settings(&settings([1025, 1], 12)), None);
        assert_eq!(Source::from_settings(&settings([4, 3], 51)), None);
    }

    #[test]
    fn a_place_footprint_is_in_place_and_nothing_else() {
        use crate::planet::{Params, PlaceShape, Planet};
        let mut p = Planet::new(7, [4, 3], Params::default()).unwrap();
        let place = PlaceShape {
            name: "yard".into(),
            tile: [1, 1],
            at: [0, 0, 0],
            lo: [-100, -100],
            hi: [100, 100],
            floor: -1,
            blend: 0,
            biome: "meadow".into(),
        };
        p.set_places(vec![place]).unwrap();
        let planet = Arc::new(p);
        let sky: Arc<dyn crate::planet::PlanetWeather> = Arc::new(crate::planet::Formula { planet: planet.clone() });
        let src = Source::Planet { planet, origin: [0, 0], sky };
        // the footprint is blocks 924..1124 east and 924..1124 south of the map's origin
        assert!(src.in_place(TILE, TILE));
        assert!(src.in_place(TILE - 100, TILE + 99));
        assert!(!src.in_place(TILE + 100, TILE));
        assert!(!src.in_place(0, 0));
        assert_eq!(src.at(TILE, TILE, 0), table().id("meadow").unwrap());
        // a map without a planet has no places
        assert!(!Source::One(0).in_place(TILE, TILE));
    }

    #[test]
    fn a_settlement_is_in_settlement_and_nothing_far_is() {
        use crate::planet::settlements::{self, plan};
        use crate::planet::{Formula, Params, PlanetWeather};
        let source = |permille: u16| {
            let planet = Arc::new(Planet::new(7, [200, 200], Params { settlement_permille: permille, ..Params::default() }).unwrap());
            let sky: Arc<dyn PlanetWeather> = Arc::new(Formula { planet: planet.clone() });
            Source::Planet { planet, origin: [0, 0], sky }
        };
        // not a planet: never
        assert!(!Source::One(0).in_settlement(TILE, TILE));
        assert!(!Source::Map { seed: 7, origin: [0, 0] }.in_settlement(TILE, TILE));
        // a planet with no settlements: never, even where a planet with them has one
        let on = source(1000);
        let Source::Planet { planet, .. } = &on else { unreachable!() };
        let tiles: Vec<[i32; 2]> = (0..20).flat_map(|b| (0..20).map(move |a| [5 + 10 * a, 10 + 9 * b])).collect();
        let (t, site) = tiles
            .iter()
            .find_map(|&t| plan(planet, t).first().cloned().map(|s| (t, s)))
            .expect("a tile with a site");
        let centre = [(site.min[0] + site.max[0]) / 2, (site.min[1] + site.max[1]) / 2];
        assert!(on.in_settlement(centre[0], centre[1]), "the site's centre");
        assert!(!source(0).in_settlement(centre[0], centre[1]));
        // a column a metre or so inside a tile's corner is in the margin no site reaches
        let corner = [t[0] * TILE - TILE / 2 + 1, t[1] * TILE - TILE / 2 + 1];
        assert!(!on.in_settlement(corner[0], corner[1]), "the margin at the corner of {t:?}");
        assert!(!settlements::in_settlement(planet, corner[0], corner[1]));
    }

    #[test]
    fn plants_are_steady_and_follow_the_density() {
        let t = table();
        let forest = t.id("forest").unwrap();
        let meadow = t.id("meadow").unwrap();
        let count = |b| (0..2000).filter(|k| plant(5, b, k % 50, k / 50).is_some()).count();
        assert_eq!(plant(5, forest, 3, 4), plant(5, forest, 3, 4));
        assert!(count(forest) > count(meadow) * 3, "{} forest vs {} meadow", count(forest), count(meadow));
        for k in 0..200 {
            if let Some(p) = plant(5, forest, k, 7) {
                assert!((0..CELL).contains(&p.at[0]) && (0..CELL).contains(&p.at[1]));
            }
        }
    }

    #[test]
    fn plant_is_unchanged_without_a_boost() {
        let t = table();
        for name in ["forest", "meadow", "desert", "tundra", "swamp"] {
            let b = t.id(name).unwrap();
            for k in 0..500 {
                assert_eq!(plant(9, b, k % 37, k / 37), plant_boosted(9, b, k % 37, k / 37, 1.0), "{name} {k}");
            }
        }
        // a boost of nothing roots nothing
        let forest = t.id("forest").unwrap();
        assert!((0..500).all(|k| plant_boosted(9, forest, k, 3, 0.0).is_none()));
    }

    #[test]
    fn banks_have_denser_trees() {
        // seed 7's planet has rivers; a bank is a dry column with fresh water on its probe grid
        let planet = Arc::new(Planet::new(7, [200, 200], Params::default()).unwrap());
        let sky: Arc<dyn PlanetWeather> = Arc::new(Formula { planet: planet.clone() });
        let src = Lookup { source: Some(Source::Planet { planet: planet.clone(), origin: [0, 0], sky }), paint: Vec::new() };
        let fresh = |x: i32, z: i32| planet.water_at(x, z).is_some_and(|w| w.kind != WaterKind::Sea);
        // the fresh water columns at the middles of the river cells (the ground's tests find them the same way)
        let c = i64::from(planet.cell);
        let water: Vec<[i32; 2]> = (0..planet.grid[1])
            .flat_map(|cy| (0..planet.grid[0]).map(move |cx| (cx, cy)))
            .filter(|&(cx, cy)| planet.is_river(cx, cy) && planet.lake_level(cx, cy).is_none())
            .map(|(cx, cy)| [(cx as i64 * c + c / 2 - 512) as i32, (cy as i64 * c + c / 2 - 512) as i32])
            .filter(|p| fresh(p[0], p[1]))
            .collect();
        assert!(!water.is_empty(), "a river on the test planet");
        // a dry column 8, 16 or 24 blocks from river water, on the probe grid, so its bank must show
        let steps: Vec<(i32, i32)> = (-3..=3).flat_map(|j| (-3..=3).map(move |i| (i, j))).filter(|&(i, j)| (i, j) != (0, 0) && i * i + j * j <= 9).collect();
        let bank = water
            .iter()
            .find_map(|q| steps.iter().map(|&(i, j)| [q[0] - 8 * i, q[1] - 8 * j]).find(|p| !fresh(p[0], p[1])))
            .expect("a dry column beside the river");
        let river = water[0];
        assert_eq!(bank_boost(&src, river[0], river[1]), 0.0, "the river itself");
        assert_eq!(bank_boost(&src, bank[0], bank[1]), BANK_BOOST, "a bank");
        // some dry column well away from every river has no boost at all
        let far = (0..8)
            .map(|k| {
                let (c, s) = ((k as f32 * std::f32::consts::FRAC_PI_4).cos(), (k as f32 * std::f32::consts::FRAC_PI_4).sin());
                [river[0] + (c * 64.0) as i32, river[1] + (s * 64.0) as i32]
            })
            .any(|p| !fresh(p[0], p[1]) && bank_boost(&src, p[0], p[1]) == 1.0);
        assert!(far, "no dry column away from the water is unboosted");
        // and the boost is what makes the denser trees. Meadow is used: forest's density is at the
        // cap already, so doubling it roots no more trees
        let meadow = table().id("meadow").unwrap();
        let count = |boost| (0..2000).filter(|k| plant_boosted(5, meadow, k % 50, k / 50, boost).is_some()).count();
        assert!(count(BANK_BOOST) * 2 > count(1.0) * 3, "{} banked vs {} plain", count(BANK_BOOST), count(1.0));
    }
}
