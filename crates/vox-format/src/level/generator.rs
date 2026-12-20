//! `world.ron`'s `generator`: what makes a world's ground when the ground is made, not stored
//! (split out of `level.rs` to keep it under the file budget).

use super::{Component, Error, World};
use serde::{Deserialize, Serialize};

/// What makes a world's ground, from `world.ron`'s `generator`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum Generator {
    /// A planet (`vox_core::planet`, ADR 0008): its seed, its size in tiles (east to west, then
    /// north to south), and the version of the code it was made for. Its numbers are in
    /// `planet.ron` beside `world.ron`.
    Planet {
        seed: u64,
        size: [i32; 2],
        version: u32,
    },
    /// A plain: `block` up to and including `height`, in every tile (`vox_core::generator::Flat`).
    Flat { block: String, height: i32 },
    /// One template (a folder `<templates>/<template>`, [`crate::template`]) on a flat plain of `block`
    /// to `height`, turned by `seed`, with `permille` of the open ground scattered with `scatter`
    /// (none when empty). The host reads the folder and hands it to [`Generator::build`].
    Place {
        template: String,
        seed: u64,
        block: String,
        height: i32,
        scatter: String,
        permille: u32,
    },
    /// Nothing: every chunk is empty (`vox_core::generator::Void`). A world of builders' work.
    Void,
    /// Rooms and corridors cut from solid rock (`vox_core::generator::Dungeon`), from a seed. One
    /// party's copy is the same spec with another seed. Template rooms come from the pools the host
    /// hands [`Generator::build`] (`pools`); with none the rooms are procedural.
    Dungeon(vox_core::generator::DungeonParams),
    /// Streets, lots and buildings on a flat plain (`vox_core::generator::City`): roads in a grid,
    /// rings or curves, a plaza, buildings from template pools or made to fit.
    City(vox_core::generator::CityParams),
}

impl Generator {
    /// The name `vox_core::generator::build` knows this generator by.
    pub fn name(&self) -> &'static str {
        match self {
            Generator::Planet { .. } => "planet",
            Generator::Flat { .. } => "flat",
            Generator::Place { .. } => "place",
            Generator::Void => "void",
            Generator::Dungeon(_) => "dungeon",
            Generator::City(_) => "city",
        }
    }

    /// The generator this spec names, from `vox_core::generator`'s registry. A planet's map is
    /// built from `planet.ron` as well ([`Level::planet`]), so the caller hands it in; the other
    /// kinds need nothing more; a place needs its template, read from the folder its spec names.
    pub fn build(
        &self,
        planet: Option<std::sync::Arc<vox_core::planet::Planet>>,
        template: Option<std::sync::Arc<vox_core::generator::Template>>,
        pools: vox_core::generator::TemplatePools,
    ) -> Result<std::sync::Arc<dyn vox_core::generator::Generator>, Error> {
        use vox_core::generator::Args;
        let args = match self {
            Generator::Planet { .. } => Args {
                planet,
                ..Default::default()
            },
            Generator::Flat { block, height } => Args {
                block: Some(block.clone()),
                height: Some(*height),
                ..Default::default()
            },
            Generator::Place {
                template: name,
                seed,
                block,
                height,
                scatter,
                permille,
                ..
            } => Args {
                template: template.or_else(|| pools.named(name).cloned()),
                seed: Some(*seed),
                block: Some(block.clone()),
                height: Some(*height),
                scatter: Some(scatter.clone()),
                permille: Some(*permille),
                ..Default::default()
            },
            Generator::Void => Args::default(),
            Generator::Dungeon(params) => Args {
                dungeon: Some(params.clone()),
                pools,
                ..Default::default()
            },
            Generator::City(params) => Args {
                city: Some(params.clone()),
                pools,
                ..Default::default()
            },
        };
        vox_core::generator::build(self.name(), &args).map_err(Error)
    }
}

impl super::Level {
    /// Whether this world's ground is made by a generator other than a planet: the host and the
    /// server run it on a new world ([`Level::generate`]).
    pub fn is_generated(&self) -> bool {
        matches!(self.file.generator, Some(Generator::Flat { .. } | Generator::Place { .. } | Generator::Void | Generator::Dungeon(_) | Generator::City(_)))
    }

    /// Makes the ground of a generated world into `world` (over what [`Level::fill`] put, so a
    /// folder's own zones win nothing: they are laid first and the generator over them) and returns
    /// the entities its markers stand for (a spawn and an objective). `instance` is the id of the
    /// world's copy, if it is one: a dungeon is the spec with a seed mixed from it. An empty list
    /// for a world with no generator of this kind.
    pub fn generate(&self, world: &mut World, palette: &[String], pools: &vox_core::generator::TemplatePools, instance: Option<&str>) -> Result<Vec<Component>, Error> {
        if !self.is_generated() {
            return Ok(Vec::new());
        }
        let Some(spec) = self.instance_spec(instance) else {
            return Ok(Vec::new());
        };
        let made = spec.build(None, None, pools.clone())?;
        made.fill(world, [0, 0], palette, vox_core::generator::Detail::Full);
        Ok(vox_core::generator::to_components(&made.markers([0, 0])))
    }

    /// The generator as one copy of the world runs it: a dungeon's or a city's spec has a seed
    /// mixed from `instance`, any other is as the file has it. The one place that rule lives, for
    /// the ground, the markers and the rules to agree. `None` for a world with no generator.
    fn instance_spec(&self, instance: Option<&str>) -> Option<Generator> {
        Some(match (self.file.generator.as_ref()?, instance) {
            (Generator::Dungeon(p), Some(key)) => Generator::Dungeon(p.for_instance(key)),
            (Generator::City(p), Some(key)) => Generator::City(p.for_instance(key)),
            (g, _) => g.clone(),
        })
    }

    /// The markers of a generated world (spawn, goal, loot, mobs, lights; tile-local, in blocks),
    /// for the same `instance` as [`Level::generate`] takes: what [`Level::generate`] turns into
    /// entities is these, and the rest (loot, mobs) is for the server's encounter planning. Empty
    /// for a world with no generator of this kind.
    pub fn markers(&self, pools: &vox_core::generator::TemplatePools, instance: Option<&str>) -> Result<Vec<vox_core::generator::Marker>, Error> {
        if !self.is_generated() {
            return Ok(Vec::new());
        }
        let Some(spec) = self.instance_spec(instance) else {
            return Ok(Vec::new());
        };
        Ok(spec.build(None, None, pools.clone())?.markers([0, 0]))
    }

    /// The world's rules: what `world.ron` says, with the generator's preset when the file names
    /// none, and the generator's special places after the file's zones. Checked: a preset that
    /// does not exist is an error. Cheap for a world with neither.
    pub fn world_rules(&self, pools: &vox_core::generator::TemplatePools, instance: Option<&str>) -> Result<vox_core::rules::Rules, Error> {
        let mut rules = self.file.rules.clone().unwrap_or_default();
        if self.is_generated() && let Some(spec) = self.instance_spec(instance) {
            let made = spec.build(None, None, pools.clone())?;
            rules = rules.with_preset(made.rules().unwrap_or("")).with_zones(made.zones([0, 0]));
        }
        rules.validate().map_err(Error)?;
        Ok(rules)
    }
}

impl super::Level {
    /// A top-down picture of a generated world, for the editor and for authors: every `step`-th
    /// column in the world's bounds coloured by its highest block (a colour made from the block's
    /// name, darker toward the bottom), as a binary PPM (`P6`) and its width and height. The world
    /// is made as a server would make it (`generate`), so what is drawn is what players get.
    /// An error for a world with no generator or no bounds.
    pub fn preview_ppm(&self, pools: &vox_core::generator::TemplatePools, step: i32) -> Result<(Vec<u8>, [usize; 2]), Error> {
        let Some(bounds) = self.bounds().filter(|_| self.is_generated()) else {
            return Err(Error("a preview needs a generated world with a size".into()));
        };
        let names = &self.file.palette;
        let mut world = vox_core::World::new(bounds, names.len() as u16);
        self.generate(&mut world, names, pools, None)?;
        let step = step.clamp(1, 64);
        let colours: Vec<[u8; 3]> = names.iter().map(|n| colour_of(n)).collect();
        let (w, d) = (((bounds.hi[0] - bounds.lo[0]) / step) as usize, ((bounds.hi[2] - bounds.lo[2]) / step) as usize);
        let mut out = format!("P6\n{w} {d}\n255\n").into_bytes();
        for zi in 0..d as i32 {
            for xi in 0..w as i32 {
                let (x, z) = (bounds.lo[0] + xi * step, bounds.lo[2] + zi * step);
                let top = (bounds.lo[1]..=bounds.hi[1]).rev().find(|&y| world.get([x, y, z]) != 0);
                let px = match top {
                    Some(y) => {
                        let c = colours.get(usize::from(world.get([x, y, z])) - 1).copied().unwrap_or([255, 0, 255]);
                        let shade = 160 + ((y - bounds.lo[1]) * 95 / (bounds.hi[1] - bounds.lo[1]).max(1)) as u32;
                        c.map(|v| (u32::from(v) * shade / 255) as u8)
                    }
                    None => [12, 12, 20],
                };
                out.extend_from_slice(&px);
            }
        }
        Ok((out, [w, d]))
    }
}

/// A colour for a block name: a hash of it, kept mid-bright so every block shows.
fn colour_of(name: &str) -> [u8; 3] {
    let mut h: u32 = 2166136261;
    for b in name.bytes() {
        h = (h ^ u32::from(b)).wrapping_mul(16777619);
    }
    [96 + (h & 0x7f) as u8, 96 + ((h >> 8) & 0x7f) as u8, 96 + ((h >> 16) & 0x7f) as u8]
}
