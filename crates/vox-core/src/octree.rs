//! The far field: each tile (1,024 blocks, 256 m, a side) as an octree of its blocks, so that
//! distant ground can be drawn from a few big cubes instead of every block. This module holds
//! the tree and its rules; the renderer reads it through [`Tile::visit`].
//!
//! Why the rules are written this way: a node is *full* when it is one block throughout, and
//! a parent whose 8 children are full and alike is pruned into one node. So a flat plain is a
//! handful of nodes, not thousands of chunks. Every node's block is a representative of its
//! children (see [`combine`]), so a thin thing (a one-block pillar) drops out at the depth where
//! it is no longer half of a cell, the way it would look from far away.
//!
//! Tiles are built from chunks by [`Tile::build`] and edited one cell at a time by
//! [`Tile::update_cell`]. The two must agree: the tree is canonical (its shape depends only on
//! the blocks), so an edited tile looks exactly like a freshly built one.

use crate::world::{CHUNK, Cell, Chunk, ChunkKey, read_varint, varint};
use std::collections::HashMap;

/// A tile is TILE_BLOCKS blocks a side.
pub const TILE_BLOCKS: i32 = 1024;
/// The finest depth: cells of 2 × 2 × 2 blocks (0.5 m).
pub const MAX_DEPTH: u8 = 9;
/// The most nodes a decoded tile may hold.
pub const MAX_TILE_NODES: usize = 1 << 20;
/// The largest |key| on any axis. Past it a tile's lowest block (key × TILE_BLOCKS) would not
/// fit an i32, so [`Tile::build`] returns an empty tile and [`Tile::decode`] an error.
pub const MAX_TILE_KEY: i32 = (1 << 21) - 1;
/// A patch is PATCH_BLOCKS blocks a side: the unit of a tile's [`MoodLayer`] (a charred patch is
/// drawn as one thing from far away, so it does not need its blocks listed).
pub const PATCH_BLOCKS: i32 = 8;
/// Patches a side in a tile (TILE_BLOCKS / PATCH_BLOCKS).
pub const PATCHES_PER_SIDE: i32 = 128;
/// The most patches a tile's mood layer may list (every patch of the tile at most once).
pub const MAX_PATCHES: usize = 16_384;

/// Which tile: cell position div TILE_BLOCKS.
pub type TileKey = [i32; 3];

/// The tile that holds `cell` (floor division, so negative cells are in the tile below zero).
pub fn tile_of(cell: Cell) -> TileKey {
    cell.map(|v| v.div_euclid(TILE_BLOCKS))
}

/// The tile's lowest block.
pub fn tile_origin(key: TileKey) -> Cell {
    key.map(|k| k.saturating_mul(TILE_BLOCKS))
}

/// Whether every axis of `key` is within ±[`MAX_TILE_KEY`].
fn key_in_range(key: TileKey) -> bool {
    key.iter().all(|k| (-MAX_TILE_KEY..=MAX_TILE_KEY).contains(k))
}

/// Which block ids are clear (they let light and sight through: glass, liquid, flame), and which
/// block each counts as in the far field. The tree keeps clear blocks apart from solid ones in
/// [`combine`].
///
/// A shape variant (a stair, a pane) counts as its base block (block-catalogue.md, section 7):
/// [`Classes::from_palette`] gives it the base's clear flag and the base's id, so a far tile holds
/// the base and the tree sees no difference between a stair and its block.
#[derive(Clone, Debug, Default)]
pub struct Classes {
    /// `clear[id - 1]` for each block id from 1 up.
    clear: Vec<bool>,
    /// `base[id - 1]`: the id of the block that `id` counts as. Empty, or an id past the table,
    /// counts as itself.
    base: Vec<u16>,
}

impl Classes {
    /// `clear[i]` says whether block id `i + 1` is clear.
    pub fn new(clear: Vec<bool>) -> Self {
        Classes { clear, base: Vec::new() }
    }

    /// No clear blocks at all (tests).
    pub fn all_solid() -> Self {
        Classes { clear: Vec::new(), base: Vec::new() }
    }

    /// Reads the `blocks` array of `data/blocks.json` in order (id = index + 1), taking
    /// `glass`, `liquid` and `flame` as the clear flags. The palette has no shape variants here,
    /// so a variant's id, past the table, is solid; [`Classes::from_palette`] takes a palette that
    /// has them.
    pub fn from_blocks_json(text: &str) -> Result<Self, String> {
        let v: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let blocks = v
            .get("blocks")
            .and_then(|b| b.as_array())
            .ok_or("the palette has no blocks array")?;
        let clear = blocks.iter().map(is_clear_entry).collect();
        Ok(Classes { clear, base: Vec::new() })
    }

    /// The classes of a whole palette: `names[i]` is block `i + 1`, as the server builds it (the
    /// base names of `blocks_json` in order, then the shape variants). `blocks_json` is
    /// `data/blocks.json`. A variant takes its base's clear flag and counts as its base's id; a
    /// name the palette does not know as a variant keeps its own flags. Ids past the palette are
    /// solid, as with [`Classes::from_blocks_json`].
    pub fn from_palette(names: &[String], blocks_json: &str) -> Result<Self, String> {
        let v: serde_json::Value = serde_json::from_str(blocks_json).map_err(|e| e.to_string())?;
        let blocks = v
            .get("blocks")
            .and_then(|b| b.as_array())
            .ok_or("the palette has no blocks array")?;
        // the first entry with a name wins, as the palette's own reader takes it
        let mut flag_of: HashMap<&str, bool> = HashMap::new();
        let mut bases: Vec<String> = Vec::new();
        for b in blocks {
            if let Some(name) = b.get("name").and_then(|n| n.as_str())
                && !flag_of.contains_key(name)
            {
                flag_of.insert(name, is_clear_entry(b));
                bases.push(name.to_string());
            }
        }
        let id_of: HashMap<&str, u16> = names.iter().enumerate().map(|(i, n)| (n.as_str(), (i + 1) as u16)).collect();
        let mut clear = Vec::with_capacity(names.len());
        let mut base = Vec::with_capacity(names.len());
        for (i, name) in names.iter().enumerate() {
            // a base block's own name is its own base; a variant's base is the one it was made from
            let own = if flag_of.contains_key(name.as_str()) {
                name.as_str()
            } else {
                crate::shape::base_of_any(name, &bases).unwrap_or(name.as_str())
            };
            clear.push(flag_of.get(own).copied().unwrap_or(false));
            base.push(id_of.get(own).copied().unwrap_or((i + 1) as u16));
        }
        Ok(Classes { clear, base })
    }

    /// The id a block counts as in far tiles: its base's id for a variant, itself otherwise.
    /// Air stays air.
    pub fn base(&self, id: u16) -> u16 {
        if id == 0 {
            return 0;
        }
        self.base.get(usize::from(id) - 1).copied().unwrap_or(id)
    }

    /// Clear blocks are not solid. Air (0) and ids past the table are not clear.
    pub fn is_clear(&self, id: u16) -> bool {
        id != 0 && self.clear.get(usize::from(id) - 1).copied().unwrap_or(false)
    }

    /// Any block that is not air and not clear.
    pub fn is_solid(&self, id: u16) -> bool {
        id != 0 && !self.is_clear(id)
    }
}

/// Whether a `data/blocks.json` entry is clear: its `glass`, `liquid` or `flame` flag is set.
fn is_clear_entry(b: &serde_json::Value) -> bool {
    ["glass", "liquid", "flame"]
        .iter()
        .any(|flag| b.get(flag).and_then(|f| f.as_bool()).unwrap_or(false))
}

/// The char levels of a tile's patches, a sparse list beside the tree (char-decay-and-far-state.md,
/// decision 4). A patch is listed only when its level is 1 to 3; the tree itself does not change, so
/// a tile with no char encodes exactly as before. Entries are sorted by patch index.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MoodLayer {
    patches: Vec<(u16, u8)>,
}

impl MoodLayer {
    /// No patch is listed.
    pub fn is_empty(&self) -> bool {
        self.patches.is_empty()
    }

    /// How many patches are listed.
    pub fn len(&self) -> usize {
        self.patches.len()
    }

    /// The level of `patch`, 0 when it is not listed.
    pub fn get(&self, patch: u16) -> u8 {
        match self.patches.binary_search_by_key(&patch, |&(p, _)| p) {
            Ok(i) => self.patches[i].1,
            Err(_) => 0,
        }
    }

    /// Sets `patch` to `level` (0 removes it, a level above 3 is 3). Returns true when the layer
    /// changed. A patch past [`MAX_PATCHES`] is refused (false), as [`Tile::decode`] would refuse it.
    pub fn set(&mut self, patch: u16, level: u8) -> bool {
        if usize::from(patch) >= MAX_PATCHES {
            return false;
        }
        let level = level.min(3);
        match (self.patches.binary_search_by_key(&patch, |&(p, _)| p), level) {
            (Ok(i), 0) => {
                self.patches.remove(i);
                true
            }
            (Ok(i), l) if self.patches[i].1 != l => {
                self.patches[i].1 = l;
                true
            }
            (Ok(_), _) => false,
            (Err(_), 0) => false,
            (Err(i), l) => {
                self.patches.insert(i, (patch, l));
                true
            }
        }
    }

    /// Each listed `(patch, level)`, in patch order.
    pub fn iter(&self) -> impl Iterator<Item = (u16, u8)> + '_ {
        self.patches.iter().copied()
    }

    /// The patch that holds the block at (`local_x`, `local_z`), offsets within the tile
    /// (0 to TILE_BLOCKS - 1): `(z / 8) * 128 + x / 8`, the index the wire form lists.
    pub fn patch_of(local_x: i32, local_z: i32) -> u16 {
        (local_z.div_euclid(PATCH_BLOCKS) * PATCHES_PER_SIDE + local_x.div_euclid(PATCH_BLOCKS)) as u16
    }

    /// The level a `Char` state value shows: 0 for none, then thirds of 1 to 255 (1 to 85 is 1,
    /// 86 to 170 is 2, above is 3). The same thirds as `vox-world`'s `char_mood`, which draws it.
    pub fn level_of_char(value: u16) -> u8 {
        match value {
            0 => 0,
            1..=85 => 1,
            86..=170 => 2,
            _ => 3,
        }
    }
}

/// Reads a mood layer (its count, then each `(step, level)`) as [`MoodLayer::iter`] writes it.
/// Every byte is untrusted: the count is checked before anything is allocated.
fn read_mood(bytes: &[u8], pos: &mut usize) -> Result<MoodLayer, String> {
    let count = read_varint(bytes, pos)? as usize;
    if count == 0 || count > MAX_PATCHES {
        return Err(format!("a mood layer of {count} patches is not 1 to {MAX_PATCHES}"));
    }
    let mut patches: Vec<(u16, u8)> = Vec::with_capacity(count);
    let mut prev: Option<u32> = None;
    for _ in 0..count {
        let step = read_varint(bytes, pos)?;
        // Each later step is the gap to the patch before, minus one, so the index only rises.
        let patch = match prev {
            None => step,
            Some(p) => p
                .checked_add(1)
                .and_then(|q| q.checked_add(step))
                .ok_or("mood patch index overflows")?,
        };
        if patch >= MAX_PATCHES as u32 {
            return Err(format!("mood patch {patch} is past {}", MAX_PATCHES - 1));
        }
        let level = *bytes.get(*pos).ok_or("tile data ends in its mood layer")?;
        *pos += 1;
        if !(1..=3).contains(&level) {
            return Err(format!("a mood of {level} is not 1 to 3"));
        }
        patches.push((patch as u16, level));
        prev = Some(patch);
    }
    Ok(MoodLayer { patches })
}

/// One node: its representative block, which children exist, and their indices.
/// `kids[i]` is only read when bit `i` of `mask` is set. At depth 9 the kids are unused and
/// `mask` is 0xFF for a full cell (all 8 blocks alike) or 0 otherwise.
#[derive(Clone, Copy, Debug, Default)]
struct Node {
    kids: [u32; 8],
    block: u16,
    mask: u8,
}

/// A tile's octree. Nodes live in one arena; nodes freed by pruning go on a free list and are
/// reused. `root` is `None` for an empty tile.
#[derive(Clone, Debug)]
pub struct Tile {
    key: TileKey,
    nodes: Vec<Node>,
    free: Vec<u32>,
    root: Option<u32>,
    /// The deepest level held: [`MAX_DEPTH`] when built or edited here, the depth written when
    /// decoded.
    depth: u8,
    /// The char levels of the patches (empty for a tile with no char).
    mood: MoodLayer,
}

/// The representative of 8 values (the children's blocks, or a depth-9 cell's blocks).
///
/// Solid values decide: with at least 4 of 8 solid, the commonest solid one wins (a tie goes to
/// the lowest id). Otherwise a run of one clear block stays that block, and anything else
/// is air. Counting values rather than volume keeps a half-filled cell from turning into
/// a solid one that is mostly air.
fn combine(reps: [u16; 8], classes: &Classes) -> u16 {
    let mut best: Option<(usize, u16)> = None;
    for &v in &reps {
        if !classes.is_solid(v) {
            continue;
        }
        let count = reps.iter().filter(|&&r| r == v).count();
        let better = match best {
            None => true,
            Some((c, id)) => count > c || (count == c && v < id),
        };
        if better {
            best = Some((count, v));
        }
    }
    let solid = reps.iter().filter(|&&r| classes.is_solid(r)).count();
    if solid >= 4 {
        return best.map_or(0, |(_, id)| id);
    }
    if classes.is_clear(reps[0]) && reps.iter().all(|&r| r == reps[0]) {
        return reps[0];
    }
    0
}

/// A depth-9 cell from its 8 blocks: (representative block, mask). Full cells are marked 0xFF.
fn leaf_value(blocks: [u16; 8], classes: &Classes) -> (u16, u8) {
    // a variant counts as its base, so a cell of stairs and planks is one cell of planks
    let blocks = blocks.map(|b| classes.base(b));
    if blocks[0] != 0 && blocks.iter().all(|&b| b == blocks[0]) {
        (blocks[0], 0xFF)
    } else {
        (combine(blocks, classes), 0)
    }
}

/// Which child (0..8) of a node holds `p`, where `p` is a position inside the node and `shift`
/// is the bit that tells the halves apart: bit 0 is x, bit 1 is y, bit 2 is z.
fn child_bit(p: [i32; 3], shift: u32) -> usize {
    (((p[0] >> shift) & 1) | (((p[1] >> shift) & 1) << 1) | (((p[2] >> shift) & 1) << 2)) as usize
}

/// The lowest corner of child `i` of a node at `origin` whose children are `half` blocks a side.
fn child_origin(origin: Cell, i: usize, half: i32) -> Cell {
    [
        origin[0] + (i & 1) as i32 * half,
        origin[1] + ((i >> 1) & 1) as i32 * half,
        origin[2] + ((i >> 2) & 1) as i32 * half,
    ]
}

impl Tile {
    /// An empty tile.
    pub fn new(key: TileKey) -> Tile {
        Tile {
            key,
            nodes: Vec::new(),
            free: Vec::new(),
            root: None,
            depth: MAX_DEPTH,
            mood: MoodLayer::default(),
        }
    }

    /// Build from chunks. `chunk(k)` returns the chunk at key `k` if loaded. Only chunk keys
    /// whose y lies in `chunk_y` are asked for. Empty chunks (`Chunk::is_empty`) are skipped.
    /// A key past [`MAX_TILE_KEY`] gives an empty tile (no chunk is asked for).
    ///
    /// Each chunk's 16³ depth-9 cells are read straight from its blocks, and the parents are
    /// then worked out bottom-up with the same rules as [`Tile::set_leaf`]. Nothing is set
    /// one cell at a time.
    pub fn build<'a>(
        key: TileKey,
        chunk: impl Fn(ChunkKey) -> Option<&'a Chunk>,
        chunk_y: std::ops::RangeInclusive<i32>,
        classes: &Classes,
    ) -> Tile {
        if !key_in_range(key) {
            return Tile::new(key);
        }
        let per = TILE_BLOCKS / CHUNK;
        let c0 = tile_origin(key).map(|v| v.div_euclid(CHUNK));
        let mut chunks: HashMap<ChunkKey, &'a Chunk> = HashMap::new();
        let ys = c0[1].max(*chunk_y.start())..=(c0[1] + per - 1).min(*chunk_y.end());
        for y in ys {
            for x in c0[0]..c0[0] + per {
                for z in c0[2]..c0[2] + per {
                    let k = ChunkKey([x, y, z]);
                    if let Some(c) = chunk(k).filter(|c| !c.is_empty()) {
                        chunks.insert(k, c);
                    }
                }
            }
        }
        let mut tile = Tile::new(key);
        tile.root = tile.build_rec(0, tile_origin(key), &chunks, classes);
        tile
    }

    /// Builds the node for the cell at `origin` (absolute) at `depth`; `None` if it holds
    /// nothing. Regions with no chunk are skipped at chunk size, so an empty tile costs little.
    fn build_rec(
        &mut self,
        depth: u8,
        origin: Cell,
        chunks: &HashMap<ChunkKey, &Chunk>,
        classes: &Classes,
    ) -> Option<u32> {
        let size = TILE_BLOCKS >> depth;
        if size == CHUNK && !chunks.contains_key(&ChunkKey::of(origin)) {
            return None;
        }
        if depth == MAX_DEPTH {
            let c = chunks.get(&ChunkKey::of(origin))?;
            let mut blocks = [0u16; 8];
            for (i, b) in blocks.iter_mut().enumerate() {
                let at = child_origin(origin, i, 1);
                *b = c.get(at);
            }
            let (block, mask) = leaf_value(blocks, classes);
            if block == 0 {
                return None;
            }
            return Some(self.alloc(Node {
                kids: [0; 8],
                block,
                mask,
            }));
        }
        let half = size / 2;
        let mut kids = [0u32; 8];
        let mut mask = 0u8;
        for (i, kid) in kids.iter_mut().enumerate() {
            if let Some(k) = self.build_rec(depth + 1, child_origin(origin, i, half), chunks, classes) {
                *kid = k;
                mask |= 1 << i;
            }
        }
        if mask == 0 {
            return None;
        }
        let n = self.alloc(Node { kids, block: 0, mask });
        self.finish(n, depth, classes)
    }

    /// Set one depth-9 cell. `leaf` is the cell's tile-local index (0..512 per axis). `blocks[i]`
    /// is the block at offset (i&1, (i>>1)&1, (i>>2)&1) in it. Recomputes the path to the root
    /// (one node per depth, re-pruning and re-expanding as needed; freed nodes are reused).
    /// A `leaf` outside 0..512 on any axis is not in this tile, so it is ignored and the tile is
    /// left as it was: a bad index must not panic the world thread.
    pub fn set_leaf(&mut self, leaf: [i32; 3], blocks: [u16; 8], classes: &Classes) {
        if !leaf.iter().all(|&v| (0..512).contains(&v)) {
            return;
        }
        self.root = self.set_rec(self.root, 0, leaf, blocks, classes);
    }

    /// Sets the leaf on the path below `node` (at `depth`) and returns the node that now stands
    /// there, or `None` if nothing is left. A pruned node on the path is expanded first, so
    /// its other children keep their blocks.
    fn set_rec(
        &mut self,
        node: Option<u32>,
        depth: u8,
        leaf: [i32; 3],
        blocks: [u16; 8],
        classes: &Classes,
    ) -> Option<u32> {
        if depth == MAX_DEPTH {
            let (block, mask) = leaf_value(blocks, classes);
            return match (node, block) {
                (Some(n), 0) => {
                    self.release(n);
                    None
                }
                (None, 0) => None,
                (Some(n), b) => {
                    self.nodes[n as usize] = Node {
                        kids: [0; 8],
                        block: b,
                        mask,
                    };
                    Some(n)
                }
                (None, b) => Some(self.alloc(Node {
                    kids: [0; 8],
                    block: b,
                    mask,
                })),
            };
        }
        let n = match node {
            Some(n) => n,
            None => self.alloc(Node::default()),
        };
        if self.full(n, depth) {
            self.expand(n, depth);
        }
        // The leaf index has one bit fewer than a tile-local cell, so the bit that picks a
        // child at this depth is 8 - depth, not 9 - depth.
        let bit = child_bit(leaf, u32::from(8 - depth));
        let now = self.nodes[n as usize];
        let old = (now.mask & (1 << bit) != 0).then_some(now.kids[bit]);
        let new = self.set_rec(old, depth + 1, leaf, blocks, classes);
        let cur = &mut self.nodes[n as usize];
        match new {
            Some(c) => {
                cur.kids[bit] = c;
                cur.mask |= 1 << bit;
            }
            None => cur.mask &= !(1 << bit),
        }
        self.finish(n, depth, classes)
    }

    /// After an edit at `cell` (which must be inside this tile): reads the cell's leaf through
    /// `get` (any block of the world, 0 = air) and calls `set_leaf`. A cell outside the tile is
    /// ignored.
    pub fn update_cell(&mut self, cell: Cell, get: impl Fn(Cell) -> u16, classes: &Classes) {
        if tile_of(cell) != self.key {
            return;
        }
        let origin = tile_origin(self.key);
        let leaf = [0, 1, 2].map(|i| (cell[i] - origin[i]) / 2);
        let at = [0, 1, 2].map(|i| origin[i] + leaf[i] * 2);
        let mut blocks = [0u16; 8];
        for (i, b) in blocks.iter_mut().enumerate() {
            *b = get(child_origin(at, i, 1));
        }
        self.set_leaf(leaf, blocks, classes);
    }

    /// The representative block of the smallest existing node holding `cell` (0 if none).
    /// A missing child is all air, so a cell in a missing child reads 0.
    pub fn lookup(&self, cell: Cell) -> u16 {
        if tile_of(cell) != self.key {
            return 0;
        }
        let origin = tile_origin(self.key);
        let local = [0, 1, 2].map(|i| cell[i] - origin[i]);
        let mut at = self.root;
        let mut depth = 0u8;
        while let Some(n) = at {
            let node = self.nodes[n as usize];
            if depth == MAX_DEPTH || node.mask == 0 {
                return node.block;
            }
            let bit = child_bit(local, u32::from(9 - depth));
            if node.mask & (1 << bit) == 0 {
                return 0;
            }
            at = Some(node.kids[bit]);
            depth += 1;
        }
        0
    }

    /// Calls `f(origin_cell, size_blocks, block)` for every node that is full, or that sits at
    /// `max_depth` and has block != 0, in a fixed order (parents' child order, depth first).
    /// `max_depth` is capped at [`MAX_DEPTH`].
    pub fn visit(&self, max_depth: u8, mut f: impl FnMut(Cell, i32, u16)) {
        if let Some(root) = self.root {
            self.visit_rec(root, 0, tile_origin(self.key), max_depth.min(MAX_DEPTH), None, &mut f);
        }
    }

    /// Like [`Tile::visit`], but only the nodes whose cube overlaps the half-open box `[lo, hi)`
    /// (and the nodes inside them). A subtree that misses the box is not entered, so a caller
    /// that wants one chunk pays for that chunk, not the tile.
    pub fn visit_region(&self, max_depth: u8, lo: Cell, hi: Cell, mut f: impl FnMut(Cell, i32, u16)) {
        if let Some(root) = self.root {
            self.visit_rec(root, 0, tile_origin(self.key), max_depth.min(MAX_DEPTH), Some((lo, hi)), &mut f);
        }
    }

    fn visit_rec<F: FnMut(Cell, i32, u16)>(
        &self,
        n: u32,
        depth: u8,
        origin: Cell,
        max_depth: u8,
        clip: Option<(Cell, Cell)>,
        f: &mut F,
    ) {
        let size = TILE_BLOCKS >> depth;
        if let Some((lo, hi)) = clip {
            // i64: origin + size can reach past i32::MAX at the tile's far edge
            let misses = (0..3).any(|a| {
                i64::from(origin[a]) >= i64::from(hi[a]) || i64::from(origin[a]) + i64::from(size) <= i64::from(lo[a])
            });
            if misses {
                return;
            }
        }
        let node = self.nodes[n as usize];
        if depth == max_depth {
            if node.block != 0 {
                f(origin, size, node.block);
            }
            return;
        }
        if node.mask == 0 {
            // A decoded tile can hold air nodes cut off above the deepest level; they are no
            // block. Built tiles never have one.
            if node.block != 0 {
                f(origin, size, node.block);
            }
            return;
        }
        for (i, &kid) in node.kids.iter().enumerate() {
            if node.mask & (1 << i) != 0 {
                self.visit_rec(kid, depth + 1, child_origin(origin, i, size / 2), max_depth, clip, f);
            }
        }
    }

    /// The tile's key: which tile this is, in tile units (see [`tile_of`]).
    pub fn key(&self) -> TileKey {
        self.key
    }

    /// Live nodes, the root included (an empty tile has none).
    pub fn node_count(&self) -> usize {
        self.nodes.len() - self.free.len()
    }

    /// True when the tile holds no node, so no block. A tile refused for its key is empty too.
    pub fn is_empty(&self) -> bool {
        self.root.is_none()
    }

    /// The deepest level a tile holds. Built and edited tiles go to [`MAX_DEPTH`]; a decoded
    /// tile has the depth its bytes wrote.
    pub fn depth_limit(&self) -> u8 {
        self.depth
    }

    /// The tile's mood layer: the char level of each patch that has char.
    pub fn mood(&self) -> &MoodLayer {
        &self.mood
    }

    /// The mood layer, for the server to set the levels it works out.
    pub fn mood_mut(&mut self) -> &mut MoodLayer {
        &mut self.mood
    }

    /// The root node's index in the arena, or `None` for an empty tile. For [`crate::tree64`],
    /// which reads the tree without its private fields.
    pub(crate) fn root_id(&self) -> Option<u32> {
        self.root
    }

    /// Block, mask and child indices of node `id`. An id past the arena reads as `(0, 0, [0; 8])`
    /// (air), so a bad index from a decoded tile cannot panic the reader.
    pub(crate) fn node_at(&self, id: u32) -> (u16, u8, [u32; 8]) {
        self.nodes
            .get(id as usize)
            .map_or((0, 0, [0; 8]), |n| (n.block, n.mask, n.kids))
    }

    /// The tile in its wire form (docs/design/far-field-octree.md, "Wire form"), down to `depth`.
    ///
    /// The written depth is `depth` clamped to [`MAX_DEPTH`], and lower still if the levels up to
    /// it would hold more than [`MAX_TILE_NODES`] nodes, so a noisy tile comes out coarser and
    /// every encoding decodes. Levels also stop where the tree has no children. The header holds
    /// the depth actually written. The bytes depend only on the tree's shape, not arena order.
    pub fn encode(&self, depth: u8) -> Vec<u8> {
        let want = usize::from(depth.min(MAX_DEPTH));
        let mut levels: Vec<Vec<u32>> = Vec::new();
        let mut total = 0usize;
        let mut cur: Vec<u32> = self.root.into_iter().collect();
        while !cur.is_empty() {
            total += cur.len();
            let below: usize = cur
                .iter()
                .map(|&n| self.nodes[n as usize].mask.count_ones() as usize)
                .sum();
            let stop = levels.len() == want || below == 0 || total + below > MAX_TILE_NODES;
            let next = if stop { Vec::new() } else { self.children(&cur) };
            levels.push(cur);
            if stop {
                break;
            }
            cur = next;
        }
        let used = levels.len().saturating_sub(1) as u8;

        // Only the blocks written count: a cut node's children are not written.
        let mut palette: Vec<u16> = levels
            .iter()
            .flatten()
            .map(|&n| self.nodes[n as usize].block)
            .filter(|&b| b != 0)
            .collect();
        palette.sort_unstable();
        palette.dedup();
        let width: u8 = if palette.len() < 256 { 1 } else { 2 };

        // A tile with no char (or no nodes) is version 1, as it was before the mood layer.
        let mood = !self.mood.is_empty() && self.root.is_some();
        let mut out = vec![if mood { 2 } else { 1 }, used];
        varint(&mut out, palette.len() as u32);
        for &id in &palette {
            varint(&mut out, u32::from(id));
        }
        out.push(width);
        for (l, level) in levels.iter().enumerate() {
            for &n in level {
                let node = self.nodes[n as usize];
                // A node cut at the written depth (above 9) keeps its block, not its children.
                let mask = if l == usize::from(used) && used != MAX_DEPTH { 0 } else { node.mask };
                out.push(mask);
                let index = if node.block == 0 {
                    0
                } else {
                    // The palette holds every block written, so the search always finds it.
                    palette.binary_search(&node.block).map_or(0, |i| i + 1)
                };
                if width == 1 {
                    out.push(index as u8);
                } else {
                    out.extend_from_slice(&(index as u16).to_le_bytes());
                }
            }
        }
        if mood {
            varint(&mut out, self.mood.patches.len() as u32);
            let mut prev: Option<u32> = None;
            for &(patch, level) in &self.mood.patches {
                // Sorted and distinct, so each step is at least 0.
                let step = match prev {
                    None => u32::from(patch),
                    Some(p) => u32::from(patch) - p - 1,
                };
                varint(&mut out, step);
                out.push(level);
                prev = Some(u32::from(patch));
            }
        }
        out
    }

    /// Reads a tile from its wire form. `key` says where the tile is; the block ids are
    /// 1..=`block_kinds`. Every byte is untrusted: counts are checked (and the node total against
    /// [`MAX_TILE_NODES`]) before anything is allocated, and any bad byte is an `Err`. A key past
    /// [`MAX_TILE_KEY`] is an `Err` too.
    pub fn decode(key: TileKey, bytes: &[u8], block_kinds: u16) -> Result<Tile, String> {
        if !key_in_range(key) {
            return Err(format!("tile key {key:?} is past {MAX_TILE_KEY} on an axis"));
        }
        let version = *bytes.first().ok_or("tile data is empty")?;
        // Version 2 is version 1 with a mood layer after the last level (char-decay-and-far-state.md).
        if version != 1 && version != 2 {
            return Err(format!("tile version {version} is not 1 or 2"));
        }
        let depth = *bytes.get(1).ok_or("tile data ends in its header")?;
        if depth > MAX_DEPTH {
            return Err(format!("tile depth {depth} is past {MAX_DEPTH}"));
        }
        let mut pos = 2usize;
        let palette_len = read_varint(bytes, &mut pos)? as usize;
        if palette_len > usize::from(block_kinds) {
            return Err(format!("a palette of {palette_len} blocks, but only {block_kinds} kinds"));
        }
        let mut palette: Vec<u16> = Vec::with_capacity(palette_len);
        let mut prev = 0u32;
        for _ in 0..palette_len {
            let id = read_varint(bytes, &mut pos)?;
            // Rising from 0 means no repeats and no air.
            if id <= prev {
                return Err("palette ids must rise, with no repeats and no 0".into());
            }
            let block = u16::try_from(id)
                .ok()
                .filter(|&b| b <= block_kinds)
                .ok_or_else(|| format!("palette id {id} is past the {block_kinds} block kinds"))?;
            palette.push(block);
            prev = id;
        }
        let width = *bytes.get(pos).ok_or("tile data ends in its palette")?;
        pos += 1;
        let fits: u8 = if palette_len < 256 { 1 } else { 2 };
        if width != fits {
            return Err(format!("index width {width} does not fit a palette of {palette_len}"));
        }
        let width = usize::from(width);
        if pos == bytes.len() {
            // Only the empty tile is written with no nodes.
            if depth == 0 && palette.is_empty() {
                // A layer is only written beside nodes, so a version 2 tile with none is refused.
                if version == 2 {
                    return Err("a version 2 tile holds no nodes, so it cannot hold a mood layer".into());
                }
                return Ok(Tile {
                    key,
                    nodes: Vec::new(),
                    free: Vec::new(),
                    root: None,
                    depth,
                    mood: MoodLayer::default(),
                });
            }
            return Err("tile data ends before its nodes".into());
        }

        // Level by level. `count` is this level's node count, known from the level above.
        let mut nodes: Vec<Node> = Vec::new();
        let mut count = 1usize;
        for level in 0..=depth {
            let deepest = level == depth;
            let need = count
                .checked_mul(1 + width)
                .ok_or("tile node count overflows")?;
            if bytes.len().saturating_sub(pos) < need {
                return Err(format!("tile data ends in level {level}"));
            }
            let start = nodes.len();
            let mut below = 0usize;
            for _ in 0..count {
                let mask = *bytes.get(pos).ok_or("tile data ends in a level")?;
                let idx = match bytes.get(pos + 1..pos + 1 + width) {
                    Some(&[a]) => usize::from(a),
                    Some(&[a, b]) => usize::from(u16::from_le_bytes([a, b])),
                    _ => return Err("tile data ends in a level".into()),
                };
                let block = if idx == 0 {
                    0
                } else {
                    *palette
                        .get(idx - 1)
                        .ok_or_else(|| format!("palette index {idx} is past the palette"))?
                };
                if level == MAX_DEPTH {
                    if mask != 0 && mask != 0xFF {
                        return Err(format!("a mask of {mask} at depth 9 must be 0 or 255"));
                    }
                } else if deepest && mask != 0 {
                    return Err(format!("the deepest level ({level}) has a mask of {mask}, not 0"));
                }
                nodes.push(Node {
                    kids: [0; 8],
                    block,
                    mask,
                });
                below = below
                    .checked_add(mask.count_ones() as usize)
                    .ok_or("tile node count overflows")?;
                pos += 1 + width;
            }
            if deepest {
                break;
            }
            // The next level holds `below` nodes: refuse the total before reading them.
            let total = nodes.len().checked_add(below).filter(|&t| t <= MAX_TILE_NODES);
            if total.is_none() {
                return Err(format!("tile would hold more than {MAX_TILE_NODES} nodes"));
            }
            // Children take the next level's indices in node order, then child order.
            let mut next = nodes.len();
            for node in nodes.iter_mut().skip(start) {
                let mask = node.mask;
                for (i, kid) in node.kids.iter_mut().enumerate() {
                    if mask & (1 << i) != 0 {
                        *kid = u32::try_from(next).map_err(|_| "tile node index overflows")?;
                        next += 1;
                    }
                }
            }
            count = below;
        }
        let mood = if version == 2 {
            read_mood(bytes, &mut pos)?
        } else {
            MoodLayer::default()
        };
        if pos != bytes.len() {
            return Err(if version == 2 {
                "tile data has bytes after its last mood entry".into()
            } else {
                "tile data has bytes after its last level".into()
            });
        }
        Ok(Tile {
            key,
            nodes,
            free: Vec::new(),
            root: Some(0),
            depth,
            mood,
        })
    }

    /// The nodes one level down: the children of `level`'s nodes, in node order then child order.
    fn children(&self, level: &[u32]) -> Vec<u32> {
        let mut out = Vec::new();
        for &n in level {
            let node = &self.nodes[n as usize];
            for (i, &kid) in node.kids.iter().enumerate() {
                if node.mask & (1 << i) != 0 {
                    out.push(kid);
                }
            }
        }
        out
    }

    fn alloc(&mut self, n: Node) -> u32 {
        match self.free.pop() {
            Some(i) => {
                self.nodes[i as usize] = n;
                i
            }
            // A tile's node count is far below u32::MAX (a tile has at most 512³ depth-9
            // cells), so the index fits.
            None => {
                self.nodes.push(n);
                (self.nodes.len() - 1) as u32
            }
        }
    }

    fn release(&mut self, i: u32) {
        self.nodes[i as usize] = Node::default();
        self.free.push(i);
    }

    /// Full: one block throughout, with no children. Depth 9 marks it with mask 0xFF.
    fn full(&self, n: u32, depth: u8) -> bool {
        let node = &self.nodes[n as usize];
        if depth == MAX_DEPTH {
            node.mask == 0xFF
        } else {
            node.mask == 0 && node.block != 0
        }
    }

    /// Makes a full node at `depth` (< 9) into one with 8 full children of its block, so that a
    /// single child can then be changed.
    fn expand(&mut self, n: u32, depth: u8) {
        let node = self.nodes[n as usize];
        let child_mask = if depth + 1 == MAX_DEPTH { 0xFF } else { 0 };
        let mut kids = [0u32; 8];
        for k in kids.iter_mut() {
            *k = self.alloc(Node {
                kids: [0; 8],
                block: node.block,
                mask: child_mask,
            });
        }
        self.nodes[n as usize] = Node {
            kids,
            block: node.block,
            mask: 0xFF,
        };
    }

    /// Recomputes node `n` (depth < 9) from its children. If the 8 children are full and alike,
    /// they are dropped and `n` becomes full. Otherwise its block is the representative of its
    /// children. A node left with nothing is freed and reported as `None`.
    fn finish(&mut self, n: u32, depth: u8, classes: &Classes) -> Option<u32> {
        let node = self.nodes[n as usize];
        if node.mask == 0xFF {
            let first = self.nodes[node.kids[0] as usize].block;
            let uniform = node
                .kids
                .iter()
                .all(|&k| self.full(k, depth + 1) && self.nodes[k as usize].block == first);
            if uniform {
                for k in node.kids {
                    self.release(k);
                }
                self.nodes[n as usize] = Node {
                    kids: [0; 8],
                    block: first,
                    mask: 0,
                };
                return Some(n);
            }
        }
        let mut reps = [0u16; 8];
        for (i, r) in reps.iter_mut().enumerate() {
            if node.mask & (1 << i) != 0 {
                *r = self.nodes[node.kids[i] as usize].block;
            }
        }
        let block = combine(reps, classes);
        if node.mask == 0 && block == 0 {
            self.release(n);
            return None;
        }
        self.nodes[n as usize].block = block;
        Some(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Bounds, World};

    const STONE: u16 = 3;
    const GRASS: u16 = 1;

    /// Ids 5 and 6 are clear (glass and water, say); 1 to 4 are solid.
    fn classes() -> Classes {
        Classes::new(vec![false, false, false, false, true, true])
    }

    fn world() -> World {
        World::new(
            Bounds {
                lo: [-2048, -64, -2048],
                hi: [2048, 192, 2048],
            },
            6,
        )
    }

    fn visits(t: &Tile, max: u8) -> Vec<(Cell, i32, u16)> {
        let mut v = Vec::new();
        t.visit(max, |c, s, b| v.push((c, s, b)));
        v
    }

    /// A hill on a stone floor, a solid cube, and some clear water, all inside tile 0.
    fn hill_world() -> World {
        let mut w = world();
        for x in 0..256 {
            for z in 0..256 {
                let (dx, dz) = (x - 128, z - 128);
                let d2 = dx * dx + dz * dz;
                let hill = if d2 < 6400 { (6400 - d2) / 100 } else { 0 };
                let h = 4 + hill;
                for y in 0..h {
                    w.set([x, y, z], if y == h - 1 { GRASS } else { STONE });
                }
            }
        }
        for x in 512..576 {
            for z in 512..576 {
                for y in 0..64 {
                    w.set([x, y, z], STONE);
                }
            }
        }
        for x in 300..310 {
            w.set([x, 20, 300], 6);
        }
        w
    }

    fn next(s: &mut u64) -> u64 {
        *s ^= *s << 13;
        *s ^= *s >> 7;
        *s ^= *s << 17;
        *s
    }

    #[test]
    fn combine_rule() {
        let solid = Classes::all_solid();
        assert_eq!(combine([3, 3, 3, 2, 0, 0, 0, 0], &solid), 3, "4 of 8 solid: commonest");
        assert_eq!(
            combine([3, 3, 2, 2, 0, 0, 0, 0], &solid),
            2,
            "tie goes to the lowest id"
        );
        assert_eq!(combine([3, 3, 3, 0, 0, 0, 0, 0], &solid), 0, "3 of 8 solid is air");
        assert_eq!(combine([3; 8], &solid), 3);
        let c = classes();
        assert_eq!(combine([5; 8], &c), 5, "8 alike clear blocks stay that block");
        assert_eq!(combine([5, 5, 5, 5, 6, 6, 6, 6], &c), 0, "mixed clear blocks are air");
        assert_eq!(combine([5, 5, 5, 5, 5, 5, 5, 0], &c), 0, "7 clear and 1 air is air");
        assert_eq!(
            combine([5, 5, 5, 5, 3, 3, 3, 0], &c),
            0,
            "clear blocks do not count as solid"
        );
        assert_eq!(
            combine([5, 5, 5, 5, 3, 3, 3, 3], &c),
            3,
            "4 solid is enough beside clear"
        );
    }

    #[test]
    fn flat_floor_prunes() {
        // A stone slab 256 blocks thick over a 256 × 256 patch of the tile: 8 × 8 × 8 chunks,
        // all the same. The patch is the largest that prunes this small. A slab across the whole
        // tile is 32 × 32 chunks; 8 chunks thick is 8,192 of them, and 32 chunks thick (the
        // tile's full 1,024 blocks, 256 m) is 32,768. A thin floor (8 blocks) can't prune under
        // the rules: its cells at every depth up to 6 are mixed (floor and air), about 5,500 nodes.
        let slab = Chunk::decode(&[0x80, 0x80, 0x02, 3], 0).unwrap();
        let inside = |k: ChunkKey| k.0.iter().all(|&v| (0..8).contains(&v));
        let tile = Tile::build(
            [0, 0, 0],
            |k| if inside(k) { Some(&slab) } else { None },
            0..=7,
            &classes(),
        );
        assert!(tile.node_count() < 64, "node_count {}", tile.node_count());
        assert_eq!(visits(&tile, 9), vec![([0, 0, 0], 256, STONE)]);
        assert_eq!(tile.lookup([10, 100, 10]), STONE);
        assert_eq!(tile.lookup([10, 300, 10]), 0);
        assert_eq!(tile.lookup([300, 100, 300]), 0);
    }

    #[test]
    fn build_is_deterministic() {
        let w = hill_world();
        let a = Tile::build([0, 0, 0], |k| w.chunk(k), 0..=2, &classes());
        let b = Tile::build([0, 0, 0], |k| w.chunk(k), 0..=2, &classes());
        assert_eq!(visits(&a, 9), visits(&b, 9));
        assert!(!a.is_empty());
    }

    #[test]
    fn visit_region_over_the_whole_tile_is_visit() {
        let w = hill_world();
        let t = Tile::build([0, 0, 0], |k| w.chunk(k), 0..=2, &classes());
        let mut got = Vec::new();
        t.visit_region(9, [0, 0, 0], [TILE_BLOCKS; 3], |c, s, b| got.push((c, s, b)));
        assert_eq!(got, visits(&t, 9));
        for depth in [3u8, 6] {
            let mut got = Vec::new();
            t.visit_region(depth, [-5000, -5000, -5000], [5000, 5000, 5000], |c, s, b| got.push((c, s, b)));
            assert_eq!(got, visits(&t, depth), "depth {depth}");
        }
    }

    #[test]
    fn visit_region_is_visit_filtered_to_the_box() {
        let w = hill_world();
        let t = Tile::build([0, 0, 0], |k| w.chunk(k), 0..=2, &classes());
        // boxes that cut through the hill, the floor and the water, and one off the tile's floor
        let boxes: [([i32; 3], [i32; 3]); 4] = [
            ([100, 0, 100], [160, 40, 160]),
            ([290, 15, 290], [320, 25, 320]),
            ([500, 0, 500], [600, 70, 600]),
            ([0, 0, 0], [1, 1, 1]),
        ];
        let mut nonempty = 0;
        for (lo, hi) in boxes {
            for depth in [4u8, 9] {
                let mut got = Vec::new();
                t.visit_region(depth, lo, hi, |c, s, b| got.push((c, s, b)));
                let want: Vec<_> = visits(&t, depth)
                    .into_iter()
                    .filter(|&(c, s, _)| (0..3).all(|a| i64::from(c[a]) < i64::from(hi[a]) && i64::from(c[a]) + i64::from(s) > i64::from(lo[a])))
                    .collect();
                nonempty += usize::from(!want.is_empty());
                assert_eq!(got, want, "box {lo:?}..{hi:?} at depth {depth}");
            }
        }
        assert!(nonempty >= 4, "the boxes should cut the hill, not miss it: {nonempty}");
    }

    #[test]
    fn edits_equal_a_rebuild() {
        let mut w = hill_world();
        let c = classes();
        let mut tile = Tile::build([0, 0, 0], |k| w.chunk(k), 0..=2, &c);
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        apply_edits(&mut w, &mut tile, &c, &mut seed, 300);
        let fresh = Tile::build([0, 0, 0], |k| w.chunk(k), 0..=2, &c);
        assert_eq!(visits(&tile, 9), visits(&fresh, 9));
        assert_eq!(tile.node_count(), fresh.node_count());
    }

    #[test]
    fn thin_pillar_vanishes_and_a_wide_one_stays() {
        let c = classes();
        let mut thin = world();
        for y in 0..16 {
            thin.set([10, y, 10], STONE);
        }
        let t = Tile::build([0, 0, 0], |k| thin.chunk(k), 0..=0, &c);
        assert!(t.is_empty(), "a 1-block pillar is 2 of 8 at depth 9 and goes");
        assert_eq!(t.lookup([10, 5, 10]), 0);

        let mut wide = world();
        for x in 100..102 {
            for z in 100..102 {
                for y in 0..16 {
                    wide.set([x, y, z], STONE);
                }
            }
        }
        let t = Tile::build([0, 0, 0], |k| wide.chunk(k), 0..=0, &c);
        assert_eq!(t.lookup([100, 5, 100]), STONE);
        assert!(!visits(&t, 9).is_empty());
    }

    #[test]
    fn lookup_of_missing_cells_is_air() {
        let w = hill_world();
        let t = Tile::build([0, 0, 0], |k| w.chunk(k), 0..=2, &classes());
        assert_eq!(t.lookup([900, 900, 900]), 0);
        assert_eq!(t.lookup([10, 90, 10]), 0);
        assert_eq!(t.lookup([2000, 0, 0]), 0, "outside the tile");
        assert_eq!(Tile::new([0, 0, 0]).lookup([1, 1, 1]), 0);
        assert_eq!(tile_of([-1, 0, 1023]), [-1, 0, 0]);
        assert_eq!(tile_origin([-1, 0, 0]), [-1024, 0, 0]);
    }

    #[test]
    fn classes_come_from_the_palette() {
        let text = include_str!("../../../data/blocks.json");
        let c = Classes::from_blocks_json(text).unwrap();
        let names = crate::palette_names(text).unwrap();
        let id = |name: &str| names.iter().position(|n| n == name).unwrap() as u16 + 1;
        assert!(c.is_clear(id("glass")));
        assert!(c.is_clear(id("water")));
        assert!(c.is_clear(id("fire")));
        assert!(c.is_solid(id("stone")));
        assert!(!c.is_clear(0));
        assert!(!c.is_solid(0));
        assert!(!c.is_clear(999), "ids past the table are not clear");
        assert!(c.is_solid(999));
    }

    /// A shape variant counts as its base in a far tile (block-catalogue.md, section 7): a stair in
    /// a cube of planks gives the same tile as planks, and a cube of panes is the cube of glass
    /// they are made of, still clear.
    #[test]
    fn a_variant_counts_as_its_base_in_a_tile() {
        let text = include_str!("../../../data/blocks.json");
        let shapes = include_str!("../../../data/shapes.json");
        let names = crate::palette_names_with(text, shapes).unwrap();
        let c = Classes::from_palette(&names, text).unwrap();
        let id = |name: &str| names.iter().position(|n| n == name).unwrap() as u16 + 1;
        let (planks, stairs, glass, pane) = (id("planks"), id("planks_stairs_n_bottom"), id("glass"), id("glass_pane"));
        assert_eq!(c.base(stairs), planks);
        assert_eq!(c.base(pane), glass);
        assert_eq!(c.base(0), 0, "air stays air");
        assert!(c.is_solid(stairs), "a stair is solid like its planks");
        assert!(c.is_clear(pane), "a pane is clear like its glass");
        assert!(c.is_solid(id("stone")), "a base block keeps its own class");
        // a cube of `block` (chunk rows 0..=3 hold y 0..64), with `one` at its middle
        let cube = |block: u16, one: Option<u16>| {
            let mut w = world();
            for x in 100..164 {
                for z in 100..164 {
                    for y in 0..64 {
                        w.set([x, y, z], block);
                    }
                }
            }
            if let Some(b) = one {
                w.set([130, 30, 130], b);
            }
            Tile::build([0, 0, 0], |k| w.chunk(k), 0..=3, &c)
        };
        assert_eq!(cube(planks, Some(stairs)).encode(9), cube(planks, None).encode(9));
        assert_eq!(cube(planks, Some(stairs)).lookup([130, 30, 130]), planks);
        assert_eq!(cube(pane, None).encode(9), cube(glass, None).encode(9));
        assert_eq!(cube(pane, None).lookup([130, 30, 130]), glass, "a pane cube reads as glass");
        // the old constructor has no variants: one past its table is solid, as before
        let old = Classes::from_blocks_json(text).unwrap();
        assert_eq!(old.base(stairs), stairs);
        assert!(old.is_solid(stairs));
    }

    /// `count` random edits to the hill world, each made in `w` and in `tile`.
    fn apply_edits(w: &mut World, tile: &mut Tile, c: &Classes, seed: &mut u64, count: usize) {
        for _ in 0..count {
            let r = next(seed);
            // Half the edits land in the solid cube (a big pruned region), the rest anywhere
            // in the patch, from the floor's depth-level to above the hill.
            let cell = if r & 1 == 0 {
                [
                    512 + ((r >> 8) % 64) as i32,
                    ((r >> 20) % 64) as i32,
                    512 + ((r >> 32) % 64) as i32,
                ]
            } else {
                [
                    ((r >> 8) % 600) as i32,
                    ((r >> 20) % 70) as i32,
                    ((r >> 32) % 600) as i32,
                ]
            };
            let b = ((r >> 44) % 7) as u16;
            w.set(cell, b);
            tile.update_cell(cell, |p| w.get(p), c);
        }
    }

    /// Cells to compare after a round trip: a fixed random sample of the hill tile, and the
    /// water and the cube's edges.
    fn sample_cells() -> Vec<Cell> {
        let mut seed = 0x1234_5678_9ABC_DEF1u64;
        let mut cells: Vec<Cell> = (0..20_000)
            .map(|_| {
                let r = next(&mut seed);
                [((r >> 8) % 700) as i32, ((r >> 24) % 80) as i32, ((r >> 40) % 700) as i32]
            })
            .collect();
        cells.extend([[305, 20, 300], [305, 19, 300], [511, 10, 511], [512, 10, 512], [600, 60, 600]]);
        cells
    }

    /// `lookup` as it reads a tree cut at `max` (the nodes at `max` are the leaves).
    fn lookup_to(t: &Tile, cell: Cell, max: u8) -> u16 {
        if tile_of(cell) != t.key {
            return 0;
        }
        let origin = tile_origin(t.key);
        let local = [0, 1, 2].map(|i| cell[i] - origin[i]);
        let mut at = t.root;
        let mut depth = 0u8;
        while let Some(n) = at {
            let node = t.nodes[n as usize];
            if depth == max || node.mask == 0 {
                return node.block;
            }
            let bit = child_bit(local, u32::from(9 - depth));
            if node.mask & (1 << bit) == 0 {
                return 0;
            }
            at = Some(node.kids[bit]);
            depth += 1;
        }
        0
    }

    /// How many nodes lie under `n` at levels `depth..=max`: the size of the tree cut at `max`.
    fn nodes_to(t: &Tile, n: u32, depth: u8, max: u8) -> usize {
        let node = t.nodes[n as usize];
        let mut total = 1;
        if depth < max {
            for (i, &kid) in node.kids.iter().enumerate() {
                if node.mask & (1 << i) != 0 {
                    total += nodes_to(t, kid, depth + 1, max);
                }
            }
        }
        total
    }

    /// The round trip at `depth`: the bytes decode, the decoded tile is the original cut at that
    /// depth (visits, node count, lookups), and encoding it again gives the same bytes.
    fn check_round_trip(tile: &Tile, depth: u8) {
        let bytes = tile.encode(depth);
        let back = Tile::decode(tile.key(), &bytes, 6).expect("decodes");
        assert_eq!(back.depth_limit(), depth, "depth written");
        assert_eq!(back.encode(depth), bytes, "encode(decode(x)) == x at depth {depth}");
        assert_eq!(visits(&back, 9), visits(tile, depth), "visits at depth {depth}");
        let root = tile.root.expect("a tile with blocks");
        assert_eq!(back.node_count(), nodes_to(tile, root, 0, depth), "nodes at depth {depth}");
        for cell in sample_cells() {
            assert_eq!(back.lookup(cell), lookup_to(tile, cell, depth), "cell {cell:?} at depth {depth}");
        }
    }

    #[test]
    fn wire_round_trip_hill() {
        let w = hill_world();
        let tile = Tile::build([0, 0, 0], |k| w.chunk(k), 0..=2, &classes());
        for depth in [9, 6, 3] {
            check_round_trip(&tile, depth);
        }
        let bytes = tile.encode(9);
        let back = Tile::decode([0, 0, 0], &bytes, 6).unwrap();
        for cell in sample_cells() {
            assert_eq!(back.lookup(cell), tile.lookup(cell), "cell {cell:?}");
        }
    }

    #[test]
    fn wire_round_trip_empty() {
        let t = Tile::new([0, 0, 0]);
        assert_eq!(t.encode(9), vec![1, 0, 0, 1]);
        let empty = world();
        let built = Tile::build([0, 0, 0], |k| empty.chunk(k), 0..=0, &classes());
        assert_eq!(built.encode(9), vec![1, 0, 0, 1]);
        let back = Tile::decode([0, 0, 0], &[1, 0, 0, 1], 6).unwrap();
        assert!(back.is_empty());
        assert_eq!(back.node_count(), 0);
        assert_eq!(back.encode(9), vec![1, 0, 0, 1]);
    }

    #[test]
    fn edited_tile_encodes_like_a_rebuild() {
        let mut w = hill_world();
        let c = classes();
        let mut tile = Tile::build([0, 0, 0], |k| w.chunk(k), 0..=2, &c);
        let mut seed = 0xD1B5_4A32_D192_ED03u64;
        apply_edits(&mut w, &mut tile, &c, &mut seed, 300);
        let fresh = Tile::build([0, 0, 0], |k| w.chunk(k), 0..=2, &c);
        for depth in [9, 6, 3] {
            assert_eq!(tile.encode(depth), fresh.encode(depth), "depth {depth}");
        }
    }

    #[test]
    fn flat_stone_patch_is_small() {
        // A slab of stone 256 × 64 × 256 blocks (8 × 2 × 8 chunks of 32). Its depth-9
        // encoding must stay under 2 KB (asserted below).
        let slab = Chunk::decode(&[0x80, 0x80, 0x02, 3], 0).unwrap();
        let inside = |k: ChunkKey| (0..8).contains(&k.0[0]) && (0..2).contains(&k.0[1]) && (0..8).contains(&k.0[2]);
        let tile = Tile::build([0, 0, 0], |k| if inside(k) { Some(&slab) } else { None }, 0..=1, &classes());
        let bytes = tile.encode(9);
        assert!(bytes.len() < 2048, "{} bytes", bytes.len());
        assert_eq!(Tile::decode([0, 0, 0], &bytes, 6).unwrap().encode(9), bytes);
    }

    #[test]
    fn a_noisy_tile_is_cut_to_fit_the_node_cap() {
        // Random 2-block cells, each half solid: they share few parents, so the tree grows past
        // the cap at depth 9. The encoding must come out coarser, and decode.
        let c = classes();
        let mut tile = Tile::new([0, 0, 0]);
        let mut seed = 0xA076_1D64_78BD_642Fu64;
        while tile.node_count() <= MAX_TILE_NODES {
            let r = next(&mut seed);
            let leaf = [(r % 512) as i32, ((r >> 12) % 512) as i32, ((r >> 24) % 512) as i32];
            tile.set_leaf(leaf, [3, 3, 3, 3, 0, 0, 0, 0], &c);
        }
        let bytes = tile.encode(9);
        let back = Tile::decode([0, 0, 0], &bytes, 6).expect("the capped encoding decodes");
        assert!(back.depth_limit() < 9, "depth {}", back.depth_limit());
        assert!(back.node_count() <= MAX_TILE_NODES);
        assert_eq!(back.encode(9), bytes);
    }

    /// A chain of single nodes, one per level, each with one child: `masks[i]` is level i's mask,
    /// the block is 1 everywhere. The depth is `masks.len() - 1`.
    fn chain(masks: &[u8]) -> Vec<u8> {
        let mut out = vec![1, (masks.len() - 1) as u8, 1, 1, 1];
        for &m in masks {
            out.extend([m, 1]);
        }
        out
    }

    fn refused(bytes: &[u8]) -> String {
        match Tile::decode([0, 0, 0], bytes, 6) {
            Ok(_) => panic!("decoded {bytes:?}"),
            Err(e) => e,
        }
    }

    #[test]
    fn decode_refuses_a_bad_header() {
        assert!(refused(&[2, 0, 0, 1]).contains("version"));
        assert!(refused(&[1, 10, 0, 1]).contains("depth"));
        assert!(refused(&[1]).contains("header"));
        assert!(refused(&[]).contains("empty"));
        assert!(refused(&[1, 0, 1, 0, 1, 0, 0]).contains("ids"), "palette id 0");
        assert!(refused(&[1, 0, 2, 2, 2, 1, 0, 0]).contains("ids"), "palette id repeated");
        assert!(Tile::decode([0, 0, 0], &[1, 0, 1, 4, 1, 0, 0], 3).is_err(), "id past block kinds");
        assert!(refused(&[1, 0, 1, 1, 2, 0, 0]).contains("index width"));
        assert!(refused(&[1, 0, 0, 2]).contains("index width"));
        assert!(refused(&[1, 0, 1, 1, 1, 0, 2]).contains("palette index"));
        assert!(refused(&[1, 0, 1, 1, 1, 1, 1]).contains("deepest"));
        assert!(refused(&[1, 0, 1, 1, 1]).contains("ends"), "no nodes");
        assert!(Tile::decode([0, 0, 0], &[1, 0, 0, 1], 6).unwrap().is_empty());
    }

    #[test]
    fn decode_checks_the_masks_by_level() {
        assert!(Tile::decode([0, 0, 0], &chain(&[1, 0]), 6).is_ok(), "two levels");
        assert!(Tile::decode([0, 0, 0], &chain(&[1; 9]), 6).is_err_and(|e| e.contains("deepest")));
        let depth9 = chain(&[1, 1, 1, 1, 1, 1, 1, 1, 1, 0]);
        assert!(Tile::decode([0, 0, 0], &depth9, 6).is_ok(), "a chain to depth 9");
        let full = chain(&[1, 1, 1, 1, 1, 1, 1, 1, 1, 0xFF]);
        assert!(Tile::decode([0, 0, 0], &full, 6).is_ok(), "a full cell at depth 9");
        let bits = chain(&[1, 1, 1, 1, 1, 1, 1, 1, 1, 1]);
        assert!(refused(&bits).contains("depth 9"), "a mask bit at depth 9");
        assert!(refused(&chain(&[1, 1])).contains("deepest"), "a mask at the deepest level");
    }

    #[test]
    fn decode_stops_at_the_node_cap() {
        // Levels of 1, 8, ..., 8^6 nodes, every one full (mask 0xFF). The next level would hold
        // 8^7 = 2^21 nodes: refused by count, before its bytes are read.
        let mut bytes = vec![1, 9, 1, 1, 1];
        let mut count = 1usize;
        for _ in 0..7 {
            for _ in 0..count {
                bytes.extend([0xFF, 1]);
            }
            count *= 8;
        }
        assert!(refused(&bytes).contains("more than"));
    }

    #[test]
    fn decode_refuses_every_prefix_and_trailing_bytes() {
        let w = hill_world();
        let tile = Tile::build([0, 0, 0], |k| w.chunk(k), 0..=2, &classes());
        let bytes = tile.encode(6);
        assert!(bytes.len() > 100, "{} bytes", bytes.len());
        for n in 0..bytes.len() {
            assert!(Tile::decode([0, 0, 0], &bytes[..n], 6).is_err(), "prefix of {n} bytes decoded");
        }
        let mut more = bytes.clone();
        more.push(0);
        assert!(refused(&more).contains("after"));
        assert!(Tile::decode([0, 0, 0], &bytes, 6).is_ok());
    }

    #[test]
    fn decode_survives_random_bytes() {
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        for i in 0..20_000 {
            let len = (next(&mut seed) % 301) as usize;
            let mut buf: Vec<u8> = (0..len).map(|_| next(&mut seed) as u8).collect();
            // Half the inputs get the right version, so they reach the palette and the levels.
            if let Some(first) = buf.first_mut().filter(|_| i % 2 == 0) {
                *first = 1;
            }
            if let Ok(t) = Tile::decode([0, 0, 0], &buf, 6) {
                let again = t.encode(9);
                assert!(Tile::decode([0, 0, 0], &again, 6).is_ok(), "input {i}");
                visits(&t, 9);
                t.lookup([1, 1, 1]);
            }
        }
    }

    #[test]
    fn decode_survives_mutated_tiles() {
        fn below(s: &mut u64, n: usize) -> usize {
            (next(s) % n as u64) as usize
        }
        let w = hill_world();
        let tile = Tile::build([0, 0, 0], |k| w.chunk(k), 0..=2, &classes());
        let seeds: Vec<Vec<u8>> = [9, 6, 3].iter().map(|&d| tile.encode(d)).collect();
        let mut seed = 0x6A09_E667_F3BC_C908u64;
        for i in 0..20_000 {
            let mut buf = seeds[i % seeds.len()].clone();
            match below(&mut seed, 4) {
                0 => {
                    // One to three changes: a bit flipped, or a byte replaced.
                    for _ in 0..=below(&mut seed, 3) {
                        let at = below(&mut seed, buf.len());
                        if below(&mut seed, 2) == 0 {
                            buf[at] ^= 1u8 << below(&mut seed, 8);
                        } else {
                            buf[at] = next(&mut seed) as u8;
                        }
                    }
                }
                1 => {
                    let keep = below(&mut seed, buf.len());
                    buf.truncate(keep);
                }
                _ => {
                    // A run of up to 16 bytes is replaced by up to 16 random bytes.
                    let at = below(&mut seed, buf.len());
                    let cut = below(&mut seed, (buf.len() - at).min(16) + 1);
                    let put: Vec<u8> = (0..below(&mut seed, 17)).map(|_| next(&mut seed) as u8).collect();
                    buf.splice(at..at + cut, put);
                }
            }
            if let Ok(t) = Tile::decode([0, 0, 0], &buf, 6) {
                let again = t.encode(t.depth_limit());
                assert!(
                    Tile::decode([0, 0, 0], &again, 6).is_ok(),
                    "iteration {i}: a decoded tile re-encoded to bytes that do not decode"
                );
                visits(&t, 9);
                t.lookup([1, 1, 1]);
            }
        }
    }

    /// A hill tile with a mood layer of four patches, the first and last at the ends of the range.
    fn mooded_hill() -> Tile {
        let w = hill_world();
        let mut tile = Tile::build([0, 0, 0], |k| w.chunk(k), 0..=2, &classes());
        for (patch, level) in [(0, 2), (500, 1), (16_383, 3), (127, 3)] {
            assert!(tile.mood_mut().set(patch, level), "patch {patch}");
        }
        tile
    }

    #[test]
    fn mood_tile_without_char_is_version_1() {
        let w = hill_world();
        let tile = Tile::build([0, 0, 0], |k| w.chunk(k), 0..=2, &classes());
        assert!(tile.mood().is_empty());
        assert_eq!(tile.encode(9)[0], 1);
        // a layer on a tree with no nodes is not written: there is nothing for it to sit beside
        let mut empty = Tile::new([0, 0, 0]);
        assert!(empty.mood_mut().set(3, 2));
        assert_eq!(empty.encode(9), vec![1, 0, 0, 1]);
    }

    #[test]
    fn mood_layer_round_trips_at_every_depth() {
        let tile = mooded_hill();
        for depth in 1..=9 {
            check_round_trip(&tile, depth);
            let back = Tile::decode([0, 0, 0], &tile.encode(depth), 6).unwrap();
            assert_eq!(back.mood(), tile.mood(), "layer at depth {depth}");
            assert_eq!(back.encode(depth)[0], 2, "version 2 at depth {depth}");
        }
    }

    #[test]
    fn mood_layer_set_and_get() {
        let mut m = MoodLayer::default();
        assert!(m.is_empty() && m.get(5) == 0);
        assert!(!m.set(5, 0), "removing nothing changes nothing");
        assert!(m.set(9, 1) && m.set(2, 7), "a level above 3 is 3");
        assert_eq!((m.get(2), m.get(9), m.len()), (3, 1, 2));
        assert!(!m.set(9, 1), "same level, no change");
        assert!(m.set(9, 2) && m.get(9) == 2);
        assert_eq!(m.iter().collect::<Vec<_>>(), vec![(2, 3), (9, 2)], "sorted by patch");
        assert!(m.set(2, 0) && m.get(2) == 0 && m.len() == 1);
        assert!(!m.set(MAX_PATCHES as u16, 1), "past the last patch");
        assert!(m.set((MAX_PATCHES - 1) as u16, 1));
    }

    #[test]
    fn mood_patch_and_level_helpers() {
        assert_eq!(MoodLayer::patch_of(0, 0), 0);
        assert_eq!(MoodLayer::patch_of(7, 7), 0);
        assert_eq!(MoodLayer::patch_of(8, 0), 1);
        assert_eq!(MoodLayer::patch_of(0, 8), 128);
        assert_eq!(MoodLayer::patch_of(1023, 1023), 16_383);
        assert_eq!(PATCH_BLOCKS * PATCHES_PER_SIDE, TILE_BLOCKS);
        assert_eq!(MAX_PATCHES, (PATCHES_PER_SIDE * PATCHES_PER_SIDE) as usize);
        let levels: Vec<u8> = [0, 1, 85, 86, 170, 171, 255, 300].iter().map(|&v| MoodLayer::level_of_char(v)).collect();
        assert_eq!(levels, vec![0, 1, 1, 2, 2, 3, 3, 3]);
    }

    /// A version 2 tile: the one-level chain of [`chain`] with `layer` after it.
    fn v2(layer: &[u8]) -> Vec<u8> {
        let mut b = chain(&[1, 0]);
        b[0] = 2;
        b.extend_from_slice(layer);
        b
    }

    /// One layer entry: its step (a varint) and its level.
    fn entry(step: u32, level: u8) -> Vec<u8> {
        let mut v = Vec::new();
        varint(&mut v, step);
        v.push(level);
        v
    }

    #[test]
    fn mood_layer_decodes_and_refuses_by_hand() {
        let good = v2(&[1, 0, 2]);
        let t = Tile::decode([0, 0, 0], &good, 6).expect("a good version 2 tile");
        assert_eq!(t.mood().iter().collect::<Vec<_>>(), vec![(0, 2)]);
        assert_eq!(t.encode(1), good, "encodes back to the same bytes");
        assert!(refused(&[2, 0, 0, 1]).contains("version"), "version 2 with no nodes");
        assert!(refused(&v2(&[0])).contains("not 1 to"), "a count of 0");
        let mut big = Vec::new();
        varint(&mut big, 16_385);
        assert!(refused(&v2(&big)).contains("not 1 to"), "a count past 16384");
        big.clear();
        varint(&mut big, u32::MAX);
        assert!(refused(&v2(&big)).contains("not 1 to"), "a huge count, refused before any allocation");
        let mut past = vec![1];
        past.extend(entry(16_384, 1));
        assert!(refused(&v2(&past)).contains("past 16383"), "an index past the last patch");
        assert!(refused(&v2(&[1, 0, 0])).contains("not 1 to 3"), "a level of 0");
        assert!(refused(&v2(&[1, 0, 4])).contains("not 1 to 3"), "a level of 4");
        let mut overflow = vec![2];
        overflow.extend(entry(16_383, 1));
        overflow.extend(entry(0, 1));
        assert!(refused(&v2(&overflow)).contains("past 16383"), "the second index runs past");
        assert!(Tile::decode([0, 0, 0], &v2(&[2, 0, 1]), 6).is_err(), "two entries promised, one given");
        assert!(Tile::decode([0, 0, 0], &v2(&[]), 6).is_err(), "no layer at all");
        assert!(refused(&v2(&[1, 0, 2, 0])).contains("after"), "a byte after the last entry");
    }

    #[test]
    fn mood_layer_refuses_every_prefix() {
        let tile = mooded_hill();
        let bytes = tile.encode(6);
        assert_eq!(bytes[0], 2);
        for n in 0..bytes.len() {
            assert!(Tile::decode([0, 0, 0], &bytes[..n], 6).is_err(), "prefix of {n} bytes decoded");
        }
        assert!(Tile::decode([0, 0, 0], &bytes, 6).is_ok());
    }

    #[test]
    fn mood_layer_survives_random_and_mutated_bytes() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        for i in 0..20_000 {
            let len = (next(&mut seed) % 301) as usize;
            let mut buf: Vec<u8> = (0..len).map(|_| next(&mut seed) as u8).collect();
            if let Some(first) = buf.first_mut().filter(|_| i % 2 == 0) {
                *first = 2;
            }
            if let Ok(t) = Tile::decode([0, 0, 0], &buf, 6) {
                assert!(Tile::decode([0, 0, 0], &t.encode(9), 6).is_ok(), "input {i}");
                visits(&t, 9);
            }
        }
        fn below(s: &mut u64, n: usize) -> usize {
            (next(s) % n as u64) as usize
        }
        let tile = mooded_hill();
        let seeds: Vec<Vec<u8>> = [9, 6, 3].iter().map(|&d| tile.encode(d)).collect();
        for i in 0..20_000 {
            let mut buf = seeds[i % seeds.len()].clone();
            match below(&mut seed, 3) {
                0 => {
                    let at = below(&mut seed, buf.len());
                    buf[at] ^= 1u8 << below(&mut seed, 8);
                }
                1 => {
                    let keep = below(&mut seed, buf.len());
                    buf.truncate(keep);
                }
                _ => {
                    // the layer's tail: a run of up to 8 bytes replaced by random ones
                    let at = buf.len() - 1 - below(&mut seed, buf.len().min(8));
                    let put: Vec<u8> = (0..below(&mut seed, 9)).map(|_| next(&mut seed) as u8).collect();
                    buf.splice(at.., put);
                }
            }
            if let Ok(t) = Tile::decode([0, 0, 0], &buf, 6) {
                let again = t.encode(t.depth_limit());
                assert!(Tile::decode([0, 0, 0], &again, 6).is_ok(), "iteration {i}");
                visits(&t, 9);
            }
        }
    }

    #[test]
    fn set_leaf_ignores_a_leaf_outside_the_tile() {
        let c = classes();
        let mut tile = Tile::new([0, 0, 0]);
        tile.set_leaf([512, 0, 0], [STONE; 8], &c);
        tile.set_leaf([0, -1, 0], [STONE; 8], &c);
        tile.set_leaf([0, 0, 1000], [STONE; 8], &c);
        assert!(tile.is_empty(), "an outside leaf must change nothing");
        tile.set_leaf([511, 511, 511], [STONE; 8], &c);
        assert_eq!(tile.lookup([1022, 1022, 1022]), STONE, "an inside leaf still lands");
    }

    #[test]
    fn keys_past_max_are_refused() {
        let c = classes();
        let slab = Chunk::decode(&[0x80, 0x80, 0x02, 3], 0).unwrap();
        let past = MAX_TILE_KEY + 1;
        for key in [[past, 0, 0], [0, -past, 0], [0, 0, i32::MIN], [i32::MAX, 0, 0]] {
            let t = Tile::build(key, |_| Some(&slab), 0..=31, &c);
            assert!(t.is_empty(), "key {key:?} built a tile");
            assert_eq!(t.key(), key);
            assert!(Tile::decode(key, &[1, 0, 0, 1], 6).is_err(), "key {key:?} decoded");
        }
        let edge = [MAX_TILE_KEY, 0, -MAX_TILE_KEY];
        assert!(!Tile::build(edge, |_| Some(&slab), 0..=31, &c).is_empty(), "the largest key builds");
        assert!(Tile::decode(edge, &[1, 0, 0, 1], 6).unwrap().is_empty());
    }

    #[test]
    fn varints_are_canonical() {
        for v in [0u32, 1, 127, 128, 16_383, 16_384, 1 << 28, u32::MAX] {
            let mut bytes = Vec::new();
            varint(&mut bytes, v);
            let mut pos = 0;
            assert_eq!(read_varint(&bytes, &mut pos), Ok(v), "value {v}");
            assert_eq!(pos, bytes.len());
        }
        let bad: [&[u8]; 6] = [
            &[0x80, 0x00],                // padded: a single 0 byte would do
            &[0x81, 0x80, 0x00],          // padded, longer
            &[0x80, 0x80, 0x80, 0x80, 0x00], // padded at five bytes
            &[0xFF, 0xFF, 0xFF, 0xFF, 0x10], // fifth byte past 0x0F: more than 32 bits
            &[0x80, 0x80, 0x80, 0x80, 0x80], // never ends
            &[0x80],                      // ends mid-number
        ];
        for b in bad {
            let mut pos = 0;
            assert!(read_varint(b, &mut pos).is_err(), "{b:?} read");
        }
        let mut pos = 0;
        assert_eq!(read_varint(&[0xFF, 0xFF, 0xFF, 0xFF, 0x0F], &mut pos), Ok(u32::MAX));
    }
}
