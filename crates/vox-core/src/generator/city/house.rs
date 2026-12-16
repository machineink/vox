//! A building made to fit a lot when the pool has none: a floor, walls with a door and windows, and
//! a pitched roof, as a [`Template`] with its door on the south side (the plan turns it to the
//! street). The theme's block names come from the city's parameters.

use super::{CityParams, Role};
use crate::generator::claim::{GroundPolicy, Surround};
use crate::generator::template::{Anchor, AnchorKind, Facing, Slot, Template, TemplateSpec};
use crate::world::{Chunk, ChunkKey};

/// The smallest side a building is made with.
pub const MIN_SIDE: i32 = 7;
/// Wall height above the floor, in blocks.
const WALL: i32 = 4;

/// A `size[0]` × `size[1]` building (x then z), its door at the middle of the south wall. The roof
/// runs along the longer side. `seed` picks the window rhythm.
pub fn building(
    name: &str,
    size: [i32; 2],
    role: Role,
    params: &CityParams,
    seed: u64,
) -> Template {
    let [w, d] = size;
    // palette: 1 wall, 2 trim (posts), 3 roof, 4 glass, 5 floor
    let palette = vec![
        params.wall.clone(),
        params.trim.clone(),
        params.roof.clone(),
        params.glass.clone(),
        params.floor.clone(),
    ];
    let roof_axis_x = w >= d; // the ridge runs along x when the building is wider than deep
    let short = if roof_axis_x { d } else { w };
    let layers = (short + 1) / 2;
    let h = 1 + WALL + layers;
    let door_x = w / 2;
    let mut c = Chunk::default();
    for x in 0..w {
        for z in 0..d {
            c.set([x, 0, z], 5);
        }
    }
    let edge = |x: i32, z: i32| x == 0 || x == w - 1 || z == 0 || z == d - 1;
    let corner = |x: i32, z: i32| (x == 0 || x == w - 1) && (z == 0 || z == d - 1);
    let rhythm = (seed % 2) as i32;
    for y in 1..=WALL {
        for x in 0..w {
            for z in 0..d {
                if !edge(x, z) {
                    continue;
                }
                let door = z == d - 1 && x == door_x && y <= 2;
                if door {
                    continue;
                }
                // windows at eye height, every third block along a wall, never beside a corner or the door
                let along = if z == 0 || z == d - 1 { x } else { z };
                let window = y == 2
                    && !corner(x, z)
                    && (along + rhythm) % 3 == 1
                    && !(z == d - 1 && (x - door_x).abs() <= 1)
                    && along > 1;
                let id = if corner(x, z) {
                    2
                } else if window {
                    4
                } else {
                    1
                };
                c.set([x, y, z], id);
            }
        }
    }
    // the roof: each layer one block in from both long sides, closing at the ridge
    for j in 0..layers {
        let y = 1 + WALL + j;
        for x in 0..w {
            for z in 0..d {
                let across = if roof_axis_x { z } else { x };
                if across >= j && across <= short - 1 - j {
                    c.set([x, y, z], 3);
                }
            }
        }
    }
    // the gable ends and the ceiling under the ridge are walls, so the roof is closed: the layers
    // above already cover every cell of their span, which includes the end rows
    let spec = TemplateSpec {
        name: name.into(),
        size: [w, h, d],
        palette,
        anchors: vec![Anchor {
            name: "door".into(),
            kind: AnchorKind::Door,
            at: [door_x, 1, d - 1],
            facing: Facing::South,
        }],
        tags: vec![format!("{}_{}", params.pool, role.name())],
        ground: GroundPolicy::Pad,
        surround: Surround::none(),
        slots: vec![Slot {
            name: "wall".into(),
            block: params.wall.clone(),
        }],
    };
    Template::new(spec, [(ChunkKey([0, 0, 0]), c)]).expect("a procedural building checks")
}
