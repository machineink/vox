//! The generators by name, so a world spec (`world.ron`'s `generator`) can say which makes its
//! ground. The planet needs its map, which is built from the planet's own files, so the caller
//! hands it in; the others are made from their numbers.

use super::{Flat, Generator, Void};
use crate::planet::Planet;
use std::sync::Arc;

/// Every name [`build`] knows.
pub const NAMES: &[&str] = &["planet", "flat", "void"];

/// What [`build`] may need. Each field is read only by the generator it names.
#[derive(Clone, Default)]
pub struct Args {
    /// `planet`: the planet, already made from its seed, size and tuning.
    pub planet: Option<Arc<Planet>>,
    /// `flat`: the block's name (default `"stone"`) and the height of its top (default 0).
    pub block: Option<String>,
    pub height: Option<i32>,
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
        "void" => Ok(Arc::new(Void)),
        other => Err(format!(
            "no generator named \"{other}\" (known: {})",
            NAMES.join(", ")
        )),
    }
}
