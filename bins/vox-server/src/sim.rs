//! The fire rules and the scheduler's core, as pure functions over a [`World`]: which blocks burn
//! and for how long, how fire spreads, goes out in rain and burns out, and the step that decides
//! one tick's changes. Nothing here touches the network or the server's state. The caller applies
//! the [`Change`]s it gets back (world blocks and states), so the same rules run on any server and
//! in tests. The design is docs/design/block-state.md sections 2 to 4.
//!
//! Every rule is integer arithmetic over the tick number and [`roll`]; no clock, no RNG, no float
//! (floats only come in at [`Env::from_air`]).

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use vox_art::grow::Species;
use vox_core::reaction::{Table, Where};
use vox_core::state::Kind;
use vox_core::world::{Cell, ChunkKey, World};

/// Wall-clock length of one sim tick. The clock only decides when a tick runs; the rules use the
/// tick number.
pub const TICK_MS: u64 = 500;
/// The longest a fire lasts, in ticks (16 minutes). A stored end is at most this far ahead, which
/// keeps the wrapping compare in [`ended`] reading the right way round.
pub const MAX_BURN_TICKS: u16 = 1920;
/// Most cells that may burn at once in one world. Ignition and spread refuse a new fire at this
/// count, which bounds the burning set and so its memory; `fire_cap` bounds the work per tick.
pub const MAX_BURNING: usize = 16_384;
/// A whole block's depth of snow, in 1/16 of a block: the most any block holds (`snow_hold`).
const SNOW_LAYER: u8 = 16;
/// A cell whose `Wet` is at least this (a quarter of a block) cannot catch fire, from a spread or a
/// lit match (docs/design/block-state.md §4). The default: `Rules` reads the shipped table's row.
pub const WET_NO_CATCH: u16 = 4;
/// A burning cell whose `Wet` reaches this (half a block) goes out, as if rain had put it out. The
/// default: `Rules` reads the shipped table's row.
pub const WET_OUT: u16 = 8;
/// The row of `data/reactions.json` that carries `WET_OUT` (`near` `self` `wet` minimum). Fire owns
/// the row: the reactions engine skips it (`reactions.rs`), and fire does the going out itself.
pub const WET_OUT_ROW: &str = "water_puts_out_fire";
/// The row that carries `WET_NO_CATCH`. The schema cannot say "prevent", so the row is a threshold
/// carrier: fire reads its `wet` minimum, the engine skips it, and its `then` is never run.
pub const WET_NO_CATCH_ROW: &str = "wet_blocks_fire";

/// The six faces, then the four above-diagonals: the cells fire can reach from a burning cell.
const REACH: [[i32; 3]; 10] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
    [1, 1, 0],
    [-1, 1, 0],
    [0, 1, 1],
    [0, 1, -1],
];
/// The six faces, for the water check.
const FACES: [[i32; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

/// One step of splitmix64's finaliser: a well-mixed 64-bit value from any 64-bit input.
pub(crate) fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A byte for (seed, tick, cell, salt). The same inputs always give the same byte, so every
/// server and every test rolls the same dice. The salt keeps the different rolls one tick makes
/// apart.
pub fn roll(seed: u32, tick: u64, cell: Cell, salt: u8) -> u8 {
    let mut h = mix(u64::from(seed));
    h = mix(h ^ tick);
    for c in cell {
        h = mix(h ^ (c as i64 as u64));
    }
    h = mix(h ^ u64::from(salt));
    (h >> 56) as u8
}

/// The weather at one chunk, in whole units so the rules stay integer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Env {
    /// tenths of a degree C
    pub temp_dc: i16,
    /// percent, 0 to 100
    pub humidity: u8,
    /// wind in dm/s, x then z
    pub wind_dms: [i16; 2],
    /// rain in tenths of mm/h
    pub rain_tenths: u16,
    /// snow is falling here
    pub snowing: bool,
}

impl Env {
    /// Fire's usual weather: 15 C, 30 % humidity, still air, no rain, no snow.
    pub fn dry() -> Env {
        Env { temp_dc: 150, humidity: 30, wind_dms: [0, 0], rain_tenths: 0, snowing: false }
    }

    /// The Env for air values: °C, relative humidity as 0 to 1, wind in m/s as (x, y, z), rain in
    /// mm/h. Each value is rounded and clamped. A NaN takes the dry value for its field, so one
    /// bad reading does not change the others. `snowing` is true when rain reaches the ground at
    /// 0.5 C or colder (rain that falls as snow); [`Air`] has no snow of its own, so this is the
    /// one place it is worked out. A NaN is never snowing.
    ///
    /// [`Air`]: vox_core::weather::Air
    pub fn from_air(temperature_c: f32, humidity01: f32, wind_ms: [f32; 3], rain_mmh: f32) -> Env {
        let dry = Env::dry();
        // a float `as` integer saturates at the integer's range, so these clamp without a branch
        let temp_dc = if temperature_c.is_nan() { dry.temp_dc } else { (temperature_c * 10.0).round() as i16 };
        let humidity = if humidity01.is_nan() {
            dry.humidity
        } else {
            (humidity01 * 100.0).round().clamp(0.0, 100.0) as u8
        };
        let wind = |v: f32| if v.is_nan() { 0 } else { (v * 10.0).round() as i16 };
        let rain_tenths = if rain_mmh.is_nan() { 0 } else { (rain_mmh * 10.0).round().max(0.0) as u16 };
        // wind_ms is (x, y, z) and fire only uses the ground plane
        let snowing = rain_mmh >= 0.3 && temperature_c <= 0.5;
        Env { temp_dc, humidity, wind_dms: [wind(wind_ms[0]), wind(wind_ms[2])], rain_tenths, snowing }
    }
}

/// What a burnt-out block becomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leaves {
    /// the block stays and gains `Char` 255
    Char,
    /// the block is removed (leaves burn away)
    Air,
}

/// How a block burns: its fire lasts `ticks` (plus a little, see [`ignition_value`]), it sets
/// its neighbours alight with a chance of `spread` out of 255, and it ends as `leaves`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Burn {
    pub ticks: u16,
    pub spread: u8,
    pub leaves: Leaves,
}

/// The block rules fire needs, read from the palette and `data/blocks.json`.
#[derive(Clone, Debug)]
pub struct Rules {
    /// index = block id (0 is air, always `None`)
    burn: Vec<Option<Burn>>,
    /// index = block id: a liquid's eighths (1 to 8, a source 8) and whether it is a source; None
    /// for every other block (`water_level`, `water_source`)
    liquid: Vec<Option<(u8, bool)>>,
    /// index = level: the id of `water_<level>`, 0 when the palette has none (`block_for_level`)
    // read by the water sweep (docs/design/water.md bead 3); tests read it before that
    #[cfg_attr(not(test), allow(dead_code))]
    flowing: [u16; 9],
    /// index = block id: liquid or flame (see `root_skips`)
    skip_root: Vec<bool>,
    /// index = block id: the top of the block in sixteenths, 0 for none (liquid, flame, air);
    /// read by `floor_top`. A shape gives its own top; a block with no shape is a full block.
    #[allow(dead_code)] // read by the falls (H7); until then only the tests read it
    floor: Vec<u8>,
    /// the hearth: its id, 0 when the palette has none. It never burns or spreads.
    pub fire_block: u16,
    /// grass and dirt: their ids, 0 when the palette has none. A plant that burns out on grass
    /// scorches it to dirt (see [`Fire::step`]).
    pub grass_block: u16,
    pub dirt_block: u16,
    /// index = block id: how much snow the block's top holds, in 1/16 of a block (0: none)
    snow: Vec<u8>,
    /// index = block id: how wet the block's top gets, in 1/16 of a block (`soak` times 16; 0: none)
    soak: Vec<u8>,
    /// index = block id: its tags from `data/blocks.json` (see `tags`); read by the reactions engine
    tags: Vec<Vec<String>>,
    /// fire's `Wet` thresholds: the constants, or the shipped table's values (`take_wet_thresholds`)
    wet_no_catch: u16,
    wet_out: u16,
}

impl Rules {
    /// The rules for a palette (`palette[i]` is block `i + 1`). `blocks_json` is `data/blocks.json`;
    /// when it is missing or doesn't parse, the built-in defaults are used (leaves, logs and planks
    /// burn; water is the block named "water").
    // the server builds its rules with `from_palette_with` (the packs' blocks are in them); this form
    // is the one the tests use, with no packs
    #[cfg(test)]
    pub fn from_palette(palette: &[String], blocks_json: Option<&str>) -> Rules {
        Rules::from_palette_with(palette, blocks_json, &[])
    }

    /// As [`Rules::from_palette`], with the block definitions of the packs a world opened: each
    /// is named `<pack>:<name>` (signed-packs.md section 7; `packs::Resolved::blocks`). They are
    /// read after the base file, so a base name keeps its own rules.
    pub fn from_palette_with(palette: &[String], blocks_json: Option<&str>, packs: &[serde_json::Value]) -> Rules {
        let parsed: Option<serde_json::Value> = blocks_json.and_then(|t| serde_json::from_str(t).ok());
        let base: &[serde_json::Value] = parsed
            .as_ref()
            .and_then(|v| v.get("blocks"))
            .and_then(|b| b.as_array())
            .map_or(&[], |a| a.as_slice());
        // the first entry with a name wins, as the palette's own reader takes it
        let mut by_name: HashMap<&str, &serde_json::Value> = HashMap::new();
        for b in base.iter().chain(packs) {
            if let Some(name) = b.get("name").and_then(|n| n.as_str()) {
                by_name.entry(name).or_insert(b);
            }
        }
        let mut burn = vec![None; palette.len() + 1];
        let mut liquid: Vec<Option<(u8, bool)>> = vec![None; palette.len() + 1];
        let mut flowing = [0u16; 9];
        let mut skip_root = vec![false; palette.len() + 1];
        let mut floor = vec![0u8; palette.len() + 1];
        let mut fire_block = 0;
        let mut grass_block = 0;
        let mut dirt_block = 0;
        let mut snow = vec![0u8; palette.len() + 1];
        let mut soak = vec![0u8; palette.len() + 1];
        let mut tags: Vec<Vec<String>> = vec![Vec::new(); palette.len() + 1];
        // the base names, for a variant's base (`shape::base_of_any`)
        let bases: Vec<String> = by_name.keys().map(|k| (*k).to_string()).collect();
        for (i, name) in palette.iter().enumerate() {
            let id = i + 1;
            // a variant of a shape family (`planks_stairs_n_bottom`) takes its base's rules, so
            // it burns, soaks and holds snow as its base does; a name in blocks.json is its own base
            let base = if by_name.contains_key(name.as_str()) {
                name.as_str()
            } else {
                vox_core::shape::base_of_any(name, &bases).unwrap_or(name.as_str())
            };
            let entry = by_name.get(base).copied();
            burn[id] = match entry.and_then(|e| e.get("burn")) {
                // a `burn` entry that doesn't read is no burn at all, not the default
                Some(b) => parse_burn(b),
                None => default_burn(base),
            };
            // a liquid with a `level` is flowing water of that many eighths; a liquid with none is a
            // source (docs/design/water.md, section 3)
            let level = entry.and_then(|e| e.get("level")).and_then(|l| l.as_u64()).and_then(|l| u8::try_from(l).ok()).filter(|l| (1..=8).contains(l));
            liquid[id] = match entry {
                Some(e) if e.get("liquid").and_then(|l| l.as_bool()).unwrap_or(false) => Some(match level {
                    Some(n) => (n, false),
                    None => (8, true),
                }),
                Some(_) => None,
                None => (base == "water").then_some((8, true)),
            };
            if let Some((n, false)) = liquid[id] {
                // the first block of a level wins: the base's, as the palette lists it first
                if flowing[usize::from(n)] == 0 {
                    flowing[usize::from(n)] = id as u16;
                }
            }
            // flame is read as the clients read it (`flame` in blocks.json), so the server and the
            // clients place the same plants
            let flame = entry.and_then(|e| e.get("flame")).and_then(|f| f.as_bool()).unwrap_or(false);
            skip_root[id] = liquid[id].is_some() || flame;
            // a liquid or a flame is no floor: a player falls through it (health.md, section c)
            floor[id] = if skip_root[id] {
                0
            } else {
                vox_core::shape::shape_of_name(name, &bases).map_or(16, |s| s.top16())
            };
            snow[id] = entry.and_then(|e| e.get("snow_hold")).and_then(parse_snow_hold).unwrap_or(0);
            soak[id] = entry.and_then(|e| e.get("soak")).and_then(parse_soak).unwrap_or(0);
            // the tags the file gives; `burnable` is implied by a burn (the file lists it too, but a
            // burn alone must make a block burnable, so a rule reading tags never misses one)
            let mut block_tags: Vec<String> = entry
                .and_then(|e| e.get("tags"))
                .and_then(|t| t.as_array())
                .map(|a| a.iter().filter_map(|t| t.as_str()).map(str::to_string).collect())
                .unwrap_or_default();
            if burn[id].is_some() && !block_tags.iter().any(|t| t == "burnable") {
                block_tags.push("burnable".to_string());
            }
            tags[id] = block_tags;
            if name == "fire" {
                fire_block = id as u16;
                burn[id] = None;
            }
            if name == "grass" {
                grass_block = id as u16;
            }
            if name == "dirt" {
                dirt_block = id as u16;
            }
        }
        Rules { burn, liquid, flowing, skip_root, floor, fire_block, grass_block, dirt_block, snow, soak, tags, wet_no_catch: WET_NO_CATCH, wet_out: WET_OUT }
    }

    /// Fire's `Wet` at which a cell cannot catch fire (`WET_NO_CATCH` unless the table says otherwise).
    pub fn wet_no_catch(&self) -> u16 {
        self.wet_no_catch
    }

    /// Fire's `Wet` at which a burning cell goes out (`WET_OUT` unless the table says otherwise).
    pub fn wet_out(&self) -> u16 {
        self.wet_out
    }

    /// Take the two thresholds from the fire rows of the reaction table. A row that is missing, or
    /// that does not check `self` for `wet`, keeps its constant, so a world with no such rows runs
    /// as before.
    pub fn take_wet_thresholds(&mut self, table: &Table) {
        if let Some(v) = wet_min(table, WET_OUT_ROW) {
            self.wet_out = v;
        }
        if let Some(v) = wet_min(table, WET_NO_CATCH_ROW) {
            self.wet_no_catch = v;
        }
    }

    /// How block `block` burns; `None` when it doesn't (air, stone, the hearth, anything unknown).
    pub fn burn(&self, block: u16) -> Option<Burn> {
        self.burn.get(usize::from(block)).copied().flatten()
    }

    /// Is `block` water? Water next to a block stops fire from reaching it. Flowing water counts too.
    pub fn is_water(&self, block: u16) -> bool {
        self.liquid(block).is_some()
    }

    /// The eighths `block` holds: 1 to 8 for flowing water, 8 for a source. None when it is not a liquid.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn water_level(&self, block: u16) -> Option<u8> {
        self.liquid(block).map(|(n, _)| n)
    }

    /// Is `block` a source (a liquid with no level, `water`)? A source never changes and feeds its neighbours.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn water_source(&self, block: u16) -> bool {
        self.liquid(block).is_some_and(|(_, source)| source)
    }

    /// The flowing block that holds `level` eighths (`water_1` to `water_8`). None when the palette has
    /// no such block, or the level is outside 1 to 8.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn block_for_level(&self, level: u8) -> Option<u16> {
        match self.flowing.get(usize::from(level)) {
            Some(&id) if id != 0 => Some(id),
            _ => None,
        }
    }

    /// May a player place `block` by hand? Anything that is not a liquid, and `water_8`: one cell of
    /// finite water. A source and the lower levels are for editors (docs/design/water.md, section 6).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn hand_water(&self, block: u16) -> bool {
        match self.liquid(block) {
            None => true,
            Some(_) => self.block_for_level(8) == Some(block),
        }
    }

    /// A block's liquid entry: its level and whether it is a source. None for a block that is not one.
    fn liquid(&self, block: u16) -> Option<(u8, bool)> {
        self.liquid.get(usize::from(block)).copied().flatten()
    }

    /// How much snow block `block` holds on its top, in 1/16 of a block (0 for none: air, and
    /// every block `data/blocks.json` gives no `snow_hold`).
    pub fn snow_hold(&self, block: u16) -> u8 {
        self.snow.get(usize::from(block)).copied().unwrap_or(0)
    }

    /// How wet rain can make block `block`'s top, in 1/16 of a block: its `soak` in
    /// `data/blocks.json` times 16, rounded. 0 for none (air, and blocks with no `soak`).
    pub fn soak_hold(&self, block: u16) -> u8 {
        self.soak.get(usize::from(block)).copied().unwrap_or(0)
    }

    /// The tags of block `block`: the file's `tags`, read by the base name, so a variant has its
    /// base's. `burnable` is added for any block with a burn. Empty for air and for a block the
    /// file does not name.
    pub fn tags(&self, block: u16) -> &[String] {
        match self.tags.get(usize::from(block)) {
            Some(t) => t.as_slice(),
            None => &[],
        }
    }

    /// How high block `block`'s floor is, in sixteenths of a block: the top of its shape (a full
    /// block is 16, a slab bottom 8). `None` for air, a liquid, a flame and an unknown id, which a
    /// player does not stand on (health.md, section c).
    #[allow(dead_code)] // the falls (H7) call this; until then only the tests do
    pub fn floor_top(&self, block: u16) -> Option<u8> {
        match self.floor.get(usize::from(block)).copied() {
            Some(0) | None => None,
            Some(top) => Some(top),
        }
    }

    /// The blocks a plant's root scan passes over: liquid and flame, as the clients' `top_root`
    /// passes them. A fire block on the ground does not take a plant away. Air is never passed
    /// over. Every flora call takes this one closure, so the server places the plants the clients draw.
    pub fn root_skips(&self) -> impl Fn(u16) -> bool + '_ {
        move |block| self.skip_root.get(usize::from(block)).copied().unwrap_or(false)
    }
}

/// A `burn` entry from `data/blocks.json`. Anything out of range or missing is `None`.
fn parse_burn(b: &serde_json::Value) -> Option<Burn> {
    let ticks = u16::try_from(b.get("ticks")?.as_u64()?).ok()?;
    if !(1..=MAX_BURN_TICKS).contains(&ticks) {
        return None;
    }
    let spread = u8::try_from(b.get("spread")?.as_u64()?).ok()?;
    let leaves = match b.get("leaves")?.as_str()? {
        "char" => Leaves::Char,
        "air" => Leaves::Air,
        _ => return None,
    };
    Some(Burn { ticks, spread, leaves })
}

/// A `snow_hold` from `data/blocks.json`: 0 to a whole block. Anything else is no hold at all.
fn parse_snow_hold(v: &serde_json::Value) -> Option<u8> {
    let n = u8::try_from(v.as_u64()?).ok()?;
    (n <= SNOW_LAYER).then_some(n)
}

/// A `soak` from `data/blocks.json`: a fraction from 0 to 1, read as a float and turned into
/// sixteenths here, so the rules only see integers. Anything else is no soak at all.
fn parse_soak(v: &serde_json::Value) -> Option<u8> {
    let s = v.as_f64()?;
    // NaN fails the range check too
    (0.0..=1.0).contains(&s).then(|| (s * f64::from(SNOW_LAYER)).round() as u8)
}

/// The burn of the blocks the world is built from, used when the palette file gives none.
fn default_burn(name: &str) -> Option<Burn> {
    match name {
        "leaves" => Some(Burn { ticks: 24, spread: 140, leaves: Leaves::Air }),
        "log" => Some(Burn { ticks: 120, spread: 60, leaves: Leaves::Char }),
        "planks" => Some(Burn { ticks: 90, spread: 90, leaves: Leaves::Char }),
        _ => None,
    }
}

/// One change to a world. The caller applies it: `Burning`/`Char`/`Clear` are states
/// (`World::set_state`), `Block` is a block (`World::set`, which clears the cell's states).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// the fire there ends at this value (see [`Kind::Burning`])
    Burning { cell: Cell, value: u16 },
    /// the char at this cell
    Char { cell: Cell, value: u8 },
    /// the block at this cell
    Block { cell: Cell, block: u16 },
    /// remove the `Burning` state only
    Clear { cell: Cell },
    /// the char at a grown plant's anchor (the ground block under its root): 255 when it burns out,
    /// 128 when rain puts it out. A scorched anchor (grass turned to dirt) gets 255 too.
    PlantChar { cell: Cell, value: u8 },
}

/// How a grown plant burns, by its species. Trees burn longest and spread furthest; a snag (a dead
/// tree) burns hot and short; shrubs and ground cover burn fast and spread little. Cacti, seaweed,
/// coral, crystals and glow bulbs do not burn (`None`).
pub fn plant_burn(species: Species) -> Option<Burn> {
    let tree = Burn { ticks: 120, spread: 100, leaves: Leaves::Char };
    match species {
        Species::Oak | Species::Birch | Species::Acacia | Species::SwampTree | Species::AutumnMaple | Species::Pine | Species::SnowPine | Species::Palm => {
            Some(tree)
        }
        Species::Snag => Some(Burn { ticks: 80, spread: 90, leaves: Leaves::Char }),
        Species::Shrub => Some(Burn { ticks: 40, spread: 120, leaves: Leaves::Char }),
        Species::GrassTuft | Species::Flower | Species::Fern | Species::BeachGrass => Some(Burn { ticks: 20, spread: 160, leaves: Leaves::Char }),
        Species::Cactus | Species::Kelp | Species::Coral | Species::Seagrass | Species::CrystalSpire | Species::GlowBulb => None,
    }
}

/// The fires in a world. `burning` maps each block cell to the account that lit it (`None` for
/// fire lit by nobody in particular); `plants` does the same for grown plants, keyed by anchor.
/// The world holds the end tick of each.
#[derive(Clone, Debug, Default)]
pub struct Fire {
    burning: BTreeMap<Cell, Option<u64>>,
    plants: BTreeMap<Cell, Option<u64>>,
    /// the last `step`'s burnouts that turned a block to air, with the igniter (`take_burnt_air`).
    /// `step` forgets the cells, so the igniter has to be kept here for the world to charge it.
    burnt_air: Vec<(Cell, Option<u64>)>,
}

/// Whether a stored `Burning` value has passed by `tick`: the wrapping difference is at most 0.
/// A stored end is never more than [`MAX_BURN_TICKS`] ahead, so the difference reads the right way.
fn ended(value: u16, tick: u64) -> bool {
    (value.wrapping_sub(tick as u16) as i16) <= 0
}

/// The stored `Burning` value for a fire that starts at `tick` in `cell`: the end tick, capped,
/// as the low 16 bits, with 0 mapped to 1 (0 means no state).
fn ignition_value(tick: u64, burn: Burn, seed: u32, cell: Cell) -> u16 {
    let ticks = u64::from(burn.ticks);
    let extra = u64::from(roll(seed, tick, cell, 1)) % (ticks / 4 + 1);
    let end = (tick + ticks + extra).min(tick + u64::from(MAX_BURN_TICKS));
    match (end & 0xFFFF) as u16 {
        0 => 1,
        v => v,
    }
}

/// The burn of the block at `cell` when fire can take it: a burnable block that is not burnt
/// out. A block with `Char` above 0 (a log or plank fire has gone through) does not catch again.
fn burnable(world: &World, rules: &Rules, cell: Cell) -> Option<Burn> {
    if world.state(cell, Kind::Char) > 0 || world.state(cell, Kind::Wet) >= rules.wet_no_catch() {
        return None;
    }
    rules.burn(world.get(cell))
}

/// The `wet` minimum of row `id`'s `near` check, when the row checks `self` for `wet`; `None`
/// otherwise (no such row, or another check).
pub fn wet_min(table: &Table, id: &str) -> Option<u16> {
    let row = table.rows.iter().find(|r| r.id == id)?;
    let s = row.near.pred.state?;
    (s.kind == Kind::Wet && row.near.at == Where::SelfCell).then_some(s.min)
}

/// Is `id` a row that fire owns (its `WET_*` rows)? The reactions engine skips these.
pub fn owns_row(id: &str) -> bool {
    id == WET_OUT_ROW || id == WET_NO_CATCH_ROW
}

/// The cell at `c` moved by `d`.
fn offset(c: Cell, d: [i32; 3]) -> Cell {
    [c[0] + d[0], c[1] + d[1], c[2] + d[2]]
}

/// Temperature factor in 16ths: 8 (half) at -10 C, rising linearly to 24 (one and a half) at 35 C.
fn temp_factor(temp_dc: i16) -> u64 {
    let t = i32::from(temp_dc).clamp(-100, 350);
    (8 + ((t + 100) * 16) / 450) as u64
}

/// Wind factor in 16ths for a spread along (dx, dz): 24 downwind, 10 upwind, 16 sideways.
/// The dot product is in dm/s, so 20 is 2 m/s.
fn wind_factor(wind: [i16; 2], dx: i32, dz: i32) -> u64 {
    let along = i32::from(wind[0]) * dx + i32::from(wind[1]) * dz;
    if along > 20 {
        24
    } else if along < -20 {
        10
    } else {
        16
    }
}

impl Fire {
    pub fn new() -> Fire {
        Fire::default()
    }

    /// Record `cell` as burning, lit by `account`, without changing the world. Used when a world
    /// loads: its `Burning` states are the fires, and each is woken here.
    pub fn wake(&mut self, cell: Cell, account: Option<u64>) {
        self.burning.insert(cell, account);
    }

    /// Stop tracking `cell` (a block, or a plant's anchor). The caller clears its state.
    pub fn forget(&mut self, cell: Cell) {
        self.burning.remove(&cell);
        self.plants.remove(&cell);
    }

    /// The burnouts of the last `step` that turned a block to air, each with the account that lit
    /// it (None for fire lit by nobody). The world charges that account for the block it lost. Taken
    /// once: a second call returns nothing.
    pub fn take_burnt_air(&mut self) -> Vec<(Cell, Option<u64>)> {
        std::mem::take(&mut self.burnt_air)
    }

    /// How many things are burning, blocks and plants (the tests count them; the server only asks
    /// `is_empty`).
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.total()
    }

    /// The burning blocks and plants, together: what [`MAX_BURNING`] bounds.
    fn total(&self) -> usize {
        self.burning.len() + self.plants.len()
    }

    pub fn is_empty(&self) -> bool {
        self.burning.is_empty() && self.plants.is_empty()
    }

    /// Is `cell` burning?
    #[cfg(test)]
    pub fn contains(&self, cell: Cell) -> bool {
        self.burning.contains_key(&cell)
    }

    /// Light `cell` if it holds a burnable block that isn't burning. Returns the change to apply,
    /// and records the fire. Refused when the burning set is full (`MAX_BURNING`).
    pub fn ignite(&mut self, cell: Cell, account: Option<u64>, world: &World, rules: &Rules, tick: u64, seed: u32) -> Option<Change> {
        if self.burning.contains_key(&cell) || self.total() >= MAX_BURNING {
            return None;
        }
        let burn = burnable(world, rules, cell)?;
        self.burning.insert(cell, account);
        Some(Change::Burning { cell, value: ignition_value(tick, burn, seed, cell) })
    }

    /// One tick of fire. Every decision reads the world and the burning sets as they were at the
    /// start of the tick, so the order cells are looked at does not change the result; the
    /// changes are returned in a fixed order (burnouts, rain, new fires), each in cell order.
    ///
    /// A grown plant burns like a block, keyed by its anchor (the ground block under its root).
    /// `plants_near(cell)` gives the plants with a block cell within one of `cell` (with their
    /// burn; `None` for one that does not burn). `plant_cells(anchor)` gives a burning plant's burn
    /// and its block cells in cell order, or `None` when there is no such plant now. A plant ends as
    /// `PlantChar` 255 on its anchor, and rain puts it out as 128. A plant that burns out on grass
    /// that may burn turns the grass to dirt, charred, as well (see [`scorches`]).
    ///
    /// `env` gives the weather of a chunk (asked once per chunk per call). `exposed` says whether
    /// rain can reach a cell (see [`exposed_in`]); it is asked only when it rains, and only for the
    /// burning cells that roll this tick. At most `cap` burning things roll per tick: the blocks
    /// first, then the plants, in one rotating window. Burnouts are not capped: every fire ends at
    /// its end tick. `may_burn(cell, igniter)` is the plot check: fire never enters a cell its
    /// igniter cannot build in (a plant is checked at its anchor).
    ///
    /// Cost: the first two phases visit every burning cell, so a tick costs O(burning) whatever
    /// `cap` is; only the spread (phase 3) is capped.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        world: &World,
        rules: &Rules,
        tick: u64,
        seed: u32,
        cap: usize,
        env: &mut dyn FnMut(ChunkKey) -> Env,
        exposed: &mut dyn FnMut(Cell) -> bool,
        may_burn: &dyn Fn(Cell, Option<u64>) -> bool,
        plants_near: &mut dyn FnMut(Cell) -> Vec<(Cell, Option<Burn>)>,
        plant_cells: &mut dyn FnMut(Cell) -> Option<(Burn, Arc<[Cell]>)>,
    ) -> Vec<Change> {
        // 1. Cells the world no longer holds as burning (cleared or replaced) are dropped without
        //    a change; the rest are sorted into still burning and ended. Plants are the same, keyed
        //    by anchor: an anchor whose state is gone (an edit clears it) is dropped.
        let mut dropped = Vec::new();
        let mut lit: Vec<(Cell, Burn, bool)> = Vec::new();
        for &cell in self.burning.keys() {
            let value = world.state(cell, Kind::Burning);
            match rules.burn(world.get(cell)) {
                Some(burn) if value != 0 => lit.push((cell, burn, ended(value, tick))),
                _ => dropped.push(cell),
            }
        }
        for cell in dropped {
            self.burning.remove(&cell);
        }
        let mut plant_lit: Vec<(Cell, bool)> = Vec::new();
        let mut plant_dropped = Vec::new();
        for &anchor in self.plants.keys() {
            match world.state(anchor, Kind::Burning) {
                0 => plant_dropped.push(anchor),
                value => plant_lit.push((anchor, ended(value, tick))),
            }
        }
        for anchor in plant_dropped {
            self.plants.remove(&anchor);
        }

        // 2. Burnouts, for every cell whose end has passed.
        let mut out = Vec::new();
        self.burnt_air.clear();
        let mut ended_cells = Vec::new();
        let mut ended_plants = Vec::new();
        let mut spreading: Vec<(Cell, Burn)> = Vec::new();
        for &(cell, burn, done) in &lit {
            if !done {
                spreading.push((cell, burn));
                continue;
            }
            ended_cells.push(cell);
            match burn.leaves {
                Leaves::Air => {
                    out.push(Change::Block { cell, block: 0 });
                    self.burnt_air.push((cell, self.burning.get(&cell).copied().flatten()));
                }
                Leaves::Char => {
                    out.push(Change::Clear { cell });
                    out.push(Change::Char { cell, value: 255 });
                }
            }
        }
        let mut plant_spreading: Vec<Cell> = Vec::new();
        for &(anchor, done) in &plant_lit {
            if !done {
                plant_spreading.push(anchor);
                continue;
            }
            ended_plants.push(anchor);
            out.push(Change::Clear { cell: anchor });
            // the block change comes before the states: a block change clears the cell's states
            let account = self.plants.get(&anchor).copied().flatten();
            if scorches(world, rules, may_burn, anchor, account) {
                out.push(Change::Block { cell: anchor, block: rules.dirt_block });
                out.push(Change::Char { cell: anchor, value: 255 });
            }
            out.push(Change::PlantChar { cell: anchor, value: 255 });
        }

        // 3. Spread and rain, for at most `cap` burning things, rotating through the list (the
        //    blocks, then the plants) so every one gets its turn. The window is picked before
        //    anything is decided.
        let blocks = spreading.len();
        let n = blocks + plant_spreading.len();
        let mut picked: Vec<usize> = if n <= cap {
            (0..n).collect()
        } else {
            let start = (tick as usize).wrapping_mul(cap) % n;
            (0..cap).map(|i| (start + i) % n).collect()
        };
        picked.sort_unstable();

        let mut env_cache: HashMap<ChunkKey, Env> = HashMap::new();
        let mut rained = Vec::new();
        let mut rained_plants = Vec::new();
        let mut rain_changes = Vec::new();
        // the fires that start this tick, applied together at the end
        let mut kindled = Kindled::default();
        let dice = Dice { world, rules, seed, tick, may_burn };
        for &i in &picked {
            if i < blocks {
                let (cell, burn) = spreading[i];
                let account = self.burning.get(&cell).copied().flatten();
                let key = ChunkKey::of(cell);
                let e = *env_cache.entry(key).or_insert_with(|| env(key));

                // wet enough goes out without a roll; otherwise the column scan happens only when it
                // rains, so dry weather never asks `exposed`
                let soaked = world.state(cell, Kind::Wet) >= rules.wet_out();
                if soaked || (e.rain_tenths >= 5 && exposed(cell) && roll(seed, tick, cell, 2) < 80) {
                    rained.push(cell);
                    rain_changes.push(Change::Clear { cell });
                    rain_changes.push(Change::Char { cell, value: 128 });
                    continue;
                }
                self.spread_from(&dice, &mut kindled, plants_near, &[cell], burn.spread, account, e);
            } else {
                let anchor = plant_spreading[i - blocks];
                let key = ChunkKey::of(anchor);
                let e = *env_cache.entry(key).or_insert_with(|| env(key));

                // rain reaches the root, the cell above the anchor; a soaked anchor goes out as well
                let soaked = world.state(anchor, Kind::Wet) >= rules.wet_out();
                if soaked || (e.rain_tenths >= 5 && exposed(offset(anchor, [0, 1, 0])) && roll(seed, tick, anchor, 2) < 80) {
                    rained_plants.push(anchor);
                    rain_changes.push(Change::Clear { cell: anchor });
                    rain_changes.push(Change::PlantChar { cell: anchor, value: 128 });
                    continue;
                }
                let Some((burn, cells)) = plant_cells(anchor) else {
                    continue;
                };
                if cells.is_empty() {
                    continue;
                }
                let account = self.plants.get(&anchor).copied().flatten();
                // six of its cells at most, picked by roll: a crown is thousands of cells, and a
                // plant's spread is no stronger for more of them
                let origins: Vec<Cell> = (0..cells.len().min(6))
                    .map(|k| cells[usize::from(roll(seed, tick, anchor, 20 + k as u8)) % cells.len()])
                    .collect();
                self.spread_from(&dice, &mut kindled, plants_near, &origins, burn.spread, account, e);
            }
        }

        // 4. Apply: the fires that rained out or ended leave the burning sets, the new ones join.
        out.extend(rain_changes);
        for (&cell, &(_, value)) in kindled.blocks.iter().chain(kindled.plants.iter()) {
            out.push(Change::Burning { cell, value });
        }
        for cell in ended_cells.iter().chain(rained.iter()) {
            self.burning.remove(cell);
        }
        for anchor in ended_plants.iter().chain(rained_plants.iter()) {
            self.plants.remove(anchor);
        }
        for (&cell, &(account, _)) in &kindled.blocks {
            self.burning.insert(cell, account);
        }
        for (&cell, &(account, _)) in &kindled.plants {
            self.plants.insert(cell, account);
        }
        out
    }

    /// The spread from one burning source: a block (`origins` is its cell) or a plant (`origins`
    /// are six of its cells). Each origin tries its reach in a rolled order and wraps through all
    /// ten, as it always has; the source lights at most two fires in all, counted over its origins.
    /// `spread` is the source's own spread. A block that catches takes that chance; a plant that
    /// catches takes its own spread (the plant's `Burn` from `plants_near`).
    #[allow(clippy::too_many_arguments)]
    fn spread_from(
        &self,
        dice: &Dice,
        kindled: &mut Kindled,
        plants_near: &mut dyn FnMut(Cell) -> Vec<(Cell, Option<Burn>)>,
        origins: &[Cell],
        spread: u8,
        account: Option<u64>,
        e: Env,
    ) {
        let f = temp_factor(e.temp_dc);
        // h = 1 + humidity/50, kept as (50 + humidity) and divided in at the end
        let humid = 50 + u64::from(e.humidity.min(100));
        let mut lit_now = 0;
        'origins: for &origin in origins {
            let start = usize::from(roll(dice.seed, dice.tick, origin, 13)) % REACH.len();
            for j in 0..REACH.len() {
                let k = (start + j) % REACH.len();
                let d = REACH[k];
                // the burning set is full: no new fire (kindled ones count too)
                if lit_now == 2 || self.total() + kindled.total() >= MAX_BURNING {
                    break 'origins;
                }
                let nb = offset(origin, d);
                // salts 3..=12, one per reach entry, so each neighbour rolls its own dice
                let salt = 3 + k as u8;
                let g = wind_factor(e.wind_dms, d[0], d[2]);
                // chance out of 255: spread * f/16 * g/16 / ((50 + humidity)/50)
                let chance = |s: u8| (u64::from(s) * f * g * 50 / (256 * humid)).min(255);

                if !self.burning.contains_key(&nb)
                    && !kindled.blocks.contains_key(&nb)
                    && let Some(nb_burn) = burnable(dice.world, dice.rules, nb)
                    && !water_next_to(dice.world, dice.rules, nb)
                    && (dice.may_burn)(nb, account)
                    && u64::from(roll(dice.seed, dice.tick, nb, salt)) < chance(spread)
                {
                    kindled.blocks.insert(nb, (account, ignition_value(dice.tick, nb_burn, dice.seed, nb)));
                    lit_now += 1;
                }

                for (anchor, plant_burn) in plants_near(nb) {
                    let Some(pb) = plant_burn else { continue };
                    // the cap is checked again for each plant: a block may have taken the last place
                    if lit_now == 2 || self.total() + kindled.total() >= MAX_BURNING {
                        break;
                    }
                    // a plant already burning or charred is not ignitable
                    if self.plants.contains_key(&anchor)
                        || kindled.plants.contains_key(&anchor)
                        || dice.world.state(anchor, Kind::Burning) != 0
                        || dice.world.state(anchor, Kind::PlantChar) != 0
                        || dice.world.state(anchor, Kind::Wet) >= dice.rules.wet_no_catch()
                    {
                        continue;
                    }
                    if water_next_to(dice.world, dice.rules, anchor) || !(dice.may_burn)(anchor, account) {
                        continue;
                    }
                    if u64::from(roll(dice.seed, dice.tick, anchor, salt)) < chance(pb.spread) {
                        kindled.plants.insert(anchor, (account, ignition_value(dice.tick, pb, dice.seed, anchor)));
                        lit_now += 1;
                    }
                }
            }
        }
    }

    /// Light the grown plant whose anchor is `anchor`, lit by `account`, as a fire that burns for
    /// `burn` (see [`plant_burn`]). Returns the change to apply. Refused when it is already
    /// burning, charred (`PlantChar` above 0), or the set is full.
    // Why: the callers sit in world.rs, outside this file, and `Fire` keeps neither the tick nor the
    // seed, so a struct for them would change those callers too. Eight arguments read clearly here.
    #[allow(clippy::too_many_arguments)]
    pub fn ignite_plant(&mut self, anchor: Cell, account: Option<u64>, world: &World, rules: &Rules, burn: Burn, tick: u64, seed: u32) -> Option<Change> {
        if self.plants.contains_key(&anchor)
            || self.total() >= MAX_BURNING
            || world.get(anchor) == 0
            || world.state(anchor, Kind::PlantChar) != 0
            || world.state(anchor, Kind::Burning) != 0
            || world.state(anchor, Kind::Wet) >= rules.wet_no_catch()
        {
            return None;
        }
        self.plants.insert(anchor, account);
        Some(Change::Burning { cell: anchor, value: ignition_value(tick, burn, seed, anchor) })
    }

    /// Record the plant at `anchor` as burning, lit by `account`, without changing the world. Used
    /// when a world loads: its `Burning` state on a plant's anchor is the fire, and it is woken here.
    pub fn wake_plant(&mut self, anchor: Cell, account: Option<u64>) {
        self.plants.insert(anchor, account);
    }
}

/// What one tick's spread reads: the world, the rules, the tick's dice and the plot check.
struct Dice<'a> {
    world: &'a World,
    rules: &'a Rules,
    seed: u32,
    tick: u64,
    may_burn: &'a dyn Fn(Cell, Option<u64>) -> bool,
}

/// Does a plant that burns out on `anchor` scorch its ground? Only grass that the plot rule lets
/// burn does: a claimed plot keeps its grass, as its plants and blocks are kept.
fn scorches(world: &World, rules: &Rules, may_burn: &dyn Fn(Cell, Option<u64>) -> bool, anchor: Cell, account: Option<u64>) -> bool {
    rules.grass_block != 0 && rules.dirt_block != 0 && world.get(anchor) == rules.grass_block && may_burn(anchor, account)
}

/// The fires one tick starts, by cell: the igniter's account and the stored end value. Blocks and
/// plants are kept apart: they are different maps in [`Fire`].
#[derive(Default)]
struct Kindled {
    blocks: BTreeMap<Cell, (Option<u64>, u16)>,
    plants: BTreeMap<Cell, (Option<u64>, u16)>,
}

impl Kindled {
    fn total(&self) -> usize {
        self.blocks.len() + self.plants.len()
    }
}

/// Is a water block on a face of `cell`? Water next to a cell sets its spread to 0.
fn water_next_to(world: &World, rules: &Rules, cell: Cell) -> bool {
    FACES.iter().any(|face| rules.is_water(world.get(offset(cell, *face))))
}

/// Whether rain can reach `cell`: true when no solid block is above it in its column, up to the
/// top of the world. The highest solid block is exposed (`y >= top`), since nothing is above it. `cache` holds each column's highest solid y, so a tick that asks
/// about many cells in one column scans it once; the caller clears the cache every tick, since
/// edits change the columns. A column with no solid block at all is exposed everywhere.
pub fn exposed_in(world: &World, cell: Cell, cache: &mut HashMap<(i32, i32), i32>) -> bool {
    let top = *cache.entry((cell[0], cell[2])).or_insert_with(|| top_solid(world, cell[0], cell[2]).unwrap_or(i32::MIN));
    // the highest solid block itself is exposed: nothing is above it
    cell[1] >= top
}

/// The height of the highest solid block in column `(x, z)` within the world's bounds. Chunks the
/// world does not hold, or holds empty, are skipped a whole chunk at a time (as `top_block` in
/// `vox-core::terrain` does): a planet tile is 8192 blocks tall, and a cell-by-cell scan of it is
/// about 8000 lookups per column.
fn top_solid(world: &World, x: i32, z: i32) -> Option<i32> {
    let b = world.bounds;
    let ch = vox_core::world::CHUNK;
    let mut y = b.hi[1] - 1;
    while y >= b.lo[1] {
        if world.chunk(ChunkKey::of([x, y, z])).is_none_or(|k| k.is_empty()) {
            // down to the top of the chunk below
            y = y.div_euclid(ch) * ch - 1;
            continue;
        }
        if world.solid([x, y, z]) {
            return Some(y);
        }
        y -= 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use vox_core::palette_names;
    use vox_core::world::Bounds;

    const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));
    const SEED: u32 = 7;

    fn palette() -> Vec<String> {
        palette_names(BLOCKS).unwrap()
    }

    fn id(name: &str) -> u16 {
        (palette().iter().position(|n| n == name).unwrap() + 1) as u16
    }

    fn rules() -> Rules {
        Rules::from_palette(&palette(), Some(BLOCKS))
    }

    #[test]
    fn tags_come_from_the_file_and_variants_inherit_them() {
        let names = vox_core::palette_names_with(BLOCKS, SHAPES).unwrap();
        let at = |n: &str| (names.iter().position(|x| x == n).unwrap() + 1) as u16;
        let r = Rules::from_palette(&names, Some(BLOCKS));
        let has = |b: u16, t: &str| r.tags(b).iter().any(|x| x == t);
        assert!(has(at("planks"), "burnable"));
        assert!(has(at("planks_stairs_n_bottom"), "burnable"), "a stair takes its base's tags");
        assert!(!has(at("stone"), "burnable"), "stone does not burn");
        assert!(has(at("magma"), "heat"));
        assert!(has(at("water"), "liquid") && has(at("water"), "conducts"));
        assert!(has(at("snow"), "cold") && has(at("ice"), "cold") && has(at("dense_ice"), "cold"));
        assert!(has(at("iron_block"), "metal") && has(at("wire"), "conducts"));
        assert!(r.tags(0).is_empty(), "air has no tags");
    }

    #[test]
    fn burn_implies_burnable_without_the_tag() {
        let json = r#"{"blocks":[{"name":"x","top":"x","burn":{"ticks":30,"spread":50,"leaves":"char"}}]}"#;
        let r = Rules::from_palette(&["x".to_string()], Some(json));
        assert_eq!(r.tags(1), &["burnable".to_string()][..]);
    }

    const SHAPES: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/shapes.json"));

    #[test]
    fn health_floor_is_a_full_block_or_a_shapes_top() {
        let names = vox_core::palette_names_with(BLOCKS, SHAPES).unwrap();
        let at = |n: &str| (names.iter().position(|x| x == n).unwrap() + 1) as u16;
        let r = Rules::from_palette(&names, Some(BLOCKS));
        assert_eq!(r.floor_top(at("stone")), Some(16));
        assert_eq!(r.floor_top(at("planks_slab_bottom")), Some(8));
        assert_eq!(r.floor_top(at("water")), None, "a liquid is no floor");
        assert_eq!(r.floor_top(at("fire")), None, "a flame is no floor");
        assert_eq!(r.floor_top(0), None, "air is no floor");
        assert_eq!(r.floor_top(60_000), None, "an unknown id is no floor");
    }

    #[test]
    fn a_planks_stair_burns_as_planks_does() {
        // the palette a world uses: the bases, then their shape variants (block-catalogue.md, section 7)
        let names = vox_core::palette_names_with(BLOCKS, SHAPES).unwrap();
        let at = |n: &str| (names.iter().position(|x| x == n).unwrap() + 1) as u16;
        let r = Rules::from_palette(&names, Some(BLOCKS));
        let planks = r.burn(at("planks"));
        assert!(planks.is_some(), "planks burn");
        assert_eq!(r.burn(at("planks_stairs_n_bottom")), planks);
        assert_eq!(r.burn(at("planks_slab_top")), planks);
        assert_eq!(r.burn(at("stone_stairs_e_top")), None, "stone does not burn");
        // holds and soaks come from the base too
        assert!(r.soak_hold(at("stone")) > 0, "stone soaks in blocks.json");
        assert_eq!(r.soak_hold(at("stone_slab_bottom")), r.soak_hold(at("stone")));
        assert_eq!(r.snow_hold(at("birch_planks_slab_bottom")), r.snow_hold(at("birch_planks")));
    }

    fn new_world() -> World {
        World::new(Bounds::default(), palette().len() as u16)
    }

    fn allow(_: Cell, _: Option<u64>) -> bool {
        true
    }

    /// Put the changes into the world the way the server will. Returns how many state changes
    /// the world refused (a chunk at its state cap); the others are made.
    fn apply(world: &mut World, changes: &[Change]) -> usize {
        let mut refused = 0;
        for ch in changes {
            let made = match *ch {
                Change::Burning { cell, value } => world.set_state(cell, Kind::Burning, value),
                Change::Char { cell, value } => world.set_state(cell, Kind::Char, u16::from(value)),
                Change::Block { cell, block } => {
                    world.set(cell, block);
                    Ok(())
                }
                Change::Clear { cell } => world.set_state(cell, Kind::Burning, 0),
                Change::PlantChar { cell, value } => world.set_state(cell, Kind::PlantChar, u16::from(value)),
            };
            if made.is_err() {
                refused += 1;
            }
        }
        refused
    }

    /// One tick: decide, then apply.
    #[allow(clippy::too_many_arguments)]
    fn tick_once(
        world: &mut World,
        fire: &mut Fire,
        rules: &Rules,
        tick: u64,
        seed: u32,
        env: Env,
        exposed: &dyn Fn(Cell) -> bool,
        may_burn: &dyn Fn(Cell, Option<u64>) -> bool,
    ) -> Vec<Change> {
        let changes = fire.step(world, rules, tick, seed, 256, &mut |_: ChunkKey| env, &mut |c: Cell| exposed(c), may_burn, &mut |_: Cell| Vec::new(), &mut |_: Cell| None);
        apply(world, &changes);
        changes
    }

    /// A row of `n` planks along x at y 10, z 0.
    fn line(n: i32) -> (World, Rules) {
        let mut world = new_world();
        let planks = id("planks");
        for x in 0..n {
            world.set([x, 10, 0], planks);
        }
        (world, rules())
    }

    /// Light the row at `start` and run `ticks` ticks in `env`. Returns the first tick each plank
    /// x in 0..n burns (`None` when it never does). `water` puts a water block in the world.
    #[allow(clippy::too_many_arguments)]
    fn line_run(seed: u32, env: Env, start: i32, n: i32, ticks: u64, water: Option<Cell>, may: &dyn Fn(Cell, Option<u64>) -> bool) -> Vec<Option<u64>> {
        let (mut world, rules) = line(n);
        if let Some(w) = water {
            world.set(w, id("water"));
        }
        let mut fire = Fire::new();
        let lit = fire.ignite([start, 10, 0], None, &world, &rules, 0, seed).unwrap();
        apply(&mut world, &[lit]);
        let mut first: Vec<Option<u64>> = vec![None; n as usize];
        first[start as usize] = Some(0);
        for tick in 1..=ticks {
            for ch in tick_once(&mut world, &mut fire, &rules, tick, seed, env, &|_: Cell| true, may) {
                let Change::Burning { cell, .. } = ch else {
                    continue;
                };
                if cell[1] != 10 || cell[2] != 0 {
                    continue;
                }
                let Some(slot) = usize::try_from(cell[0]).ok().and_then(|x| first.get_mut(x)) else {
                    continue;
                };
                if slot.is_none() {
                    *slot = Some(tick);
                }
            }
        }
        first
    }

    #[test]
    fn roll_is_stable_and_salted() {
        // golden values: a change here changes every fire in every world
        let got = [roll(1, 2, [3, 4, 5], 6), roll(7, 600, [-1, 0, 40], 2), roll(0, 0, [0, 0, 0], 0)];
        eprintln!("roll golden: {got:?}");
        assert_eq!(got, GOLDEN_ROLL);
        let salts: std::collections::HashSet<u8> = (0..16).map(|s| roll(1, 2, [3, 4, 5], s)).collect();
        assert!(salts.len() > 1, "every salt rolled the same");
    }

    const GOLDEN_ROLL: [u8; 3] = [188, 132, 203];

    #[test]
    fn env_from_air_clamps_and_takes_dry_for_nan() {
        assert_eq!(
            Env::from_air(-40.0, 0.5, [3.0, 9.0, -2.0], 2.5),
            Env { temp_dc: -400, humidity: 50, wind_dms: [30, -20], rain_tenths: 25, snowing: true }
        );
        assert_eq!(Env::from_air(f32::NAN, f32::NAN, [f32::NAN, 0.0, f32::NAN], f32::NAN), Env::dry());
        let e = Env::from_air(1.0e6, 3.0, [0.0, 0.0, 1.0e6], -4.0);
        assert_eq!(e.temp_dc, i16::MAX);
        assert_eq!(e.humidity, 100);
        assert_eq!(e.wind_dms, [0, i16::MAX]);
        assert_eq!(e.rain_tenths, 0);
        // rain that is too light, or falls on warm air, is not snow
        assert!(!Env::from_air(-5.0, 0.5, [0.0; 3], 0.2).snowing);
        assert!(!Env::from_air(5.0, 0.5, [0.0; 3], 2.5).snowing);
        assert!(Env::from_air(0.5, 0.5, [0.0; 3], 0.3).snowing);
    }

    #[test]
    fn snow_holds_come_from_the_palette() {
        let rules = rules();
        assert_eq!(rules.snow_hold(id("leaves")), 10);
        // snow is a state on leaves (and plant roots) only: ground snow is the weather's field
        assert_eq!(rules.snow_hold(id("log")), 0);
        assert_eq!(rules.snow_hold(id("stone")), 0);
        assert_eq!(rules.snow_hold(id("glass")), 0, "a block with no hold listed holds none");
        assert_eq!(rules.snow_hold(0), 0, "air holds none");
        assert_eq!(Rules::from_palette(&palette(), None).snow_hold(id("leaves")), 0, "no file, no holds");
        // a hold past a whole block is refused, not clamped
        let over = r#"{"blocks": [{"name": "x", "snow_hold": 17}]}"#;
        assert_eq!(Rules::from_palette(&["x".to_string()], Some(over)).snow_hold(1), 0);
    }

    #[test]
    fn rules_come_from_the_real_palette() {
        let r = rules();
        assert_eq!(r.burn(id("leaves")), Some(Burn { ticks: 24, spread: 140, leaves: Leaves::Air }));
        assert_eq!(r.burn(id("log")), Some(Burn { ticks: 120, spread: 60, leaves: Leaves::Char }));
        assert_eq!(r.burn(id("planks")), Some(Burn { ticks: 90, spread: 90, leaves: Leaves::Char }));
        assert_eq!(r.burn(id("fire")), None);
        assert_eq!(r.fire_block, id("fire"));
        assert_eq!(r.burn(id("stone")), None);
        assert_eq!(r.burn(0), None);
        assert!(r.is_water(id("water")));
        assert!(!r.is_water(id("stone")));
        // with no palette file, or a broken one, the built-in defaults still burn
        for json in [None, Some("{ not json")] {
            let d = Rules::from_palette(&palette(), json);
            assert_eq!(d.burn(id("leaves")), r.burn(id("leaves")));
            assert_eq!(d.burn(id("log")), r.burn(id("log")));
            assert_eq!(d.burn(id("planks")), r.burn(id("planks")));
            assert_eq!(d.burn(id("stone")), None);
            assert!(d.is_water(id("water")));
        }
    }

    #[test]
    fn a_lone_leaf_burns_to_air_and_a_log_chars() {
        let rules = rules();
        for name in ["leaves", "log"] {
            let mut world = new_world();
            let cell = [0, 10, 0];
            world.set(cell, id(name));
            let mut fire = Fire::new();
            let lit = fire.ignite(cell, None, &world, &rules, 100, SEED).expect("it lights");
            apply(&mut world, &[lit]);
            let mut out = Vec::new();
            let mut ended_at = 0;
            for tick in 101..=400 {
                let changes = tick_once(&mut world, &mut fire, &rules, tick, SEED, Env::dry(), &|_: Cell| false, &allow);
                if !changes.is_empty() {
                    out = changes;
                    ended_at = tick;
                    break;
                }
            }
            let (min, max) = if name == "leaves" { (124, 130) } else { (220, 250) };
            assert!((min..=max).contains(&ended_at), "{name} ended at {ended_at}");
            assert!(fire.is_empty());
            if name == "leaves" {
                assert_eq!(out, vec![Change::Block { cell, block: 0 }]);
                assert_eq!(world.get(cell), 0);
            } else {
                assert_eq!(out, vec![Change::Clear { cell }, Change::Char { cell, value: 255 }]);
                assert_eq!(world.get(cell), id("log"));
                assert_eq!(world.state(cell, Kind::Char), 255);
                assert_eq!(world.state(cell, Kind::Burning), 0);
            }
        }
    }

    #[test]
    fn a_charred_block_does_not_catch_again() {
        let rules = rules();
        let log = id("log");
        let mut world = new_world();
        world.set([0, 10, 0], log);
        world.set_state([0, 10, 0], Kind::Char, 255).unwrap();
        let mut fire = Fire::new();
        assert!(fire.ignite([0, 10, 0], None, &world, &rules, 0, SEED).is_none(), "lit by ignite");
        // a log beside it burns, and the charred one is never lit by it
        world.set([1, 10, 0], log);
        let lit = fire.ignite([1, 10, 0], None, &world, &rules, 0, SEED).unwrap();
        apply(&mut world, &[lit]);
        for tick in 1..=200 {
            let changes = tick_once(&mut world, &mut fire, &rules, tick, SEED, Env::dry(), &|_: Cell| true, &allow);
            assert!(!changes.iter().any(|c| matches!(c, Change::Burning { cell: [0, 10, 0], .. })), "tick {tick}: lit");
        }
        assert_eq!(world.state([1, 10, 0], Kind::Char), 255, "the burning log did not burn out");
        assert_eq!(world.state([0, 10, 0], Kind::Burning), 0);
    }

    #[test]
    fn fire_runs_along_a_row_of_planks_in_dry_weather() {
        for seed in 1..=20 {
            let first = line_run(seed, Env::dry(), 0, 10, 300, None, &allow);
            assert!(first.iter().all(Option::is_some), "seed {seed}: {first:?}");
        }
    }

    #[test]
    fn cold_wet_air_spreads_fire_more_slowly() {
        let wet_cold = Env { temp_dc: -100, humidity: 100, ..Env::dry() };
        let (mut dry_n, mut wet_n) = (0, 0);
        for seed in 1..=20 {
            dry_n += line_run(seed, Env::dry(), 0, 10, 60, None, &allow).iter().flatten().count();
            wet_n += line_run(seed, wet_cold, 0, 10, 60, None, &allow).iter().flatten().count();
        }
        assert!(wet_n < dry_n, "dry {dry_n}, cold and wet {wet_n}");
    }

    #[test]
    fn fire_runs_downwind_faster_than_upwind() {
        let breeze = Env { wind_dms: [30, 0], ..Env::dry() };
        let (mut down, mut up) = (0u64, 0u64);
        for seed in 1..=20 {
            let first = line_run(seed, breeze, 5, 11, 200, None, &allow);
            down += first[6].expect("the downwind plank catches");
            up += first[4].expect("the upwind plank catches");
        }
        assert!(down < up, "downwind {down}, upwind {up}");
    }

    #[test]
    fn water_next_to_a_plank_keeps_fire_from_it() {
        // water above the plank at x 6: that plank has a water neighbour, so fire can't take it
        for seed in 1..=5 {
            let first = line_run(seed, Env::dry(), 5, 10, 300, Some([6, 11, 0]), &allow);
            assert_eq!(first[6], None, "seed {seed}");
            assert!(first[4].is_some(), "seed {seed}: the control plank should burn");
            assert!(first[7..].iter().all(Option::is_none), "seed {seed}: {first:?}");
        }
    }

    #[test]
    fn fire_never_enters_a_cell_its_igniter_cannot_build_in() {
        let inside = |c: Cell, _: Option<u64>| c[0] < 5;
        for seed in 1..=5 {
            let first = line_run(seed, Env::dry(), 0, 10, 300, None, &inside);
            assert!(first[..5].iter().all(Option::is_some), "seed {seed}: {first:?}");
            assert!(first[5..].iter().all(Option::is_none), "seed {seed}: {first:?}");
        }
    }

    #[test]
    fn exposed_skips_empty_chunks_and_answers_as_a_cell_scan() {
        // a tile's height: blocks far apart, with whole empty chunks between them
        let bounds = Bounds { lo: [-64, -100, -64], hi: [64, 8192, 64] };
        let mut world = World::new(bounds, palette().len() as u16);
        for cell in [[3, 5000, 3], [3, 40, 3], [-5, -99, 7]] {
            world.set(cell, 1);
        }
        // the answer a cell-by-cell scan gives, for the column's top
        let top = |x: i32, z: i32| (bounds.lo[1]..bounds.hi[1]).rev().find(|&y| world.solid([x, y, z])).unwrap_or(i32::MIN);
        let mut cache = HashMap::new();
        for (x, z) in [(3, 3), (-5, 7), (0, 0)] {
            let t = top(x, z);
            for y in [t.saturating_sub(2), t.saturating_sub(1), t, t.saturating_add(1), t.saturating_add(2), bounds.hi[1] - 1, bounds.lo[1], 0, 100, 4000] {
                assert_eq!(exposed_in(&world, [x, y, z], &mut cache), y >= t, "column ({x}, {z}) at {y}");
            }
        }
        assert!(exposed_in(&world, [3, 5000, 3], &mut HashMap::new()), "the highest solid block is exposed");
        assert!(!exposed_in(&world, [3, 4999, 3], &mut HashMap::new()), "under the highest is not");
    }

    #[test]
    fn rain_puts_out_an_exposed_fire_and_not_a_covered_one() {
        let rules = rules();
        let rain = Env { rain_tenths: 50, ..Env::dry() };
        let cell = [0, 10, 0];

        let mut world = new_world();
        world.set(cell, id("log"));
        let mut fire = Fire::new();
        let lit = fire.ignite(cell, None, &world, &rules, 0, SEED).unwrap();
        apply(&mut world, &[lit]);
        let mut out_at = None;
        for tick in 1..=60 {
            let changes = tick_once(&mut world, &mut fire, &rules, tick, SEED, rain, &|_: Cell| true, &allow);
            if changes.contains(&Change::Char { cell, value: 128 }) {
                out_at = Some(tick);
                break;
            }
        }
        assert!(out_at.is_some(), "not out within 60 ticks");
        assert!(fire.is_empty());
        assert_eq!(world.state(cell, Kind::Burning), 0);
        assert_eq!(world.state(cell, Kind::Char), 128);

        let mut world = new_world();
        world.set(cell, id("log"));
        let mut fire = Fire::new();
        let lit = fire.ignite(cell, None, &world, &rules, 0, SEED).unwrap();
        apply(&mut world, &[lit]);
        for tick in 1..=60 {
            let changes = tick_once(&mut world, &mut fire, &rules, tick, SEED, rain, &|_: Cell| false, &allow);
            assert!(changes.is_empty(), "tick {tick}: {changes:?}");
        }
        assert!(fire.contains(cell));
    }

    #[test]
    fn a_wet_block_cannot_be_lit_and_a_quarter_wet_is_enough() {
        let rules = rules();
        let cell = [0, 10, 0];
        let mut world = new_world();
        world.set(cell, id("planks"));
        world.set_state(cell, Kind::Wet, WET_NO_CATCH - 1).unwrap();
        assert!(Fire::new().ignite(cell, None, &world, &rules, 0, SEED).is_some(), "a block under a quarter wet did not light");
        world.set_state(cell, Kind::Wet, WET_NO_CATCH).unwrap();
        assert!(Fire::new().ignite(cell, None, &world, &rules, 0, SEED).is_none(), "a quarter wet block lit");
    }

    #[test]
    fn a_wet_plank_does_not_catch_from_its_burning_neighbour() {
        for seed in 1..=5 {
            let (mut world, rules) = line(10);
            world.set_state([6, 10, 0], Kind::Wet, WET_NO_CATCH).unwrap();
            let mut fire = Fire::new();
            let lit = fire.ignite([5, 10, 0], None, &world, &rules, 0, seed).unwrap();
            apply(&mut world, &[lit]);
            let mut burnt = [false; 10];
            burnt[5] = true;
            for tick in 1..=300 {
                for ch in tick_once(&mut world, &mut fire, &rules, tick, seed, Env::dry(), &|_: Cell| true, &allow) {
                    if let Change::Burning { cell, .. } = ch
                        && cell[1] == 10
                        && cell[2] == 0
                    {
                        burnt[cell[0] as usize] = true;
                    }
                }
            }
            assert!(!burnt[6], "seed {seed}: a wet plank caught from its neighbour");
            assert!(burnt[4], "seed {seed}: the control plank did not catch");
        }
    }

    #[test]
    fn a_burning_block_that_gets_soaked_goes_out_and_a_damp_one_does_not() {
        let rules = rules();
        let cell = [0, 10, 0];
        let mut world = new_world();
        world.set(cell, id("planks"));
        let mut fire = Fire::new();
        let lit = fire.ignite(cell, None, &world, &rules, 0, SEED).unwrap();
        apply(&mut world, &[lit]);
        world.set_state(cell, Kind::Wet, WET_OUT - 1).unwrap();
        let changes = tick_once(&mut world, &mut fire, &rules, 1, SEED, Env::dry(), &|_: Cell| true, &allow);
        assert!(!changes.contains(&Change::Char { cell, value: 128 }), "a damp fire went out");
        assert!(fire.contains(cell));
        world.set_state(cell, Kind::Wet, WET_OUT).unwrap();
        let changes = tick_once(&mut world, &mut fire, &rules, 2, SEED, Env::dry(), &|_: Cell| true, &allow);
        assert!(changes.contains(&Change::Char { cell, value: 128 }), "a soaked fire did not go out: {changes:?}");
        assert!(fire.is_empty());
        assert_eq!(world.state(cell, Kind::Burning), 0);
        assert_eq!(world.state(cell, Kind::Char), 128);
    }

    #[test]
    fn a_wet_plant_anchor_does_not_light_and_a_soaked_burning_one_goes_out() {
        let rules = rules();
        let anchor = [0, 10, 0];
        let mut world = new_world();
        world.set(anchor, id("dirt"));
        let burn = plant_burn(Species::Oak).unwrap();
        world.set_state(anchor, Kind::Wet, WET_NO_CATCH).unwrap();
        assert!(Fire::new().ignite_plant(anchor, None, &world, &rules, burn, 0, SEED).is_none(), "a wet anchor lit");
        world.set_state(anchor, Kind::Wet, 0).unwrap();
        let mut fire = Fire::new();
        let lit = fire.ignite_plant(anchor, None, &world, &rules, burn, 0, SEED).unwrap();
        apply(&mut world, &[lit]);
        world.set_state(anchor, Kind::Wet, WET_OUT).unwrap();
        let changes = tick_once(&mut world, &mut fire, &rules, 1, SEED, Env::dry(), &|_: Cell| true, &allow);
        assert!(changes.contains(&Change::PlantChar { cell: anchor, value: 128 }), "{changes:?}");
        assert!(fire.is_empty());
    }

    #[test]
    fn a_cap_bounds_the_work_per_tick_but_not_burnout() {
        let rules = rules();
        let planks = id("planks");
        let mut world = new_world();
        let mut fire = Fire::new();
        for x in 0..40 {
            for z in 0..25 {
                let c = [x, 10, z];
                world.set(c, planks);
                world.set_state(c, Kind::Burning, 500).unwrap();
                fire.wake(c, None);
            }
        }
        assert_eq!(fire.len(), 1000);
        // dry: every cell is looked at through the cap, and all end together at tick 500
        for tick in 0..=500u64 {
            let mut looked = 0usize;
            let changes = {
                let mut exposed = |_: Cell| {
                    looked += 1;
                    false
                };
                let mut env = |_: ChunkKey| Env::dry();
                fire.step(&world, &rules, tick, SEED, 16, &mut env, &mut exposed, &allow, &mut |_: Cell| Vec::new(), &mut |_: Cell| None)
            };
            assert!(looked <= 16, "tick {tick}: {looked} cells looked at");
            assert!(changes.iter().all(|c| !matches!(c, Change::Burning { .. })), "tick {tick}: new fire");
            let burnt = changes.iter().filter(|c| matches!(c, Change::Char { value: 255, .. })).count();
            assert_eq!(burnt, if tick == 500 { 1000 } else { 0 }, "tick {tick}");
            apply(&mut world, &changes);
        }
        assert!(fire.is_empty());
        assert_eq!(world.state([0, 10, 0], Kind::Char), 255);

        // rain on a full plane: at most 16 cells roll each tick
        let mut world = new_world();
        let mut fire = Fire::new();
        for x in 0..40 {
            for z in 0..25 {
                let c = [x, 10, z];
                world.set(c, planks);
                world.set_state(c, Kind::Burning, 500).unwrap();
                fire.wake(c, None);
            }
        }
        let raining = Env { rain_tenths: 50, ..Env::dry() };
        for tick in 0..40u64 {
            let mut looked = 0usize;
            let changes = {
                let mut exposed = |_: Cell| {
                    looked += 1;
                    true
                };
                let mut env = |_: ChunkKey| raining;
                fire.step(&world, &rules, tick, SEED, 16, &mut env, &mut exposed, &allow, &mut |_: Cell| Vec::new(), &mut |_: Cell| None)
            };
            assert!(looked <= 16, "tick {tick}: {looked} cells looked at");
            let put_out = changes.iter().filter(|c| matches!(c, Change::Char { value: 128, .. })).count();
            assert!(put_out <= 16, "tick {tick}: {put_out} put out");
            apply(&mut world, &changes);
        }
        assert!(fire.len() < 1000, "rain put out none");
    }

    /// A 40 × 20 × 40 forest of leaves and logs from a fixed xorshift pattern (about 19,000 blocks).
    fn forest() -> (World, Rules) {
        let rules = rules();
        let leaves = id("leaves");
        let log = id("log");
        let mut world = new_world();
        let mut s: u32 = 0x2545_F491;
        for y in 4..24 {
            for z in 0..40 {
                for x in 0..40 {
                    s ^= s << 13;
                    s ^= s >> 17;
                    s ^= s << 5;
                    if s % 10 < 6 {
                        world.set([x, y, z], if (s >> 8).is_multiple_of(3) { log } else { leaves });
                    }
                }
            }
        }
        (world, rules)
    }

    /// The forest's solid cells, in the order the forest was built.
    fn solid_cells(world: &World) -> Vec<Cell> {
        let mut v = Vec::new();
        for y in 4..24 {
            for z in 0..40 {
                for x in 0..40 {
                    if world.solid([x, y, z]) {
                        v.push([x, y, z]);
                    }
                }
            }
        }
        v
    }

    /// Weather that changes with the tick: temperature, humidity, wind and rain all move.
    fn weather(tick: u64) -> Env {
        Env {
            temp_dc: -50 + ((tick * 13) % 300) as i16,
            humidity: ((tick * 7) % 101) as u8,
            wind_dms: [((tick * 11) % 61) as i16 - 30, ((tick * 5) % 41) as i16 - 20],
            rain_tenths: if (tick / 50).is_multiple_of(3) { 40 } else { 0 },
            snowing: false,
        }
    }

    fn push_blob(out: &mut Vec<u8>, tag: u8, k: ChunkKey, blob: &[u8]) {
        out.push(tag);
        for v in k.0 {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&(blob.len() as u32).to_le_bytes());
        out.extend_from_slice(blob);
    }

    /// Every chunk's blocks in key order, then every chunk's states in key order.
    fn encode_world(world: &World) -> Vec<u8> {
        let mut out = Vec::new();
        for k in world.keys() {
            let blob = world.chunk(k).map(|c| c.encode()).unwrap_or_default();
            push_blob(&mut out, b'C', k, &blob);
        }
        for k in world.state_chunks() {
            let blob = world.states(k).map(|s| s.encode()).unwrap_or_default();
            push_blob(&mut out, b'S', k, &blob);
        }
        out
    }

    fn fnv1a(bytes: &[u8]) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in bytes {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h
    }

    /// Twelve fake plants under the forest: each on stone at y 3 with three blocks of cell above
    /// it, oaks and shrubs by turns. The stone is not forest, so a plant's anchor never burns as a
    /// block.
    fn forest_plants(world: &mut World) -> Fake {
        let mut plants = Vec::new();
        for i in 0..12 {
            let anchor = [2 + 3 * i, 3, 5];
            ground(world, anchor);
            let burn = if i % 2 == 0 { plant_burn(Species::Oak) } else { plant_burn(Species::Shrub) };
            plants.push((anchor, burn, column_above(anchor, 3)));
        }
        Fake { plants }
    }

    /// Three fires in the forest, `ticks` ticks of weather. With `plants`, the twelve fake plants
    /// stand under the forest too; without, the plant closures are empty (no plant at all) and the
    /// world is the blocks alone. Returns the world's bytes, how many changes were made, how many
    /// state changes the world refused (its chunk cap), and how many of the fake plants ended
    /// charred.
    fn run_forest(ticks: u64, plants: bool) -> (Vec<u8>, usize, usize, usize) {
        let (mut world, rules) = forest();
        let fake = if plants { forest_plants(&mut world) } else { Fake { plants: Vec::new() } };
        let mut fire = Fire::new();
        let mut refused = 0;
        for c in solid_cells(&world).into_iter().take(3) {
            let lit = fire.ignite(c, Some(42), &world, &rules, 0, SEED).unwrap();
            refused += apply(&mut world, &[lit]);
        }
        let mut changed = 0;
        for tick in 1..=ticks {
            let changes = {
                let mut cache = HashMap::new();
                let mut exposed = |c: Cell| exposed_in(&world, c, &mut cache);
                let mut env = |_: ChunkKey| weather(tick);
                fire.step(&world, &rules, tick, SEED, 256, &mut env, &mut exposed, &allow, &mut |c: Cell| fake.near(c), &mut |a: Cell| fake.cells(a))
            };
            refused += apply(&mut world, &changes);
            changed += changes.len();
        }
        let charred = fake.plants.iter().filter(|(a, _, _)| world.state(*a, Kind::PlantChar) > 0).count();
        (encode_world(&world), changed, refused, charred)
    }

    #[test]
    fn wet_thresholds_come_from_the_shipped_table() {
        const REACTIONS: &str = include_str!("../../../data/reactions.json");
        let mut names = vox_core::palette_names(BLOCKS).unwrap();
        names.push("air".to_string());
        let tags: Vec<String> = ["burnable", "heat", "cold", "liquid", "metal", "conducts"].iter().map(|s| s.to_string()).collect();
        let table = Table::parse(REACTIONS, &names, &tags).unwrap();
        assert_eq!(wet_min(&table, WET_OUT_ROW), Some(WET_OUT), "the shipped water row is not WET_OUT");
        assert_eq!(wet_min(&table, WET_NO_CATCH_ROW), Some(WET_NO_CATCH), "the shipped wet row is not WET_NO_CATCH");
        let mut r = rules();
        r.take_wet_thresholds(&table);
        assert_eq!((r.wet_out(), r.wet_no_catch()), (WET_OUT, WET_NO_CATCH));
        // a table without the rows keeps the constants
        let mut none = rules();
        none.take_wet_thresholds(&Table { rows: Vec::new() });
        assert_eq!((none.wet_out(), none.wet_no_catch()), (WET_OUT, WET_NO_CATCH));
        // the value in the table is the one fire reads
        let moved = REACTIONS.replace("\"min\": 8", "\"min\": 9");
        assert_ne!(moved, REACTIONS, "the test's edit did not apply");
        let table = Table::parse(&moved, &names, &tags).unwrap();
        let mut r = rules();
        r.take_wet_thresholds(&table);
        assert_eq!(r.wet_out(), 9, "fire does not read the table's threshold");
        assert_eq!(r.wet_no_catch(), WET_NO_CATCH);
    }

    #[test]
    fn a_600_tick_forest_fire_without_plants_is_deterministic() {
        let (a, changed_a, refused_a, _) = run_forest(600, false);
        let (b, changed_b, refused_b, _) = run_forest(600, false);
        assert_eq!(a, b, "two runs from scratch differ");
        assert_eq!((changed_a, refused_a), (changed_b, refused_b));
        assert!(changed_a > 100, "the fire did little: {changed_a} changes");
        let h = fnv1a(&a);
        eprintln!("600-tick forest, blocks only: {} bytes, {changed_a} changes, {refused_a} refused, fnv1a {h:#018x}", a.len());
        assert_eq!(h, GOLDEN_FOREST_600_BLOCKS);
    }

    #[test]
    fn a_600_tick_forest_fire_is_deterministic() {
        let (a, changed_a, refused_a, charred_a) = run_forest(600, true);
        let (b, changed_b, refused_b, charred_b) = run_forest(600, true);
        assert_eq!(a, b, "two runs from scratch differ");
        assert_eq!((changed_a, refused_a, charred_a), (changed_b, refused_b, charred_b));
        assert!(changed_a > 100, "the fire did little: {changed_a} changes");
        assert!(charred_a > 0, "no fake plant burnt in the forest fire");
        let h = fnv1a(&a);
        eprintln!("600-tick forest: {} bytes, {changed_a} changes, {refused_a} refused, {charred_a} plants charred, fnv1a {h:#018x}", a.len());
        assert_eq!(h, GOLDEN_FOREST_600);
    }

    /// The FNV-1a of the forest world after 600 ticks of `weather` and three fires, with no plants
    /// (see `run_forest`). It pins the block rules at once: the rolls and their salts, the reach's
    /// rotation, the wind, the temperature and humidity factors, the rain, the cap and the char rule.
    /// Recompute it only when one of those changes on purpose.
    const GOLDEN_FOREST_600_BLOCKS: u64 = 0xa5a14d177e63ee41;

    /// The FNV-1a of the same forest with twelve fake plants under it (see `run_forest`): the block
    /// rules above, and the plants' spread too. Recompute it only when one of those changes on purpose.
    const GOLDEN_FOREST_600: u64 = 0xfcf1771082011406;

    #[test]
    fn one_step_over_a_big_fire_is_quick() {
        let (mut world, rules) = forest();
        let mut fire = Fire::new();
        for c in solid_cells(&world).into_iter().take(256) {
            let lit = fire.ignite(c, None, &world, &rules, 0, SEED).unwrap();
            apply(&mut world, &[lit]);
        }
        assert_eq!(fire.len(), 256);
        let mut cache = HashMap::new();
        let mut exposed = |c: Cell| exposed_in(&world, c, &mut cache);
        let mut env = |_: ChunkKey| Env::dry();
        let started = std::time::Instant::now();
        let changes = fire.step(&world, &rules, 1, SEED, 256, &mut env, &mut exposed, &allow, &mut |_: Cell| Vec::new(), &mut |_: Cell| None);
        let took = started.elapsed();
        eprintln!("one step, 256 burning cells, {} blocks: {took:?} ({} changes)", world.count(), changes.len());
        let limit = Duration::from_millis(if cfg!(debug_assertions) { 500 } else { 50 });
        assert!(took < limit, "one step took {took:?}");
    }

    /// A plane of `MAX_BURNING` burning planks (x and z 0 to 127 at y 10), and the fire that tracks
    /// them. Each burns until tick 1000.
    fn full_plane() -> (World, Fire) {
        let planks = id("planks");
        let side = 128;
        assert_eq!((side * side) as usize, MAX_BURNING);
        let mut world = new_world();
        let mut fire = Fire::new();
        for x in 0..side {
            for z in 0..side {
                let c = [x, 10, z];
                world.set(c, planks);
                world.set_state(c, Kind::Burning, 1000).unwrap();
                fire.wake(c, None);
            }
        }
        (world, fire)
    }

    #[test]
    fn the_burning_set_holds_at_most_max_burning() {
        let rules = rules();
        let (mut world, mut fire) = full_plane();
        let edge = [128, 10, 0];
        world.set(edge, id("planks"));
        // ignition is refused at the cap, and is not refused once a cell has gone out
        assert!(fire.ignite(edge, None, &world, &rules, 1, SEED).is_none(), "lit past the cap");
        assert_eq!(fire.len(), MAX_BURNING);
        fire.forget([0, 10, 0]);
        assert!(fire.ignite(edge, None, &world, &rules, 1, SEED).is_some(), "not lit below the cap");

        // spread is refused at the cap: the plank beside the plane is not lit by it
        let (mut world, mut fire) = full_plane();
        world.set(edge, id("planks"));
        let changes = fire.step(&world, &rules, 1, SEED, MAX_BURNING, &mut |_: ChunkKey| Env::dry(), &mut |_: Cell| false, &allow, &mut |_: Cell| Vec::new(), &mut |_: Cell| None);
        assert!(changes.iter().all(|c| !matches!(c, Change::Burning { .. })), "spread past the cap: {changes:?}");
        assert_eq!(fire.len(), MAX_BURNING);

        // a control: one cell short of the cap, the same plank does catch in some of 20 seeds
        let mut caught = 0;
        for seed in 1..=20 {
            let (mut world, mut fire) = full_plane();
            world.set(edge, id("planks"));
            fire.forget([0, 10, 0]);
            let changes = fire.step(&world, &rules, 1, seed, MAX_BURNING, &mut |_: ChunkKey| Env::dry(), &mut |_: Cell| false, &allow, &mut |_: Cell| Vec::new(), &mut |_: Cell| None);
            caught += changes.iter().filter(|c| matches!(c, Change::Burning { cell, .. } if *cell == edge)).count();
        }
        assert!(caught > 0, "the control never caught: the cap test proves nothing");
    }

    #[test]
    fn the_rotating_cap_reaches_every_burning_cell_in_n_over_cap_ticks() {
        let rules = rules();
        let planks = id("planks");
        let (n, cap) = (1000usize, 16usize);
        let mut world = new_world();
        let mut fire = Fire::new();
        for i in 0..n {
            let c = [(i % 40) as i32, 10, (i / 40) as i32];
            world.set(c, planks);
            world.set_state(c, Kind::Burning, 1000).unwrap();
            fire.wake(c, None);
        }
        // rain, so `exposed` is asked for each cell that rolls; none is exposed, so none is put out
        let rain = Env { rain_tenths: 50, ..Env::dry() };
        let mut seen: std::collections::HashSet<Cell> = std::collections::HashSet::new();
        // the windows tile the list: after k ticks, k * cap distinct cells have rolled (or all n)
        for tick in 0..n.div_ceil(cap) as u64 {
            let changes = {
                let mut looked = Vec::new();
                let mut exposed = |c: Cell| {
                    looked.push(c);
                    false
                };
                let mut env = |_: ChunkKey| rain;
                let changes = fire.step(&world, &rules, tick, SEED, cap, &mut env, &mut exposed, &allow, &mut |_: Cell| Vec::new(), &mut |_: Cell| None);
                assert!(looked.len() <= cap, "tick {tick}: {} cells rolled", looked.len());
                seen.extend(looked);
                changes
            };
            assert_eq!(seen.len(), (((tick + 1) as usize) * cap).min(n), "tick {tick}");
            apply(&mut world, &changes);
        }
        assert_eq!(seen.len(), n, "some burning cell never rolled in {} ticks", n.div_ceil(cap));
    }

    #[test]
    fn a_fire_ends_on_its_tick_across_the_u16_wrap() {
        let rules = rules();
        let planks = id("planks");
        let mut world = new_world();
        let mut fire = Fire::new();
        // two lone planks, lit at 65,530 and 65,535: their stored ends wrap past 0 (`ended` reads
        // the difference, so a fire that is not ended before its tick must not end early)
        let (a, b) = ([0, 10, 0], [5, 10, 0]);
        world.set(a, planks);
        world.set(b, planks);
        let mut ends = Vec::new();
        for (c, at) in [(a, 65_530u64), (b, 65_535u64)] {
            let Some(lit @ Change::Burning { value, .. }) = fire.ignite(c, None, &world, &rules, at, SEED) else {
                panic!("not lit at {at}");
            };
            apply(&mut world, &[lit]);
            let end = at + u64::from(value.wrapping_sub(at as u16));
            assert!(end >= 65_536, "the end {end} does not wrap: the test proves nothing");
            ends.push((c, end));
        }
        let last = ends.iter().map(|&(_, e)| e).max().unwrap();
        let mut ended: HashMap<Cell, u64> = HashMap::new();
        for tick in 65_531..=last + 1 {
            let changes = fire.step(&world, &rules, tick, SEED, 256, &mut |_: ChunkKey| Env::dry(), &mut |_: Cell| false, &allow, &mut |_: Cell| Vec::new(), &mut |_: Cell| None);
            for ch in &changes {
                if let Change::Char { cell, value: 255 } = ch {
                    ended.insert(*cell, tick);
                }
            }
            apply(&mut world, &changes);
        }
        for (c, end) in ends {
            assert_eq!(ended.get(&c), Some(&end), "{c:?} did not end on its tick");
        }
        assert!(fire.is_empty());
    }

    /// Fake plants for the tests: each is an anchor, its burn and its block cells. The two
    /// callbacks read them as `flora` reads the real plants.
    struct Fake {
        plants: Vec<(Cell, Option<Burn>, Vec<Cell>)>,
    }

    impl Fake {
        fn near(&self, c: Cell) -> Vec<(Cell, Option<Burn>)> {
            self.plants
                .iter()
                .filter(|(_, _, cells)| cells.iter().any(|p| (0..3).all(|i| (p[i] - c[i]).abs() <= 1)))
                .map(|(a, b, _)| (*a, *b))
                .collect()
        }

        fn cells(&self, a: Cell) -> Option<(Burn, Arc<[Cell]>)> {
            let (_, burn, cells) = self.plants.iter().find(|(x, _, _)| *x == a)?;
            Some(((*burn)?, Arc::from(cells.as_slice())))
        }
    }

    /// One tick with fake plants, decided then applied. `exposed` and `may` are as in `tick_once`.
    #[allow(clippy::too_many_arguments)]
    fn tick_plants(
        world: &mut World,
        fire: &mut Fire,
        rules: &Rules,
        tick: u64,
        env: Env,
        exposed: &dyn Fn(Cell) -> bool,
        may: &dyn Fn(Cell, Option<u64>) -> bool,
        fake: &Fake,
    ) -> Vec<Change> {
        let changes = fire.step(
            world,
            rules,
            tick,
            SEED,
            256,
            &mut |_: ChunkKey| env,
            &mut |c: Cell| exposed(c),
            may,
            &mut |c: Cell| fake.near(c),
            &mut |a: Cell| fake.cells(a),
        );
        apply(world, &changes);
        changes
    }

    /// An oak's burn, the one most tests light.
    fn oak() -> Burn {
        plant_burn(Species::Oak).unwrap()
    }

    /// The ground under a plant's root: a stone block, which does not burn.
    fn ground(world: &mut World, anchor: Cell) {
        world.set(anchor, id("stone"));
    }

    /// The block cells of a plant `height` blocks tall on `anchor`'s column, from the root up.
    fn column_above(anchor: Cell, height: i32) -> Vec<Cell> {
        (1..=height).map(|dy| [anchor[0], anchor[1] + dy, anchor[2]]).collect()
    }

    #[test]
    fn a_tree_next_to_a_burning_log_catches() {
        let rules = rules();
        let mut world = new_world();
        let anchor = [2, 9, 0];
        ground(&mut world, anchor);
        let fake = Fake { plants: vec![(anchor, Some(oak()), column_above(anchor, 3))] };
        world.set([0, 10, 0], id("log"));
        let mut fire = Fire::new();
        let lit = fire.ignite([0, 10, 0], None, &world, &rules, 0, SEED).unwrap();
        apply(&mut world, &[lit]);
        let mut caught = None;
        for tick in 1..=120 {
            tick_plants(&mut world, &mut fire, &rules, tick, Env::dry(), &|_: Cell| true, &allow, &fake);
            if world.state(anchor, Kind::Burning) != 0 {
                caught = Some(tick);
                break;
            }
        }
        assert!(caught.is_some(), "the tree did not catch from the log in 120 ticks");
        assert!(fire.plants.contains_key(&anchor));
    }

    #[test]
    fn two_neighbouring_trees_pass_fire() {
        let rules = rules();
        let mut world = new_world();
        let (a, b) = ([2, 9, 0], [6, 9, 0]);
        ground(&mut world, a);
        ground(&mut world, b);
        // a's crown is at x 2 and b's at x 4: one air cell between them, within a block of both
        let fake = Fake { plants: vec![(a, Some(oak()), column_above(a, 3)), (b, Some(oak()), vec![[4, 10, 0], [4, 11, 0], [4, 12, 0]])] };
        let mut fire = Fire::new();
        let lit = fire.ignite_plant(a, None, &world, &rules, oak(), 0, SEED).unwrap();
        apply(&mut world, &[lit]);
        let mut reached = None;
        for tick in 1..=120 {
            tick_plants(&mut world, &mut fire, &rules, tick, Env::dry(), &|_: Cell| true, &allow, &fake);
            if world.state(b, Kind::Burning) != 0 {
                reached = Some(tick);
                break;
            }
        }
        assert!(reached.is_some(), "the neighbouring tree did not catch in 120 ticks");
    }

    #[test]
    fn a_burnt_out_plant_leaves_plant_char_on_its_anchor() {
        let rules = rules();
        let mut world = new_world();
        let anchor = [2, 9, 0];
        ground(&mut world, anchor);
        let fake = Fake { plants: vec![(anchor, Some(oak()), column_above(anchor, 3))] };
        let mut fire = Fire::new();
        let lit = fire.ignite_plant(anchor, None, &world, &rules, oak(), 0, SEED).unwrap();
        apply(&mut world, &[lit]);
        let mut out_at = None;
        for tick in 1..=200 {
            let changes = tick_plants(&mut world, &mut fire, &rules, tick, Env::dry(), &|_: Cell| true, &allow, &fake);
            if changes.contains(&Change::PlantChar { cell: anchor, value: 255 }) {
                out_at = Some(tick);
                break;
            }
        }
        let out_at = out_at.expect("not burnt out in 200 ticks");
        assert!((120..=150).contains(&out_at), "burnt out at {out_at}");
        assert_eq!(world.state(anchor, Kind::PlantChar), 255);
        assert_eq!(world.state(anchor, Kind::Burning), 0);
        assert!(fire.is_empty());
    }

    #[test]
    fn rain_puts_out_an_exposed_plant_and_not_a_covered_one() {
        let rules = rules();
        let rain = Env { rain_tenths: 50, ..Env::dry() };
        let anchor = [2, 9, 0];
        for exposed_now in [true, false] {
            let mut world = new_world();
            ground(&mut world, anchor);
            let fake = Fake { plants: vec![(anchor, Some(oak()), column_above(anchor, 3))] };
            let mut fire = Fire::new();
            let lit = fire.ignite_plant(anchor, None, &world, &rules, oak(), 0, SEED).unwrap();
            apply(&mut world, &[lit]);
            let mut out = false;
            for tick in 1..=60 {
                let changes = tick_plants(&mut world, &mut fire, &rules, tick, rain, &|_: Cell| exposed_now, &allow, &fake);
                if changes.contains(&Change::PlantChar { cell: anchor, value: 128 }) {
                    out = true;
                    break;
                }
            }
            assert_eq!(out, exposed_now, "exposed {exposed_now}");
            if exposed_now {
                assert_eq!(world.state(anchor, Kind::PlantChar), 128);
                assert_eq!(world.state(anchor, Kind::Burning), 0);
                assert!(fire.is_empty());
            } else {
                assert!(fire.plants.contains_key(&anchor), "a covered plant went out");
            }
        }
    }

    #[test]
    fn a_plot_never_lights_a_plant() {
        let rules = rules();
        let mut world = new_world();
        let anchor = [2, 9, 0];
        ground(&mut world, anchor);
        let fake = Fake { plants: vec![(anchor, Some(oak()), column_above(anchor, 3))] };
        world.set([0, 10, 0], id("log"));
        let mut fire = Fire::new();
        let lit = fire.ignite([0, 10, 0], None, &world, &rules, 0, SEED).unwrap();
        apply(&mut world, &[lit]);
        // the plot holds the plant's anchor but not the log beside it
        let keep_out = |c: Cell, _: Option<u64>| c != anchor;
        for tick in 1..=200 {
            tick_plants(&mut world, &mut fire, &rules, tick, Env::dry(), &|_: Cell| true, &keep_out, &fake);
            assert_eq!(world.state(anchor, Kind::Burning), 0, "tick {tick}: the plot's plant caught");
        }
        assert!(!fire.plants.contains_key(&anchor));
    }

    #[test]
    fn a_charred_plant_does_not_catch_again() {
        let rules = rules();
        let mut world = new_world();
        let anchor = [2, 9, 0];
        ground(&mut world, anchor);
        world.set_state(anchor, Kind::PlantChar, 255).unwrap();
        let fake = Fake { plants: vec![(anchor, Some(oak()), column_above(anchor, 3))] };
        let mut fire = Fire::new();
        assert!(fire.ignite_plant(anchor, None, &world, &rules, oak(), 0, SEED).is_none(), "lit by ignite_plant");
        world.set([0, 10, 0], id("log"));
        let lit = fire.ignite([0, 10, 0], None, &world, &rules, 0, SEED).unwrap();
        apply(&mut world, &[lit]);
        for tick in 1..=200 {
            let changes = tick_plants(&mut world, &mut fire, &rules, tick, Env::dry(), &|_: Cell| true, &allow, &fake);
            assert!(!changes.iter().any(|c| matches!(c, Change::Burning { cell, .. } if *cell == anchor)), "tick {tick}: lit");
        }
        assert_eq!(world.state(anchor, Kind::PlantChar), 255);
    }

    /// A plant of oaks lit on `anchor`, which holds `block`, run until it burns out (or 200 ticks).
    /// Returns the world and whether it burnt out; `may` is the plot check for the whole run.
    fn burn_out_on(block: &str, may: &dyn Fn(Cell, Option<u64>) -> bool) -> (World, bool, Vec<Change>) {
        let rules = rules();
        let mut world = new_world();
        let anchor = [2, 9, 0];
        world.set(anchor, id(block));
        let fake = Fake { plants: vec![(anchor, Some(oak()), column_above(anchor, 3))] };
        let mut fire = Fire::new();
        let lit = fire.ignite_plant(anchor, None, &world, &rules, oak(), 0, SEED).unwrap();
        apply(&mut world, &[lit]);
        let mut all = Vec::new();
        for tick in 1..=200 {
            let changes = tick_plants(&mut world, &mut fire, &rules, tick, Env::dry(), &|_: Cell| true, may, &fake);
            let out = changes.contains(&Change::PlantChar { cell: anchor, value: 255 });
            all.extend(changes);
            if out {
                return (world, true, all);
            }
        }
        (world, false, all)
    }

    #[test]
    fn scorch_a_plant_on_grass_that_burns_out_leaves_scorched_dirt() {
        let rules = rules();
        assert_eq!(rules.grass_block, id("grass"));
        assert_eq!(rules.dirt_block, id("dirt"));
        let anchor = [2, 9, 0];
        let (world, out, changes) = burn_out_on("grass", &allow);
        assert!(out, "not burnt out in 200 ticks");
        assert_eq!(world.get(anchor), id("dirt"));
        assert_eq!(world.state(anchor, Kind::Char), 255);
        assert_eq!(world.state(anchor, Kind::PlantChar), 255);
        assert_eq!(world.state(anchor, Kind::Burning), 0);
        assert!(changes.contains(&Change::Block { cell: anchor, block: id("dirt") }), "{changes:?}");
    }

    #[test]
    fn scorch_rain_puts_out_a_plant_on_grass_and_keeps_the_grass() {
        let rules = rules();
        let rain = Env { rain_tenths: 50, ..Env::dry() };
        let anchor = [2, 9, 0];
        let mut world = new_world();
        world.set(anchor, id("grass"));
        let fake = Fake { plants: vec![(anchor, Some(oak()), column_above(anchor, 3))] };
        let mut fire = Fire::new();
        let lit = fire.ignite_plant(anchor, None, &world, &rules, oak(), 0, SEED).unwrap();
        apply(&mut world, &[lit]);
        let mut out = false;
        for tick in 1..=60 {
            let changes = tick_plants(&mut world, &mut fire, &rules, tick, rain, &|_: Cell| true, &allow, &fake);
            if changes.contains(&Change::PlantChar { cell: anchor, value: 128 }) {
                out = true;
                break;
            }
        }
        assert!(out, "rain did not put the plant out");
        assert_eq!(world.state(anchor, Kind::PlantChar), 128);
        assert_eq!(world.get(anchor), id("grass"));
        assert_eq!(world.state(anchor, Kind::Char), 0);
    }

    #[test]
    fn scorch_a_plot_keeps_its_grass_and_the_plant_still_goes_out() {
        // the plot holds the anchor: the plant is lit (by `allow`, before the plot), then burns out
        let rules = rules();
        let anchor = [2, 9, 0];
        let mut world = new_world();
        world.set(anchor, id("grass"));
        let fake = Fake { plants: vec![(anchor, Some(oak()), column_above(anchor, 3))] };
        let mut fire = Fire::new();
        let lit = fire.ignite_plant(anchor, None, &world, &rules, oak(), 0, SEED).unwrap();
        apply(&mut world, &[lit]);
        let keep_out = |c: Cell, _: Option<u64>| c != anchor;
        let mut out = false;
        for tick in 1..=200 {
            let changes = tick_plants(&mut world, &mut fire, &rules, tick, Env::dry(), &|_: Cell| true, &keep_out, &fake);
            if changes.contains(&Change::PlantChar { cell: anchor, value: 255 }) {
                out = true;
                break;
            }
        }
        assert!(out, "not burnt out in 200 ticks");
        assert_eq!(world.get(anchor), id("grass"));
        assert_eq!(world.state(anchor, Kind::Char), 0);
        assert_eq!(world.state(anchor, Kind::PlantChar), 255);
    }

    #[test]
    fn scorch_a_plant_on_sand_or_stone_is_not_scorched() {
        let anchor = [2, 9, 0];
        for block in ["sand", "stone"] {
            let (world, out, changes) = burn_out_on(block, &allow);
            assert!(out, "{block}: not burnt out in 200 ticks");
            assert_eq!(world.get(anchor), id(block), "{block} changed");
            assert_eq!(world.state(anchor, Kind::Char), 0, "{block} charred");
            assert!(!changes.iter().any(|c| matches!(c, Change::Block { .. })), "{block}: {changes:?}");
        }
    }

    #[test]
    fn rules_water_levels() {
        let rules = rules();
        let flowing = |n: u8| rules.block_for_level(n).expect("a flowing block for each level");
        for n in 1..=8u8 {
            assert_eq!(flowing(n), id(&format!("water_{n}")), "level {n} is water_{n}");
            assert_eq!(rules.water_level(flowing(n)), Some(n));
            assert!(rules.is_water(flowing(n)) && !rules.water_source(flowing(n)));
        }
        assert_eq!(rules.block_for_level(0), None, "no level 0");
        assert_eq!(rules.block_for_level(9), None, "no level 9");
        // the source holds a full cell and is not a flowing block
        assert_eq!(rules.water_level(id("water")), Some(8));
        assert!(rules.water_source(id("water")) && rules.is_water(id("water")));
        assert_eq!(rules.water_level(id("stone")), None);
        assert_eq!(rules.water_level(0), None);
        assert!(!rules.is_water(id("stone")));
        // players place water_8 by hand, and nothing else that is liquid; anything solid is free
        assert!(rules.hand_water(id("stone")) && rules.hand_water(0) && rules.hand_water(id("fire")));
        assert!(rules.hand_water(flowing(8)));
        assert!(!rules.hand_water(id("water")) && !rules.hand_water(flowing(3)) && !rules.hand_water(flowing(1)));
        // a palette without the flowing names has no flowing block, and its source is still a source
        let bare = Rules::from_palette(&["stone".to_string(), "water".to_string()], Some(BLOCKS));
        assert_eq!(bare.block_for_level(3), None);
        assert!(bare.water_source(2) && !bare.hand_water(2) && bare.hand_water(1));
    }

    #[test]
    fn the_root_scan_passes_over_liquid_and_flame() {
        let rules = rules();
        let skips = rules.root_skips();
        assert!(skips(id("water")), "water is not passed over");
        assert!(skips(id("fire")), "fire is not passed over");
        assert!(!skips(id("stone")) && !skips(id("grass")), "ground is passed over");
        assert!(!skips(0), "air is passed over");
    }

    #[test]
    fn a_block_and_a_plant_in_one_reach_do_not_pass_the_cap() {
        let rules = rules();
        let burn = Burn { ticks: 120, spread: 255, leaves: Leaves::Char };
        let mut caught = 0;
        for seed in 1..=32 {
            // the plane is one short of the cap, and an oak-like plant (spread 255) and a planks block
            // are both the candidates of one burning plank's reach (the same entry, so the same step
            // of the reach): one may light, not both
            let (mut world, mut fire) = full_plane();
            // two holes in the plane, made air: a planks hole would be a candidate of its neighbours
            for c in [[0, 10, 0], [1, 10, 0]] {
                world.set(c, 0);
                fire.forget(c);
            }
            let origin = [500, 10, 500];
            let block = [501, 10, 500];
            let anchor = [502, 10, 500];
            world.set(origin, id("planks"));
            world.set_state(origin, Kind::Burning, 1000).unwrap();
            fire.wake(origin, None);
            world.set(block, id("planks"));
            ground(&mut world, anchor);
            let fake = Fake { plants: vec![(anchor, Some(burn), vec![[502, 11, 500]])] };
            assert_eq!(fire.len(), MAX_BURNING - 1);
            let changes = fire.step(
                &world,
                &rules,
                1,
                seed,
                MAX_BURNING,
                &mut |_: ChunkKey| Env::dry(),
                &mut |_: Cell| false,
                &allow,
                &mut |c: Cell| fake.near(c),
                &mut |a: Cell| fake.cells(a),
            );
            let new = changes.iter().filter(|c| matches!(c, Change::Burning { .. })).count();
            assert!(new <= 1, "seed {seed}: {new} fires started in the last place: {changes:?}");
            assert!(fire.len() <= MAX_BURNING, "seed {seed}: {} burning", fire.len());
            caught += new;
        }
        assert!(caught > 0, "nothing caught in 32 seeds: the cap test proves nothing");
    }
}
