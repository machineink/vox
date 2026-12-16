//! The two plainest generators: a flat plain (one block up to a height, air above) and the void
//! (nothing). Both exist to test the layer stack and to give a world spec something to name; a
//! flat world is also a fair start for a builder.

use super::{ColumnPlan, Detail, Generator, Layer, LayerKind, Layers};
use crate::world::{CHUNK, Chunk, ChunkKey};

/// Version of [`Flat`]'s output.
pub const FLAT_VERSION: u32 = 1;

/// A plain: `block` at every y up to and including `height`, the same in every tile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flat {
    pub block: String,
    pub height: i32,
}

struct Ground {
    /// The block's palette id (position + 1); None when the palette lacks it, which leaves the
    /// plain empty as `terrain::fill` leaves out a block it cannot name.
    id: Option<u16>,
    height: i64,
}

impl Layer for Ground {
    fn name(&self) -> &'static str {
        "flat-ground"
    }
    fn kind(&self) -> LayerKind {
        LayerKind::Base
    }
    fn plan(&self, plan: &mut ColumnPlan) {
        // the claims on this chunk column shape the plain: a pad cuts or fills it, a skirt eases it
        let mut top = i64::MIN;
        let mut surface = Vec::with_capacity((CHUNK * CHUNK) as usize);
        for cz in 0..CHUNK {
            for cx in 0..CHUNK {
                let (x, z) = (plan.origin[0] + i64::from(cx), plan.origin[1] + i64::from(cz));
                let (h, _) = plan.footprints.shape(x, z, self.height, self.height);
                top = top.max(h);
                surface.push(h);
            }
        }
        plan.surface = surface;
        if self.id.is_some() {
            plan.raise_top(top);
        }
    }
    fn paint(&self, key: ChunkKey, plan: &ColumnPlan, chunk: &mut Chunk) {
        let Some(id) = self.id else { return };
        let y0 = i64::from(key.0[1]) * i64::from(CHUNK);
        // each column's cells at or under its surface: none, some, or all of the chunk's rows
        let rows = |i: usize| (plan.surface[i] - y0 + 1).clamp(0, i64::from(CHUNK)) as i32;
        if plan.surface.iter().all(|&h| h >= y0 + i64::from(CHUNK) - 1) {
            *chunk = Chunk::filled(id);
            return;
        }
        for cz in 0..CHUNK {
            for cx in 0..CHUNK {
                for y in 0..rows((cz * CHUNK + cx) as usize) {
                    chunk.set([cx, y, cz], id);
                }
            }
        }
    }
}

impl Flat {
    /// The plain's ground as a layer, for generators that build on it (`PlaceTemplate`).
    pub(super) fn ground_layer(&self, palette: &[String]) -> Box<dyn Layer> {
        let id = palette.iter().position(|n| *n == self.block).map(|i| i as u16 + 1);
        Box::new(Ground { id, height: i64::from(self.height) })
    }
}

impl Generator for Flat {
    fn name(&self) -> &'static str {
        "flat"
    }
    fn version(&self) -> u32 {
        FLAT_VERSION
    }
    fn layers<'a>(&'a self, _tile: [i32; 2], palette: &'a [String], _detail: Detail) -> Layers<'a> {
        let id = palette
            .iter()
            .position(|n| *n == self.block)
            .map(|i| i as u16 + 1);
        Layers::new(vec![Box::new(Ground {
            id,
            height: i64::from(self.height),
        })])
    }
}

/// Nothing: every chunk is empty. For a world that is all builders' work, or all sky.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Void;

impl Generator for Void {
    fn name(&self) -> &'static str {
        "void"
    }
    fn version(&self) -> u32 {
        1
    }
    fn layers<'a>(
        &'a self,
        _tile: [i32; 2],
        _palette: &'a [String],
        _detail: Detail,
    ) -> Layers<'a> {
        Layers::new(Vec::new())
    }
}
