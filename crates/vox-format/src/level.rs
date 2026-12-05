//! A world as a folder: `world.ron` for what people read, and the blocks as zone blobs in
//! `zones/`. Each zone is `zones/<x>_<z>.blocks`, a [`Zone`] as [`crate::zone`] writes it.
//!
//! ```text
//! world.ron          name, about, bounds, the block palette by name, settings, entities
//! zones/0_0.blocks   the blocks of zone 0,0 (chunk columns 0..16, 0..16), a zone blob
//! zones/-1_0.blocks  and so on; a zone with no blocks has no file
//! scripts/<hash>.luau  a script a trigger names (its hash is the trigger's `script`); a level
//!                      with no triggers has none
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
//! give the same blocks and entities. The folder functions use the file system, so they are
//! not built for wasm32.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use vox_core::{
    Bounds, CHUNK, Chunk, ChunkKey, World,
    entity::{Component, Settings},
    level as json_level,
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
}

/// What makes a world's ground, from `world.ron`'s `generator`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum Generator {
    /// A planet (`vox_core::planet`, ADR 0008): its seed, its size in tiles (east to west, then
    /// north to south), and the version of the code it was made for. Its numbers are in
    /// `planet.ron` beside `world.ron`.
    Planet { seed: u64, size: [i32; 2], version: u32 },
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
}

impl Level {
    /// A JSON level as a folder's contents. `palette` is the block list the level's names are
    /// looked up in (`vox_core::palette_names` of `data/blocks.json`); the folder keeps all of
    /// it, so its ids match the JSON's.
    pub fn from_json(text: &str, palette: &[String]) -> Result<Level, Error> {
        // a level with triggers is refused here (its entities need their scripts): use from_json_in
        let components = json_level::entities(text).map_err(Error)?;
        Self::from_components(text, palette, components, BTreeMap::new())
    }

    /// As [`Level::from_json`], for a level whose triggers name scripts: each script a trigger
    /// names is read from `scripts_dir` (a level's `<stem>.scripts/`, scripting.md, Level files),
    /// checked and hashed. A missing or bad script is an error that names it.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_json_in(text: &str, palette: &[String], scripts_dir: &Path) -> Result<Level, Error> {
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
        Self::from_components(text, palette, components, scripts)
    }

    /// The level from its entities (as `vox_core::level` gives them) and its scripts.
    fn from_components(
        text: &str,
        palette: &[String],
        components: Vec<Component>,
        scripts: BTreeMap<Hash, String>,
    ) -> Result<Level, Error> {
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
        };
        check_scripts(&file, &scripts)?;
        Ok(Level { file, zones, params: None, scripts })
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
        let zones_dir = dir.join(ZONES_DIR);
        fs::create_dir_all(&zones_dir)?;
        // planet.ron belongs to a planet and only to one: what is written must read back the same
        if self.file.generator.is_some() != self.params.is_some() {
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

        let mut shapes = Vec::with_capacity(self.file.places.len());
        let mut places = Vec::with_capacity(self.file.places.len());
        // the same checks as reading: a Level made in memory reaches here too
        check_file(&self.file)?;
        for place in &self.file.places {
            let level = Level::read_dir(&worlds.join(&place.world))
                .map_err(|e| Error(format!("place {}: {e}", place.name)))?;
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
            None => None,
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
        Ok(Level { file, zones, params, scripts })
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

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::{entity::Spawn, palette_names};

    /// `data/` at the repository root.
    fn data_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
    }

    fn palette() -> Vec<String> {
        palette_names(&fs::read_to_string(data_dir().join("blocks.json")).unwrap()).unwrap()
    }

    /// A folder under the temp dir, removed when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> TempDir {
            let p = std::env::temp_dir().join(format!("vox-level-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&p);
            TempDir(p)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn level_files(dir: &Path, out: &mut Vec<PathBuf>) {
        let mut entries: Vec<PathBuf> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                level_files(&p, out);
            } else if p.extension().is_some_and(|e| e == "json") {
                out.push(p);
            }
        }
    }

    /// The same blocks, cell by cell, and the same chunks (versions aside).
    fn same_blocks(a: &World, b: &World) {
        assert_eq!(a.bounds, b.bounds);
        assert_eq!(a.keys(), b.keys(), "chunks differ");
        assert_eq!(a.count(), b.count());
        for k in a.keys() {
            let (Some(ca), Some(cb)) = (a.chunk(k), b.chunk(k)) else {
                panic!("chunk {k:?} is missing");
            };
            let o = k.origin();
            for y in 0..CHUNK {
                for z in 0..CHUNK {
                    for x in 0..CHUNK {
                        let c = [o[0] + x, o[1] + y, o[2] + z];
                        assert_eq!(ca.get(c), cb.get(c), "block at {c:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn every_data_level_is_the_same_as_a_folder() {
        let pal = palette();
        let mut files = Vec::new();
        level_files(&data_dir().join("levels"), &mut files);
        assert!(files.len() >= 5, "found {} levels", files.len());
        for path in files {
            let text = fs::read_to_string(&path).unwrap();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let started = std::time::Instant::now();
            // a level's triggers name scripts in its `<stem>.scripts/` folder (as vox-convert reads them)
            let scripts = path.with_file_name(format!("{}.scripts", path.file_stem().unwrap().to_string_lossy()));
            let level = Level::from_json_in(&text, &pal, &scripts).unwrap_or_else(|e| panic!("{name}: {e}"));
            let dir = TempDir::new(&name);
            level.write_dir(&dir.0).unwrap_or_else(|e| panic!("{name}: {e}"));
            let back = Level::read_dir(&dir.0).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(back.file, level.file, "{name}: world.ron");
            // zones list their chunks in the order they were written (sorted), which a read
            // doesn't keep, so compare them in key order
            let by_key = |zs: &[Zone]| -> Vec<Zone> {
                zs.iter()
                    .map(|z| {
                        let mut z = z.clone();
                        z.chunks.sort_by_key(|(k, _, _)| *k);
                        z
                    })
                    .collect()
            };
            assert_eq!(by_key(&back.zones), by_key(&level.zones), "{name}: zones");

            let mut direct = World::new(level.bounds().unwrap_or_default(), pal.len() as u16);
            json_level::fill(&mut direct, &text, &pal).unwrap();
            let mut from_dir = World::new(level.bounds().unwrap_or_default(), pal.len() as u16);
            back.fill(&mut from_dir, &pal).unwrap();
            same_blocks(&direct, &from_dir);

            // a trigger's script is the hash of its file, which `from_json_in` took the same way
            let resolve = |stem: &str| -> Result<[u8; 16], String> {
                let src = fs::read(scripts.join(format!("{stem}.luau"))).map_err(|e| e.to_string())?;
                Ok(script::hash(&src).0)
            };
            assert_eq!(back.components(), json_level::entities_with(&text, &resolve).unwrap(), "{name}: components");
            // a converted level is not a planet, so its folder says nothing of one
            assert!(back.params.is_none() && back.file.generator.is_none() && back.file.places.is_empty(), "{name}: planet keys");
            assert_eq!(back.file.name, serde_json::from_str::<Value>(&text).unwrap()["name"].as_str().unwrap_or(""));
            println!("{name}: {} zones, {} blocks, round trip {:?}", back.zones.len(), from_dir.count(), started.elapsed());
        }
    }

    #[test]
    fn a_block_the_palette_lacks_is_named() {
        let pal = palette();
        let text = r#"{"name": "crafted", "boxes": [{ "block": "stone", "from": [0, 0, 0], "to": [2, 2, 2] }]}"#;
        let level = Level::from_json(text, &pal).unwrap();
        let dir = TempDir::new("missing-name");
        level.write_dir(&dir.0).unwrap();
        // the same folder, with its palette's "stone" renamed to a block this build doesn't have
        let ron_path = dir.0.join(WORLD_FILE);
        let ron = fs::read_to_string(&ron_path).unwrap();
        assert_eq!(ron.matches("\"stone\"").count(), 1);
        fs::write(&ron_path, ron.replace("\"stone\"", "\"lava\"")).unwrap();

        let back = Level::read_dir(&dir.0).unwrap();
        let mut world = World::new(Bounds::default(), pal.len() as u16);
        let err = back.fill(&mut world, &pal).unwrap_err();
        assert!(err.0.contains("lava"), "{err}");
        assert_eq!(world.count(), 0, "nothing is set when a name is missing");
    }

    #[test]
    fn a_zone_file_with_the_wrong_name_is_refused() {
        let pal = palette();
        let text = r#"{"boxes": [{ "block": "stone", "from": [0, 0, 0], "to": [2, 2, 2] }]}"#;
        let level = Level::from_json(text, &pal).unwrap();
        assert_eq!(level.zones.len(), 1);
        let dir = TempDir::new("wrong-zone-name");
        level.write_dir(&dir.0).unwrap();
        let zones = dir.0.join(ZONES_DIR);
        fs::rename(zones.join("0_0.blocks"), zones.join("3_3.blocks")).unwrap();
        let err = Level::read_dir(&dir.0).unwrap_err();
        assert!(err.0.contains("3_3.blocks"), "{err}");
    }

    #[test]
    fn writing_again_removes_zones_the_level_no_longer_has() {
        let pal = palette();
        let with = Level::from_json(r#"{"boxes": [{ "block": "stone", "from": [0, 0, 0], "to": [2, 2, 2] }]}"#, &pal).unwrap();
        let without = Level::from_json(r#"{"boxes": []}"#, &pal).unwrap();
        let dir = TempDir::new("stale");
        with.write_dir(&dir.0).unwrap();
        without.write_dir(&dir.0).unwrap();
        assert_eq!(Level::read_dir(&dir.0).unwrap(), without);
    }

    #[test]
    fn a_chunk_key_too_big_for_its_origin_is_skipped_not_a_panic() {
        // the largest x the zone format's key allows, and a y whose origin is past i32
        let pal = palette();
        let mut chunk = Chunk::default();
        chunk.set([0, 0, 0], 1);
        let key = ChunkKey([1_600_000_000, i32::MAX / 2, 0]);
        let zone = Zone::from_chunks(ZoneKey { x: 100_000_000, z: 0 }, 0, [(key, &chunk)]);
        let level = Level {
            file: WorldFile {
                name: "crafted".into(),
                about: String::new(),
                bounds: None,
                palette: vec!["stone".into()],
                settings: Value::Null,
                entities: Vec::new(),
                generator: None,
                places: Vec::new(),
            },
            zones: vec![zone],
            params: None,
            scripts: BTreeMap::new(),
        };
        let dir = TempDir::new("crafted-chunk");
        level.write_dir(&dir.0).unwrap();
        assert!(dir.0.join(ZONES_DIR).join("100000000_0.blocks").is_file());

        let back = Level::read_dir(&dir.0).unwrap();
        let mut world = World::new(Bounds::default(), pal.len() as u16);
        assert_eq!(back.fill(&mut world, &pal).unwrap(), 0);
        assert_eq!(world.count(), 0);
    }

    #[test]
    fn an_entity_with_a_non_finite_position_is_refused() {
        let dir = TempDir::new("nan-entity");
        let level = Level {
            file: WorldFile {
                name: "nan".into(),
                about: String::new(),
                bounds: None,
                palette: Vec::new(),
                settings: Value::Null,
                entities: vec![Component::Spawn(Spawn {
                    at: [f32::NAN, 0.0, 0.0],
                    yaw: 0.0,
                })],
                generator: None,
                places: Vec::new(),
            },
            zones: Vec::new(),
            params: None,
            scripts: BTreeMap::new(),
        };
        level.write_dir(&dir.0).unwrap();
        let err = Level::read_dir(&dir.0).unwrap_err();
        assert!(err.0.contains("entity 0"), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn a_world_ron_that_is_a_symlink_is_refused() {
        let real = TempDir::new("symlink-target");
        let level = Level::from_json(r#"{"name": "real", "boxes": []}"#, &palette()).unwrap();
        level.write_dir(&real.0).unwrap();
        let dir = TempDir::new("symlink-folder");
        fs::create_dir_all(&dir.0).unwrap();
        std::os::unix::fs::symlink(real.0.join(WORLD_FILE), dir.0.join(WORLD_FILE)).unwrap();
        let err = Level::read_dir(&dir.0).unwrap_err();
        assert!(err.0.contains("regular file"), "{err}");
    }

    #[test]
    fn a_json_level_written_and_read_back_is_equal() {
        // a box across four zones and several chunks in each, so the order of the chunks matters
        let text = r#"{"name": "round trip", "about": "four zones", "world": {"sky": "void"},
            "boxes": [{ "block": "stone", "from": [-40, 0, -40], "to": [40, 6, 40] }]}"#;
        let level = Level::from_json(text, &palette()).unwrap();
        assert!(level.zones.len() > 1, "found {} zones", level.zones.len());
        let dir = TempDir::new("round-trip");
        level.write_dir(&dir.0).unwrap();
        assert_eq!(Level::read_dir(&dir.0).unwrap(), level);
    }

    /// `data/worlds/`, where the committed world folders are (`home` and the places it uses).
    fn worlds_dir() -> PathBuf {
        data_dir().join("worlds")
    }

    #[test]
    fn home_is_a_planet_with_the_yard_as_its_first_place() {
        let home = Level::read_dir(&worlds_dir().join("home")).unwrap();
        assert_eq!(home.file.name, "Home");
        assert_eq!(
            home.file.generator,
            Some(Generator::Planet { seed: 7, size: [200, 200], version: 3 })
        );
        // the landing tile was made before version 3, so it is the whole legacy list (see planet.ron)
        assert_eq!(home.params, Some(Params { legacy: vec![[39, 154]], ..Params::default() }));
        assert_eq!(home.file.palette, palette());
        assert!(home.zones.is_empty(), "the planet makes the ground; home has no blocks of its own");
        // the yard, then the Crypt's gate; both name their height, so doorways elsewhere can name
        // arrival points in the landing tile's blocks (it is the natural ground there, below)
        assert_eq!(home.file.places.len(), 2);
        let yard = &home.file.places[0];
        assert_eq!((yard.name.as_str(), yard.world.as_str()), ("yard", "yard"));
        assert_eq!((yard.at, yard.y, yard.floor), ([0, 0], Some(21), -1));
        assert_eq!(home.file.places[1].name, "crypt-gate");
    }

    #[test]
    fn home_makes_its_planet_with_the_yard_on_the_ground() {
        let worlds = worlds_dir();
        let home = Level::read_dir(&worlds.join("home")).unwrap();
        let (planet, places) = home.planet(&worlds).unwrap();
        assert_eq!(planet.size, [200, 200]);
        assert_eq!(planet.places().len(), 2);
        let shape = &planet.places()[0];
        let (_, yard) = &places[0];
        assert_eq!(shape.name, "yard");

        // the footprint covers every chunk of the yard's blocks (footprints are whole chunks)
        let mut blocks = 0;
        for zone in &yard.zones {
            for (k, chunk) in zone.decode_chunks().unwrap() {
                if chunk.is_empty() {
                    continue;
                }
                blocks += 1;
                let o = k.origin();
                for a in 0..2 {
                    let axis = [0, 2][a];
                    assert!(
                        shape.lo[a] <= o[axis] && o[axis] + CHUNK <= shape.hi[a],
                        "chunk {o:?} outside the footprint {:?}..{:?}",
                        shape.lo,
                        shape.hi
                    );
                }
            }
        }
        assert!(blocks > 0, "the yard has no blocks");

        // the floor sits on the natural ground at the origin, and the planet's ground there is
        // the floor, so the yard stands on the ground it was set into
        let origin_x = i32::try_from(i64::from(shape.tile[0]) * 1024 + i64::from(shape.at[0])).unwrap();
        let origin_z = i32::try_from(i64::from(shape.tile[1]) * 1024 + i64::from(shape.at[2])).unwrap();
        let ground = planet.natural_column(origin_x, origin_z).height;
        assert_eq!(shape.at[1] + shape.floor, ground);
        assert_eq!(planet.column(origin_x, origin_z).height, ground);
    }

    #[test]
    fn orbit_hangs_over_the_planet_home_and_the_yards_tile() {
        let home = Level::read_dir(&worlds_dir().join("home")).unwrap();
        let orbit = Level::read_dir(&worlds_dir().join("orbit")).unwrap();
        let Some(Generator::Planet { seed, size, version }) = home.file.generator else { panic!("home has no planet") };
        let yard = home.file.places.iter().find(|p| p.name == "yard").expect("home has a yard");
        let below = &orbit.file.settings["planet_below"];
        assert_eq!(below["seed"], seed);
        assert_eq!(below["size"], serde_json::json!(size));
        assert_eq!(below["version"], version);
        assert_eq!(below["over"], serde_json::json!(yard.tile));
        // orbit gives its numbers as home's (the generator's defaults and the legacy list), so the
        // client's planet is home's planet over the legacy tiles too
        assert_eq!(home.params, Some(Params { legacy: vec![[39, 154]], ..Params::default() }));
        let below_params: Params = serde_json::from_value(below["params"].clone()).unwrap();
        assert_eq!(Some(below_params), home.params);
    }

    /// Reads a copy of `home`'s `world.ron` in a folder of its own, with `from` replaced by `to`.
    fn home_copy_with(dir: &TempDir, from: &str, to: &str) -> Result<Level, Error> {
        let ron = fs::read_to_string(worlds_dir().join("home").join(WORLD_FILE)).unwrap();
        assert!(ron.contains(from), "home's world.ron has no {from}");
        fs::create_dir_all(&dir.0).unwrap();
        fs::write(dir.0.join(WORLD_FILE), ron.replace(from, to)).unwrap();
        Level::read_dir(&dir.0)
    }

    #[test]
    fn a_place_outside_the_worlds_folder_is_refused() {
        let dir = TempDir::new("place-escape");
        let err = home_copy_with(&dir, "world: \"yard\"", "world: \"../x\"").unwrap_err();
        assert!(err.0.contains("../x"), "{err}");
    }

    #[test]
    fn a_planet_of_another_version_is_refused() {
        let dir = TempDir::new("planet-version");
        let (now, next) = (vox_core::planet::VERSION, vox_core::planet::VERSION + 1);
        let level = home_copy_with(&dir, &format!("version: {now}"), &format!("version: {next}")).unwrap();
        let err = level.planet(&worlds_dir()).unwrap_err();
        assert!(err.0.contains(&format!("planet version {next}")), "{err}");
    }

    /// A level with one trigger that names the script `altar`, as scripting.md's example has it.
    const ALTAR_LEVEL: &str = r#"{"name": "altar level", "world": {"triggers": [{"name": "altar",
        "script": "altar", "fn": "on_enter", "watch": {"box": {"from": [-6, 0, -22], "to": [6, 6, -10]}},
        "on": ["enter"], "params": {"message": "The altar hums."}}]}, "boxes": []}"#;
    const ALTAR_SRC: &str = "function on_enter(who)\n\treturn who\nend\n";

    /// The folder `altar.scripts/` beside the level `altar-level.json`, with `altar.luau` in it.
    fn altar_scripts(dir: &TempDir) -> PathBuf {
        let scripts = dir.0.join("altar-level.scripts");
        fs::create_dir_all(&scripts).unwrap();
        fs::write(scripts.join("altar.luau"), ALTAR_SRC).unwrap();
        scripts
    }

    #[test]
    fn a_level_with_a_script_round_trips_through_its_folder() {
        let pal = palette();
        let dir = TempDir::new("level-script-round-trip");
        let level = Level::from_json_in(ALTAR_LEVEL, &pal, &altar_scripts(&dir)).unwrap();
        let hash = script::hash(ALTAR_SRC.as_bytes());
        assert_eq!(level.scripts.len(), 1);
        assert_eq!(level.scripts.get(&hash).map(String::as_str), Some(ALTAR_SRC));
        assert!(level.file.entities.iter().any(|c| matches!(c, Component::Trigger(t) if t.script == hash.0)));

        let out = TempDir::new("level-script-round-trip-out");
        level.write_dir(&out.0).unwrap();
        assert!(out.0.join(SCRIPTS_DIR).join(format!("{}.luau", hash.hex())).is_file());
        assert_eq!(Level::read_dir(&out.0).unwrap(), level);
    }

    #[test]
    fn writing_a_level_clears_stray_files_from_its_scripts_folder() {
        let dir = TempDir::new("level-script-stray");
        let level = Level::from_json_in(ALTAR_LEVEL, &palette(), &altar_scripts(&dir)).unwrap();
        let out = TempDir::new("level-script-stray-out");
        let scripts = out.0.join(SCRIPTS_DIR);
        fs::create_dir_all(scripts.join("backup.d")).unwrap();
        fs::write(scripts.join(".DS_Store"), "x").unwrap();
        level.write_dir(&out.0).unwrap();
        assert!(!scripts.join(".DS_Store").exists());
        assert!(!scripts.join("backup.d").exists());
        assert_eq!(Level::read_dir(&out.0).unwrap(), level);
    }

    #[test]
    fn a_level_with_a_missing_script_names_it() {
        let dir = TempDir::new("level-script-missing");
        fs::create_dir_all(&dir.0).unwrap();
        let err = Level::from_json_in(ALTAR_LEVEL, &palette(), &dir.0).unwrap_err();
        assert!(err.0.contains("altar"), "{err}");
    }

    #[test]
    fn a_tampered_script_is_refused_on_read() {
        let dir = TempDir::new("level-script-tampered");
        let level = Level::from_json_in(ALTAR_LEVEL, &palette(), &altar_scripts(&dir)).unwrap();
        let out = TempDir::new("level-script-tampered-out");
        level.write_dir(&out.0).unwrap();
        let hex = script::hash(ALTAR_SRC.as_bytes()).hex();
        let path = out.0.join(SCRIPTS_DIR).join(format!("{hex}.luau"));

        // other source under the same name: the hash no longer matches
        fs::write(&path, "function on_enter(who)\n\treturn 'changed'\nend\n").unwrap();
        let err = Level::read_dir(&out.0).unwrap_err();
        assert!(err.0.contains(&hex), "{err}");

        // a control character is refused by the script check, before the hash
        fs::write(&path, "bad\0").unwrap();
        let err = Level::read_dir(&out.0).unwrap_err();
        assert!(err.0.contains("control"), "{err}");

        // a script no trigger names is refused, even a good one
        fs::write(&path, ALTAR_SRC).unwrap();
        let stray = "0".repeat(32);
        fs::write(out.0.join(SCRIPTS_DIR).join(format!("{stray}.luau")), ALTAR_SRC).unwrap();
        let err = Level::read_dir(&out.0).unwrap_err();
        assert!(err.0.contains(&stray), "{err}");
    }

    #[test]
    fn a_level_without_triggers_has_no_scripts() {
        let text = r#"{"name": "plain", "boxes": [{ "block": "stone", "from": [0, 0, 0], "to": [2, 2, 2] }]}"#;
        // no scripts folder is read when no trigger names one
        let none = TempDir::new("level-no-scripts");
        let level = Level::from_json_in(text, &palette(), &none.0).unwrap();
        assert!(level.scripts.is_empty());
        let dir = TempDir::new("level-no-triggers-out");
        level.write_dir(&dir.0).unwrap();
        assert!(!dir.0.join(SCRIPTS_DIR).exists());
        assert_eq!(Level::read_dir(&dir.0).unwrap(), level);
        assert_eq!(level, Level::from_json(text, &palette()).unwrap());
    }
}
