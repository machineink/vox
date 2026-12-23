//! What the server's walk meets in each block of the palette: the shape and how it connects, read
//! once when the world opens from the names and the `blocks.json` text the client reads its own from.
//! The rules that pick a cell's boxes are the client's (`vox_core::walk_shape`).
//!
//! A read costs one block lookup and one table index, and for a fence, wall, pane, wire or stair
//! four more of each (its neighbours). Nothing is allocated.

use std::collections::HashMap;

use vox_core::shape::{self, Box16, Connect, Neighbour, Shape};
use vox_core::walk_shape;
use vox_core::world::Cell;

use crate::sim;

#[derive(Default)]
struct Block {
    /// a shape variant's shape; None for a base block, a pack's block and a hole (a full cube)
    shape: Option<Shape>,
    connect: Option<Connect>,
    /// what it counts as beside a connecting block
    neighbour: Option<Neighbour>,
}

/// The table, by block id (0 is air).
#[derive(Default)]
pub(crate) struct WalkBlocks {
    blocks: Vec<Block>,
}

impl WalkBlocks {
    /// The table for a palette (`names[i]` is block `i + 1`), from the same `blocks.json` text and
    /// pack definitions as `rules` (which says what is solid).
    pub(crate) fn new(names: &[String], blocks_json: Option<&str>, packs: &[serde_json::Value], rules: &sim::Rules) -> WalkBlocks {
        let parsed: Option<serde_json::Value> = blocks_json.and_then(|t| serde_json::from_str(t).ok());
        let base = parsed.as_ref().and_then(|v| v.get("blocks")).and_then(|b| b.as_array()).map_or(&[][..], |a| a.as_slice());
        // the first entry with a name wins, as `sim::Rules` reads them
        let mut by_name: HashMap<&str, &serde_json::Value> = HashMap::new();
        for b in base.iter().chain(packs) {
            if let Some(name) = b.get("name").and_then(|n| n.as_str()) {
                by_name.entry(name).or_insert(b);
            }
        }
        let bases: Vec<String> = by_name.keys().map(|k| (*k).to_string()).collect();
        let mut blocks = vec![Block::default()];
        for (i, name) in names.iter().enumerate() {
            // a pack's block has no shape, as in the client's palette (`Palette::merged`). A merged
            // list has entries for the variants too, so the name says what is one
            let variant = if name.contains(':') { None } else { shape::variant_of_any(name, &bases) };
            let entry = by_name.get(name.as_str()).or_else(|| variant.as_ref().and_then(|v| by_name.get(v.base)));
            let glass = entry.and_then(|e| e.get("glass")).and_then(|g| g.as_bool()).unwrap_or(false);
            let (own, connect, gate) = variant.map_or((None, None, false), |v| {
                (shape::shape_of_variant(v.family, &v.key), Connect::of_variant(v.family, &v.key), v.family == "gate")
            });
            let liquid_or_flame = u16::try_from(i + 1).is_ok_and(|id| rules.floor_top(id).is_none());
            let neighbour = walk_shape::neighbour(connect, gate, glass || liquid_or_flame, own.as_ref());
            blocks.push(Block { shape: own, connect, neighbour });
        }
        WalkBlocks { blocks }
    }

    /// Whether `id` is air or one of the palette's blocks.
    pub(crate) fn knows(&self, id: u16) -> bool {
        usize::from(id) < self.blocks.len()
    }

    /// The boxes of block `id` in cell `c`, a solid one (the caller's test): its shape's, its arms
    /// taken from the neighbours `get` reads, or a full cube.
    pub(crate) fn boxes(&self, id: u16, c: Cell, get: impl Fn(Cell) -> u16) -> &[Box16] {
        let Some(b) = self.blocks.get(usize::from(id)) else { return walk_shape::FULL_CUBE };
        let around = || {
            walk_shape::AROUND.map(|d| {
                let at = [c[0].saturating_add(d[0]), c[1], c[2].saturating_add(d[2])];
                self.blocks.get(usize::from(get(at))).and_then(|b| b.neighbour)
            })
        };
        walk_shape::boxes(walk_shape::shape_around(b.connect, b.shape.as_ref(), around))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOCKS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/blocks.json"));
    const SHAPES: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/shapes.json"));

    /// Every name of the real palette has the shape and connection the client's palette gives it:
    /// none for a base block, and for a variant those of its family and key, as `shapes.json` lists them.
    #[test]
    fn walk_shadow_the_table_agrees_with_the_shapes_file_for_every_block() {
        let names = vox_core::palette_names_with(BLOCKS, SHAPES).unwrap();
        let bases = vox_core::palette_names(BLOCKS).unwrap();
        let families = shape::Families::parse(SHAPES, &bases).unwrap();
        let rules = sim::Rules::from_palette(&names, Some(BLOCKS));
        let table = WalkBlocks::new(&names, Some(BLOCKS), &[], &rules);
        assert_eq!(table.blocks.len(), names.len() + 1);
        for (i, name) in names.iter().enumerate() {
            let variant = if i < bases.len() { None } else { shape::variant_of(name, &families, &bases) };
            let want = variant.as_ref().and_then(|v| shape::shape_of_variant(v.family, &v.key));
            let connect = variant.as_ref().and_then(|v| Connect::of_variant(v.family, &v.key));
            assert_eq!((&table.blocks[i + 1].shape, table.blocks[i + 1].connect), (&want, connect), "{name}");
        }
        let at = |n: &str| table.blocks[names.iter().position(|x| x == n).unwrap() + 1].neighbour;
        assert_eq!(at("stone"), Some(Neighbour::Cube));
        assert_eq!(at("glass"), None);
        assert_eq!(at("water"), None);
        assert_eq!(at("planks_gate_n_open"), Some(Neighbour::Block(Connect::Fence)));
        assert_eq!(at("planks_door_n_open_low"), None);
        // a fence between a fence and a stone, west and east of it: the post and two rails each way
        let id = |n: &str| names.iter().position(|x| x == n).unwrap() as u16 + 1;
        let beside = |c: Cell| match c[0] {
            -1 => id("planks_fence"),
            1 => id("stone"),
            _ => 0,
        };
        assert_eq!(table.boxes(id("planks_fence"), [0, 0, 0], beside).len(), 5);
        assert_eq!(table.boxes(id("planks_fence"), [0, 0, 0], |_| 0).len(), 1);
    }
}
