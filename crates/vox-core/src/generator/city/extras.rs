//! What a city may add to its streets and buildings (`docs/design/world-generators.md`, "City
//! additions"): a wall round it with gates, and trees on the empty ground of its lots. Both are
//! off by default (`CityParams::rampart`, `trees_permille`), so a city that asks for neither is
//! the layers it always was. Dress only: nothing here replaces a block another layer set.

use super::CityParams;
use super::plan::CityPlan;
use crate::generator::{ColumnPlan, Layer, LayerKind};
use crate::terrain::mix;
use crate::world::{CHUNK, Chunk, ChunkKey};
use std::sync::Arc;

/// Trunk height and the crown's reach, in blocks.
const TRUNK: i64 = 3;

/// Cells apart trees stand, so two crowns never share a cell.
const SPACING: i32 = 4;

/// Free cells round a building where no tree stands.
const YARD: i32 = 2;

/// The wall, its gates and the trees.
pub struct CityExtras {
    size: [i32; 2],
    road: Arc<CityPlan>,
    origin: [i64; 2],
    level: i64,
    rampart: i64,
    wall: u16,
    trunk: u16,
    leaf: u16,
    /// Tree feet, in the plan's cells.
    trees: Vec<[i32; 2]>,
}

impl CityExtras {
    pub fn new(
        plan: &Arc<CityPlan>,
        params: &CityParams,
        origin: [i64; 2],
        level: i64,
        palette: &[String],
    ) -> CityExtras {
        let id = |n: &str| {
            palette
                .iter()
                .position(|x| x == n)
                .map_or(0, |i| i as u16 + 1)
        };
        CityExtras {
            size: plan.size,
            road: plan.clone(),
            origin,
            level,
            rampart: i64::from(params.rampart),
            wall: id(&params.floor),
            trunk: id(&params.trim),
            leaf: id(&params.leaf),
            trees: trees(plan, params),
        }
    }

    /// Whether the ring cell `(x, z)` (on the city's outer edge) is a gate: a road comes to it, or
    /// it is within a road's width of the middle of its side.
    fn gate(&self, x: i32, z: i32) -> bool {
        let [w, d] = self.size;
        let (ix, iz) = (x.clamp(1, w - 2), z.clamp(1, d - 2));
        self.road.is_road(x, z)
            || self.road.is_road(ix, iz)
            || ((x - w / 2).abs() <= 2 && (z == 0 || z == d - 1))
            || ((z - d / 2).abs() <= 2 && (x == 0 || x == w - 1))
    }
}

/// Where trees stand: on a grid of cells inside a lot's rectangle, a yard away from every
/// building and off the road, picked by a hash of the cell and the plan's size and the permille.
fn trees(plan: &CityPlan, params: &CityParams) -> Vec<[i32; 2]> {
    if params.trees_permille == 0 || params.leaf.is_empty() {
        return Vec::new();
    }
    let built: Vec<[i32; 4]> = plan
        .buildings
        .iter()
        .map(|b| {
            let [sw, _, sd] = b.transform.size(b.template.spec.size);
            [
                b.at[0] - YARD,
                b.at[1] - YARD,
                b.at[0] + sw + YARD,
                b.at[1] + sd + YARD,
            ]
        })
        .collect();
    let mut out = Vec::new();
    for lot in &plan.lots {
        let [x0, z0, x1, z1] = lot.rect;
        // one cell in from the lot's edge so a crown does not reach into the street
        for z in ((z0 + 1)..(z1 - 1)).filter(|z| z % SPACING == 0) {
            for x in ((x0 + 1)..(x1 - 1)).filter(|x| x % SPACING == 0) {
                let h =
                    mix(params.seed ^ (u64::from(x as u32) << 32 | u64::from(z as u32)) ^ 0x7EE5);
                let near = built
                    .iter()
                    .any(|r| x >= r[0] && x < r[2] && z >= r[1] && z < r[3]);
                if !near && !plan.is_road(x, z) && h % 1000 < u64::from(params.trees_permille) {
                    out.push([x, z]);
                }
            }
        }
    }
    out
}

impl Layer for CityExtras {
    fn name(&self) -> &'static str {
        "city-extras"
    }
    fn kind(&self) -> LayerKind {
        LayerKind::Dress
    }
    fn paint(&self, key: ChunkKey, _plan: &ColumnPlan, chunk: &mut Chunk) {
        let lo = key.0.map(|k| i64::from(k) * i64::from(CHUNK));
        let c = i64::from(CHUNK);
        let mut put = |x: i64, y: i64, z: i64, id: u16| {
            let (cx, cy, cz) = (x - lo[0], y - lo[1], z - lo[2]);
            if id != 0
                && (0..c).contains(&cx)
                && (0..c).contains(&cy)
                && (0..c).contains(&cz)
                && chunk.get([cx as i32, cy as i32, cz as i32]) == 0
            {
                chunk.set([cx as i32, cy as i32, cz as i32], id);
            }
        };
        let [w, d] = self.size;
        if self.rampart > 0 && lo[1] <= self.level + self.rampart && self.level < lo[1] + c {
            for z in 0..d {
                for x in 0..w {
                    if x != 0 && z != 0 && x != w - 1 && z != d - 1 {
                        continue;
                    }
                    let (wx, wz) = (self.origin[0] + i64::from(x), self.origin[1] + i64::from(z));
                    if wx < lo[0] || wx >= lo[0] + c || wz < lo[2] || wz >= lo[2] + c {
                        continue;
                    }
                    let gate = self.gate(x, z);
                    for dy in 1..=self.rampart {
                        // a gate is open to three blocks and has a lintel above; the wall's top row is toothed
                        let open = gate && dy <= 3.min(self.rampart - 1);
                        let tooth = dy == self.rampart && (x + z) % 2 == 1;
                        if !open && !tooth {
                            put(wx, self.level + dy, wz, self.wall);
                        }
                    }
                }
            }
        }
        for &[x, z] in &self.trees {
            let (wx, wz) = (self.origin[0] + i64::from(x), self.origin[1] + i64::from(z));
            if wx < lo[0] - 1 || wx > lo[0] + c || wz < lo[2] - 1 || wz > lo[2] + c {
                continue;
            }
            for dy in 1..=TRUNK {
                put(wx, self.level + dy, wz, self.trunk);
            }
            // a crown of two layers: three by three, then a plus, then the tip
            for (dy, reach) in [(TRUNK, 1), (TRUNK + 1, 1), (TRUNK + 2, 0)] {
                for dz in -reach..=reach {
                    for dx in -reach..=reach {
                        if reach == 1 && dy == TRUNK + 1 && dx != 0 && dz != 0 {
                            continue;
                        }
                        put(wx + dx, self.level + dy, wz + dz, self.leaf);
                    }
                }
            }
        }
    }
}
