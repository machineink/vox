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
        plan.surface = vec![self.height; (CHUNK * CHUNK) as usize];
        if self.id.is_some() {
            plan.raise_top(self.height);
        }
    }
    fn paint(&self, key: ChunkKey, _plan: &ColumnPlan, chunk: &mut Chunk) {
        let Some(id) = self.id else { return };
        let y0 = i64::from(key.0[1]) * i64::from(CHUNK);
        // the cells at or under `height`: none, some, or all of the chunk's rows
        let rows = (self.height - y0 + 1).clamp(0, i64::from(CHUNK)) as i32;
        if rows == CHUNK {
            *chunk = Chunk::filled(id);
            return;
        }
        for y in 0..rows {
            for z in 0..CHUNK {
                for x in 0..CHUNK {
                    chunk.set([x, y, z], id);
                }
            }
        }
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
