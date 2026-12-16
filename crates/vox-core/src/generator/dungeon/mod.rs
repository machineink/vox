//! The dungeon generator (`docs/design/world-generators.md`, step 3): rooms and corridors cut from
//! solid rock, from a seed.
//!
//! The plan ([`plan::plan`]) is made once, whole, and kept: rooms (procedural, or templates from
//! pools by tag), corridors between them, floors, and markers. It is checked solvable before it is
//! used (a walkable way from the spawn to the goal), re-rolled from the seed and an attempt number
//! when it is not, and a straight line of rooms stands in after the last attempt. Chunks then read the
//! plan: the ground layer fills rock, cuts the air and lays the floors; template rooms are stamped
//! over their carved volume by the template layer; the dress layer sets the altar and the lights.
//!
//! A dungeon is one world of `size` blocks: only tile `[0, 0]` has anything. One party's copy is a
//! different `seed` (the host derives it from the party; see the design doc).

pub mod pieces;
pub mod plan;

use super::marker::{Marker, to_components};
use super::place::TemplatePlacements;
use super::template::Template;
use super::{ColumnPlan, Detail, Generator, Layer, LayerKind, Layers};
use crate::world::{CHUNK, Chunk, ChunkKey};
use plan::{AirBox, Plan, RoomKind};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

/// Version of the dungeon's output.
pub const DUNGEON_VERSION: u32 = 1;

/// How the rooms are laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Layout {
    /// Rooms dropped at random, joined by a spanning tree and a few loops.
    #[default]
    Rooms,
    /// The area split in two over and over, a room in each leaf, neighbours joined.
    Bsp,
}

/// The dungeon's numbers: what `world.ron`'s `Dungeon` holds. Every field has a default, and
/// [`DungeonParams::sane`] clamps what a file asks for.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DungeonParams {
    pub seed: u64,
    pub layout: Layout,
    /// Rooms wanted, 2 to 64 (fewer when they do not fit).
    pub rooms: u16,
    /// The area in blocks, x then z, 48 to 512 each.
    pub size: [i32; 2],
    /// Air above a procedural room's floor, 4 to 16.
    pub height: i32,
    /// The theme: block names. Rock fills; floors are laid under every room and corridor; the altar
    /// is set in the goal room; lights stand in the corners.
    pub rock: String,
    pub floor: String,
    pub altar: String,
    pub light: String,
    /// The template pool: rooms come from the templates tagged `<pool>_entrance`, `<pool>_room` and
    /// `<pool>_goal`, and a pool with none leaves those rooms procedural.
    pub pool: String,
    /// The rules zone the whole dungeon is, by name (`"crypt"`): carried for the world's rules
    /// (`docs/design/world-generators.md`, "World rules"), not read here.
    pub rules: String,
    /// Plans tried before the straight line, 1 to 64.
    pub attempts: u32,
}

impl Default for DungeonParams {
    fn default() -> Self {
        DungeonParams {
            seed: 1,
            layout: Layout::Rooms,
            rooms: 9,
            size: [160, 160],
            height: 6,
            rock: "stone".into(),
            floor: "stone_bricks".into(),
            altar: "polished_stone".into(),
            light: "lantern".into(),
            pool: "crypt".into(),
            rules: String::new(),
            attempts: 16,
        }
    }
}

impl DungeonParams {
    /// The world's box: the dungeon with a little air round it, tall enough for the highest room.
    pub fn bounds(&self) -> crate::world::Bounds {
        let p = self.sane();
        crate::world::Bounds { lo: [-8, -8, -8], hi: [p.size[0] + 8, 56, p.size[1] + 8] }
    }

    /// The copy of this dungeon for `key` (an instance's id): the same spec with a seed mixed from
    /// the key, so each party's copy has its own layout and one copy is the same wherever it is made.
    pub fn for_instance(&self, key: &str) -> DungeonParams {
        let h = key.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
        DungeonParams { seed: crate::terrain::mix(self.seed ^ h), ..self.clone() }
    }

    /// The same, with every number in range.
    pub fn sane(&self) -> DungeonParams {
        DungeonParams {
            rooms: self.rooms.clamp(2, 64),
            size: self.size.map(|s| s.clamp(48, 512)),
            height: self.height.clamp(4, 16),
            attempts: self.attempts.clamp(1, 64),
            ..self.clone()
        }
    }
}

/// Templates by tag.
#[derive(Clone, Debug, Default)]
pub struct TemplatePools {
    by_tag: BTreeMap<String, Vec<Arc<Template>>>,
    by_name: BTreeMap<String, Arc<Template>>,
}

impl TemplatePools {
    /// The pools of `templates`: each is in the pool of every tag it has. Sorted by name, so the
    /// order does not depend on how they were read.
    pub fn from_templates(templates: impl IntoIterator<Item = Arc<Template>>) -> TemplatePools {
        let mut by_tag: BTreeMap<String, Vec<Arc<Template>>> = BTreeMap::new();
        let mut by_name = BTreeMap::new();
        for t in templates {
            by_name.insert(t.spec.name.clone(), t.clone());
            for tag in &t.spec.tags {
                by_tag.entry(tag.clone()).or_default().push(t.clone());
            }
        }
        for list in by_tag.values_mut() {
            list.sort_by(|a, b| a.spec.name.cmp(&b.spec.name));
        }
        TemplatePools { by_tag, by_name }
    }

    /// These pools with `newer`'s templates added; one of `newer` replaces the one of its name. For a
    /// host that reads the templates editors saved since it started (`vox-host`).
    pub fn merged(&self, newer: &TemplatePools) -> TemplatePools {
        let mut by_name = self.by_name.clone();
        by_name.extend(newer.by_name.iter().map(|(k, v)| (k.clone(), v.clone())));
        TemplatePools::from_templates(by_name.into_values())
    }

    /// The template called `name`, as a `place` spec names it.
    pub fn named(&self, name: &str) -> Option<&Arc<Template>> {
        self.by_name.get(name)
    }

    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }

    pub fn tagged(&self, tag: &str) -> &[Arc<Template>] {
        self.by_tag.get(tag).map_or(&[], Vec::as_slice)
    }
}

/// The dungeon generator.
pub struct Dungeon {
    params: DungeonParams,
    pools: TemplatePools,
    plan: OnceLock<Arc<Plan>>,
}

impl Dungeon {
    pub fn new(params: &DungeonParams, pools: TemplatePools) -> Dungeon {
        Dungeon { params: params.sane(), pools, plan: OnceLock::new() }
    }

    pub fn params(&self) -> &DungeonParams {
        &self.params
    }

    /// The plan, made on first use.
    pub fn plan(&self) -> &Arc<Plan> {
        self.plan.get_or_init(|| Arc::new(plan::plan(&self.params, &self.pools)))
    }
}

/// The block ids a dungeon paints with, by name in the world's palette.
#[derive(Clone, Copy)]
struct Blocks {
    rock: u16,
    floor: u16,
    altar: u16,
    light: u16,
}

impl Blocks {
    fn new(p: &DungeonParams, palette: &[String]) -> Blocks {
        let id = |n: &str| palette.iter().position(|x| x == n).map_or(0, |i| i as u16 + 1);
        Blocks { rock: id(&p.rock), floor: id(&p.floor), altar: id(&p.altar), light: id(&p.light) }
    }
}

struct Ground {
    plan: Arc<Plan>,
    blocks: Blocks,
    air: Vec<AirBox>,
}

fn chunk_box(key: ChunkKey) -> ([i32; 3], [i32; 3]) {
    let lo = key.0.map(|k| k * CHUNK);
    (lo, lo.map(|v| v + CHUNK))
}

impl Layer for Ground {
    fn name(&self) -> &'static str {
        "dungeon-ground"
    }
    fn kind(&self) -> LayerKind {
        LayerKind::Base
    }
    fn claim(&self, plan: &mut ColumnPlan) {
        // each room is a footprint, so a dress layer leaves it alone
        for r in &self.plan.rooms {
            let (min, max) = (r.min.map(i64::from), r.max().map(i64::from));
            plan.footprints.add(min, max);
        }
    }
    fn plan(&self, plan: &mut ColumnPlan) {
        let inside = plan.kx >= 0 && plan.kz >= 0 && plan.kx * CHUNK < self.plan.size[0] && plan.kz * CHUNK < self.plan.size[1];
        if inside && self.blocks.rock != 0 {
            plan.raise_top(i64::from(self.plan.top) - 1);
        }
    }
    fn paint(&self, key: ChunkKey, _plan: &ColumnPlan, chunk: &mut Chunk) {
        let (lo, hi) = chunk_box(key);
        let [w, d] = self.plan.size;
        if self.blocks.rock == 0 || lo[0] >= w || lo[2] >= d || lo[0] < 0 && hi[0] <= 0 || lo[2] < 0 && hi[2] <= 0 || lo[1] >= self.plan.top || hi[1] <= 0 {
            return;
        }
        let cell = |v: i32, i: usize| v - lo[i];
        // rock: the dungeon's whole box
        let (x0, x1) = (lo[0].max(0), hi[0].min(w));
        let (z0, z1) = (lo[2].max(0), hi[2].min(d));
        let (y0, y1) = (lo[1].max(0), hi[1].min(self.plan.top));
        if (x0, x1, z0, z1, y0, y1) == (lo[0], hi[0], lo[2], hi[2], lo[1], hi[1]) && !self.air.iter().any(|b| overlaps(b.min, b.max, lo, hi)) {
            *chunk = Chunk::filled(self.blocks.rock);
            return;
        }
        for y in y0..y1 {
            for z in z0..z1 {
                for x in x0..x1 {
                    chunk.set([cell(x, 0), cell(y, 1), cell(z, 2)], self.blocks.rock);
                }
            }
        }
        // air: every box that meets the chunk
        for b in self.air.iter().filter(|b| overlaps(b.min, b.max, lo, hi)) {
            for y in b.min[1].max(lo[1])..b.max[1].min(hi[1]) {
                for z in b.min[2].max(lo[2])..b.max[2].min(hi[2]) {
                    for x in b.min[0].max(lo[0])..b.max[0].min(hi[0]) {
                        chunk.set([cell(x, 0), cell(y, 1), cell(z, 2)], 0);
                    }
                }
            }
        }
        // floors: the block under each box's bottom, where there is rock to make one of
        if self.blocks.floor != 0 {
            for b in &self.air {
                let y = b.min[1] - 1;
                if y < lo[1] || y >= hi[1] {
                    continue;
                }
                for z in b.min[2].max(lo[2])..b.max[2].min(hi[2]) {
                    for x in b.min[0].max(lo[0])..b.max[0].min(hi[0]) {
                        let c = [cell(x, 0), cell(y, 1), cell(z, 2)];
                        if chunk.get(c) != 0 {
                            chunk.set(c, self.blocks.floor);
                        }
                    }
                }
            }
        }
    }
}

fn overlaps(min: [i32; 3], max: [i32; 3], lo: [i32; 3], hi: [i32; 3]) -> bool {
    (0..3).all(|i| min[i] < hi[i] && lo[i] < max[i])
}

/// The altar in the goal room and the lights in the corners.
struct Dress {
    plan: Arc<Plan>,
    blocks: Blocks,
}

impl Layer for Dress {
    fn name(&self) -> &'static str {
        "dungeon-dress"
    }
    fn kind(&self) -> LayerKind {
        LayerKind::Dress
    }
    fn paint(&self, key: ChunkKey, _plan: &ColumnPlan, chunk: &mut Chunk) {
        let (lo, hi) = chunk_box(key);
        let mut put = |at: [i64; 3], id: u16| {
            let c = at.map(|v| v as i32);
            if id != 0 && (0..3).all(|i| c[i] >= lo[i] && c[i] < hi[i]) && chunk.get([c[0] - lo[0], c[1] - lo[1], c[2] - lo[2]]) == 0 {
                chunk.set([c[0] - lo[0], c[1] - lo[1], c[2] - lo[2]], id);
            }
        };
        for m in &self.plan.markers {
            match m.kind {
                // the altar is a pedestal in a procedural goal room (a template brings its own)
                crate::generator::MarkerKind::Goal if self.plan.rooms[m.room as usize].placement.is_none() => put(m.at, self.blocks.altar),
                crate::generator::MarkerKind::Light => put(m.at, self.blocks.light),
                _ => {}
            }
        }
    }
}

impl Generator for Dungeon {
    fn name(&self) -> &'static str {
        "dungeon"
    }
    fn version(&self) -> u32 {
        DUNGEON_VERSION
    }
    fn layers<'a>(&'a self, tile: [i32; 2], palette: &'a [String], _detail: Detail) -> Layers<'a> {
        if tile != [0, 0] {
            return Layers::new(Vec::new());
        }
        let plan = self.plan().clone();
        let blocks = Blocks::new(&self.params, palette);
        let mut placements: Vec<_> = plan.rooms.iter().filter_map(|r| r.placement.clone()).collect();
        // straight runs of corridor dressed with the `<pool>_corridor` pieces, if the pool has any that fit
        placements.extend(pieces::pieces(&plan, self.pools.tagged(&format!("{}_corridor", self.params.pool)), self.params.seed));
        let air = plan.air();
        let mut stack: Vec<Box<dyn Layer>> = vec![Box::new(Ground { plan: plan.clone(), blocks, air })];
        if !placements.is_empty() {
            stack.push(Box::new(TemplatePlacements::new(&placements, palette, [0, 0])));
        }
        stack.push(Box::new(Dress { plan, blocks }));
        Layers::new(stack)
    }
    fn markers(&self, tile: [i32; 2]) -> Vec<Marker> {
        if tile == [0, 0] { self.plan().markers.clone() } else { Vec::new() }
    }
    fn rules(&self) -> Option<&str> {
        (!self.params.rules.is_empty()).then_some(self.params.rules.as_str())
    }
}

/// The entrance room's spawn and the goal as entities, for a server that wants them
/// ([`to_components`]).
pub fn entities(d: &Dungeon) -> Vec<crate::entity::Component> {
    to_components(&d.plan().markers)
}

/// Whether the plan has a room of `kind` (a test helper).
pub fn has_room(p: &Plan, kind: RoomKind) -> bool {
    p.rooms.iter().any(|r| r.kind == kind)
}

#[cfg(test)]
mod tests;
