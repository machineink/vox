//! The generators by name, so a world spec (`world.ron`'s `generator`) can say which makes its
//! ground. The planet needs its map, which is built from the planet's own files, so the caller
//! hands it in; the others are made from their numbers.

use super::{City, CityParams, Dungeon, DungeonParams, Flat, Generator, PlaceTemplate, Template, TemplatePools, Void};
use crate::planet::Planet;
use std::sync::Arc;

/// Every name [`build`] knows.
pub const NAMES: &[&str] = &["planet", "flat", "void", "place", "dungeon", "city"];

/// What [`build`] may need. Each field is read only by the generator it names.
#[derive(Clone, Default)]
pub struct Args {
    /// `planet`: the planet, already made from its seed, size and tuning.
    pub planet: Option<Arc<Planet>>,
    /// `flat`: the block's name (default `"stone"`) and the height of its top (default 0).
    pub block: Option<String>,
    pub height: Option<i32>,
    /// `place`: the template, the seed that turns it, its slot swaps, and the scatter's block (none
    /// by default) and thickness in thousandths.
    pub template: Option<Arc<Template>>,
    pub seed: Option<u64>,
    pub swaps: Vec<(String, String)>,
    pub scatter: Option<String>,
    pub permille: Option<u32>,
    /// `dungeon`: its numbers and the template pools its rooms come from.
    pub dungeon: Option<DungeonParams>,
    /// `city`: its numbers (the pools are `pools`).
    pub city: Option<CityParams>,
    pub pools: TemplatePools,
}

/// The generator `name` names. An error names an unknown generator, or a planet asked for without
/// one in `args`.
pub fn build(name: &str, args: &Args) -> Result<Arc<dyn Generator>, String> {
    match name {
        "planet" => match &args.planet {
            Some(p) => Ok(p.clone()),
            None => Err("the planet generator needs a planet (seed, size and tuning)".into()),
        },
        "flat" => Ok(Arc::new(Flat {
            block: args.block.clone().unwrap_or_else(|| "stone".into()),
            height: args.height.unwrap_or(0),
        })),
        "place" => {
            let Some(template) = args.template.clone() else { return Err("the place generator needs a template".into()) };
            Ok(Arc::new(PlaceTemplate {
                template,
                seed: args.seed.unwrap_or(0),
                swaps: args.swaps.clone(),
                base: Flat { block: args.block.clone().unwrap_or_else(|| "stone".into()), height: args.height.unwrap_or(0) },
                scatter_block: args.scatter.clone().unwrap_or_default(),
                scatter_permille: args.permille.unwrap_or(0),
            }))
        }
        "city" => Ok(Arc::new(City::new(&args.city.clone().unwrap_or_default(), args.pools.clone()))),
        "dungeon" => Ok(Arc::new(Dungeon::new(&args.dungeon.clone().unwrap_or_default(), args.pools.clone()))),
        "void" => Ok(Arc::new(Void)),
        other => Err(format!(
            "no generator named \"{other}\" (known: {})",
            NAMES.join(", ")
        )),
    }
}
