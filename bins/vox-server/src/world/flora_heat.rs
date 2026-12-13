//! Plants and heat under a body: flora built from entities, the ground and trunk under a cell, heat around it (moved verbatim from world.rs, G2).

use super::*;

/// The cell a state index sits at in chunk `k`. The index is the one `vox_core::world` keeps for
/// a chunk: y, then z, then x, each 0 to 31.
pub(super) fn cell_at(k: ChunkKey, idx: u16) -> [i32; 3] {
    let i = i32::from(idx);
    let o = k.origin();
    let c = vox_core::world::CHUNK;
    [o[0] + i % c, o[1] + i / (c * c), o[2] + (i / c) % c]
}

/// Rebuilds the world's plants from its settings and its painted biomes. The entities are the
/// source of truth, as for the other settings; the plants are placed again on their next ask.
pub(super) fn build_flora(flora: &mut flora::Flora, ents: &Entities, world_name: &str) {
    let paints = ents.map.values().filter_map(|(_, c)| match c {
        Component::BiomePaint(b) => Some(b),
        _ => None,
    });
    flora.rebuild(&settings_of(ents), world_name, paints);
}

/// A biome paint: the plants it grows depend on it (see `build_flora`).
pub(super) fn is_biome_paint(c: &Component) -> bool {
    matches!(c, Component::BiomePaint(_))
}

/// The Settings entity's JSON (`{}` when there is none), read as `settings_now` reads it.
pub(super) fn settings_of(ents: &Entities) -> serde_json::Value {
    let json = ents
        .map
        .values()
        .find_map(|(_, c)| match c {
            Component::Settings(s) => Some(s.json.as_str()),
            _ => None,
        })
        .unwrap_or("{}");
    serde_json::from_str(json).unwrap_or_else(|_| serde_json::json!({}))
}

/// What a player with feet at `at` (blocks) stands on, for the fall tracker (health.md section c). The cell
/// under the feet is the one `health::floor_cell` names. A liquid there, or at the feet, is water. A block whose
/// top is at or above the feet is a floor, its height from the rules (a slab's top is 8 sixteenths). A grown
/// plant's trunk is a floor too (`trunk_under`). Anything else is air. No bounds test: a cell outside every chunk
/// reads as air (`World::get`), so nothing is held there.
pub(super) fn ground_under(world: &World, rules: &sim::Rules, fl: &mut flora::Flora, palette: &[String], at: [f32; 3]) -> vox_core::health::Ground {
    use vox_core::health::{Ground, Under};
    let under = [at[0].floor() as i32, vox_core::health::floor_cell(at[1]), at[2].floor() as i32];
    let feet = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
    if rules.is_water(world.get(under)) || rules.is_water(world.get(feet)) {
        return Ground::Water;
    }
    match rules.floor_top(world.get(under)) {
        Some(top16) if vox_core::health::supported(at[1], Under::Solid { top16 }) => Ground::Floor,
        _ if trunk_under(world, rules, fl, palette, under, at[1]) => Ground::Floor,
        _ => Ground::Air,
    }
}

/// Is the cell under the feet the trunk of a grown plant (`plants::Part::Trunk`)? Plants are not blocks, so
/// the block read in `ground_under` says air for them. Only a cell that a plant's box touches is looked at, and
/// only then is that plant grown again (`plants::grow` and `plants::cells`, about 2,000 cells). A pose on bare
/// air is the common case, so this costs nothing there. Nothing is cached: a plant follows its column's blocks.
pub(super) fn trunk_under(world: &World, rules: &sim::Rules, fl: &mut flora::Flora, palette: &[String], under: vox_core::world::Cell, feet_y: f32) -> bool {
    use vox_core::health::{Under, supported};
    if !supported(feet_y, Under::Solid { top16: 16 }) {
        return false;
    }
    let skips = rules.root_skips();
    fl.plants_touching(under, world, palette, &skips).into_iter().any(|anchor| {
        let Some(p) = fl.plant_at_anchor(anchor, world, palette, &skips) else { return false };
        let cells = vox_core::plants::cells(&p.placed, &vox_core::plants::grow(&p.placed));
        cells.get(&under) == Some(&vox_core::plants::Part::Trunk)
    })
}

/// Is a player with feet at `at` (blocks) in heat (health.md section c, "Fire and heat")? Water at the feet or
/// the head puts the fire out, so that is never heat. Otherwise it is heat when the feet, the head or the cell
/// under the feet is a `heat` block (magma, a hearth), the cell under the feet burns, a burning block is beside
/// the feet or the head, or a burning plant's flame (the cell above its anchor, its root) is in the body box.
/// Plants are looked up only for the body's own cells, so this costs nothing where no plant grows near.
/// `player` is a player's size in the world's blocks.
pub(super) fn in_heat(world: &World, rules: &sim::Rules, fl: &mut flora::Flora, palette: &[String], at: [f32; 3], player: vox_core::body::Player) -> bool {
    let (half, height) = (player.half, player.height);
    use vox_core::world::Cell;
    let [x, y, z] = at;
    let feet: Cell = [x.floor() as i32, y.floor() as i32, z.floor() as i32];
    let head: Cell = [feet[0], (y + height).floor() as i32, feet[2]];
    let under: Cell = [feet[0], vox_core::health::floor_cell(y), feet[2]];
    if rules.is_water(world.get(feet)) || rules.is_water(world.get(head)) {
        return false;
    }
    let tagged_heat = |c: Cell| rules.tags(world.get(c)).iter().any(|t| t == "heat");
    let burning = |c: Cell| world.state(c, Kind::Burning) != 0;
    if tagged_heat(feet) || tagged_heat(head) || tagged_heat(under) || burning(under) {
        return true;
    }
    let beside = [[-1, 0], [1, 0], [0, -1], [0, 1]];
    if [feet, head].iter().any(|c| beside.iter().any(|d| burning([c[0] + d[0], c[1], c[2] + d[1]]))) {
        return true;
    }
    // a burning plant: its anchor is the ground block under the root, and the flame is the root's cell, so the
    // body box reaches a flame when it covers the cell above a burning anchor. The anchors are looked up for
    // each cell of the body box (a plant's root can be up to a block from the feet).
    let body = [[x - half, y, z - half], [x + half, y + height, z + half]];
    let in_body = |c: Cell| (0..3).all(|i| body[0][i] < c[i] as f32 + 1.0 && body[1][i] > c[i] as f32);
    let skips = rules.root_skips();
    let lo = [(x - half).floor() as i32, feet[1], (z - half).floor() as i32];
    let hi = [(x + half).floor() as i32, head[1], (z + half).floor() as i32];
    let mut anchors: Vec<Cell> = Vec::new();
    for bx in lo[0]..=hi[0] {
        for by in lo[1]..=hi[1] {
            for bz in lo[2]..=hi[2] {
                anchors.extend(fl.plants_touching([bx, by, bz], world, palette, &skips));
            }
        }
    }
    anchors.sort();
    anchors.dedup();
    anchors.into_iter().any(|a| burning(a) && in_body([a[0], a[1] + 1, a[2]]))
}
