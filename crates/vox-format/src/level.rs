//! A world as a folder: `world.ron` for what people read, and the blocks as zone blobs in
//! `zones/`. Each zone is `zones/<x>_<z>.blocks`, a [`Zone`] as [`crate::zone`] writes it.
//!
//! ```text
//! world.ron          name, about, bounds, the block palette by name, settings, entities
//! zones/0_0.blocks   the blocks of zone 0,0 (chunk columns 0..16, 0..16), a zone blob
//! zones/-1_0.blocks  and so on; a zone with no blocks has no file
//! scripts/<hash>.luau  a script a trigger names (its hash is the trigger's `script`); a level
//!                      with no triggers has none
//! agents/defs.json     the agent defs (vox_core::agent); agents/brains/<id>.json a behaviour
//!                      tree per file, agents/profiles/<id>.json a nav profile per file
//!                      (ai-navigation.md, section 7); a level with no agents has none of these
//! ```
//!
//! RON is for the readable part: a person can open `world.ron` and see the name, the palette
//! and the doorways. The blocks stay in zone blobs, because a world's blocks are far too many
//! to read and are already stored, compressed and hashed, that way. Zone ids refer to the
//! `palette` list (id = index + 1, 0 is air), so a folder can be read by a build whose block
//! list is in another order: [`Level::fill`] maps each name to that build's id.
//!
//! This is the level-as-files step of ADR 0008 decision 12 (`docs/design/world-format.md`,
//! "Levels as files"). A JSON level ([`vox_core::level`]) converts to a folder with
//! [`Level::from_json`] and [`Level::write_dir`], and back with [`Level::read_dir`]; both
//! give the same blocks and entities. A JSON level's agent files are in `<stem>.agents/` beside
//! its JSON, with the same `defs.json`, `brains/` and `profiles/` as a folder's `agents/`
//! ([`Level::from_json_with_agents`]). The folder functions use the file system, so they are
//! not built for wasm32.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use vox_core::{
    Bounds, CHUNK, Chunk, ChunkKey, World,
    agent::{AgentDefs, BrainRef, Lines},
    agent_places::Places,
    dialogue::Dialogue,
    brain::{Brains, Tree},
    entity::{Component, Settings},
    level as json_level,
    nav::Profile,
    planet::Params,
};

use crate::{
    Error, script,
    store::Hash,
    zone::{Zone, ZoneKey, zone_of},
};

#[cfg(not(target_arch = "wasm32"))]
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

/// The readable part of a world folder.
#[cfg(not(target_arch = "wasm32"))]
const WORLD_FILE: &str = "world.ron";
/// Where the zone blobs are, under the folder.
#[cfg(not(target_arch = "wasm32"))]
const ZONES_DIR: &str = "zones";
/// The extension of a zone blob's file name.
#[cfg(not(target_arch = "wasm32"))]
const BLOCKS_EXT: &str = ".blocks";
/// Largest `world.ron` read, in bytes.
#[cfg(not(target_arch = "wasm32"))]
const MAX_WORLD_FILE: u64 = 64 << 20;
/// Most zone files a folder may hold. A level is far smaller than a whole 256 km map (2000 by
/// 2000 zones of 128 m); 4096 zones is a square 64 zones (8 km) across. The cap only stops a
/// folder of many thousands of files from being read.
#[cfg(not(target_arch = "wasm32"))]
const MAX_ZONES: usize = 4096;
/// Most zone bytes a folder may hold in all. Real zones are kilobytes, so this is far more than
/// a level needs; it bounds what a folder can make a read take.
#[cfg(not(target_arch = "wasm32"))]
const MAX_ZONE_BYTES: u64 = 1 << 30;
/// The planet's numbers, beside `world.ron` in a planet's folder (see [`Params`]).
#[cfg(not(target_arch = "wasm32"))]
const PLANET_FILE: &str = "planet.ron";
/// Most places a planet's `world.ron` may list (the planet takes at most this many).
#[cfg(not(target_arch = "wasm32"))]
const MAX_PLACES: usize = 64;
/// The folder of scripts beside `world.ron`: a script is `scripts/<hash>.luau`.
#[cfg(not(target_arch = "wasm32"))]
const SCRIPTS_DIR: &str = "scripts";
/// The extension of a script's file name.
#[cfg(not(target_arch = "wasm32"))]
const SCRIPT_EXT: &str = ".luau";
/// The folder of agent files beside `world.ron`.
const AGENTS_DIR: &str = "agents";
/// The agent defs file in [`AGENTS_DIR`].
const DEFS_FILE: &str = "defs.json";
/// The agents' lines in [`AGENTS_DIR`] (what their `say` nodes show), optional.
const LINES_FILE: &str = "lines.json";
/// The agents' named places and routes in [`AGENTS_DIR`], optional.
const PLACES_FILE: &str = "places.json";
/// The folder of behaviour trees in [`AGENTS_DIR`], one `<id>.json` each.
const BRAINS: &str = "brains";
/// The folder of nav profiles in [`AGENTS_DIR`], one `<id>.json` each.
const PROFILES: &str = "profiles";
/// The folder of dialogues in [`AGENTS_DIR`], one `<id>.json` each (`vox_core::dialogue`).
const DIALOGUE: &str = "dialogue";
/// The extension of an agent file's name.
const AGENT_EXT: &str = ".json";
/// Most brain files, and most profile files, a folder may hold.
const MAX_AGENT_FILES: usize = 64;

/// What a world folder's `world.ron` says. Blocks are not here: they are in the zones.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct WorldFile {
    pub name: String,
    #[serde(default)]
    pub about: String,
    /// The size the world takes, if the level gave one (else [`Bounds::default`]).
    #[serde(default)]
    pub bounds: Option<Bounds>,
    /// The block names the zones' ids refer to: id = index + 1, 0 is air.
    pub palette: Vec<String>,
    /// The level's `world` object without its entities, as JSON (`null` when there is none).
    #[serde(default)]
    pub settings: Value,
    /// The level's other components (portals, objective, painted biomes), in the order
    /// [`vox_core::level::entities`] gives them. The settings are not here: see `settings`.
    #[serde(default)]
    pub entities: Vec<Component>,
    /// What makes the ground, when a generator does (a planet). A hand-built world has none, and
    /// its `world.ron` then says nothing about it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generator: Option<Generator>,
    /// The hand-made places set into a planet's ground, in the order they are listed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<PlaceRef>,
    /// A block's side in metres when it is not 0.25 (docs/design/world-block-size.md): 0.5 for a
    /// world of half-metre blocks. Absent means 0.25; anything but the two is refused on load
    /// ([`WorldFile::scale`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_m: Option<f32>,
}

impl WorldFile {
    /// The world's block size: [`vox_core::Scale::Quarter`] unless `block_m` says 0.5. An error
    /// names a `block_m` that is neither.
    pub fn scale(&self) -> Result<vox_core::Scale, String> {
        match self.block_m {
            None => Ok(vox_core::Scale::Quarter),
            Some(m) => vox_core::Scale::of(m).ok_or_else(|| format!("world.ron's block_m is {m}: a world's blocks are 0.25 or 0.5 m")),
        }
    }
}

/// What makes a world's ground, from `world.ron`'s `generator`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum Generator {
    /// A planet (`vox_core::planet`, ADR 0008): its seed, its size in tiles (east to west, then
    /// north to south), and the version of the code it was made for. Its numbers are in
    /// `planet.ron` beside `world.ron`.
    Planet { seed: u64, size: [i32; 2], version: u32 },
    /// A plain: `block` up to and including `height`, in every tile (`vox_core::generator::Flat`).
    Flat { block: String, height: i32 },
    /// Nothing: every chunk is empty (`vox_core::generator::Void`). A world of builders' work.
    Void,
}

impl Generator {
    /// The name `vox_core::generator::build` knows this generator by.
    pub fn name(&self) -> &'static str {
        match self {
            Generator::Planet { .. } => "planet",
            Generator::Flat { .. } => "flat",
            Generator::Void => "void",
        }
    }

    /// The generator this spec names, from `vox_core::generator`'s registry. A planet's map is
    /// built from `planet.ron` as well ([`Level::planet`]), so the caller hands it in; the other
    /// kinds need nothing more.
    pub fn build(&self, planet: Option<std::sync::Arc<vox_core::planet::Planet>>) -> Result<std::sync::Arc<dyn vox_core::generator::Generator>, Error> {
        let args = match self {
            Generator::Planet { .. } => vox_core::generator::Args { planet, ..Default::default() },
            Generator::Flat { block, height } => vox_core::generator::Args { block: Some(block.clone()), height: Some(*height), ..Default::default() },
            Generator::Void => vox_core::generator::Args::default(),
        };
        vox_core::generator::build(self.name(), &args).map_err(Error)
    }
}

/// A hand-made place in a planet, from `world.ron`'s `places`: another world folder, set into a
/// tile. `world` names a folder beside this one (`"yard"` is `<worlds>/yard`). The place's origin
/// is `at`, in its tile's blocks. Its own y is `y`, or else the one that puts its `floor` on the
/// ground under the origin. The ground round it eases to the generated ground over `blend` blocks.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PlaceRef {
    pub name: String,
    pub world: String,
    pub tile: [i32; 2],
    pub at: [i32; 2],
    #[serde(default)]
    pub y: Option<i32>,
    /// The top of the place's ground, in its own y (the yard's grass top is -1).
    pub floor: i32,
    pub blend: i32,
    /// The biome inside the footprint, by name (`data/biomes.json`).
    pub biome: String,
}

/// A level's agent files: the defs, the behaviour trees and the nav profiles, parsed and checked
/// together. The text of each file is kept in `sources`, so a folder is written back as it was read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AgentFiles {
    /// `agents/defs.json`: the agents, by id.
    pub defs: AgentDefs,
    /// `agents/brains/<id>.json`: the behaviour trees, by id.
    pub brains: Brains,
    /// `agents/profiles/<id>.json`: the nav profiles, by id.
    pub profiles: BTreeMap<String, Profile>,
    /// `agents/lines.json`: what the agents' `say` nodes show, by line name (empty without the file).
    pub lines: Lines,
    /// `agents/places.json`: the named places and routes a brain's `move_to` and `patrol` use (empty without the file).
    pub places: Places,
    /// `agents/dialogue/<id>.json`: what agents say when a player talks to them, by id.
    pub dialogues: BTreeMap<String, Dialogue>,
    /// Each file's text, by its path in the folder (`agents/defs.json`, `agents/lines.json`,
    /// `agents/brains/<id>.json`, `agents/profiles/<id>.json`, `agents/dialogue/<id>.json`). This is what [`Level::write_dir`] writes.
    pub sources: BTreeMap<String, String>,
}

impl AgentFiles {
    /// The agent files from their sources (path in the folder, to text), checked as values from a
    /// folder are: each path has one of the three shapes, a brain or profile file's id is its file
    /// name, each file parses (the parsers cap the text), no more than [`MAX_AGENT_FILES`] of each
    /// kind, every def names a tree and a profile that are held, and the trees pass
    /// [`Brains::validate`]. An error names the file.
    pub fn from_sources(sources: BTreeMap<String, String>) -> Result<AgentFiles, String> {
        let defs_path = defs_key();
        let lines_path = format!("{AGENTS_DIR}/{LINES_FILE}");
        let mut defs = AgentDefs::default();
        let mut lines = Lines::default();
        let mut places = Places::default();
        let places_path = format!("{AGENTS_DIR}/{PLACES_FILE}");
        let mut brains = Brains::new();
        let mut profiles = BTreeMap::new();
        let mut dialogues = BTreeMap::new();
        let (mut n_brains, mut n_profiles) = (0usize, 0usize);
        for (path, text) in &sources {
            if *path == defs_path {
                defs = AgentDefs::parse(text)?;
            } else if *path == lines_path {
                lines = Lines::parse(text)?;
            } else if *path == places_path {
                places = Places::parse(text)?;
            } else if let Some(id) = agent_file_id(path, BRAINS) {
                n_brains += 1;
                if n_brains > MAX_AGENT_FILES {
                    return Err(format!("{AGENTS_DIR}/{BRAINS} holds more than {MAX_AGENT_FILES} files"));
                }
                let tree = Tree::parse(text).map_err(|e| format!("{path}: {e}"))?;
                if tree.id != id {
                    return Err(format!("{path}: the tree in it is brain \"{}\"", tree.id));
                }
                brains.insert(tree).map_err(|e| format!("{path}: {e}"))?;
            } else if let Some(id) = agent_file_id(path, PROFILES) {
                n_profiles += 1;
                if n_profiles > MAX_AGENT_FILES {
                    return Err(format!("{AGENTS_DIR}/{PROFILES} holds more than {MAX_AGENT_FILES} files"));
                }
                let profile = Profile::parse(text).map_err(|e| format!("{path}: {e}"))?;
                if profile.id != id {
                    return Err(format!("{path}: the profile in it is \"{}\"", profile.id));
                }
                profiles.insert(id.to_string(), profile);
            } else if let Some(id) = agent_file_id(path, DIALOGUE) {
                if dialogues.len() >= MAX_AGENT_FILES {
                    return Err(format!("{AGENTS_DIR}/{DIALOGUE} holds more than {MAX_AGENT_FILES} files"));
                }
                let d = Dialogue::parse(text).map_err(|e| format!("{path}: {e}"))?;
                if d.id != id {
                    return Err(format!("{path}: the dialogue in it is \"{}\"", d.id));
                }
                dialogues.insert(id.to_string(), d);
            } else {
                return Err(format!("{path} is not a file an agents folder holds"));
            }
        }
        for def in defs.defs.values() {
            let BrainRef::Tree(tree) = &def.brain;
            if brains.get(tree).is_none() {
                return Err(format!(
                    "{defs_path}: agent \"{}\" names brain \"{tree}\", which {AGENTS_DIR}/{BRAINS}/ has no file for",
                    def.id
                ));
            }
            if let Some(d) = &def.dialogue
                && !dialogues.contains_key(d)
            {
                return Err(format!(
                    "{defs_path}: agent \"{}\" names dialogue \"{d}\", which {AGENTS_DIR}/{DIALOGUE}/ has no file for",
                    def.id
                ));
            }
            if !profiles.contains_key(&def.profile) {
                return Err(format!(
                    "{defs_path}: agent \"{}\" names profile \"{}\", which {AGENTS_DIR}/{PROFILES}/ has no file for",
                    def.id, def.profile
                ));
            }
        }
        brains.validate().map_err(|e| format!("{AGENTS_DIR}/{BRAINS}: {e}"))?;
        Ok(AgentFiles { defs, brains, profiles, lines, places, dialogues, sources })
    }
}

/// The path of the defs file in a folder: `agents/defs.json`.
fn defs_key() -> String {
    format!("{AGENTS_DIR}/{DEFS_FILE}")
}

/// The id of an agent file at `path` in a folder, when it is `agents/<kind>/<id>.json`: the
/// part between the folder and the extension, which is non-empty and has no `/` or `.` in it.
fn agent_file_id<'a>(path: &'a str, kind: &str) -> Option<&'a str> {
    let rest = path.strip_prefix(AGENTS_DIR)?.strip_prefix('/')?.strip_prefix(kind)?.strip_prefix('/')?;
    let id = rest.strip_suffix(AGENT_EXT)?;
    (!id.is_empty() && !id.contains(['/', '.'])).then_some(id)
}

/// A world: what `world.ron` says, and its zones' blocks.
#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    pub file: WorldFile,
    /// Sorted by key, each non-empty.
    pub zones: Vec<Zone>,
    /// A planet's numbers, from `planet.ron` (the defaults when the file is absent). `None` for
    /// a world with no planet generator.
    pub params: Option<Params>,
    /// The scripts the level's triggers name, by the hash of their source (the trigger's `script`).
    /// Written to `scripts/<hash>.luau`. Empty for a level with no triggers.
    pub scripts: BTreeMap<Hash, String>,
    /// The agent files in `agents/` (defs, behaviour trees and nav profiles). Empty for a level
    /// with no agents.
    pub agents: AgentFiles,
}

impl Level {
    /// A JSON level as a folder's contents. `palette` is the block list the level's names are
    /// looked up in (`vox_core::palette_names` of `data/blocks.json`); the folder keeps all of
    /// it, so its ids match the JSON's.
    pub fn from_json(text: &str, palette: &[String]) -> Result<Level, Error> {
        // a level with triggers is refused here (its entities need their scripts): use from_json_in
        let components = json_level::entities(text).map_err(Error)?;
        Self::from_components(text, palette, components, BTreeMap::new(), AgentFiles::default())
    }

    /// As [`Level::from_json`], for a level whose agents its `<stem>.agents/` folder defines: the
    /// folder's `defs.json`, `brains/*.json` and `profiles/*.json` are read (each with the cap its
    /// parser has), checked, and kept as the level's agent files. A folder that is absent gives no
    /// agent files, so a level with `world.agents` and no folder is refused. Its triggers' scripts
    /// are read from `scripts_dir` as [`Level::from_json_in`] does.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_json_with_agents(text: &str, palette: &[String], scripts_dir: &Path, agents_dir: &Path) -> Result<Level, Error> {
        let agents = AgentFiles::from_sources(read_agent_sources(agents_dir)?).map_err(Error)?;
        Self::from_json_parts(text, palette, scripts_dir, agents)
    }

    /// As [`Level::from_json`], for a level whose triggers name scripts: each script a trigger
    /// names is read from `scripts_dir` (a level's `<stem>.scripts/`, scripting.md, Level files),
    /// checked and hashed. A missing or bad script is an error that names it.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_json_in(text: &str, palette: &[String], scripts_dir: &Path) -> Result<Level, Error> {
        Self::from_json_parts(text, palette, scripts_dir, AgentFiles::default())
    }

    /// The scripts and the entities of a JSON level, with the agent files it was given. A level
    /// with placed agents is refused unless its files hold each agent's def.
    #[cfg(not(target_arch = "wasm32"))]
    fn from_json_parts(text: &str, palette: &[String], scripts_dir: &Path, agents: AgentFiles) -> Result<Level, Error> {
        let v: Value = serde_json::from_str(text).map_err(|e| Error(e.to_string()))?;
        let mut hashes: BTreeMap<String, Hash> = BTreeMap::new();
        let mut scripts = BTreeMap::new();
        if let Some(list) = v.get("world").and_then(|w| w.get("triggers")) {
            for t in vox_core::trigger::parse_level(list).map_err(Error)? {
                if hashes.contains_key(&t.script) {
                    continue;
                }
                let source = read_script(scripts_dir, &t.script)?;
                let h = script::hash(&source);
                hashes.insert(t.script, h);
                let source = String::from_utf8(source).map_err(|_| Error("a script isn't UTF-8".into()))?;
                scripts.insert(h, source);
            }
        }
        let resolve = |stem: &str| hashes.get(stem).map(|h| h.0).ok_or_else(|| format!("no script `{stem}`"));
        let components = json_level::entities_with(text, &resolve).map_err(Error)?;
        Self::from_components(text, palette, components, scripts, agents)
    }

    /// The level from its entities (as `vox_core::level` gives them), its scripts and its agent
    /// files. Each placed agent must name a def the agent files hold.
    fn from_components(
        text: &str,
        palette: &[String],
        components: Vec<Component>,
        scripts: BTreeMap<Hash, String>,
        agents: AgentFiles,
    ) -> Result<Level, Error> {
        for c in &components {
            if let Component::Agent(a) = c {
                if agents.sources.is_empty() {
                    return Err(Error(format!(
                        "world.agents places agent `{}`, but the level has no agents folder (`<stem>.agents/`)",
                        a.def
                    )));
                }
                if !agents.defs.defs.contains_key(&a.def) {
                    return Err(Error(format!(
                        "world.agents places agent `{}`, which the agents folder's {DEFS_FILE} has no def for",
                        a.def
                    )));
                }
            }
        }
        let v: Value = serde_json::from_str(text).map_err(|e| Error(e.to_string()))?;
        let text_of = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let bounds = json_level::bounds(text);
        let kinds = u16::try_from(palette.len()).map_err(|_| Error("a palette of more than 65535 blocks".into()))?;
        let mut world = World::new(bounds.unwrap_or_default(), kinds);
        json_level::fill(&mut world, text, palette).map_err(Error)?;

        // the settings are one of the entities, and go to their own field
        let mut settings = Value::Object(serde_json::Map::new());
        let mut entities = Vec::new();
        for c in components {
            match c {
                Component::Settings(s) => {
                    settings = serde_json::from_str(&s.json).map_err(|e| Error(format!("settings: {e}")))?;
                }
                other => entities.push(other),
            }
        }

        let mut by_zone: BTreeMap<ZoneKey, Vec<(ChunkKey, &Chunk)>> = BTreeMap::new();
        for k in world.keys() {
            if let Some(c) = world.chunk(k) {
                by_zone.entry(zone_of(k)).or_default().push((k, c));
            }
        }
        // written the way Zone writes its chunks (sorted by y, z, x), so a read-back Level is
        // equal to this one; the BTreeMap keeps the zones sorted by key
        let zones = by_zone
            .into_iter()
            .map(|(key, mut chunks)| {
                chunks.sort_by_key(|(k, _)| (k.0[1], k.0[2], k.0[0]));
                Zone::from_chunks(key, 0, chunks)
            })
            .collect();

        let file = WorldFile {
            name: text_of("name"),
            about: text_of("about"),
            bounds,
            palette: palette.to_vec(),
            settings,
            entities,
            generator: None,
            places: Vec::new(),
            block_m: None,
        };
        check_scripts(&file, &scripts)?;
        Ok(Level { file, zones, params: None, scripts, agents })
    }

    /// This quarter-metre level made into half-metre blocks (docs/design/world-block-size.md):
    /// each 2 × 2 × 2 cube of blocks becomes one (`vox_core::rescale::halve`), every place and
    /// size in blocks is halved (`rescale::component_by`, `settings_by`), and `block_m` says 0.5.
    /// Props keep their 5 cm positions. Refused for a level already at half-metre blocks or one
    /// with a planet generator (its ground is made, not stored).
    pub fn halved(&self) -> Result<Level, Error> {
        if self.file.scale().map_err(Error)? != vox_core::Scale::Quarter {
            return Err(Error("the level's blocks are already half a metre".into()));
        }
        if self.file.generator.is_some() {
            return Err(Error("a planet is made by its generator, not halved".into()));
        }
        let kinds = u16::try_from(self.file.palette.len()).map_err(|_| Error("a palette of more than 65535 blocks".into()))?;
        let mut world = World::new(self.bounds().unwrap_or_default(), kinds);
        self.fill(&mut world, &self.file.palette)?;
        let half = vox_core::rescale::halve(&world);
        let mut by_zone: BTreeMap<ZoneKey, Vec<(ChunkKey, &Chunk)>> = BTreeMap::new();
        for k in half.keys() {
            if let Some(c) = half.chunk(k) {
                by_zone.entry(zone_of(k)).or_default().push((k, c));
            }
        }
        let zones = by_zone
            .into_iter()
            .map(|(key, mut chunks)| {
                chunks.sort_by_key(|(k, _)| (k.0[1], k.0[2], k.0[0]));
                Zone::from_chunks(key, 0, chunks)
            })
            .collect();
        let mut file = self.file.clone();
        file.bounds = self.file.bounds.map(|_| half.bounds);
        file.settings = vox_core::rescale::settings_by(&self.file.settings, 1, 2);
        file.entities = self.file.entities.iter().map(|c| vox_core::rescale::component_by(c, 1, 2)).collect();
        file.block_m = Some(vox_core::Scale::Half.block_m());
        Ok(Level { file, zones, params: self.params.clone(), scripts: self.scripts.clone(), agents: self.agents.clone() })
    }

    /// The world's size, if it gave one.
    pub fn bounds(&self) -> Option<Bounds> {
        self.file.bounds
    }

    /// The settings as JSON text; `{}` when there are none.
    pub fn settings_json(&self) -> String {
        settings_text(&self.file.settings)
    }

    /// The level's components, as [`vox_core::level::entities`] gives them for the JSON this
    /// folder came from: the entities in order, then the settings last.
    pub fn components(&self) -> Vec<Component> {
        let mut out = self.file.entities.clone();
        out.push(Component::Settings(Settings { json: self.settings_json() }));
        out
    }

    /// Put the blocks into `world`, only the cells inside its bounds. `palette` is the block
    /// list of this build; each name in the folder's palette is looked up in it, and a name
    /// it doesn't have is an error (named), before anything is set. Air in the zones is left
    /// as it is: the folder's chunks hold the blocks, so a fresh world gets exactly them.
    /// Returns how many blocks were set.
    pub fn fill(&self, world: &mut World, palette: &[String]) -> Result<usize, Error> {
        self.put(world, palette, [0; 3])
    }

    /// Like [`Level::fill`], with every block `offset` from where the folder has it: how a place
    /// goes into a planet's tile. Air is left out (as `fill` leaves it), so the ground round the
    /// place stays. Cells outside `world.bounds` are skipped.
    pub fn overlay(&self, world: &mut World, palette: &[String], offset: [i32; 3]) -> Result<usize, Error> {
        self.put(world, palette, offset)
    }

    fn put(&self, world: &mut World, palette: &[String], offset: [i32; 3]) -> Result<usize, Error> {
        // ids are u16, so a build's palette longer than that can't be numbered
        if palette.len() > usize::from(u16::MAX) {
            return Err(Error("a palette of more than 65535 blocks".into()));
        }
        let map: Vec<u16> = self
            .file
            .palette
            .iter()
            .map(|name| {
                palette
                    .iter()
                    .position(|n| n == name)
                    .map(|i| i as u16 + 1)
                    .ok_or_else(|| Error(format!("no block called \"{name}\"")))
            })
            .collect::<Result<_, _>>()?;

        let mut set = 0;
        for z in &self.zones {
            for (k, chunk) in z.decode_chunks()? {
                // the chunk's lowest block in i64: a key from a folder can be any i32, and
                // key * 32 overflows i32 (ChunkKey::origin would panic in a debug build)
                let mut origin = k.0.map(|v| i64::from(v) * i64::from(CHUNK));
                for (o, d) in origin.iter_mut().zip(offset) {
                    *o = o.checked_add(i64::from(d)).ok_or_else(|| Error("a place's offset is too far out".into()))?;
                }
                if !box_overlaps(origin, &world.bounds) {
                    continue;
                }
                for y in 0..CHUNK {
                    for dz in 0..CHUNK {
                        for x in 0..CHUNK {
                            let Some(c) = cell_in(origin, [x, y, dz], &world.bounds) else {
                                continue;
                            };
                            // read at the folder's own cell (chunk-local), not where it lands
                            let id = chunk.get([x, y, dz]);
                            if id == 0 {
                                continue;
                            }
                            let target = map
                                .get(usize::from(id) - 1)
                                .copied()
                                .ok_or_else(|| Error(format!("block id {id} isn't in the folder's palette")))?;
                            world.set(c, target);
                            set += 1;
                        }
                    }
                }
            }
        }
        Ok(set)
    }

    /// Write the folder: `world.ron`, and each zone as `zones/<key>.blocks`. Zone blobs in
    /// `zones/` that this level doesn't have are removed, so the folder is this level after.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn write_dir(&self, dir: &Path) -> Result<(), Error> {
        // what is written must read back: the same check as reading
        check_scripts(&self.file, &self.scripts)?;
        check_agents(&self.agents)?;
        let zones_dir = dir.join(ZONES_DIR);
        fs::create_dir_all(&zones_dir)?;
        // planet.ron belongs to a planet and only to one: what is written must read back the same
        if matches!(self.file.generator, Some(Generator::Planet { .. })) != self.params.is_some() {
            return Err(Error("a planet's tuning (params) goes with a generator, and only with one".into()));
        }
        let text = ron::ser::to_string_pretty(&self.file, ron::ser::PrettyConfig::default())
            .map_err(|e| Error(format!("{WORLD_FILE}: {e}")))?;
        let mut keep = std::collections::BTreeSet::new();
        for z in &self.zones {
            let (blob, _) = z.encode()?;
            // what is written must read back: read_dir refuses a blob this big
            if blob.len() > crate::zone::MAX_DATA {
                return Err(Error(format!("zone {} is too big to write", z.key)));
            }
            let name = format!("{}{BLOCKS_EXT}", z.key);
            fs::write(zones_dir.join(&name), blob)?;
            keep.insert(name);
        }
        fs::write(dir.join(WORLD_FILE), text)?;
        // a planet's numbers go beside world.ron; a level without them has no planet.ron to keep
        let planet_path = dir.join(PLANET_FILE);
        match &self.params {
            Some(p) => {
                let text = ron::ser::to_string_pretty(p, ron::ser::PrettyConfig::default())
                    .map_err(|e| Error(format!("{PLANET_FILE}: {e}")))?;
                fs::write(&planet_path, text)?;
            }
            None => match fs::remove_file(&planet_path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            },
        }
        for entry in fs::read_dir(&zones_dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(BLOCKS_EXT) && !keep.contains(&name) {
                fs::remove_file(entry.path())?;
            }
        }
        // each script is written under its hash. Everything else in scripts/ goes too: read_dir
        // refuses any file a trigger doesn't name, so a stray file (a backup, .DS_Store) would
        // leave the folder unreadable.
        let scripts_dir = dir.join(SCRIPTS_DIR);
        if !self.scripts.is_empty() {
            fs::create_dir_all(&scripts_dir)?;
        }
        let mut keep_scripts = BTreeSet::new();
        for (h, source) in &self.scripts {
            let name = format!("{}{SCRIPT_EXT}", h.hex());
            fs::write(scripts_dir.join(&name), source)?;
            keep_scripts.insert(name);
        }
        if scripts_dir.is_dir() {
            for entry in fs::read_dir(&scripts_dir)? {
                let entry = entry?;
                let name = entry.file_name().to_string_lossy().into_owned();
                if keep_scripts.contains(&name) {
                    continue;
                }
                if entry.file_type()?.is_dir() {
                    fs::remove_dir_all(entry.path())?;
                } else {
                    fs::remove_file(entry.path())?;
                }
            }
        }
        write_agents(dir, &self.agents)?;
        Ok(())
    }

    /// The planet this folder makes, with its places (its `generator` must be a planet): the map
    /// from its seed, size and `planet.ron`, with each place set into its tile. A place's folder
    /// is `worlds/<world>`, read like any folder. Refused: a version other than
    /// [`vox_core::planet::VERSION`] (this build makes only its own version), and a place whose
    /// folder doesn't read. Returns the planet, and the places with their levels in the order
    /// `world.ron` lists them.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn planet(
        &self,
        worlds: &Path,
    ) -> Result<(vox_core::planet::Planet, Vec<(PlaceRef, Level)>), Error> {
        let Some(Generator::Planet { seed, size, version }) = self.file.generator.clone() else {
            return Err(Error("not a planet: world.ron has no planet generator".into()));
        };
        if version != vox_core::planet::VERSION {
            return Err(Error(format!(
                "planet version {version}: this build makes planet version {} only",
                vox_core::planet::VERSION
            )));
        }
        let params = self.params.clone().unwrap_or_default();
        let mut planet = vox_core::planet::Planet::new(seed, size, params).map_err(Error)?;
        // the planet folder's own settings are every tile's look (its sky, weather...); Home has none
        if let Value::Object(look) = &self.file.settings {
            planet.set_look(look.clone());
        }

        let mut shapes = Vec::with_capacity(self.file.places.len());
        let mut places = Vec::with_capacity(self.file.places.len());
        // the same checks as reading: a Level made in memory reaches here too
        check_file(&self.file)?;
        let scale = self.file.scale().map_err(Error)?;
        for place in &self.file.places {
            let level = Level::read_dir(&worlds.join(&place.world))
                .map_err(|e| Error(format!("place {}: {e}", place.name)))?;
            // a place's blocks are laid into the tiles' blocks one for one, so they must be the same size
            if level.file.scale().map_err(Error)? != scale {
                return Err(Error(format!(
                    "place {}: its blocks are {} m and the planet's {} m (vox-convert --half makes a half-metre copy)",
                    place.name,
                    level.file.scale().map_err(Error)?.block_m(),
                    scale.block_m()
                )));
            }
            let (lo, hi) = level
                .footprint()
                .map_err(|e| Error(format!("place {}: {e}", place.name)))?;
            // the origin on the map: the tile's centre plus the place's offset in its tile
            let tile = i64::from(vox_core::terrain::TILE);
            let origin = [
                i64::from(place.tile[0]) * tile + i64::from(place.at[0]),
                i64::from(place.tile[1]) * tile + i64::from(place.at[1]),
            ];
            let y = match place.y {
                Some(y) => y,
                None => {
                    // the ground under the origin, so the place's floor lands on it
                    let map = |v: i64| {
                        i32::try_from(v).map_err(|_| Error(format!("place {}: its origin is off the map", place.name)))
                    };
                    let ground = planet.natural_column(map(origin[0])?, map(origin[1])?).height;
                    i32::try_from(i64::from(ground) - i64::from(place.floor))
                        .map_err(|_| Error(format!("place {}: its floor is off the map", place.name)))?
                }
            };
            shapes.push(vox_core::planet::PlaceShape {
                name: place.name.clone(),
                tile: place.tile,
                at: [place.at[0], y, place.at[1]],
                lo,
                hi,
                floor: place.floor,
                blend: place.blend,
                biome: place.biome.clone(),
            });
            places.push((place.clone(), level));
        }
        planet.set_places(shapes).map_err(Error)?;
        Ok((planet, places))
    }

    /// The footprint of a place: its chunks' extents in x and z, in its own blocks, as the low
    /// corner and the high corner (exclusive). A folder with no blocks gets 8 blocks either way.
    #[cfg(not(target_arch = "wasm32"))]
    fn footprint(&self) -> Result<([i32; 2], [i32; 2]), String> {
        let mut lo = [i64::MAX; 2];
        let mut hi = [i64::MIN; 2];
        for zone in &self.zones {
            for (key, _, _) in &zone.chunks {
                // the key's x and z (its y is the middle one)
                for (a, axis) in [0usize, 2].into_iter().enumerate() {
                    let c = i64::from(key.0[axis]) * i64::from(CHUNK);
                    lo[a] = lo[a].min(c);
                    hi[a] = hi[a].max(c + i64::from(CHUNK));
                }
            }
        }
        if lo[0] > hi[0] || lo[1] > hi[1] {
            return Ok(([-8, -8], [8, 8]));
        }
        let conv = |v: i64| i32::try_from(v).map_err(|_| format!("footprint {v} is off the map"));
        Ok(([conv(lo[0])?, conv(lo[1])?], [conv(hi[0])?, conv(hi[1])?]))
    }

    /// Read a folder written by [`Level::write_dir`] (or made by hand): checked, never panics.
    /// A zone whose file name isn't its key's `<x>_<z>.blocks` is refused, as is a file over
    /// its size cap, anything that isn't a regular file (a symlink included), an entity that
    /// doesn't validate, and a folder with more than [`MAX_ZONES`] zone files or more than
    /// [`MAX_ZONE_BYTES`] of them. A folder with no `zones/` has no blocks.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_dir(dir: &Path) -> Result<Level, Error> {
        let text = read_capped(&dir.join(WORLD_FILE), MAX_WORLD_FILE)?;
        let text = String::from_utf8(text).map_err(|_| Error(format!("{WORLD_FILE} isn't UTF-8")))?;
        let file: WorldFile = ron::de::from_str(&text).map_err(|e| Error(format!("{WORLD_FILE}: {e}")))?;
        check_file(&file)?;
        let params = match &file.generator {
            Some(Generator::Planet { .. }) => Some(read_params(dir)?),
            Some(Generator::Flat { .. } | Generator::Void) | None => None,
        };

        // list the zone files and add up their sizes before reading any, so a folder that is
        // too big is refused early
        let zones_dir = dir.join(ZONES_DIR);
        let mut found: Vec<(String, PathBuf)> = Vec::new();
        let mut total = 0u64;
        if zones_dir.is_dir() {
            for entry in fs::read_dir(&zones_dir)? {
                let entry = entry?;
                let name = entry.file_name().to_string_lossy().into_owned();
                if !name.ends_with(BLOCKS_EXT) {
                    continue;
                }
                if found.len() == MAX_ZONES {
                    return Err(Error(format!("more than {MAX_ZONES} zone files")));
                }
                let path = entry.path();
                total = total.saturating_add(regular_file(&path)?.len());
                if total > MAX_ZONE_BYTES {
                    return Err(Error(format!("the zone files are more than {MAX_ZONE_BYTES} bytes")));
                }
                found.push((name, path));
            }
        }

        // the sizes above are from the file system; the bytes actually read are counted too,
        // in case a file grew between the two
        let mut read = 0u64;
        let mut zones = Vec::with_capacity(found.len());
        for (name, path) in found {
            let bytes = read_capped(&path, crate::zone::MAX_DATA as u64)?;
            read += bytes.len() as u64;
            if read > MAX_ZONE_BYTES {
                return Err(Error(format!("the zone files are more than {MAX_ZONE_BYTES} bytes")));
            }
            let zone = Zone::decode(&bytes)?;
            if format!("{}{BLOCKS_EXT}", zone.key) != name {
                return Err(Error(format!("zones/{name} holds zone {}", zone.key)));
            }
            zones.push(zone);
        }
        zones.sort_by_key(|z| z.key);
        let scripts = read_scripts(dir, &file)?;
        check_scripts(&file, &scripts)?;
        let agents = AgentFiles::from_sources(read_agent_sources(&dir.join(AGENTS_DIR))?).map_err(Error)?;
        Ok(Level { file, zones, params, scripts, agents })
    }
}

/// Whether the chunk box at `origin` (32 blocks a side) shares a block with `bounds`. Done in
/// i64, where a key's origin cannot overflow.
fn box_overlaps(origin: [i64; 3], bounds: &Bounds) -> bool {
    (0..3).all(|i| origin[i] < i64::from(bounds.hi[i]) && origin[i] + i64::from(CHUNK) > i64::from(bounds.lo[i]))
}

/// The cell at `origin + offset`, if it is inside `bounds`. The sum is checked, and the result
/// is narrowed to a cell only once it is known to be in the world.
fn cell_in(origin: [i64; 3], offset: [i32; 3], bounds: &Bounds) -> Option<[i32; 3]> {
    let mut c = [0i32; 3];
    for (i, slot) in c.iter_mut().enumerate() {
        let v = origin[i].checked_add(i64::from(offset[i]))?;
        if v < i64::from(bounds.lo[i]) || v >= i64::from(bounds.hi[i]) {
            return None;
        }
        *slot = i32::try_from(v).ok()?;
    }
    Some(c)
}

/// What a folder's `world.ron` may say, checked as values from the network are: every entity
/// validates, and the settings are a JSON object (or none) that validates as settings.
#[cfg(not(target_arch = "wasm32"))]
fn check_file(file: &WorldFile) -> Result<(), Error> {
    for (i, c) in file.entities.iter().enumerate() {
        // the settings have their own field; a second copy here would make two
        if matches!(c, Component::Settings(_)) {
            return Err(Error(format!(
                "{WORLD_FILE}: entity {i} is the settings; they go in `settings`"
            )));
        }
        c.validate()
            .map_err(|e| Error(format!("{WORLD_FILE}: entity {i}: {e}")))?;
    }
    file.scale().map_err(|e| Error(format!("{WORLD_FILE}: {e}")))?;
    if file.places.len() > MAX_PLACES {
        return Err(Error(format!(
            "{WORLD_FILE}: {} places: at most {MAX_PLACES}",
            file.places.len()
        )));
    }
    // a name is a folder's name, so it can't reach outside the worlds folder; and names are
    // unique, so a place can be found by its name
    let mut seen = std::collections::BTreeSet::new();
    for p in &file.places {
        if !seen.insert(p.name.as_str()) {
            return Err(Error(format!("{WORLD_FILE}: two places are called \"{}\"", p.name)));
        }
        for name in [&p.name, &p.world] {
            if !is_folder_name(name) {
                return Err(Error(format!(
                    "{WORLD_FILE}: place \"{}\": \"{name}\" must be lower-case letters, digits, '-' and '_' only",
                    p.name
                )));
            }
        }
    }
    if !matches!(file.settings, Value::Null | Value::Object(_)) {
        return Err(Error(format!("{WORLD_FILE}: settings must be a JSON object or null")));
    }
    Component::Settings(Settings {
        json: settings_text(&file.settings),
    })
    .validate()
    .map_err(|e| Error(format!("{WORLD_FILE}: settings: {e}")))
}

/// Whether `name` can name a world folder or a place: not empty, and only lower-case letters,
/// digits, '-' and '_' (no '/' and no '.', so never a path).
#[cfg(not(target_arch = "wasm32"))]
fn is_folder_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// The scripts a level's triggers name, checked as values from a folder are: each trigger's script
/// is in `scripts`, each script is named by a trigger, each passes [`script::check`], and each
/// hashes to the name it is kept under. No more scripts than a level may have triggers.
fn check_scripts(file: &WorldFile, scripts: &BTreeMap<Hash, String>) -> Result<(), Error> {
    let most = vox_core::trigger::MAX_LEVEL_TRIGGERS;
    if scripts.len() > most {
        return Err(Error(format!("{} scripts: a level has at most {most} triggers", scripts.len())));
    }
    let mut named = BTreeSet::new();
    for c in &file.entities {
        if let Component::Trigger(t) = c {
            let h = Hash(t.script);
            if !scripts.contains_key(&h) {
                return Err(Error(format!(
                    "trigger \"{}\" names script {}, which the level does not have",
                    t.name,
                    h.hex()
                )));
            }
            named.insert(h);
        }
    }
    for (h, source) in scripts {
        if !named.contains(h) {
            return Err(Error(format!("script {} is named by no trigger", h.hex())));
        }
        script::check(source.as_bytes()).map_err(|e| Error(format!("script {}: {e}", h.hex())))?;
        if script::hash(source.as_bytes()) != *h {
            return Err(Error(format!("script {} does not hash to its name", h.hex())));
        }
    }
    Ok(())
}

/// The source of a level's script `<stem>.luau` in `dir` (the level's `<stem>.scripts/`), read
/// with the cap a script may have, and checked. The error names the script.
#[cfg(not(target_arch = "wasm32"))]
fn read_script(dir: &Path, stem: &str) -> Result<Vec<u8>, Error> {
    let path = dir.join(format!("{stem}{SCRIPT_EXT}"));
    let source = read_capped(&path, script::MAX_SCRIPT as u64)
        .map_err(|e| Error(format!("script `{stem}` ({}): {e}", path.display())))?;
    script::check(&source).map_err(|e| Error(format!("script `{stem}`: {e}")))?;
    Ok(source)
}

/// The scripts in a folder's `scripts/`, by hash: one `<hash>.luau` for each script a trigger
/// names. Each is read with the script cap, checked, and kept only if it hashes to its name. A
/// file that no trigger names is refused, so the folder is the level it reads as.
#[cfg(not(target_arch = "wasm32"))]
fn read_scripts(dir: &Path, file: &WorldFile) -> Result<BTreeMap<Hash, String>, Error> {
    let named: BTreeSet<Hash> = file
        .entities
        .iter()
        .filter_map(|c| match c {
            Component::Trigger(t) => Some(Hash(t.script)),
            _ => None,
        })
        .collect();
    let most = vox_core::trigger::MAX_LEVEL_TRIGGERS;
    if named.len() > most {
        return Err(Error(format!("{} scripts: a level has at most {most} triggers", named.len())));
    }
    let name_of = |h: &Hash| format!("{}{SCRIPT_EXT}", h.hex());
    let scripts_dir = dir.join(SCRIPTS_DIR);
    if scripts_dir.is_dir() {
        for entry in fs::read_dir(&scripts_dir)? {
            let name = entry?.file_name().to_string_lossy().into_owned();
            if !named.iter().any(|h| name_of(h) == name) {
                return Err(Error(format!("{SCRIPTS_DIR}/{name} is not a script a trigger names")));
            }
        }
    }
    let mut scripts = BTreeMap::new();
    for h in &named {
        let name = name_of(h);
        let bytes = read_capped(&scripts_dir.join(&name), script::MAX_SCRIPT as u64)
            .map_err(|e| Error(format!("{SCRIPTS_DIR}/{name}: {e}")))?;
        script::check(&bytes).map_err(|e| Error(format!("{SCRIPTS_DIR}/{name}: {e}")))?;
        if script::hash(&bytes) != *h {
            return Err(Error(format!("{SCRIPTS_DIR}/{name} holds other source than its name gives")));
        }
        let source = String::from_utf8(bytes).map_err(|_| Error(format!("{SCRIPTS_DIR}/{name} isn't UTF-8")))?;
        scripts.insert(*h, source);
    }
    Ok(scripts)
}

/// The numbers in `planet.ron`, or the generator's defaults when the folder has no such file.
/// The file is read like `world.ron`: capped, and only if it is a regular file.
#[cfg(not(target_arch = "wasm32"))]
fn read_params(dir: &Path) -> Result<Params, Error> {
    let path = dir.join(PLANET_FILE);
    match fs::symlink_metadata(&path) {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Params::default()),
        Err(e) => return Err(e.into()),
    }
    let text = read_capped(&path, MAX_WORLD_FILE)?;
    let text = String::from_utf8(text).map_err(|_| Error(format!("{PLANET_FILE} isn't UTF-8")))?;
    ron::de::from_str::<Params>(&text).map_err(|e| Error(format!("{PLANET_FILE}: {e}")))
}

/// The settings as JSON text: `null` (none) is `{}`.
fn settings_text(v: &Value) -> String {
    match v {
        Value::Null => "{}".into(),
        v => v.to_string(),
    }
}

/// The metadata of a regular file. A symlink is refused, not followed; so are directories and
/// anything else that isn't a plain file.
#[cfg(not(target_arch = "wasm32"))]
fn regular_file(path: &Path) -> Result<fs::Metadata, Error> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() {
        return Err(Error(format!("{} isn't a regular file", path.display())));
    }
    Ok(meta)
}

/// The bytes of a regular file of at most `max` bytes. The read is capped too, so a file that
/// grows while it is read is refused rather than read to its end.
#[cfg(not(target_arch = "wasm32"))]
fn read_capped(path: &Path, max: u64) -> Result<Vec<u8>, Error> {
    let too_big = || Error(format!("{} is bigger than the limit of {max} bytes", path.display()));
    if regular_file(path)?.len() > max {
        return Err(too_big());
    }
    let mut bytes = Vec::new();
    File::open(path)?.take(max + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Err(too_big());
    }
    Ok(bytes)
}

/// Refuses agent files that would not read back as they are: the sources must parse to the values
/// held, since write_dir writes the sources and read_dir parses them.
#[cfg(not(target_arch = "wasm32"))]
fn check_agents(agents: &AgentFiles) -> Result<(), Error> {
    let again = AgentFiles::from_sources(agents.sources.clone()).map_err(Error)?;
    if again != *agents {
        return Err(Error("agents: the parsed files don't match their sources".into()));
    }
    Ok(())
}

/// Writes each agent source under its path, then removes what the folder holds beyond them (as
/// stale scripts are removed): read_dir refuses any other file in `agents/`.
#[cfg(not(target_arch = "wasm32"))]
fn write_agents(dir: &Path, agents: &AgentFiles) -> Result<(), Error> {
    // Nothing is written or removed through a link: a symlinked agents/ (or brains/, profiles/,
    // or file) would send the writes, and the removal of what is not a source, somewhere else.
    let root = dir.join(AGENTS_DIR);
    for folder in [root.clone(), root.join(BRAINS), root.join(PROFILES), root.join(DIALOGUE)] {
        match fs::symlink_metadata(&folder) {
            Ok(m) if m.is_dir() => {}
            Ok(_) => return Err(Error(format!("{} isn't a folder", folder.display()))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    for path in agents.sources.keys() {
        match fs::symlink_metadata(dir.join(path)) {
            Ok(m) if m.is_file() => {}
            Ok(_) => return Err(Error(format!("{path} isn't a file"))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    for (path, text) in &agents.sources {
        let file = dir.join(path);
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&file, text)?;
    }
    if !fs::symlink_metadata(&root).is_ok_and(|m| m.is_dir()) {
        return Ok(());
    }
    for entry in fs::read_dir(&root)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let key = format!("{AGENTS_DIR}/{name}");
        if (name == BRAINS || name == PROFILES || name == DIALOGUE) && entry.file_type()?.is_dir() {
            for sub in fs::read_dir(entry.path())? {
                let sub = sub?;
                let sub_key = format!("{key}/{}", sub.file_name().to_string_lossy());
                if !agents.sources.contains_key(&sub_key) {
                    remove_entry(&sub)?;
                }
            }
        } else if !agents.sources.contains_key(&key) {
            remove_entry(&entry)?;
        }
    }
    Ok(())
}

/// Removes a file, or a folder and all in it.
#[cfg(not(target_arch = "wasm32"))]
fn remove_entry(entry: &fs::DirEntry) -> Result<(), Error> {
    if entry.file_type()?.is_dir() {
        fs::remove_dir_all(entry.path())?;
    } else {
        fs::remove_file(entry.path())?;
    }
    Ok(())
}

/// The agent files of an agents folder `root` (a folder's `agents/`, or a JSON level's
/// `<stem>.agents/`), by path in the folder (`agents/...`), each read with the cap its parser has.
/// A missing folder has none. Anything else in it is refused, and so is a brain or profile folder
/// past [`MAX_AGENT_FILES`] files (refused before any is read).
#[cfg(not(target_arch = "wasm32"))]
fn read_agent_sources(root: &Path) -> Result<BTreeMap<String, String>, Error> {
    let mut sources = BTreeMap::new();
    match fs::symlink_metadata(root) {
        Ok(m) if m.is_dir() => {}
        Ok(_) => return Err(Error(format!("{AGENTS_DIR} isn't a folder"))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(sources),
        Err(e) => return Err(e.into()),
    }
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let key = format!("{AGENTS_DIR}/{name}");
        if name == DEFS_FILE {
            let text = read_agent_file(&entry.path(), &key, vox_core::agent::MAX_DEFS_TEXT as u64)?;
            sources.insert(key, text);
        } else if name == LINES_FILE {
            let text = read_agent_file(&entry.path(), &key, vox_core::agent::MAX_LINES_TEXT as u64)?;
            sources.insert(key, text);
        } else if name == PLACES_FILE {
            let text = read_agent_file(&entry.path(), &key, vox_core::agent_places::MAX_PLACES_TEXT as u64)?;
            sources.insert(key, text);
        } else if name == BRAINS || name == PROFILES || name == DIALOGUE {
            if !entry.file_type()?.is_dir() {
                return Err(Error(format!("{key} isn't a folder")));
            }
            let max: u64 = if name == BRAINS {
                vox_core::brain::MAX_TREE_BYTES as u64
            } else if name == DIALOGUE {
                vox_core::dialogue::MAX_DIALOGUE_BYTES as u64
            } else {
                vox_core::nav::PROFILE_MAX_BYTES as u64
            };
            read_agent_folder(&entry.path(), &name, max, &mut sources)?;
        } else {
            return Err(Error(format!(
                "{key} is not part of an agents folder, which holds {DEFS_FILE}, {LINES_FILE}, {PLACES_FILE}, {BRAINS}/, {PROFILES}/ and {DIALOGUE}/"
            )));
        }
    }
    Ok(sources)
}

/// The `<id>.json` files of one agent folder (`sub` is its name), each read into `out`. Every
/// entry must be a `.json` file; the count is checked before any file is read.
#[cfg(not(target_arch = "wasm32"))]
fn read_agent_folder(folder: &Path, sub: &str, max: u64, out: &mut BTreeMap<String, String>) -> Result<(), Error> {
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(AGENT_EXT) {
            return Err(Error(format!("{AGENTS_DIR}/{sub}/{name} isn't a {AGENT_EXT} file")));
        }
        if found.len() == MAX_AGENT_FILES {
            return Err(Error(format!("{AGENTS_DIR}/{sub} holds more than {MAX_AGENT_FILES} files")));
        }
        found.push((name, entry.path()));
    }
    for (name, path) in found {
        let key = format!("{AGENTS_DIR}/{sub}/{name}");
        let text = read_agent_file(&path, &key, max)?;
        out.insert(key, text);
    }
    Ok(())
}

/// The text of one agent file, read with its cap. The error names the file.
#[cfg(not(target_arch = "wasm32"))]
fn read_agent_file(path: &Path, key: &str, max: u64) -> Result<String, Error> {
    let bytes = read_capped(path, max).map_err(|e| Error(format!("{key}: {e}")))?;
    String::from_utf8(bytes).map_err(|_| Error(format!("{key} isn't UTF-8")))
}

#[cfg(test)]
mod tests;
