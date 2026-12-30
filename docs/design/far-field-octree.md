# The far-field octree: exact shape (`vox_core::octree`)

The contract behind `vox-cti.11`. The reasons are in [chunk-streaming.md](chunk-streaming.md) §5
and knowledge `decisions/far-field-octree-and-raymarch`; this page is what a writer implements.

## Tiles and depths

- A **tile** is a cube of 1,024 blocks (256 m) a side. `tile_of(cell) = cell.div_euclid(1024)` per
  axis; `tile_origin(key) = key * 1024`. A tile is cubic, so tall worlds use several tiles in y.
- **Depth d** cells are `1024 >> d` blocks a side: depth 0 is the whole tile (256 m), depth 5 is a
  chunk (32 blocks), **depth 9 is the finest: 2 x 2 x 2 blocks (0.5 m)**. `MAX_DEPTH = 9`.
- A depth-9 cell has no children in the tree; its value is worked out from its 8 blocks.
- Child index `i` of a node: bit 0 is x, bit 1 is y, bit 2 is z of the child's offset.

## Block classes (one shared function)

`Classes` says which block ids are **clear** (glass, liquid or flame in `data/blocks.json`).
`Classes::from_blocks_json(text)` reads the `blocks` array in order (id = index + 1) and the
`glass`, `liquid` and `flame` flags (default false). `Classes::all_solid()` has no clear blocks
(tests). `is_clear(id)` is false for ids past the table and for 0. `is_solid(id) = id != 0 &&
!is_clear(id)`. Trees are built in **server block ids**.

## What a node holds

`block: u16` (0 = air) and `mask: u8` (which children exist). A missing child is all air.

**Representative of 8 values** (`combine(reps: [u16; 8], classes) -> u16`; the 8 values are the
children's blocks, or at depth 9 the cell's 8 real blocks):
1. Let `n` be the count of solid values (`is_solid`). If `n >= 4`: the commonest solid value;
   a tie goes to the lowest id. (Counts the values, not volume.)
2. Else if all 8 values are the same clear block: that block.
3. Else 0.

**Full nodes.** A node is *full* when it is that block throughout, and then it has no children:
- depth < 9: `mask == 0 && block != 0`;
- depth 9: all 8 blocks are the same non-air block; it is stored with `mask = 0xFF`
  (a marker: depth-9 nodes never have children), otherwise `mask = 0`.

A parent whose 8 children all exist, are all full, and have the same block is **pruned**: it takes
that block, `mask = 0`, and its children are dropped (`mask == 0` is then "full"). A node whose
representative is 0 and which has no children does not exist (its parent's bit is clear).
Otherwise the parent's `block` is `combine` of its 8 children (a missing child counts as 0).

## API

```rust
pub const TILE_BLOCKS: i32 = 1024;
pub const MAX_DEPTH: u8 = 9;
pub const MAX_TILE_NODES: usize = 1 << 20;     // decode refuses more
pub type TileKey = [i32; 3];
pub fn tile_of(cell: Cell) -> TileKey;
pub fn tile_origin(key: TileKey) -> Cell;

pub struct Classes { .. }                      // new(Vec<bool>), from_blocks_json, all_solid, is_clear, is_solid

pub struct Tile { .. }                         // node arena + free list; kids: [u32; 8] per node
impl Tile {
    pub fn new(key: TileKey) -> Tile;          // empty
    /// Build from chunks. `chunk(k)` returns the chunk at key `k` if loaded. Only chunk keys
    /// whose y lies in `chunk_y` are asked for. Empty chunks (`Chunk::is_empty`) are skipped.
    pub fn build<'a>(key: TileKey, chunk: impl Fn(ChunkKey) -> Option<&'a Chunk>,
                     chunk_y: std::ops::RangeInclusive<i32>, classes: &Classes) -> Tile;
    /// Set one depth-9 cell. `leaf` is the cell's tile-local index (0..512 per axis). `blocks[i]`
    /// is the block at offset (i&1, (i>>1)&1, (i>>2)&1) in it. Recomputes the path to the root
    /// (one node per depth, re-pruning and re-expanding as needed; freed nodes are reused).
    pub fn set_leaf(&mut self, leaf: [i32; 3], blocks: [u16; 8], classes: &Classes);
    /// After an edit at `cell` (which must be inside this tile): reads the cell's leaf through
    /// `get` (any block of the world, 0 = air) and calls `set_leaf`.
    pub fn update_cell(&mut self, cell: Cell, get: impl Fn(Cell) -> u16, classes: &Classes);
    /// The representative block of the smallest existing node holding `cell` (0 if none).
    pub fn lookup(&self, cell: Cell) -> u16;
    /// Calls `f(origin_cell, size_blocks, block)` for every node that is full, or that sits at
    /// `max_depth` and has block != 0, in a fixed order (parents' child order, depth first).
    pub fn visit(&self, max_depth: u8, f: impl FnMut(Cell, i32, u16));
    pub fn key(&self) -> TileKey; pub fn node_count(&self) -> usize; pub fn is_empty(&self) -> bool;
    pub fn depth_limit(&self) -> u8;           // MAX_DEPTH, or the depth a decoded tile stops at
    pub fn encode(&self, depth: u8) -> Vec<u8>;
    pub fn decode(key: TileKey, bytes: &[u8], block_kinds: u16) -> Result<Tile, String>;
}
```

## Wire form (`encode(depth)`, `decode`)

Canonical: it depends only on the tree's shape, never on arena order, so two trees holding the
same blocks encode to the same bytes (tests compare encodings).

```
u8   version = 1
u8   depth            0..=9, the deepest level written
varint palette_len    distinct block ids in the nodes written, ascending, 0 not included
varint id * palette_len
u8   index_bytes      1 if palette_len < 256 else 2
then the nodes breadth-first, level by level from depth 0: for each node in order
  u8   mask           (for nodes at level `depth` the encoder writes 0, or 0xFF for a full
                       depth-9 node; every other level writes the real mask)
  u8/u16-LE index     palette index + 1 of its block, 0 for block 0 (air)
```
The next level's nodes are the children of this level's, in node order then child order. An empty
tile is `version, 0, 0 (palette), 1` followed by no nodes (zero bytes of nodes means empty).
A node cut at `depth < 9` that has children is written as `mask = 0` with its representative
block: a decoder shows it as one block (the LOD).

**Decode refuses (returns `Err`, never panics):** a wrong version; `depth > 9`; `index_bytes`
other than 1 or 2 matching the palette size; palette ids that repeat, are 0, or are `>= block_kinds
+ 1`; a palette index past the palette; a mask at the deepest written level other than 0 (or 0xFF
at level 9); a mask with bits set at level 9; a level whose node count (the popcount sum of the
previous level's masks, checked) would push the total past `MAX_TILE_NODES`; running out of bytes
mid-level; any bytes left after the last level. All sizes use checked arithmetic.
A decoded tile's `depth_limit()` is the depth written; edits are for built tiles only.

## Mood layer (version 2)

A tile with char on its blocks also carries a sparse list of patch levels beside the tree
(char-decay-and-far-state.md, decision 4). The tree is unchanged, so a tile with no char is written
exactly as above, with version 1.

A **patch** is an 8 x 8 block column of the tile: 128 x 128 patches, index `z / 8 * 128 + x / 8` for
an offset `(x, z)` inside the tile (`MoodLayer::patch_of`). A tile whose tree is not empty and whose layer
is not empty is written as version 2: the version 1 bytes with the first byte `2`, then, after the last
level:

```
varint  count                  patches listed, 1 to 16384
count x ( varint step, u8 level )
```

The first `step` is the patch index; each later one is the gap to the patch before, minus one, so the
index rises and repeats nothing. `level` is 1 to 3: thirds of the `Char` state's value (0 for none, 1 to 85
is 1, 86 to 170 is 2, above is 3; `MoodLayer::level_of_char`, the same thirds the mesher reads).

**Decode** accepts versions 1 and 2. A version 2 tile is refused when it has no nodes, when its count is 0
or past 16384, when an index runs past 16383, when a level is 0 or above 3, and when any byte follows the
last entry. The count is checked before anything is allocated. Version 1 still refuses trailing bytes.

## Server: keeping and sending far tiles (`bins/vox-server/src/far.rs`)

Protocol 12 already has `ToServer::View { centre, radius, rings, budget_kbps }` and
`ToClient::FarTile { key, depth, bytes }` (`far_tile_ok` checks size and depth <= 12; the octree
decoder is stricter: depth <= 9, node cap). The server's part:

- **Classes.** `Config::far_classes: octree::Classes` (default `all_solid()`); `main.rs` of
  `vox-server` and `vox-host` set it with `Classes::from_blocks_json` from the blocks file text.
  Trees are built in server block ids; `block_kinds` for decode is `palette.len()`.
- **`FarField`** (one per world): `HashMap<TileKey, Held>`, `Held { tile: Tile, version: u32,
  changed_at: Option<f64>, wire: HashMap<u8 depth, (u32 version, Vec<u8>)> }`. Built **lazily**
  by `ensure(key, world_chunks, chunk_y, classes)` the first time a player wants it
  (`Tile::build` with the world's chunk lookup and the world's chunk y range). `edit(cell, get,
  classes, now)`: if that cell's tile is held, `update_cell`, `version += 1`, `changed_at =
  Some(now)` if it was None, and the wire cache is cleared. `clear()` forgets everything (after a
  snapshot restore). `bytes(key, depth)` encodes (or returns the cached bytes for the current
  version). A tile with `is_empty()` is held but never sent (no message for empty air).
  At most `MAX_HELD_TILES = 256` tiles are held; past that the farthest-unused is evicted (tiles
  are rebuilt on demand; keep it simple: evict the one whose last use is oldest).
- **What a player wants** (`FarInterest::set_view(view, limits, bounds)`): the horizontal
  distance from the view's centre chunk (in blocks, to the nearest point of the tile's box;
  tiles are cubes, but only the world's y range matters, so use x and z only) gives a ring level
  `L = 1 + floor(log2(d / R_b))` for `d >= R_b` and `L = 1` for `d < R_b`, where `R_b = radius *
  32` blocks; wanted when `L <= rings` (rings clamped to the world's limit). Its depth is
  `10 - L` (L=1 -> 9, L=2 -> 8 ... never below 1). Tiles with no blocks in the world are skipped
  after `ensure`. Nearest first.
- **Sending**: `FarInterest` keeps `sent: HashMap<TileKey, (u8 depth, u32 version)>`. A tile is due
  when not sent, or sent at a coarser depth than now wanted, or held at an older version and
  `now - changed_at >= REBUILD_EVERY` (3.0 s). Paced by its own token bucket at one quarter of
  the view's budget (at least 16 kbps) with one second of burst; at least one tile goes when the
  bucket is not in debt. A tile whose bytes exceed `MAX_MESSAGE` at the wanted depth is sent at
  the deepest depth that fits (encode at lower depths until it does; skip it if depth 1 does not
  fit). Tiles past the ring range and two tiles more are forgotten (a later view may resend).
- **Not for clients without a View** (they get every chunk and no far tiles), and watchers get
  far tiles only with their own View, same as chunks.
- **Cost bounds**: building a tile is bounded by 32 x 32 x (world height in chunks) chunk
  lookups; `ensure` is called at most 1 time per tick (spread the rest over ticks).
