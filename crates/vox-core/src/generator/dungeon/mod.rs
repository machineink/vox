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

use super::marker::{EXIT_SIZE, Marker, exit_marker, to_components};
use super::place::TemplatePlacements;
use super::template::{Facing, Template};
use super::{ColumnPlan, Detail, Generator, Layer, LayerKind, Layers};
use crate::world::{CHUNK, Chunk, ChunkKey};
use plan::{AirBox, Plan, RoomKind};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

/// Version of the dungeon's output. 2: the straight-line fallback's entrance room is 11 wide (room
/// for the exit), so fallback seeds lay out differently. 3: with `open_top` the rock stands
/// [`OPEN_WALL`] over the floors, not up to the plan's top (without it, as in 2).
pub const DUNGEON_VERSION: u32 = 3;

/// How the rooms are laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Layout {
    /// Rooms dropped at random, joined by a spanning tree and a few loops.
    #[default]
    Rooms,
    /// The area split in two over and over, a room in each leaf, neighbours joined.
    Bsp,
}

/// A doorway out of a generated dungeon: where it leads. It stands in the entrance room, a few
/// blocks ahead of the spawn and to one side, with room for a default-size player (quarter-metre
/// blocks) to walk through it; an entrance room too small for that gets none (see
/// [`Dungeon::markers`]).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ExitSpec {
    /// The world to dial, as a portal's `url` (`"/w/atlas-home-39-154/ws"`); no spaces.
    pub url: String,
    /// Where you arrive there, in blocks.
    pub arrive: [f32; 3],
    /// The level the doorway's echo shows, by name; empty shows none. Known gap: the echo is meshed
    /// from that level's file around `arrive` *in the level's own coordinates*, so a level whose
    /// file does not cover `arrive` (the crypt's gate pad is at 200, 20, 4 on Home's tile, and
    /// `crypt_gate.json` spans -8..8) shows nothing; a real echo needs an offset. Leave it empty
    /// for such a destination.
    #[serde(default)]
    pub level: String,
}

// `arrive` is finite whenever the spec has passed `DungeonParams::sane`, so it equals itself.
impl Eq for ExitSpec {}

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
    /// Whether every carved box is also cleared up to the top of the rock, so rooms and corridors
    /// are open to the sky for a camera looking down. The walls stay rock, [`OPEN_WALL`] high over the
    /// floors beside them, so they hide little from a camera that looks down at a slant. Off by default.
    pub open_top: bool,
    /// A doorway out, in the entrance room (none by default).
    pub exit: Option<ExitSpec>,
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
            open_top: false,
            exit: None,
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
            // an exit that could not be a doorway (a url with spaces or control characters, an
            // arrival that is not a number) is left out rather than handed on
            exit: self.exit.clone().filter(|e| {
                let plain = |s: &str| !s.chars().any(|c| c.is_whitespace() || c.is_control());
                !e.url.is_empty() && plain(&e.url) && plain(&e.level) && e.arrive.iter().all(|v| v.is_finite())
            }),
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

    /// The exit doorway's marker, if the params ask for one and it fits.
    pub fn exit_marker(&self) -> Option<Marker> {
        let spec = self.params.exit.as_ref()?;
        let (at, facing, room) = exit_place(self.plan())?;
        Some(exit_marker(at, facing, room, &spec.url, &spec.level, spec.arrive))
    }
}

/// How far ahead of the spawn the exit's plane stands, along the way it faces, widest first: you
/// see it 2 to 4 blocks off, and the spawn is never on its plane.
const EXIT_BEHIND: [i64; 3] = [4, 3, 2];
/// How far the exit is slid sideways from the line ahead of the spawn. At least 2, so the spawn is
/// outside the opening (it reaches 1.5 blocks either side of its middle): arriving there you stand
/// in front of the exit, and walking straight on from the spawn is not latched to it
/// (`vox-world`'s `portals::latched`, which needs you in the opening).
const EXIT_SLIDE: [i64; 4] = [2, -2, 3, -3];

/// The cells on each side of the doorway's plane that must be air: a body walking through it has its
/// middle cross the plane, and reaches half its width either side, so a default-size player
/// ([`crate::body::PLAYER_HALF`], 1.2 blocks at quarter-metre blocks) needs two. The generator does
/// not know its world's scale, so this is for the largest body, and the rooms that cannot hold it
/// get no exit.
fn exit_clear() -> i64 {
    crate::body::PLAYER_HALF.ceil() as i64
}

/// How far from the middle of the exit's opening, across it, a way out of the room may run on the far
/// side of its plane: half the opening's width and half a default-size player's width (both
/// 1.2 blocks at quarter-metre blocks), so a body walking the way out never has its middle inside
/// the opening.
fn exit_keep_off() -> f32 {
    EXIT_SIZE[0] * 0.5 + crate::body::PLAYER_HALF
}

/// The cells of the corridors that leave `room`, and each one's first cell outside it: the ways out.
/// A cell counts when it is in the room or a block from it (the ends of a corridor are the port's
/// own cells). A corridor is walked from the room outward.
pub fn room_ways(plan: &Plan, room: &plan::Room) -> (Vec<[i64; 2]>, Vec<[i64; 2]>) {
    let (mut cells, mut leaving) = (Vec::new(), Vec::new());
    for c in plan.corridors.iter().filter(|c| c.a == room.id || c.b == room.id) {
        let mut path: Vec<[i64; 2]> = c.path.iter().map(|q| [i64::from(q[0]), i64::from(q[1])]).collect();
        if c.a != room.id {
            path.reverse();
        }
        let touching = |q: &[i64; 2]| {
            q[0] >= i64::from(room.min[0]) - 1 && q[0] <= i64::from(room.max()[0]) && q[1] >= i64::from(room.min[1]) - 1 && q[1] <= i64::from(room.max()[1])
        };
        cells.extend(path.iter().filter(|q| touching(q)));
        leaving.extend(path.iter().find(|q| !room.contains([q[0] as i32, q[1] as i32])));
    }
    (cells, leaving)
}

/// Where the exit goes: in the entrance room, 2 to 4 blocks ahead of the spawn and slid 2 or 3 to one
/// side of it. The doorway is three wide and four high and you walk through it along the line from
/// the spawn, so the spawn faces it. Its volume is three across by `2 * exit_clear() + 1` along, and
/// all of it must be air in the room, with no block of a template and no light in it, and no
/// corridor's middle line through it (that would walk you through the doorway).
///
/// It must also not be on the way out of the room. Of the ways out ([`room_ways`]: the corridors that
/// really leave the room, not every door the template has), each must be on the spawn's side of its
/// plane, or [`exit_keep_off`] from the middle of its opening across the plane; a direction that
/// points to where the corridors leave is out. Among what is left, the one furthest from them wins.
/// Returns the sill's cell, the way you walk through it, and the room's number. (The doorway is four
/// high; the headroom above that is the room's, open only when `open_top` is on.)
fn exit_place(plan: &Plan) -> Option<([i64; 3], Facing, u32)> {
    let spawn = plan.markers.iter().find(|m| m.kind == crate::generator::MarkerKind::Spawn)?;
    let room = &plan.rooms[spawn.room as usize];
    let solid: std::collections::BTreeSet<[i64; 3]> = room
        .placement
        .as_ref()
        .map(|p| p.template.cells().into_iter().map(|(c, _)| p.world_cell(c)).collect())
        .unwrap_or_default();
    let (lo, hi) = ([i64::from(room.min[0]), i64::from(room.min[1])], [i64::from(room.max()[0]), i64::from(room.max()[1])]);
    let floor = i64::from(room.floor);
    let high = i64::from(room.height);
    let (sx, sz) = (spawn.at[0], spawn.at[2]);
    let (ways, leaving) = room_ways(plan, room);
    // how far the corridors leave along each way (smaller is further from them)
    let toward = |d: [i64; 2]| -> i64 { leaving.iter().map(|q| (q[0] - sx) * d[0] + (q[1] - sz) * d[1]).sum() };
    let lights: Vec<[i64; 3]> = plan.markers.iter().filter(|m| m.kind != crate::generator::MarkerKind::Spawn && m.room == room.id as u32).map(|m| m.at).collect();
    let mut candidates = Vec::new();
    for (rank, d) in [[0i64, -1], [1, 0], [0, 1], [-1, 0]].into_iter().enumerate() {
        // `p` runs along the doorway's width: across the line from the spawn
        let p = [d[1].abs(), d[0].abs()];
        let clear = exit_clear();
        for (n, behind) in EXIT_BEHIND.into_iter().enumerate() {
            for slide in EXIT_SLIDE {
                let mid = [sx + d[0] * behind + p[0] * slide, sz + d[1] * behind + p[1] * slide];
                // the volume: `clear` either side of the plane along `d`, three along `p`, four up
                let columns: Vec<[i64; 2]> = (-clear..=clear)
                    .flat_map(|t| (-1..=1).map(move |w| [mid[0] + d[0] * t + p[0] * w, mid[1] + d[1] * t + p[1] * w]))
                    .collect();
                let fits = columns.iter().all(|c| {
                    c[0] >= lo[0] && c[0] < hi[0] && c[1] >= lo[1] && c[1] < hi[1] && (0..EXIT_SIZE[1] as i64).all(|h| {
                        h < high && !solid.contains(&[c[0], floor + h, c[1]]) && !lights.contains(&[c[0], floor + h, c[1]])
                    })
                });
                if !fits {
                    continue;
                }
                // a corridor's middle line through the volume: you would walk through it by accident
                let corridor = plan.corridors.iter().flat_map(|c| &c.path).any(|q| columns.contains(&[i64::from(q[0]), i64::from(q[1])]));
                if corridor {
                    continue;
                }
                // the ways out of the room stay on the spawn's side of the plane, or clear of the opening
                let off_the_way = ways.iter().all(|q| {
                    let (along, across) = ((q[0] - mid[0]) * d[0] + (q[1] - mid[1]) * d[1], (q[0] - mid[0]) * p[0] + (q[1] - mid[1]) * p[1]);
                    along < 0 || (across.abs() as f32) >= exit_keep_off()
                });
                if !off_the_way {
                    continue;
                }
                let facing = if d[0] != 0 { Facing::East } else { Facing::South };
                if toward(d) > 0 {
                    continue;
                }
                candidates.push(((toward(d), n, slide.abs(), rank), [mid[0], floor, mid[1]], facing));
            }
        }
    }
    candidates.into_iter().min_by_key(|c| c.0).map(|(_, at, facing)| (at, facing, room.id as u32))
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

/// With `open_top`: how high the rock stands over the floors beside it, in blocks. More than a jump
/// from an altar with a lantern on it (3.6 blocks from 2 up), so nobody climbs out; less than a player is tall.
pub const OPEN_WALL: i32 = 6;
/// How far from a room or corridor the rock keeps that height, in blocks: as far as a running jump off its
/// floor comes down on the rock round the lowest floor (17 blocks to the same height, with 4 for the body's
/// width at both ends; `dungeon_rock_is_out_of_a_running_jumps_reach` holds it against the constants).
/// With 2, one layout in four had a way out: back through a doorway from a corridor that climbs.
const OPEN_RING: i32 = 22;

/// With `open_top`: the height of the rock in each column (`z * size + x`), never over the plan's top.
/// Near floors of different heights the highest one's walls count.
fn open_tops(plan: &Plan, air: &[AirBox]) -> Vec<i32> {
    let [w, d] = plan.size;
    let mut tops = vec![(plan::BASE_FLOOR + OPEN_WALL).min(plan.top); (w * d) as usize];
    for b in air {
        let top = (b.min[1] + OPEN_WALL).min(plan.top);
        for z in (b.min[2] - OPEN_RING).max(0)..(b.max[2] + OPEN_RING).min(d) {
            for x in (b.min[0] - OPEN_RING).max(0)..(b.max[0] + OPEN_RING).min(w) {
                let t = &mut tops[(z * w + x) as usize];
                *t = top.max(*t);
            }
        }
    }
    tops
}

struct Ground {
    plan: Arc<Plan>,
    blocks: Blocks,
    air: Vec<AirBox>,
    /// With `open_top`: the column over each air box, from its roof to the top of the rock. Empty
    /// otherwise, so the output is what it was.
    sky: Vec<AirBox>,
    /// With `open_top`: the rock's height in each column ([`open_tops`]). Empty otherwise: the rock
    /// goes up to the plan's top everywhere.
    tops: Vec<i32>,
}

impl Ground {
    /// The height of the rock in column `(x, z)`, inside the plan.
    fn rock_top(&self, x: i32, z: i32) -> i32 {
        self.tops.get((z * self.plan.size[0] + x) as usize).copied().unwrap_or(self.plan.top)
    }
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
        let full = (z0..z1).all(|z| (x0..x1).all(|x| self.rock_top(x, z) >= y1));
        if full && (x0, x1, z0, z1, y0, y1) == (lo[0], hi[0], lo[2], hi[2], lo[1], hi[1]) && !self.air.iter().chain(&self.sky).any(|b| overlaps(b.min, b.max, lo, hi)) {
            *chunk = Chunk::filled(self.blocks.rock);
            return;
        }
        for y in y0..y1 {
            for z in z0..z1 {
                for x in x0..x1 {
                    if full || y < self.rock_top(x, z) {
                        chunk.set([cell(x, 0), cell(y, 1), cell(z, 2)], self.blocks.rock);
                    }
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
        // the sky: after the floors, and only rock goes, so a floor over another box's air stays
        for b in self.sky.iter().filter(|b| overlaps(b.min, b.max, lo, hi)) {
            for y in b.min[1].max(lo[1])..b.max[1].min(hi[1]) {
                for z in b.min[2].max(lo[2])..b.max[2].min(hi[2]) {
                    for x in b.min[0].max(lo[0])..b.max[0].min(hi[0]) {
                        let c = [cell(x, 0), cell(y, 1), cell(z, 2)];
                        if chunk.get(c) == self.blocks.rock {
                            chunk.set(c, 0);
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

/// With `open_top`: takes the roof off each room a template made. A template's top layer is its
/// roof, the last block of the room's height; the sky above it is cleared by [`Ground`], so this
/// takes the roof itself, over the room's footprint, once the templates are stamped. A template's walls
/// end under its roof, lower than the rock beside them: they are raised to it, or the ledge between would
/// be a way up onto the rock ([`Roofs::walls`]).
struct Roofs {
    cut: Vec<AirBox>,
    /// one column each: rock on top of a template's outer wall, up to the rock's height there
    raise: Vec<AirBox>,
    rock: u16,
}

impl Roofs {
    /// The columns that raise `r`'s outer walls: over each cell of the room's edge that is solid just
    /// under the roof (a doorway is not). `tops` is [`open_tops`]: a higher corridor passing by counts too.
    fn walls(r: &plan::Room, tops: &[i32], width: i32) -> Vec<AirBox> {
        let Some(p) = &r.placement else { return Vec::new() };
        let (roof, max) = (r.floor + r.height - 1, r.max());
        let edge = |x: i32, z: i32| x == r.min[0] || z == r.min[1] || x == max[0] - 1 || z == max[1] - 1;
        p.template
            .cells()
            .into_iter()
            .map(|(c, _)| p.world_cell(c).map(|v| v as i32))
            .filter(|c| c[1] == roof - 1 && edge(c[0], c[2]))
            .map(|[x, _, z]| AirBox { min: [x, roof, z], max: [x + 1, tops[(z * width + x) as usize], z + 1] })
            .collect()
    }
}

impl Layer for Roofs {
    fn name(&self) -> &'static str {
        "dungeon-roofs"
    }
    fn kind(&self) -> LayerKind {
        LayerKind::Dress
    }
    fn paint(&self, key: ChunkKey, _plan: &ColumnPlan, chunk: &mut Chunk) {
        let (lo, hi) = chunk_box(key);
        for b in self.cut.iter().filter(|b| overlaps(b.min, b.max, lo, hi)) {
            for y in b.min[1].max(lo[1])..b.max[1].min(hi[1]) {
                for z in b.min[2].max(lo[2])..b.max[2].min(hi[2]) {
                    for x in b.min[0].max(lo[0])..b.max[0].min(hi[0]) {
                        chunk.set([x - lo[0], y - lo[1], z - lo[2]], 0);
                    }
                }
            }
        }
        for b in self.raise.iter().filter(|b| overlaps(b.min, b.max, lo, hi)) {
            for y in b.min[1].max(lo[1])..b.max[1].min(hi[1]) {
                chunk.set([b.min[0] - lo[0], y - lo[1], b.min[2] - lo[2]], self.rock);
            }
        }
    }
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
        let sky = if self.params.open_top {
            air.iter().filter(|b| b.max[1] < plan.top).map(|b| AirBox { min: [b.min[0], b.max[1], b.min[2]], max: [b.max[0], plan.top, b.max[2]] }).collect()
        } else {
            Vec::new()
        };
        let tops = if self.params.open_top { open_tops(&plan, &air) } else { Vec::new() };
        let mut stack: Vec<Box<dyn Layer>> = vec![Box::new(Ground { plan: plan.clone(), blocks, air, sky, tops: tops.clone() })];
        if !placements.is_empty() {
            stack.push(Box::new(TemplatePlacements::new(&placements, palette, [0, 0])));
        }
        if self.params.open_top {
            let cut: Vec<AirBox> = plan
                .rooms
                .iter()
                .filter(|r| r.placement.is_some())
                .map(|r| AirBox { min: [r.min[0], r.floor + r.height - 1, r.min[1]], max: [r.max()[0], plan.top.max(r.floor + r.height), r.max()[1]] })
                .collect();
            if !cut.is_empty() {
                let raise = plan.rooms.iter().flat_map(|r| Roofs::walls(r, &tops, plan.size[0])).collect();
                stack.push(Box::new(Roofs { cut, raise, rock: blocks.rock }));
            }
        }
        stack.push(Box::new(Dress { plan, blocks }));
        Layers::new(stack)
    }
    fn markers(&self, tile: [i32; 2]) -> Vec<Marker> {
        if tile != [0, 0] {
            return Vec::new();
        }
        let mut markers = self.plan().markers.clone();
        markers.extend(self.exit_marker());
        markers
    }
    fn rules(&self) -> Option<&str> {
        (!self.params.rules.is_empty()).then_some(self.params.rules.as_str())
    }
}

/// The entrance room's spawn and the goal, and the exit doorway when there is one, as entities, for
/// a server that wants them ([`to_components`]).
pub fn entities(d: &Dungeon) -> Vec<crate::entity::Component> {
    to_components(&d.markers([0, 0]))
}

/// Whether the plan has a room of `kind` (a test helper).
pub fn has_room(p: &Plan, kind: RoomKind) -> bool {
    p.rooms.iter().any(|r| r.kind == kind)
}

#[cfg(test)]
mod tests;
