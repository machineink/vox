//! vox-core: the rules every part of Vox shares, with no engine in them.
//!
//! - [`world`]: blocks in 32³ chunks, the world's bounds, edits and the checks on them.
//! - [`ray`]: which block the crosshair is on (a voxel walk).
//! - [`body`]: moving a box through the blocks (walking, falling, bumping into walls).
//! - [`walk_shape`]: which shape a walking body meets in a cell, for the client and the server alike.
//! - [`circuit`]: how charge moves through blocks in a tick (the solver, its rules and timers).
//! - [`reaction`]: the data-driven table of reactions (`data/reactions.json`): its checks and predicates.
//! - [`level`]: reading a level file (boxes of blocks) into a world.
//! - [`wire`]: the messages between a world server and its players.
//! - [`auth`]: sign-in tokens from the directory, checked by world servers.
//! - [`moves`]: how far a player can really move (the server's check on reported positions).
//! - [`neighbour`]: the link between neighbouring world servers (its handshake and heartbeat).
//! - [`netguard`]: which resolved network addresses are never fetched from (the SSRF guard shared by pack and OAuth-metadata fetching).
//! - [`terrain`]: generated ground for an atlas (a big map of tiles), the same on every machine.
//! - [`planet`]: the planet's map (tiles wrapping east to west, ice caps at the poles) from a seed, the same on every machine.
//! - [`noise`]: seeded value noise (the weather's wind, the fog's billows), the same on every machine.
//! - [`relief`]: the shallow dips in natural ground, from a seed, the same on every machine.
//! - [`wildlife`]: the ambient animals on a planet, where they are at a time and how they wander (client-drawn, not stored).
//! - [`portal`]: doorways to other places: where they are and where going through takes you.
//! - [`tree64`]: the far field's 4 × 4 × 4 tree for the GPU, built from the octree near the camera.
//! - [`entity`]: the things placed in a world beside its blocks (doorways, spawns, settings).
//! - [`generator`]: pluggable world generators: a trait, a stack of base, structure and dress layers, and a registry by name (the planet, a flat plain, the void).
//! - [`flow`]: water's flow rules: one pass of volume moves over the awake cells, as integers.
//! - [`trigger`]: script triggers, the entities that say when a script runs (what it watches, what it is given).
//! - [`rescale`]: converting a world saved at half-metre blocks to quarter-metre ones.
//! - [`pack`]: content packs: the blocks a world's required packs add, their names and ids.
//! - [`state`]: per-block state (fire's burning and char, snow, a plant's char), cleared with its block.
//! - [`light`]: a chunk's sky and block light, one byte a cell, run-length encoded and checked on decode.
//! - [`predict`]: a player's view of the world: confirmed blocks plus their own edits that
//!   the server hasn't answered yet.
//! - [`combat`]: combat's state: who a fighter is, a stamina pool, cooldowns, the swing lock and status effects (a slow, a knock-back).
//! - [`shard`]: which shard (host process) holds a planet's tile, the same in Rust and in the edge Worker.
//!
//! Positions in here are in blocks: block (x, y, z) spans x..x+1 etc. A block is [`BLOCK_M`]
//! metres (a quarter metre); sizes that are really metres (a body, a reach, a plot) are written
//! in metres and turned into blocks with [`in_blocks`], so the block size lives in one place.

pub mod agent;
pub mod agent_needs;
pub mod agent_professions;
pub mod agent_places;
pub mod auth;
pub mod biome;
pub mod blueprint;
pub mod body;
pub mod brain;
pub mod circuit;
pub mod combat;
pub mod dialogue;
pub mod edit;
pub mod entitle;
pub mod entity;
pub mod item;
pub mod flow;
pub mod gear;
pub mod generator;
pub mod health;
pub mod history;
pub mod icicle;
pub mod inventory;
pub mod level;
pub mod light;
pub mod loot;
pub mod movement;
pub mod moves;
pub mod nav;
pub mod nav_route;
pub mod neighbour;
pub mod netguard;
pub mod noise;
pub mod octree;
pub mod planet;
pub mod pack;
pub mod signed_pack;
pub mod plants;
pub mod pose;
pub mod portal;
pub mod predict;
pub mod probes;
pub mod quest;
pub mod reaction;
pub mod rules;
pub mod ray;
pub mod relief;
pub mod resume;
pub mod rubble;
pub mod rescale;
pub mod shape;
pub mod shard;
pub mod state;
pub mod sweep;
pub mod terrain;
pub mod travel;
pub mod tree64;
pub mod trigger;
pub mod walk_shape;
pub mod weather;
pub mod wildlife;
pub mod wire;
pub mod world;

pub use world::{Bounds, CHUNK, Cell, Chunk, ChunkKey, Why, World};

/// A block's side in metres, in every world (docs/design/block-scale.md). `data/blocks.json`
/// says the same (`block_size`), and [`block_size`] checks that it does.
pub const BLOCK_M: f32 = 0.25;

/// `metres` as a number of blocks.
pub const fn in_blocks(metres: f32) -> f32 {
    metres / BLOCK_M
}

/// `metres` as a whole number of blocks (rounded to the nearest).
pub const fn whole_blocks(metres: f32) -> i32 {
    (metres / BLOCK_M + 0.5) as i32
}

/// A world's block size (docs/design/world-block-size.md). Most worlds are [`Scale::Quarter`]
/// (0.25 m, [`BLOCK_M`]); a world's `world.ron` may say `block_m: 0.5` for [`Scale::Half`].
/// Only these two: every size that is a whole number of half-metres stays whole at both, and a
/// trip between them converts by exactly two.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Scale {
    /// 0.25 m blocks, the default.
    #[default]
    Quarter,
    /// 0.5 m blocks.
    Half,
}

impl Scale {
    /// A block's side in metres.
    pub const fn block_m(self) -> f32 {
        match self {
            Scale::Quarter => 0.25,
            Scale::Half => 0.5,
        }
    }

    /// `metres` as a number of blocks at this scale.
    pub const fn blocks(self, metres: f32) -> f32 {
        metres / self.block_m()
    }

    /// `metres` as a whole number of blocks at this scale (rounded to the nearest).
    pub const fn whole(self, metres: f32) -> i32 {
        (metres / self.block_m() + 0.5) as i32
    }

    /// The scale of blocks `block_m` metres across, if it is one of the two. Anything else
    /// (including a non-finite number from a file or the network) is `None`.
    pub fn of(block_m: f32) -> Option<Scale> {
        [Scale::Quarter, Scale::Half].into_iter().find(|s| (s.block_m() - block_m).abs() < 1e-6)
    }

    /// How many of this scale's blocks fit along one of `to`'s: 0.5 from quarter to half, 2
    /// from half to quarter. Positions and speeds in blocks are multiplied by it on a trip
    /// from a world at this scale to one at `to`.
    pub const fn ratio_to(self, to: Scale) -> f32 {
        self.block_m() / to.block_m()
    }
}

/// The full palette from `data/blocks.json` and `data/shapes.json`, in id order (id = index + 1;
/// 0 is air): the base blocks, then every shape family's variants (block-catalogue.md, section 7).
pub fn palette_names_with(blocks_json: &str, shapes_json: &str) -> Result<Vec<String>, String> {
    let bases = palette_names(blocks_json)?;
    let families = shape::Families::parse(shapes_json, &bases)?;
    Ok(shape::expand(&bases, &families))
}

/// The base block names from `data/blocks.json` alone, in id order (id = index + 1; 0 is air).
/// Variants are not in it: see [`palette_names_with`] for the palette a world uses.
pub fn palette_names(blocks_json: &str) -> Result<Vec<String>, String> {
    #[derive(serde::Deserialize)]
    struct File {
        blocks: Vec<Def>,
    }
    #[derive(serde::Deserialize)]
    struct Def {
        name: String,
    }
    let f: File = serde_json::from_str(blocks_json).map_err(|e| e.to_string())?;
    Ok(f.blocks.into_iter().map(|d| d.name).collect())
}

/// The block size in metres from `data/blocks.json`, which must be [`BLOCK_M`]: every rule
/// measured in blocks is worked out for that size, so a palette that says otherwise is refused
/// rather than played at the wrong scale.
pub fn block_size(blocks_json: &str) -> Result<f32, String> {
    let size = serde_json::from_str::<serde_json::Value>(blocks_json)
        .map_err(|e| e.to_string())?
        .get("block_size")
        .and_then(|s| s.as_f64())
        .ok_or("the palette has no block_size")? as f32;
    if (size - BLOCK_M).abs() > 1e-6 {
        return Err(format!("the palette's blocks are {size} m, but this build is made for {BLOCK_M} m blocks"));
    }
    Ok(size)
}

#[cfg(test)]
mod tests {
    use super::palette_names;
    use super::{BLOCK_M, Scale};

    #[test]
    fn scales_convert_metres_and_each_other() {
        assert_eq!(Scale::default().block_m(), BLOCK_M);
        assert_eq!(Scale::Half.blocks(1.8), 3.6);
        assert_eq!(Scale::Quarter.blocks(1.8), 7.2);
        assert_eq!(Scale::Half.whole(256.0), 512);
        assert_eq!(Scale::of(0.5), Some(Scale::Half));
        assert_eq!(Scale::of(0.25), Some(Scale::Quarter));
        assert_eq!(Scale::of(0.375), None);
        assert_eq!(Scale::of(f32::NAN), None);
        assert_eq!(Scale::Quarter.ratio_to(Scale::Half), 0.5);
        assert_eq!(Scale::Half.ratio_to(Scale::Quarter), 2.0);
        assert_eq!(Scale::Half.ratio_to(Scale::Half), 1.0);
    }

    use std::collections::HashSet;

    /// Block ids are append-only: a block's id is its position in `data/blocks.json`, and saved
    /// worlds that have no stored palette rely on those positions. New blocks go at the end;
    /// renaming or reordering the first 25 changes what saved worlds mean (block-catalogue.md 3.1).
    #[test]
    fn palette_first_25_names_are_fixed_and_unique() {
        let names = palette_names(include_str!("../../../data/blocks.json")).expect("blocks.json parses");
        let fixed = [
            "grass", "dirt", "stone", "cobblestone", "bricks", "planks", "log", "sand", "gravel",
            "snow", "leaves", "glass", "concrete", "metal", "tile", "lamp", "water", "obsidian",
            "basalt", "magma", "ash", "crystal", "fire", "pearl", "lumen",
        ];
        assert!(names.len() >= fixed.len(), "palette has {} blocks, expected at least 25", names.len());
        assert_eq!(&names[..fixed.len()], &fixed[..]);
        let mut seen = HashSet::new();
        for name in &names {
            assert!(seen.insert(name.as_str()), "duplicate block name {name:?}");
        }
    }

    /// The flowing water blocks are `water_1` to `water_8`: each is a hidden liquid with its level,
    /// and every level from 1 to 8 is there once. `water` is the source and has no level.
    #[test]
    fn palette_has_eight_flowing_levels() {
        let json: serde_json::Value = serde_json::from_str(include_str!("../../../data/blocks.json")).expect("blocks.json parses");
        let blocks = json["blocks"].as_array().expect("a blocks array");
        let mut levels = Vec::new();
        for b in blocks {
            let name = b["name"].as_str().expect("a name");
            if !name.starts_with("water") {
                continue;
            }
            if name == "water" {
                assert!(b.get("level").is_none(), "the source has no level");
                continue;
            }
            let level = b["level"].as_u64().unwrap_or_else(|| panic!("{name} has a level"));
            assert_eq!(name, format!("water_{level}"), "a flowing block is named for its level");
            assert!(b["liquid"] == true, "{name} is a liquid");
            assert!(b["hidden"] == true, "{name} is hidden from the wheel");
            levels.push(level);
        }
        levels.sort_unstable();
        assert_eq!(levels, (1..=8).collect::<Vec<u64>>(), "one flowing block for each level 1 to 8");
    }
}
