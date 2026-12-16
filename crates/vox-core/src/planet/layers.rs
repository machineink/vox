//! The planet's ground as a stack of generator layers (`generator`, `docs/design/world-generators.md`).
//! The same steps `chunk.rs` always took, now named and ordered by the layer stack:
//!
//! 1. **base** — the ground's columns (pads laid in), filled into blocks;
//! 2. **structure** — settlements stamped on it, their footprints published;
//! 3. **dress** — arches carved, then caves.
//!
//! Output is byte-identical to the path before the layers (the test in `chunk/tests.rs` compares
//! them). The settlements claim their footprints with a `Pad` ground policy (`Layer::claim`), and
//! the ground layer shapes its columns from the claims, not from the sites: the same path a
//! template's claim takes.

use super::arch::Arch;
use super::chunk::map_coord;
use super::chunk::{Blocks, Detail, Layers as ColumnLayers, carve_arches, carve_caves, fill_chunk};
use super::settlements::write::{self as settle, Stamp};
use super::{Column, Planet, VERSION};
use crate::generator::{ColumnPlan, Generator, Layer, LayerKind, Layers};
use crate::world::{CHUNK, Chunk, ChunkKey};

/// The base layer's columns, kept in the plan for the carving layers.
struct Ground(Vec<ColumnLayers>);

/// The arches that meet the chunk column, kept in the plan for the arch layer.
struct ChunkArches(Vec<Arch>);

struct GroundLayer<'a> {
    planet: &'a Planet,
    tile: [i32; 2],
    blocks: Blocks,
}

impl Layer for GroundLayer<'_> {
    fn name(&self) -> &'static str {
        "planet-ground"
    }
    fn kind(&self) -> LayerKind {
        LayerKind::Base
    }
    fn plan(&self, plan: &mut ColumnPlan) {
        // the pads are the structure layers' claims, made before this plan (`Layer::claim`)
        let fp = &plan.footprints;
        let pad = |mx: i32, mz: i32, col: Column| {
            let (height, water) = fp.shape(i64::from(mx), i64::from(mz), i64::from(col.height), i64::from(col.water));
            Column { height: height as i32, water: water as i32, ..col }
        };
        let in_pad = |mx: i32, mz: i32| fp.in_pad(i64::from(mx), i64::from(mz));
        let cols = self.planet.chunk_column_with(self.tile, plan.kx, plan.kz, &self.blocks, pad, in_pad);
        plan.surface = cols.iter().map(|l| l.height).collect();
        if let Some(top) = cols.iter().map(|l| l.height.max(l.water)).max() {
            plan.raise_top(top);
        }
        plan.keep(Ground(cols));
    }
    fn paint(&self, key: ChunkKey, plan: &ColumnPlan, chunk: &mut Chunk) {
        if let Some(Ground(cols)) = plan.kept::<Ground>() {
            *chunk = fill_chunk(key, cols, &self.blocks);
        }
    }
}

struct SettlementLayer<'a> {
    planet: &'a Planet,
    tile: [i32; 2],
    palette: &'a [String],
}

impl Layer for SettlementLayer<'_> {
    fn name(&self) -> &'static str {
        "planet-settlements"
    }
    fn kind(&self) -> LayerKind {
        LayerKind::Structure
    }
    fn claim(&self, plan: &mut ColumnPlan) {
        // the sites that reach the chunk column and its one-column ring: their pads shape the ground
        let x0 = i64::from(map_coord(self.tile[0], i64::from(plan.kx) * i64::from(CHUNK)));
        let z0 = i64::from(map_coord(self.tile[1], i64::from(plan.kz) * i64::from(CHUNK)));
        let side = i64::from(CHUNK);
        for claim in settle::claims(self.planet, x0 - 1, x0 + side + 1, z0 - 1, z0 + side + 1) {
            plan.footprints.claim(claim);
        }
    }
    fn plan(&self, plan: &mut ColumnPlan) {
        let built = settle::built(self.planet, self.tile, self.palette, plan.kx, plan.kz);
        plan.raise_top(built.top);
        plan.keep(built);
    }
    fn paint(&self, key: ChunkKey, plan: &ColumnPlan, chunk: &mut Chunk) {
        if let Some(built) = plan.kept::<Stamp>() {
            settle::stamp(built, self.tile, key, chunk);
        }
    }
}

struct ArchLayer<'a> {
    planet: &'a Planet,
    tile: [i32; 2],
}

impl Layer for ArchLayer<'_> {
    fn name(&self) -> &'static str {
        "planet-arches"
    }
    fn kind(&self) -> LayerKind {
        LayerKind::Dress
    }
    fn plan(&self, plan: &mut ColumnPlan) {
        plan.keep(ChunkArches(
            self.planet.chunk_arches(self.tile, plan.kx, plan.kz),
        ));
    }
    fn paint(&self, key: ChunkKey, plan: &ColumnPlan, chunk: &mut Chunk) {
        if let Some(ChunkArches(arches)) = plan.kept::<ChunkArches>() {
            carve_arches(self.tile, key, arches, chunk);
        }
    }
}

struct CaveLayer<'a> {
    planet: &'a Planet,
    tile: [i32; 2],
    detail: Detail,
}

impl Layer for CaveLayer<'_> {
    fn name(&self) -> &'static str {
        "planet-caves"
    }
    fn kind(&self) -> LayerKind {
        LayerKind::Dress
    }
    fn paint(&self, key: ChunkKey, plan: &ColumnPlan, chunk: &mut Chunk) {
        if let Some(Ground(cols)) = plan.kept::<Ground>() {
            carve_caves(self.planet, self.tile, key, cols, chunk, self.detail);
        }
    }
}

impl Planet {
    /// The planet's layers for `tile`: ground, settlements, arches, caves.
    pub(super) fn layers_for<'a>(
        &'a self,
        tile: [i32; 2],
        palette: &'a [String],
        detail: Detail,
    ) -> Layers<'a> {
        // templates on this tile, stamped after the settlements and before the dress; their
        // claims pad the ground like a settlement's. None for a planet with no sites (Home).
        let placements = self.sites_on(tile);
        let mut stack: Vec<Box<dyn Layer + 'a>> = vec![
            Box::new(GroundLayer {
                planet: self,
                tile,
                blocks: Blocks::new(palette),
            }),
            Box::new(SettlementLayer {
                planet: self,
                tile,
                palette,
            }),
            Box::new(ArchLayer { planet: self, tile }),
            Box::new(CaveLayer {
                planet: self,
                tile,
                detail,
            }),
        ];
        let cities = self.city_layers_on(tile, palette);
        for (i, layer) in cities.into_iter().enumerate() {
            stack.insert(2 + i, layer);
        }
        if !placements.is_empty() {
            let frame = i64::from(tile[0]) * i64::from(super::TILE);
            let frame_z = i64::from(tile[1]) * i64::from(super::TILE);
            stack.insert(
                2,
                Box::new(crate::generator::TemplatePlacements::new(&placements, palette, [frame, frame_z])),
            );
        }
        Layers::new(stack)
    }
}

impl Generator for Planet {
    fn name(&self) -> &'static str {
        "planet"
    }
    fn version(&self) -> u32 {
        VERSION
    }
    fn layers<'a>(&'a self, tile: [i32; 2], palette: &'a [String], detail: Detail) -> Layers<'a> {
        self.layers_for(tile, palette, detail)
    }
}
