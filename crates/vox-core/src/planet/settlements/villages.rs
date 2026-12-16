//! Generator 5's settlement planner: the roles as data, and villages and towns placed by the land
//! (`docs/design/world-generators.md`, step 8). The farmsteads, cabins, ruins and wells of
//! generator 3 keep their planner (`super::plan`); what changes is that their chances are read
//! from the planet's [`Vocabulary`] instead of constants, and that a tile may also take a village
//! or a town: a whole city of the city generator (`generator::city`) set on flat, dry ground near
//! water, in a biome its role allows, padded to the median level of the ground it stands on.
//!
//! Everything is a pure function of the seed, the tile, the planet's numbers and its template
//! pools. Integers only, so every machine and wasm plans the same places. A tile in `legacy` or
//! `settlement_skip` (one a player may already have edited) plans nothing, as for the older sites.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use super::{APRON, MARGIN, Site, draw, named, near_legacy, near_place, tile_lo};
use crate::generator::TemplatePools;
use crate::generator::city::{CityLayout, CityParams, plan::plan as plan_city};
use crate::planet::Planet;
use crate::planet::sites::CityPlaced;
use crate::terrain::{SEA, TILE};
use serde::{Deserialize, Serialize};

/// Most roles a vocabulary keeps.
const MAX_ROLES: usize = 8;
/// Blocks round a city over which the ground eases back (`generator::city`'s claim reach).
const CITY_BLEND: i32 = 24;
/// The step of the samples that check the ground under a city, in blocks.
const LATTICE: i32 = 8;
/// Candidate positions tried for each role in a tile.
const TRIES: u64 = 12;
/// How far from a role's centre the search for water goes in steps of this many blocks.
const WATER_STEP: i32 = 16;
/// The hash tag of a role's roll (plus its index); the older planner uses 1 to 11.
const T_ROLE: u64 = 20;
const T_AT_X: u64 = 40;
const T_AT_Z: u64 = 41;
const T_CITY: u64 = 42;

/// A place a tile may take whole: a village, a town. Data in `planet.ron`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaceRole {
    pub name: String,
    /// The chance a tile has one, in thousandths (scaled by `settlement_permille`).
    pub permille: u16,
    /// Its area in blocks, x then z.
    pub size: [i32; 2],
    pub layout: CityLayout,
    /// The template pool its buildings come from (`<pool>_house`, `_shop`, `_hall`).
    pub pool: String,
    /// How far the ground under it may stray from its median height, in blocks.
    pub spread: i32,
    /// It must stand within this many blocks of water (the sea, a lake or a river); 0 for any.
    pub water: i32,
    /// Biomes this role is never set in, by id, besides the ones no place stands in (sea, beach,
    /// ice, tundra, alpine, ash): a town may refuse a swamp that a village accepts. A name the
    /// biome table lacks is ignored.
    pub refuse: Vec<String>,
    /// The rules preset the place is (`"city"`); its plaza is a `market` zone. Empty for none.
    pub rules: String,
    /// How many guards stand in it (the server gives it a mayor and a shopkeeper too).
    pub guards: u8,
}

impl Default for PlaceRole {
    fn default() -> Self {
        PlaceRole {
            name: "village".into(),
            permille: 150,
            size: [192, 192],
            layout: CityLayout::Grid,
            pool: "town".into(),
            spread: 20,
            water: 256,
            refuse: Vec::new(),
            rules: "city".into(),
            guards: 1,
        }
    }
}

/// The settlement roles of a generator-5 planet, as data: how often a tile has a farmstead, cabins
/// and ruins (the numbers generator 3 has as constants), and the whole places.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Vocabulary {
    /// A farmstead's chance, in thousandths.
    pub farmstead: u16,
    /// A tile has two cabins below `cabin_two`, one below `cabin_one` (cumulative), else none.
    pub cabin_two: u16,
    pub cabin_one: u16,
    /// The same for ruins.
    pub ruin_two: u16,
    pub ruin_one: u16,
    /// Villages and towns, in the order they are tried (the largest first).
    pub places: Vec<PlaceRole>,
}

impl Default for Vocabulary {
    fn default() -> Self {
        Vocabulary {
            farmstead: super::FARMSTEAD as u16,
            cabin_two: super::CABIN_TWO as u16,
            cabin_one: super::CABIN_ONE as u16,
            ruin_two: super::RUIN_TWO as u16,
            ruin_one: super::RUIN_ONE as u16,
            places: vec![
                PlaceRole {
                    name: "town".into(),
                    permille: 30,
                    size: [352, 320],
                    layout: CityLayout::Organic,
                    spread: 28,
                    water: 384,
                    guards: 2,
                    ..PlaceRole::default()
                },
                PlaceRole::default(),
            ],
        }
    }
}

impl Vocabulary {
    /// The vocabulary with every number in its range.
    pub fn sane(self) -> Vocabulary {
        let cap = |v: u16| v.min(1000);
        let (two, one) = (cap(self.cabin_two), cap(self.cabin_one));
        let (rtwo, rone) = (cap(self.ruin_two), cap(self.ruin_one));
        Vocabulary {
            farmstead: cap(self.farmstead),
            cabin_two: two,
            cabin_one: one.max(two),
            ruin_two: rtwo,
            ruin_one: rone.max(rtwo),
            places: self
                .places
                .into_iter()
                .take(MAX_ROLES)
                .map(|r| PlaceRole {
                    permille: cap(r.permille),
                    size: r.size.map(|s| (s.clamp(96, 600) / 2) * 2),
                    spread: r.spread.clamp(1, 64),
                    water: r.water.clamp(0, 1000),
                    refuse: r.refuse.into_iter().take(16).collect(),
                    guards: r.guards.min(8),
                    ..r
                })
                .collect(),
        }
    }
}

/// The template pools a planet plans its places from, set by `Planet::set_sites`. Equal when the
/// same pools are shared.
#[derive(Clone, Debug, Default)]
pub struct Pools(pub Option<Arc<TemplatePools>>);

impl PartialEq for Pools {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// One planned village or town: its city, and its box in map blocks.
#[derive(Clone, Debug)]
pub(in crate::planet) struct Village {
    pub role: usize,
    pub placed: CityPlaced,
    pub min: [i32; 2],
    pub max: [i32; 2],
}

/// Whether two boxes `min..max` overlap once each is grown by `by` blocks.
fn near(a: ([i32; 2], [i32; 2]), b: ([i32; 2], [i32; 2]), by: i32) -> bool {
    (0..2).all(|k| a.0[k] - by < b.1[k] + by && b.0[k] - by < a.1[k] + by)
}

/// The villages and towns of `tile`, in role order. Empty when the planet is not generator 5, has
/// no pools yet, the switch is 0, the tile is off the map, or it is in `legacy` or `settlement_skip`.
pub(in crate::planet) fn plan(planet: &Planet, tile: [i32; 2]) -> Vec<Village> {
    let p = &planet.params;
    let [w, h] = planet.size;
    let Some(pools) = planet.pools.0.as_deref() else {
        return Vec::new();
    };
    if p.generator < 5
        || p.settlement_permille == 0
        || !(0..w).contains(&tile[0])
        || !(0..h).contains(&tile[1])
        || p.legacy.contains(&tile)
        || p.settlement_skip.contains(&tile)
        || p.village_skip.contains(&tile)
    {
        return Vec::new();
    }
    let refused = named(&[
        "sea",
        "deep_ocean",
        "beach",
        "ice_cap",
        "space",
        "ash_wastes",
        "tundra",
        "alpine",
    ]);
    // the older sites stand where they stand: a place keeps clear of each one's pad and blend
    let old: Vec<([i32; 2], [i32; 2])> = super::plan(planet, tile)
        .iter()
        .map(|s: &Site| (s.min, s.max))
        .collect();
    let (lo, seed) = (tile_lo(tile), planet.seed);
    let mut out: Vec<Village> = Vec::new();
    for (idx, role) in p.vocabulary.places.iter().enumerate() {
        let chance = u64::from(role.permille) * u64::from(p.settlement_permille) / 1000;
        if draw(seed, tile, T_ROLE + idx as u64, 0) % 1000 >= chance {
            continue;
        }
        let span = TILE - 2 * (MARGIN + CITY_BLEND) - role.size[0].max(role.size[1]);
        if span <= 0 {
            continue;
        }
        let mut best: Option<(i32, [i32; 2], i32)> = None;
        for n in 0..TRIES {
            let id = idx as u64 * 64 + n;
            let min = [
                lo[0] + MARGIN + CITY_BLEND + (draw(seed, tile, T_AT_X, id) % span as u64) as i32,
                lo[1] + MARGIN + CITY_BLEND + (draw(seed, tile, T_AT_Z, id) % span as u64) as i32,
            ];
            let max = [min[0] + role.size[0], min[1] + role.size[1]];
            let bx = (min, max);
            let reach = CITY_BLEND + APRON;
            if old.iter().any(|&o| near(bx, o, reach + super::BLEND))
                || out.iter().any(|v| near(bx, (v.min, v.max), 2 * CITY_BLEND))
                || near_place(
                    planet,
                    [min[0] - reach, min[1] - reach],
                    [max[0] + reach, max[1] + reach],
                )
                || near_legacy(
                    planet,
                    [min[0] - reach, min[1] - reach],
                    [max[0] + reach, max[1] + reach],
                )
            {
                continue;
            }
            let mut role_refused = refused.clone();
            role_refused.extend(named(&role.refuse.iter().map(String::as_str).collect::<Vec<_>>()));
            let Some((level, dist)) = fits(planet, role, min, max, &role_refused) else {
                continue;
            };
            // the nearest water wins; the first candidate on a tie
            if best.is_none_or(|(d, _, _)| dist < d) {
                best = Some((dist, min, level));
            }
        }
        let Some((_, min, level)) = best else {
            continue;
        };
        let max = [min[0] + role.size[0], min[1] + role.size[1]];
        let params = CityParams {
            seed: draw(seed, tile, T_CITY, idx as u64),
            layout: role.layout,
            size: role.size,
            pool: role.pool.clone(),
            ..CityParams::default()
        }
        .sane();
        let frame = [tile[0] * TILE, tile[1] * TILE];
        let placed = CityPlaced {
            tile,
            origin: [i64::from(min[0] - frame[0]), i64::from(min[1] - frame[1])],
            level: i64::from(level),
            plan: Arc::new(plan_city(&params, pools)),
            params,
        };
        out.push(Village {
            role: idx,
            placed,
            min,
            max,
        });
    }
    out
}

/// The median height of the ground under the box and the distance to the nearest water, if the
/// box may be a place of `role`: dry, above the sea, no river, in an allowed biome, flat within
/// the role's spread, and water within the role's reach.
fn fits(
    planet: &Planet,
    role: &PlaceRole,
    min: [i32; 2],
    max: [i32; 2],
    refused: &[crate::biome::BiomeId],
) -> Option<(i32, i32)> {
    let mut heights = Vec::new();
    for x in (min[0] - APRON..max[0] + APRON).step_by(LATTICE as usize) {
        for z in (min[1] - APRON..max[1] + APRON).step_by(LATTICE as usize) {
            let col = planet.column(x, z);
            if col.river
                || col.height <= SEA
                || refused.contains(&col.biome)
                || planet.water_at(x, z).is_some()
            {
                return None;
            }
            heights.push(col.height);
        }
    }
    heights.sort_unstable();
    let median = heights[heights.len() / 2];
    if heights.iter().any(|&h| (h - median).abs() > role.spread) {
        return None;
    }
    if role.water == 0 {
        return Some((median, 0));
    }
    let centre = [(min[0] + max[0]) / 2, (min[1] + max[1]) / 2];
    let wet = |x: i32, z: i32| {
        let c = planet.column(x, z);
        c.river || planet.water_at(x, z).is_some()
    };
    // sixteen directions at each radius; the half-size is skipped, as the box is dry
    const DIRS: [[i32; 2]; 16] = [
        [4, 0],
        [4, 1],
        [3, 3],
        [1, 4],
        [0, 4],
        [-1, 4],
        [-3, 3],
        [-4, 1],
        [-4, 0],
        [-4, -1],
        [-3, -3],
        [-1, -4],
        [0, -4],
        [1, -4],
        [3, -3],
        [4, -1],
    ];
    let inner = role.size[0].min(role.size[1]) / 2;
    let mut r = WATER_STEP * ((inner / WATER_STEP) + 1);
    while r <= role.water {
        if DIRS
            .iter()
            .any(|d| wet(centre[0] + d[0] * r / 4, centre[1] + d[1] * r / 4))
        {
            return Some((median, r));
        }
        r += WATER_STEP;
    }
    None
}

/// How many recent plans a thread keeps; a chunk's plants ask about a few tiles again and again.
const RECENT: usize = 8;
type Key = ((u64, [i32; 2], u64), usize, [i32; 2]);

thread_local! {
    /// The last plans made on this thread, newest last. Thread-local, so no lock and no clock.
    static RECENT_PLANS: RefCell<Vec<(Key, Rc<Vec<Village>>)>> = const { RefCell::new(Vec::new()) };
}

/// [`plan`], kept, as `super::plan_cached` keeps the older sites: by the planet's identity, its
/// pools and the tile.
pub(in crate::planet) fn plan_cached(planet: &Planet, tile: [i32; 2]) -> Rc<Vec<Village>> {
    if planet.params.generator < 5 {
        return Rc::new(Vec::new());
    }
    let pools = planet
        .pools
        .0
        .as_ref()
        .map_or(0, |a| Arc::as_ptr(a) as usize);
    let key = (super::identity(planet), pools, tile);
    RECENT_PLANS.with(|recent| {
        let mut recent = recent.borrow_mut();
        if let Some((_, v)) = recent.iter().find(|(k, _)| *k == key) {
            return v.clone();
        }
        let v = Rc::new(plan(planet, tile));
        if recent.len() == RECENT {
            recent.remove(0);
        }
        recent.push((key, v.clone()));
        v
    })
}

/// Whether map block `(x, z)` of `tile` is in a village's box with its blend round it.
pub(in crate::planet) fn contains(planet: &Planet, tile: [i32; 2], x: i32, z: i32) -> bool {
    plan_cached(planet, tile).iter().any(|v| {
        (v.min[0] - CITY_BLEND..v.max[0] + CITY_BLEND).contains(&x)
            && (v.min[1] - CITY_BLEND..v.max[1] + CITY_BLEND).contains(&z)
    })
}

impl Planet {
    /// The villages' and towns' rules zones on `tile`, in the tile's own blocks: each one's box
    /// with its role's preset, and its plaza as a `market` (trade is allowed there whatever the
    /// town says elsewhere). Data for the world's rules, as `Generator::zones` is.
    pub fn village_zones(&self, tile: [i32; 2]) -> Vec<crate::rules::Zone> {
        use crate::rules::{Area, Zone};
        let frame = [i64::from(tile[0]) * i64::from(TILE), i64::from(tile[1]) * i64::from(TILE)];
        let mut out = Vec::new();
        for v in plan_cached(self, tile).iter() {
            let Some(role) = self.params.vocabulary.places.get(v.role) else { continue };
            if role.rules.is_empty() {
                continue;
            }
            let [x0, z0] = [i64::from(v.min[0]) - frame[0], i64::from(v.min[1]) - frame[1]];
            let area = Area::Rect { min: [x0, z0], max: [i64::from(v.max[0]) - frame[0], i64::from(v.max[1]) - frame[1]] };
            out.push(Zone { name: role.name.clone(), area, owners: Vec::new(), preset: Some(role.rules.clone()), laws: Vec::new() });
            let p = v.placed.plan.plaza;
            let plaza = Area::Rect { min: [x0 + i64::from(p[0]), z0 + i64::from(p[1])], max: [x0 + i64::from(p[2]), z0 + i64::from(p[3])] };
            out.push(Zone { name: format!("{} market", role.name), area: plaza, owners: Vec::new(), preset: Some("market".into()), laws: Vec::new() });
        }
        out
    }
}

/// A planned village or town as the tools see it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VillageInfo {
    /// The role's name in the vocabulary.
    pub role: String,
    /// The box in map blocks, `min` inclusive and `max` exclusive.
    pub min: [i32; 2],
    pub max: [i32; 2],
    /// The level the ground is padded to, in blocks.
    pub level: i32,
    /// The middle of the plaza, in map blocks (where the place's people stand).
    pub centre: [i32; 2],
    /// How many guards the role gives it.
    pub guards: u8,
}

impl Planet {
    /// The villages and towns generator 5 plans on `tile` (none under the other generators, and
    /// none before `set_sites` has given the planet its template pools).
    pub fn villages_on(&self, tile: [i32; 2]) -> Vec<VillageInfo> {
        plan_cached(self, tile)
            .iter()
            .map(|v| VillageInfo {
                role: self
                    .params
                    .vocabulary
                    .places
                    .get(v.role)
                    .map_or_else(String::new, |r| r.name.clone()),
                min: v.min,
                max: v.max,
                level: v.placed.level as i32,
                centre: {
                    let p = v.placed.plan.plaza;
                    [v.min[0] + (p[0] + p[2]) / 2, v.min[1] + (p[1] + p[3]) / 2]
                },
                guards: self.params.vocabulary.places.get(v.role).map_or(0, |r| r.guards),
            })
            .collect()
    }
}
