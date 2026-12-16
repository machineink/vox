//! Templates set on the planet (`docs/design/world-generators.md`, step 3b): a planet's
//! `planet.ron` lists `sites`, each a template (by name), the tile it stands on, where in the
//! tile, and the seed that turns it. The host resolves them against its template pools
//! ([`Planet::set_sites`]); the planet's layers then stamp them with the same structure layer a
//! flat `place` world uses, so a template claims its footprint, pads the ground under it to the
//! level the planet has there, and keeps the dress layers out. A planet with no sites makes
//! exactly the ground it did before.

use super::{Planet, TILE};
use crate::generator::city::{CityParams, plan::CityPlan};
use crate::generator::{Placement, TemplatePools, Transform};
use crate::terrain::mix;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Most sites a planet keeps, and most cities.
pub const MAX_SITES: usize = 64;
pub const MAX_CITIES: usize = 8;
pub const MAX_ENTRANCES: usize = 16;

/// One template on the planet, in `planet.ron`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SiteSpec {
    /// The template's name (`data/templates/<name>`).
    pub template: String,
    /// The tile `[i, j]` it stands on.
    pub tile: [i32; 2],
    /// The footprint's lowest corner in the tile's own blocks (`-512..512`, the tile's middle is 0),
    /// x then z. The footprint must lie inside the tile.
    pub at: [i32; 2],
    /// Turns the template (a quarter-turn count and a mirror).
    pub seed: u64,
}

/// A doorway on the planet's ground to a dungeon (`Dest::Dungeon`, the traveller's raid party's own
/// copy) or to a standalone world such as a town (`Dest::World`, which the directory resolves), in
/// `planet.ron`. Exactly one of `dungeon` and `world` is named. `at` is the doorway's block in the tile's own coordinates (`-512..512`,
/// the middle is 0); the doorway stands on the ground there and is not made on water. `arrive` is
/// where the traveller appears in the dungeon, `yaw` which way the doorway faces.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EntranceSpec {
    pub tile: [i32; 2],
    pub at: [i32; 2],
    pub dungeon: String,
    pub world: String,
    pub arrive: [f32; 3],
    pub yaw: f32,
}

impl EntranceSpec {
    /// A name a directory can route (letters, digits, `_`, `-`), a position in the tile and finite numbers.
    pub fn valid(&self) -> bool {
        let half = TILE / 2;
        let ok = |n: &str| {
            n.len() <= 32
                && n.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        };
        let name = self.dungeon.is_empty() != self.world.is_empty()
            && ok(&self.dungeon)
            && ok(&self.world);
        name && self.at.iter().all(|a| (-half..half).contains(a))
            && self.arrive.iter().all(|a| a.is_finite())
            && self.yaw.is_finite()
    }
}

/// A resolved site: the tile and the placement, `at` in the tile's own blocks and `y` at the
/// planet's ground there.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Site {
    pub tile: [i32; 2],
    pub placement: Placement,
}

/// One city on the planet, in `planet.ron`: the city generator's numbers, the tile it stands on and
/// where in the tile its low corner is (`-512..512`). The city must lie inside the tile.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CitySite {
    pub tile: [i32; 2],
    pub at: [i32; 2],
    pub city: CityParams,
}

/// A resolved city: its plan, and the ground level it is padded to (the planet's at its middle).
#[derive(Clone, Debug)]
pub(super) struct CityPlaced {
    pub tile: [i32; 2],
    pub origin: [i64; 2],
    pub level: i64,
    pub plan: Arc<CityPlan>,
    pub params: CityParams,
}

impl PartialEq for CityPlaced {
    fn eq(&self, other: &Self) -> bool {
        (self.tile, self.origin, self.level, &self.params)
            == (other.tile, other.origin, other.level, &other.params)
    }
}

impl Planet {
    /// The doorways to dungeons and standalone worlds on `tile`, as the world entity each makes
    /// (`Dest::Dungeon`, `Dest::World`): named `dungeon-<name>-<i>` or `world-<id>-<i>`, standing on the ground at the entrance's block (in the tile's own
    /// blocks), none where that is water. The tile's open puts each once.
    pub fn entrances_on(&self, tile: [i32; 2]) -> Vec<crate::entity::Portal> {
        use crate::entity::{Axis, Dest, Portal};
        let mut out = Vec::new();
        for (i, e) in self
            .params
            .entrances
            .iter()
            .enumerate()
            .filter(|(_, e)| e.tile == tile)
        {
            let c = self.column(tile[0] * TILE + e.at[0], tile[1] * TILE + e.at[1]);
            if c.water > c.height {
                continue;
            }
            let at = [
                e.at[0] as f32 + 0.5,
                c.height as f32 + 1.0,
                e.at[1] as f32 + 0.5,
            ];
            let (kind, to_name) = if e.world.is_empty() {
                ("dungeon", &e.dungeon)
            } else {
                ("world", &e.world)
            };
            out.push(Portal {
                name: format!("{kind}-{to_name}-{i}"),
                at,
                axis: if (e.yaw.rem_euclid(180.0) - 90.0).abs() < 45.0 {
                    Axis::X
                } else {
                    Axis::Z
                },
                size: [3.0, 4.0],
                yaw: e.yaw,
                level: to_name.clone(),
                to: if e.world.is_empty() {
                    Dest::Dungeon {
                        name: e.dungeon.clone(),
                        arrive: e.arrive,
                    }
                } else {
                    Dest::World {
                        world: e.world.clone(),
                    }
                },
                key: None,
            });
        }
        out
    }

    /// Resolves `params.sites` against `pools`, keeping the sites that can stand. Returns one line
    /// for each that cannot (an unknown template, a tile off the map, a footprint outside its
    /// tile, a wet site); the rest are set. Call after the map is made, before the planet is shared.
    pub fn set_sites(&mut self, pools: &TemplatePools) -> Vec<String> {
        let (mut sites, mut why) = (Vec::new(), Vec::new());
        for (i, spec) in self.params.sites.clone().iter().enumerate().take(MAX_SITES) {
            match self.resolve(spec, pools) {
                Ok(site) => sites.push(site),
                Err(e) => why.push(format!("site {i} ({}): {e}", spec.template)),
            }
        }
        self.sites = sites;
        // the cities: planned from the pools, set on the ground at the middle's height
        let mut cities = Vec::new();
        for (i, spec) in self
            .params
            .cities
            .clone()
            .iter()
            .enumerate()
            .take(MAX_CITIES)
        {
            match self.resolve_city(spec, pools) {
                Ok(c) => cities.push(c),
                Err(e) => why.push(format!("city {i}: {e}")),
            }
        }
        self.cities = cities;
        // generator 5 plans its villages lazily, tile by tile, from these pools
        self.pools = super::settlements::villages::Pools(Some(Arc::new(pools.clone())));
        why
    }

    fn resolve_city(&self, spec: &CitySite, pools: &TemplatePools) -> Result<CityPlaced, String> {
        if !(0..self.size[0]).contains(&spec.tile[0]) || !(0..self.size[1]).contains(&spec.tile[1])
        {
            return Err("its tile is off the map".into());
        }
        let half = i64::from(TILE) / 2;
        let city = spec.city.sane();
        let (x, z) = (i64::from(spec.at[0]), i64::from(spec.at[1]));
        if x < -half
            || z < -half
            || x + i64::from(city.size[0]) > half
            || z + i64::from(city.size[1]) > half
        {
            return Err("it is not inside its tile".into());
        }
        // the ground at the middle, and dry at the corners and the middle: a city is not built in a lake
        let at = |dx: i32, dz: i32| {
            self.column(
                spec.tile[0] * TILE + spec.at[0] + dx,
                spec.tile[1] * TILE + spec.at[1] + dz,
            )
        };
        let (w, d) = (city.size[0], city.size[1]);
        let mid = at(w / 2, d / 2);
        if [
            (0, 0),
            (w - 1, 0),
            (0, d - 1),
            (w - 1, d - 1),
            (w / 2, d / 2),
        ]
        .iter()
        .any(|&(dx, dz)| {
            let c = at(dx, dz);
            c.water > c.height
        }) {
            return Err("there is water inside it".into());
        }
        let plan = Arc::new(crate::generator::city::plan::plan(&city, pools));
        Ok(CityPlaced {
            tile: spec.tile,
            origin: [x, z],
            level: i64::from(mid.height),
            plan,
            params: city,
        })
    }

    /// The layers of the cities on `tile`.
    pub(super) fn city_layers_on(
        &self,
        tile: [i32; 2],
        palette: &[String],
    ) -> Vec<Box<dyn crate::generator::Layer>> {
        let frame = [
            i64::from(tile[0]) * i64::from(TILE),
            i64::from(tile[1]) * i64::from(TILE),
        ];
        let planned = super::settlements::villages::plan_cached(self, tile);
        self.cities
            .iter()
            .chain(planned.iter().map(|v| &v.placed))
            .filter(|c| c.tile == tile)
            .flat_map(|c| {
                crate::generator::city::city_layers(
                    &c.plan, &c.params, c.origin, frame, c.level, palette,
                )
            })
            .collect()
    }

    fn resolve(&self, spec: &SiteSpec, pools: &TemplatePools) -> Result<Site, String> {
        let template = pools
            .named(&spec.template)
            .ok_or("no such template")?
            .clone();
        if !(0..self.size[0]).contains(&spec.tile[0]) || !(0..self.size[1]).contains(&spec.tile[1])
        {
            return Err("its tile is off the map".into());
        }
        let transform = Transform::from_seed(mix(spec.seed ^ 0x517e));
        let s = transform.size(template.spec.size);
        let half = i64::from(TILE) / 2;
        let (x, z) = (i64::from(spec.at[0]), i64::from(spec.at[1]));
        // the low corner is in its tile and the footprint may run on into the next tiles east and
        // south (each of them stamps its part, `sites_on`); it must stay on the map, which a site
        // does not wrap round, and be no bigger than a tile
        let (end_x, end_z) = (i64::from(spec.tile[0]) * i64::from(TILE) + x + i64::from(s[0]) + half, i64::from(spec.tile[1]) * i64::from(TILE) + z + i64::from(s[2]) + half);
        if x < -half || z < -half || x >= half || z >= half || s[0] > TILE || s[2] > TILE {
            return Err("its low corner is not inside its tile".into());
        }
        if end_x > i64::from(self.size[0]) * i64::from(TILE) || end_z > i64::from(self.size[1]) * i64::from(TILE) {
            return Err("its footprint runs off the map".into());
        }
        // the ground at the footprint's middle, in map blocks: the template's floor sits on it
        let (mx, mz) = (
            spec.tile[0] * TILE + spec.at[0] + s[0] / 2,
            spec.tile[1] * TILE + spec.at[1] + s[2] / 2,
        );
        let col = self.column(mx, mz);
        if col.water > col.height {
            return Err("the ground there is under water".into());
        }
        let placement = Placement {
            template,
            at: [x, i64::from(col.height) + 1, z],
            transform,
            swaps: Vec::new(),
        };
        Ok(Site {
            tile: spec.tile,
            placement,
        })
    }

    /// The placements on `tile`, for its structure layer, in the tile's own blocks. A site stamps
    /// every tile its footprint and its skirt reach, each from the same placement moved by the
    /// tiles between, so the tiles agree at their edges.
    pub(super) fn sites_on(&self, tile: [i32; 2]) -> Vec<Placement> {
        let half = i64::from(TILE) / 2;
        self.sites
            .iter()
            .filter_map(|s| {
                let shift = [i64::from(s.tile[0] - tile[0]) * i64::from(TILE), i64::from(s.tile[1] - tile[1]) * i64::from(TILE)];
                let mut p = s.placement.clone();
                p.at[0] += shift[0];
                p.at[2] += shift[1];
                let ([x0, z0], [x1, z1]) = p.footprint();
                let reach = i64::from(p.template.spec.surround.radius) + 1;
                (x1 + reach > -half && x0 - reach < half && z1 + reach > -half && z0 - reach < half).then_some(p)
            })
            .collect()
    }
}
