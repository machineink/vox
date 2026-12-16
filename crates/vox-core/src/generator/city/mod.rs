//! The city generator (`docs/design/world-generators.md`, step 4): roads, blocks, lots and
//! buildings from a seed, standing on a flat plain of its own or on a planet's ground.
//!
//! [`plan::plan`] makes the whole city once in its own frame: a road bitmap (grid, rings and spokes,
//! or a warped grid), a paved plaza, lots cut from the blocks between the roads, a role for each lot
//! (the hall on the plaza, shops round it, houses beyond), and a building for each, drawn from the
//! template pool for its role or made to fit. The chunks read the plan: [`CityGround`] pads the
//! ground flat under the whole city and paves the roads; the buildings are placed by the template
//! layer (they claim their own footprints); [`CityDress`] stands lamp posts at the plaza.

pub mod extras;
pub mod house;
pub mod plan;

use super::marker::{Marker, to_components};
use super::place::TemplatePlacements;
use super::{Claim, ColumnPlan, Detail, Flat, Generator, GroundPolicy, Layer, LayerKind, Layers, SurroundMode, TemplatePools};
use crate::world::{CHUNK, Chunk, ChunkKey};
use plan::CityPlan;
use std::sync::{Arc, OnceLock};

/// Version of the city's output.
pub const CITY_VERSION: u32 = 1;

/// The road pattern.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CityLayout {
    /// Straight streets at a fixed spacing, every third an avenue.
    #[default]
    Grid,
    /// Rings round a hub, crossed by spokes.
    Radial,
    /// The grid bent by noise, so the streets curve.
    Organic,
}

/// What a lot is for. The role picks the template pool (`<pool>_house`, `_shop`, `_hall`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    House,
    Shop,
    Hall,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Role::House => "house",
            Role::Shop => "shop",
            Role::Hall => "hall",
        }
    }

    /// The most a procedural building of this role takes, in blocks, wide and deep.
    pub fn cap(self) -> (i32, i32) {
        match self {
            Role::House => (11, 10),
            Role::Shop => (13, 11),
            Role::Hall => (19, 15),
        }
    }
}

/// The city's numbers: what `world.ron`'s `City` holds (and a planet's city site). Every field has a
/// default; [`CityParams::sane`] clamps what a file asks for.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct CityParams {
    pub seed: u64,
    pub layout: CityLayout,
    /// The city's area in blocks, x then z, 96 to 900 each.
    pub size: [i32; 2],
    /// Streets' spacing, 20 to 80, and their width, 3 to 9.
    pub spacing: i32,
    pub road: i32,
    /// The paved plaza's side, 9 to 41.
    pub plaza: i32,
    /// The shortest and longest side a lot is cut to.
    pub lot: [i32; 2],
    /// The ground's height on the plain the city stands on (a planet gives its own).
    pub level: i32,
    /// The plain's block, the road's and the plaza's.
    pub ground: String,
    pub street: String,
    pub paving: String,
    /// The procedural buildings' blocks.
    pub wall: String,
    pub trim: String,
    pub roof: String,
    pub glass: String,
    pub floor: String,
    /// The lamp posts' block and lamp.
    pub post: String,
    pub lamp: String,
    /// The template pool: `<pool>_house`, `<pool>_shop`, `<pool>_hall`.
    pub pool: String,
    /// The rules zone the city is (`"city"`): carried for the world's rules.
    pub rules: String,
    /// Storeys of a procedural building, 1 or 2 (a second storey has stairs and its own windows).
    pub storeys: i32,
    /// Height of a wall round the city, 0 (none) or 3 to 8; it is made of `floor`, with a gate
    /// wherever a road meets it and at the middle of each side (`extras`).
    pub rampart: i32,
    /// Trees on the empty ground of lots, in thousandths of the cells they may stand on (0 to 300):
    /// a `trim` trunk and `leaf` crown.
    pub trees_permille: u16,
    pub leaf: String,
    /// A river along the city, this many blocks wide (0, none, or 3 to 9); roads cross it as bridges.
    /// A river that would touch the plaza is not made. Water is the `water` block.
    pub river: i32,
    pub water: String,
}

impl Default for CityParams {
    fn default() -> Self {
        CityParams {
            seed: 1,
            layout: CityLayout::Grid,
            size: [256, 256],
            spacing: 32,
            road: 5,
            plaza: 17,
            lot: [12, 22],
            level: 8,
            ground: "grass".into(),
            street: "gravel".into(),
            paving: "cobblestone".into(),
            wall: "planks".into(),
            trim: "log".into(),
            roof: "bricks".into(),
            glass: "glass".into(),
            floor: "cobblestone".into(),
            post: "cobblestone".into(),
            lamp: "lantern".into(),
            pool: "town".into(),
            rules: String::new(),
            storeys: 1,
            rampart: 0,
            trees_permille: 0,
            leaf: "leaves".into(),
            river: 0,
            water: "water".into(),
        }
    }
}

impl CityParams {
    /// The same, with every number in range.
    pub fn sane(&self) -> CityParams {
        let lot_lo = self.lot[0].clamp(plan::LOT_MIN, 40);
        CityParams {
            size: self.size.map(|s| s.clamp(96, 900)),
            spacing: self.spacing.clamp(20, 80),
            road: self.road.clamp(3, 9),
            plaza: (self.plaza.clamp(9, 41)) | 1,
            lot: [lot_lo, self.lot[1].clamp(lot_lo + 4, 60)],
            level: self.level.clamp(1, 200),
            storeys: self.storeys.clamp(1, 2),
            rampart: if self.rampart < 3 { 0 } else { self.rampart.min(8) },
            trees_permille: self.trees_permille.min(300),
            river: if self.river < 3 { 0 } else { self.river.min(9) },
            ..self.clone()
        }
    }

    /// The world's box for a city on its own plain: the city (centred on the origin) with room round it.
    pub fn bounds(&self) -> crate::world::Bounds {
        let p = self.sane();
        let (hx, hz) = (p.size[0] / 2 + 64, p.size[1] / 2 + 64);
        crate::world::Bounds { lo: [-hx, -16, -hz], hi: [hx, p.level + 48, hz] }
    }

    /// The copy of this city for `key`, with a seed mixed from it (see `DungeonParams::for_instance`).
    pub fn for_instance(&self, key: &str) -> CityParams {
        let h = key.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
        CityParams { seed: crate::terrain::mix(self.seed ^ h), ..self.clone() }
    }
}

/// The city generator: a flat plain with a city on it, centred on the origin of tile `[0, 0]`.
pub struct City {
    params: CityParams,
    pools: TemplatePools,
    plan: OnceLock<Arc<CityPlan>>,
}

impl City {
    pub fn new(params: &CityParams, pools: TemplatePools) -> City {
        City { params: params.sane(), pools, plan: OnceLock::new() }
    }

    pub fn params(&self) -> &CityParams {
        &self.params
    }

    pub fn plan(&self) -> &Arc<CityPlan> {
        self.plan.get_or_init(|| Arc::new(plan::plan(&self.params, &self.pools)))
    }

    /// Where the city's low corner is, in the tile's own blocks: the city is centred on the origin.
    pub fn origin(&self) -> [i64; 2] {
        origin_of(self.params.size)
    }
}

/// The low corner of a centred city of `size`.
pub fn origin_of(size: [i32; 2]) -> [i64; 2] {
    [-i64::from(size[0] / 2), -i64::from(size[1] / 2)]
}

/// The layers that put `plan` on any ground: pad it flat at `level`, pave the roads, stamp the
/// buildings, stand the lamps. `origin` is the city's low corner in the layers' own blocks and
/// `frame` the layers' origin on the map (`[0, 0]` for a world's own tile).
pub fn city_layers(plan: &Arc<CityPlan>, params: &CityParams, origin: [i64; 2], frame: [i64; 2], level: i64, palette: &[String]) -> Vec<Box<dyn Layer>> {
    let id = |n: &str| palette.iter().position(|x| x == n).map_or(0, |i| i as u16 + 1);
    let blocks = CityBlocks { water: id(&params.water), street: id(&params.street), paving: id(&params.paving), post: id(&params.post), lamp: id(&params.lamp) };
    let placements = plan.placements(origin, level);
    let mut layers: Vec<Box<dyn Layer>> = vec![
        Box::new(CityGround { plan: plan.clone(), origin, frame, level, blocks }),
        Box::new(TemplatePlacements::new(&placements, palette, frame)),
        Box::new(CityDress { plan: plan.clone(), origin, level, blocks }),
    ];
    // a wall and trees only where the city asks, so a city that does not is the layers it was
    if params.rampart > 0 || params.trees_permille > 0 {
        layers.push(Box::new(extras::CityExtras::new(plan, params, origin, level, palette)));
    }
    layers
}

#[derive(Clone, Copy)]
struct CityBlocks {
    water: u16,
    street: u16,
    paving: u16,
    post: u16,
    lamp: u16,
}

/// Pads the ground under the city flat and paves its roads and plaza.
struct CityGround {
    plan: Arc<CityPlan>,
    origin: [i64; 2],
    frame: [i64; 2],
    level: i64,
    blocks: CityBlocks,
}

impl Layer for CityGround {
    fn name(&self) -> &'static str {
        "city-ground"
    }
    fn kind(&self) -> LayerKind {
        LayerKind::Structure
    }
    fn claim(&self, plan: &mut ColumnPlan) {
        let [w, d] = self.plan.size;
        let (min, max) = ([self.origin[0] + self.frame[0], self.origin[1] + self.frame[1]], [self.origin[0] + self.frame[0] + i64::from(w), self.origin[1] + self.frame[1] + i64::from(d)]);
        let reach = 24;
        let (here, there) = (plan.origin, [plan.origin[0] + i64::from(CHUNK), plan.origin[1] + i64::from(CHUNK)]);
        if here[0] < max[0] + reach && min[0] - reach < there[0] && here[1] < max[1] + reach && min[1] - reach < there[1] {
            plan.footprints.claim(Claim { min, max, apron: 0, blend: reach, level: self.level, policy: GroundPolicy::Pad, mode: SurroundMode::Blend });
        }
    }
    fn paint(&self, key: ChunkKey, plan: &ColumnPlan, chunk: &mut Chunk) {
        let y0 = i64::from(key.0[1]) * i64::from(CHUNK);
        let wet = !self.plan.river.is_empty() && self.blocks.water != 0;
        let in_chunk = |y: i64| (y0..y0 + i64::from(CHUNK)).contains(&y);
        if !in_chunk(self.level) && !(wet && in_chunk(self.level - 1)) {
            return;
        }
        let [w, d] = self.plan.size;
        for cz in 0..CHUNK {
            for cx in 0..CHUNK {
                let (lx, lz) = (i64::from(key.0[0]) * i64::from(CHUNK) + i64::from(cx) - self.origin[0], i64::from(key.0[2]) * i64::from(CHUNK) + i64::from(cz) - self.origin[1]);
                if lx < 0 || lz < 0 || lx >= i64::from(w) || lz >= i64::from(d) {
                    continue;
                }
                let (x, z) = (lx as i32, lz as i32);
                let i = (cz * CHUNK + cx) as usize;
                // only where the ground reaches the level (a column the pad left lower is not paved over air)
                let flat = plan.surface.get(i).is_none_or(|&h| h == self.level);
                if wet && flat && self.plan.is_river(x, z) {
                    // the channel: water one under the street, the ground over it cleared (a road's deck is a bridge)
                    if in_chunk(self.level - 1) {
                        chunk.set([cx, (self.level - 1 - y0) as i32, cz], self.blocks.water);
                    }
                    if in_chunk(self.level) && !self.plan.is_road(x, z) {
                        chunk.set([cx, (self.level - y0) as i32, cz], 0);
                    }
                }
                if !in_chunk(self.level) || !self.plan.is_road(x, z) {
                    continue;
                }
                let block = if self.plan.in_plaza(x, z) { self.blocks.paving } else { self.blocks.street };
                if block != 0 && flat {
                    chunk.set([cx, (self.level - y0) as i32, cz], block);
                }
            }
        }
    }
}

/// Lamp posts on the plaza's corners and the middles of its sides.
struct CityDress {
    plan: Arc<CityPlan>,
    origin: [i64; 2],
    level: i64,
    blocks: CityBlocks,
}

impl Layer for CityDress {
    fn name(&self) -> &'static str {
        "city-dress"
    }
    fn kind(&self) -> LayerKind {
        LayerKind::Dress
    }
    fn paint(&self, key: ChunkKey, _plan: &ColumnPlan, chunk: &mut Chunk) {
        let lo = key.0.map(|k| i64::from(k) * i64::from(CHUNK));
        let mut put = |x: i64, y: i64, z: i64, id: u16| {
            let (cx, cy, cz) = (x - lo[0], y - lo[1], z - lo[2]);
            if id != 0 && (0..i64::from(CHUNK)).contains(&cx) && (0..i64::from(CHUNK)).contains(&cy) && (0..i64::from(CHUNK)).contains(&cz) && chunk.get([cx as i32, cy as i32, cz as i32]) == 0 {
                chunk.set([cx as i32, cy as i32, cz as i32], id);
            }
        };
        for m in self.plan.markers.iter().filter(|m| m.tag == "lamp") {
            let (x, z) = (self.origin[0] + m.at[0], self.origin[1] + m.at[2]);
            for dy in 1..=2 {
                put(x, self.level + dy, z, self.blocks.post);
            }
            put(x, self.level + 3, z, self.blocks.lamp);
        }
    }
}

impl Generator for City {
    fn name(&self) -> &'static str {
        "city"
    }
    fn version(&self) -> u32 {
        CITY_VERSION
    }
    fn layers<'a>(&'a self, tile: [i32; 2], palette: &'a [String], _detail: Detail) -> Layers<'a> {
        let level = i64::from(self.params.level);
        let mut stack: Vec<Box<dyn Layer>> = vec![Flat { block: self.params.ground.clone(), height: self.params.level }.ground_layer(palette)];
        if tile == [0, 0] {
            stack.extend(city_layers(self.plan(), &self.params, self.origin(), [0, 0], level, palette));
        }
        Layers::new(stack)
    }
    fn markers(&self, tile: [i32; 2]) -> Vec<Marker> {
        if tile != [0, 0] {
            return Vec::new();
        }
        let o = self.origin();
        let y = i64::from(self.params.level) + 1;
        self.plan().markers.iter().map(|m| Marker { at: [o[0] + m.at[0], y, o[1] + m.at[2]], ..m.clone() }).collect()
    }
    fn zones(&self, tile: [i32; 2]) -> Vec<crate::rules::Zone> {
        if tile != [0, 0] {
            return Vec::new();
        }
        // the plaza is the market: trade is allowed there whatever the town says elsewhere
        let (o, p) = (self.origin(), self.plan().plaza);
        let area = crate::rules::Area::Rect { min: [o[0] + i64::from(p[0]), o[1] + i64::from(p[1])], max: [o[0] + i64::from(p[2]), o[1] + i64::from(p[3])] };
        vec![crate::rules::Zone { name: "market".into(), area, owners: Vec::new(), preset: Some("market".into()), laws: Vec::new() }]
    }
    fn rules(&self) -> Option<&str> {
        (!self.params.rules.is_empty()).then_some(self.params.rules.as_str())
    }
}

/// The city's spawn as entities (see `generator::to_components`).
pub fn entities(c: &City) -> Vec<crate::entity::Component> {
    to_components(&c.markers([0, 0]))
}

#[cfg(test)]
mod tests;
