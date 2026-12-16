//! Markers: the places a generator wants the server to know about (where players start, the goal,
//! loot, mob spawns, lights), as plain data. A marker is not an entity: [`to_components`] makes the
//! ones that map onto the world's entity types (a spawn, an objective); the rest are for scripts
//! and agent placement, and for tests and tools that draw a map.

use super::template::Facing;
use crate::entity::{Component, Objective, Spawn};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkerKind {
    /// Where a player enters.
    Spawn,
    /// The objective: reaching it ends a raid.
    Goal,
    /// A place for loot to be put.
    Loot,
    /// A place for a mob to spawn.
    Mob,
    /// A light (the block is already placed; the marker is for tools).
    Light,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Marker {
    pub kind: MarkerKind,
    /// The block the marker stands in (feet), tile-local.
    pub at: [i64; 3],
    pub facing: Option<Facing>,
    /// The room the marker is in, by the plan's numbering (0 when the generator has no rooms).
    pub room: u32,
    /// What the marker is for, free text for scripts: `"altar"`, `"crypt_room"`.
    pub tag: String,
}

/// The degrees a level file's yaw means for a facing (the Crypt's exit faces 180 toward south).
fn yaw(f: Option<Facing>) -> f32 {
    match f {
        Some(Facing::North) | None => 0.0,
        Some(Facing::East) => 90.0,
        Some(Facing::South) => 180.0,
        Some(Facing::West) => 270.0,
    }
}

/// The entities for the markers that have one: each `Spawn` and each `Goal` (an objective named by
/// its tag, three blocks across). Feet are the block's middle, in blocks.
pub fn to_components(markers: &[Marker]) -> Vec<Component> {
    markers
        .iter()
        .filter_map(|m| {
            let at = [m.at[0] as f32 + 0.5, m.at[1] as f32, m.at[2] as f32 + 0.5];
            match m.kind {
                MarkerKind::Spawn => Some(Component::Spawn(Spawn {
                    at,
                    yaw: yaw(m.facing),
                })),
                MarkerKind::Goal => Some(Component::Objective(Objective {
                    name: m.tag.clone(),
                    at,
                    radius: 3.0,
                })),
                _ => None,
            }
        })
        .collect()
}
