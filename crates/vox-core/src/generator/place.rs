//! Layers that set templates into the ground, and dress it round them, and the generator that
//! puts one template on a plain (`docs/design/world-generators.md`, "Templates").
//!
//! - [`TemplatePlacements`] (structure): stamps placed templates into chunks, claims their
//!   footprints with the ground policy and skirt the template asks for, and, for stilts, fills
//!   pillars down to the ground.
//! - [`Scatter`] (dress): puts a block on the ground where the claims allow it, deterministically.
//! - [`PlaceTemplate`]: a flat plain with one template at its origin and scatter round it.

use super::claim::{Claim, GroundPolicy};
use super::flat::Flat;
use super::template::{Placement, Template, Transform};
use super::{ColumnPlan, Detail, Generator, Layer, LayerKind, Layers};
use crate::terrain::mix;
use crate::world::{CHUNK, Chunk, ChunkKey};
use std::collections::HashMap;
use std::sync::Arc;

/// A placement with its cells sorted into the chunks they fall in.
struct Prepared {
    placement: Placement,
    /// Each chunk's cells: the position in the chunk and the world's block id.
    by_chunk: HashMap<ChunkKey, Vec<([i32; 3], u16)>>,
    stilt: Option<u16>,
    /// The footprint in the layers' frame (`[min, max)`, x then z) and the highest block's y.
    min: [i64; 2],
    max: [i64; 2],
    top: i64,
}

/// The structure layer that stamps placed templates. Its placements are in the layers' own frame
/// (tile-local blocks); `frame` is that frame's origin on the map, which the claims are made in.
pub struct TemplatePlacements {
    placed: Vec<Prepared>,
    frame: [i64; 2],
}

impl TemplatePlacements {
    /// The layer for `placements`, with block names looked up in `palette`.
    pub fn new(
        placements: &[Placement],
        palette: &[String],
        frame: [i64; 2],
    ) -> TemplatePlacements {
        let placed = placements
            .iter()
            .map(|p| {
                let ids = p.ids(palette);
                let mut by_chunk: HashMap<ChunkKey, Vec<([i32; 3], u16)>> = HashMap::new();
                for (cell, id) in p.template.cells() {
                    let world = ids[usize::from(id) - 1];
                    if world == 0 {
                        continue;
                    }
                    let w = p.world_cell(cell);
                    let key = ChunkKey(w.map(|v| v.div_euclid(i64::from(CHUNK)) as i32));
                    let local = w.map(|v| v.rem_euclid(i64::from(CHUNK)) as i32);
                    by_chunk.entry(key).or_default().push((local, world));
                }
                let (min, max) = p.footprint();
                Prepared {
                    stilt: p.stilt_id(palette),
                    top: p.at[1] + i64::from(p.size()[1]) - 1,
                    placement: p.clone(),
                    by_chunk,
                    min,
                    max,
                }
            })
            .collect();
        TemplatePlacements { placed, frame }
    }
}

/// Whether `[a0, a1)` and `[b0, b1)` overlap on both axes.
fn meets(a: ([i64; 2], [i64; 2]), b: ([i64; 2], [i64; 2])) -> bool {
    a.0[0] < b.1[0] && b.0[0] < a.1[0] && a.0[1] < b.1[1] && b.0[1] < a.1[1]
}

/// The pillars' columns: every fourth from the footprint's corner, and its far edge.
fn on_grid(v: i64, min: i64, max: i64) -> bool {
    (v - min) % 4 == 0 || v == max - 1
}

impl Layer for TemplatePlacements {
    fn name(&self) -> &'static str {
        "template-placements"
    }
    fn kind(&self) -> LayerKind {
        LayerKind::Structure
    }
    fn claim(&self, plan: &mut ColumnPlan) {
        // the chunk column and a one-column ring, as the planet's ground reads
        let ring = (
            [plan.origin[0] - 1, plan.origin[1] - 1],
            [
                plan.origin[0] + i64::from(CHUNK) + 1,
                plan.origin[1] + i64::from(CHUNK) + 1,
            ],
        );
        for p in &self.placed {
            let spec = &p.placement.template.spec;
            let reach = i64::from(spec.surround.radius);
            let (min, max) = (
                [p.min[0] + self.frame[0], p.min[1] + self.frame[1]],
                [p.max[0] + self.frame[0], p.max[1] + self.frame[1]],
            );
            if meets(
                ring,
                (
                    [min[0] - reach, min[1] - reach],
                    [max[0] + reach, max[1] + reach],
                ),
            ) {
                plan.footprints.claim(Claim {
                    min,
                    max,
                    apron: 0,
                    blend: reach,
                    level: p.placement.at[1] - 1,
                    policy: spec.ground,
                    mode: spec.surround.mode,
                });
            }
        }
    }
    fn plan(&self, plan: &mut ColumnPlan) {
        let here = (
            [plan.kx as i64 * 32, plan.kz as i64 * 32],
            [plan.kx as i64 * 32 + 32, plan.kz as i64 * 32 + 32],
        );
        for p in &self.placed {
            if meets(here, (p.min, p.max)) {
                plan.raise_top(p.top);
            }
        }
    }
    fn paint(&self, key: ChunkKey, plan: &ColumnPlan, chunk: &mut Chunk) {
        let c = i64::from(CHUNK);
        let y0 = i64::from(key.0[1]) * c;
        for p in &self.placed {
            if let Some(cells) = p.by_chunk.get(&key) {
                for &(local, id) in cells {
                    chunk.set(local, id);
                }
            }
            // stilts: pillars from the ground up to the floor, in this chunk column's columns
            let (Some(stilt), GroundPolicy::Stilts) = (p.stilt, p.placement.template.spec.ground)
            else {
                continue;
            };
            let (x0, z0) = (i64::from(key.0[0]) * c, i64::from(key.0[2]) * c);
            for cz in 0..CHUNK {
                for cx in 0..CHUNK {
                    let (x, z) = (x0 + i64::from(cx), z0 + i64::from(cz));
                    let inside = x >= p.min[0] && x < p.max[0] && z >= p.min[1] && z < p.max[1];
                    if !inside || !on_grid(x, p.min[0], p.max[0]) || !on_grid(z, p.min[1], p.max[1])
                    {
                        continue;
                    }
                    let ground = plan
                        .surface
                        .get((cz * CHUNK + cx) as usize)
                        .copied()
                        .unwrap_or(i64::MAX);
                    let floor = p.placement.at[1];
                    for y in (ground + 1).max(y0)..floor.min(y0 + c) {
                        chunk.set([cx, (y - y0) as i32, cz], stilt);
                    }
                }
            }
        }
    }
}

/// The dress layer that puts one block on the ground's top, where it may: a plant, a stone. A column
/// takes it when a hash of its map position falls under what the claims allow
/// ([`super::Footprints::allow`]), so nothing grows in a footprint and the skirts thin it as their
/// mode says. It never writes over a block that is already there.
pub struct Scatter {
    block: Option<u16>,
    permille: u32,
    seed: u64,
}

impl Scatter {
    /// Scatter of the block named `block` (left out if `palette` lacks it) on `permille` of open
    /// ground's columns.
    pub fn new(palette: &[String], block: &str, permille: u32, seed: u64) -> Scatter {
        Scatter {
            block: palette
                .iter()
                .position(|n| n == block)
                .map(|i| i as u16 + 1),
            permille: permille.min(1000),
            seed,
        }
    }
}

impl Layer for Scatter {
    fn name(&self) -> &'static str {
        "scatter"
    }
    fn kind(&self) -> LayerKind {
        LayerKind::Dress
    }
    fn paint(&self, key: ChunkKey, plan: &ColumnPlan, chunk: &mut Chunk) {
        let Some(block) = self.block else { return };
        if plan.surface.is_empty() {
            return;
        }
        let y0 = i64::from(key.0[1]) * i64::from(CHUNK);
        for cz in 0..CHUNK {
            for cx in 0..CHUNK {
                // the cell on top of the ground; only the chunk that holds it paints it
                let y = plan.surface[(cz * CHUNK + cx) as usize] + 1;
                if y < y0 || y >= y0 + i64::from(CHUNK) {
                    continue;
                }
                let (x, z) = (
                    plan.origin[0] + i64::from(cx),
                    plan.origin[1] + i64::from(cz),
                );
                let allow = plan.footprints.allow(x, z, self.permille);
                let hash = mix(self.seed ^ ((x as u64) << 32) ^ (z as u64 & 0xffff_ffff));
                let cell = [cx, (y - y0) as i32, cz];
                if hash % 1000 < u64::from(allow) && chunk.get(cell) == 0 {
                    chunk.set(cell, block);
                }
            }
        }
    }
}

/// A flat plain with one template set at the origin of tile `[0, 0]`, turned by the seed, and a
/// scatter of one block round it. The template's ground policy and surround say how the plain
/// meets it and what the scatter does near it. Other tiles are the plain alone.
#[derive(Clone)]
pub struct PlaceTemplate {
    pub template: Arc<Template>,
    pub seed: u64,
    pub swaps: Vec<(String, String)>,
    pub base: Flat,
    pub scatter_block: String,
    pub scatter_permille: u32,
}

/// Version of [`PlaceTemplate`]'s output.
pub const PLACE_VERSION: u32 = 1;

impl PlaceTemplate {
    /// The placement: the template turned by the seed, centred on the origin, its bottom layer on
    /// the plain's top.
    pub fn placement(&self) -> Placement {
        let transform = Transform::from_seed(self.seed);
        let size = transform.size(self.template.spec.size);
        Placement {
            template: self.template.clone(),
            at: [
                -i64::from(size[0] / 2),
                i64::from(self.base.height) + 1,
                -i64::from(size[2] / 2),
            ],
            transform,
            swaps: self.swaps.clone(),
        }
    }
}

impl Generator for PlaceTemplate {
    fn name(&self) -> &'static str {
        "place"
    }
    fn version(&self) -> u32 {
        PLACE_VERSION
    }
    fn layers<'a>(&'a self, tile: [i32; 2], palette: &'a [String], _detail: Detail) -> Layers<'a> {
        let mut stack = vec![self.base.ground_layer(palette)];
        if tile == [0, 0] {
            stack.push(Box::new(TemplatePlacements::new(
                &[self.placement()],
                palette,
                [0, 0],
            )));
        }
        stack.push(Box::new(Scatter::new(
            palette,
            &self.scatter_block,
            self.scatter_permille,
            self.seed,
        )));
        Layers::new(stack)
    }
}
