//! Templates set on the planet (`docs/design/world-generators.md`, step 3b): a planet's
//! `planet.ron` lists `sites`, each a template (by name), the tile it stands on, where in the
//! tile, and the seed that turns it. The host resolves them against its template pools
//! ([`Planet::set_sites`]); the planet's layers then stamp them with the same structure layer a
//! flat `place` world uses, so a template claims its footprint, pads the ground under it to the
//! level the planet has there, and keeps the dress layers out. A planet with no sites makes
//! exactly the ground it did before.

use super::{Planet, TILE};
use crate::generator::{Placement, TemplatePools, Transform};
use crate::terrain::mix;
use serde::{Deserialize, Serialize};

/// Most sites a planet keeps.
pub const MAX_SITES: usize = 64;

/// One template on the planet, in `planet.ron`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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

impl Default for SiteSpec {
    fn default() -> Self {
        SiteSpec {
            template: String::new(),
            tile: [0, 0],
            at: [0, 0],
            seed: 0,
        }
    }
}

/// A resolved site: the tile and the placement, `at` in the tile's own blocks and `y` at the
/// planet's ground there.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Site {
    pub tile: [i32; 2],
    pub placement: Placement,
}

impl Planet {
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
        why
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
        if x < -half || z < -half || x + i64::from(s[0]) > half || z + i64::from(s[2]) > half {
            return Err("its footprint is not inside its tile".into());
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

    /// The placements on `tile`, for its structure layer.
    pub(super) fn sites_on(&self, tile: [i32; 2]) -> Vec<Placement> {
        self.sites
            .iter()
            .filter(|s| s.tile == tile)
            .map(|s| s.placement.clone())
            .collect()
    }
}
