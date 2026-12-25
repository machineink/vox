//! Markers: the places a generator wants the server to know about (where players start, the goal,
//! loot, mob spawns, lights), as plain data. A marker is not an entity: [`to_components`] makes the
//! ones that map onto the world's entity types (a spawn, an objective); the rest are for scripts
//! and agent placement, and for tests and tools that draw a map.

use super::template::Facing;
use crate::entity::{Axis, Component, Dest, Objective, Portal, Spawn};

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
    /// A doorway out of the generated world: `at` is the middle of its sill, `facing` the way you
    /// walk through it, and the tag holds where it leads (see [`exit_marker`]).
    Exit,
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

/// The name of the exit doorway, and its size in blocks: as wide and high as an entrance.
pub const EXIT_NAME: &str = "exit";
pub const EXIT_SIZE: [f32; 2] = [3.0, 4.0];

/// What separates the parts of an exit marker's tag: a control character, which no url or level
/// name (checked by `DungeonParams::sane`) can hold.
const SEP: char = '\u{1f}';

/// An exit marker. A marker has no room for a destination, so the tag carries it as
/// `<url> <level> <x> <y> <z>` split by [`SEP`], and [`to_components`] reads it back. `level` is
/// the level the doorway's echo shows (may be empty).
pub fn exit_marker(
    at: [i64; 3],
    facing: Facing,
    room: u32,
    url: &str,
    level: &str,
    arrive: [f32; 3],
) -> Marker {
    let tag = format!(
        "{url}{SEP}{level}{SEP}{}{SEP}{}{SEP}{}",
        arrive[0], arrive[1], arrive[2]
    );
    Marker {
        kind: MarkerKind::Exit,
        at,
        facing: Some(facing),
        room,
        tag,
    }
}

/// The destination an exit marker's tag holds: the url, the echo level and the arrival point. None
/// when the tag is not one [`exit_marker`] made.
fn exit_dest(tag: &str) -> Option<(String, String, [f32; 3])> {
    let mut parts = tag.split(SEP);
    let (url, level) = (parts.next()?, parts.next()?);
    let n = |s: Option<&str>| s?.parse::<f32>().ok().filter(|v| v.is_finite());
    let arrive = [n(parts.next())?, n(parts.next())?, n(parts.next())?];
    parts
        .next()
        .is_none()
        .then(|| (url.to_string(), level.to_string(), arrive))
}

/// The entities for the markers that have one: each `Spawn`, each `Goal` (an objective named by
/// its tag, three blocks across) and each `Exit` (a doorway, [`EXIT_SIZE`], arriving facing south
/// as the Crypt's `out` does). Feet are the block's middle, in blocks.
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
                MarkerKind::Exit => {
                    let (url, level, arrive) = exit_dest(&m.tag)?;
                    Some(Component::Portal(Portal {
                        name: EXIT_NAME.into(),
                        at,
                        // you walk through along the way the marker faces
                        axis: if matches!(m.facing, Some(Facing::East | Facing::West)) {
                            Axis::X
                        } else {
                            Axis::Z
                        },
                        size: EXIT_SIZE,
                        yaw: 180.0,
                        level,
                        to: Dest::Url { url, arrive },
                        key: None,
                    }))
                }
                _ => None,
            }
        })
        .collect()
}
