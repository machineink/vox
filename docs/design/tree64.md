# The 64-tree for the GPU (`vox_core::tree64`)

Contract for `vox-cti.18`. Reasons: [chunk-streaming.md](chunk-streaming.md) §6 and knowledge
`decisions/far-field-octree-and-raymarch`. The far octree ([far-field-octree.md](far-field-octree.md))
is the source; the 64-tree is built from it on the client and read only by the ray-march shader.

## Geometry

A **cell** is a depth-9 octree cell: 2 x 2 x 2 blocks, **0.5 m**. A **root** is a 512 m cube: 1024
cells a side, 2 x 2 x 2 far tiles. Root key `r = tile_key.div_euclid(2)` per axis; a root's first
cell is `r * 1024` (in cells), its first block `r * 2048`.

Levels (`level 0` is the root): node side in cells `1024 >> (2 * level)`: 1024 (512 m), 256 (128 m),
64 (32 m), 16 (8 m), 4 (2 m). A node has 4 x 4 x 4 = 64 children (index `i = x + 4 * (y + 4 * z)`,
x fastest). Children of a level-4 node are cells (leaf values). Octree depths: a level-`L` node of
a tile is the octree node at depth `2L - 1` (level 1 = depth 1 = 128 m ... level 4 = depth 7 = 2 m);
its children are the octree nodes two depths down; the root's children are the depth-1 nodes of its
(up to 8) tiles.

## Node format (16 bytes, four u32)

`[mask_lo, mask_hi, base, block]`

- `mask_lo` / `mask_hi`: bit `i` (`i < 32` in lo, else bit `i - 32` in hi) set when child `i` exists
  (is not air). WGSL has no u64, hence two halves.
- `base`: for levels 0 to 3, the index in `nodes` of the first existing child; child `i` is at
  `base + popcount(mask bits below i)`. For a level-4 node it is the index in `leaves` (in u32 words,
  see below) of the first existing cell's block; the `j`-th existing cell is the u16 at
  half-word `2 * base + j` (low half first).
- `block`: the node's representative block (server block ids, as in the octree), used when a ray
  stops here by footprint. A node with `mask_lo == 0 && mask_hi == 0` and `block != 0` is **solid
  throughout** (a pruned octree node): a hit anywhere inside it is that block.
- Air is never stored: a missing child is air.

`leaves: Vec<u32>`: packed u16 block ids, two per word.

## The buffer (`to_words`)

One `Vec<u32>` for a read-only storage buffer:

```
word 0   magic 0x36345452 ("RT46")
word 1   version = 1
word 2   root_nx   word 3 root_ny   word 4 root_nz        grid size in roots
word 5   origin_x  word 6 origin_y  word 7 origin_z       the grid's first root key (i32 as u32)
word 8   nodes_at  (word offset of the node array)
word 9   leaves_at (word offset of the leaves)
word 10  total words
word 11  node_count
words 12 .. 12 + nx*ny*nz   root grid, index = x + nx*(y + ny*z) (x fastest):
                            node index of that root, or 0xFFFFFFFF for none
then nodes (4 words each, `nodes_at`), then leaves (`leaves_at`).
```
A node index is relative to the node array. Caps: the grid holds at most `MAX_ROOTS = 4096`
entries. Candidates are the roots in a `BOX_ROOTS = 16` box a side (16 x 16 x 16 roots, 8 km)
centred on the camera's root, so the 4096-entry grid is capped by that box, whatever the reach.
Total size is `<= cap_bytes` given by the caller (`Detail::tree_mb`), and never more than
`MAX_CAP_BYTES = 1 GiB`. Building adds roots nearest the camera first and stops when the next root
would pass the cap, reporting how many were left out. A cap below 48 bytes (the header alone)
cannot be honoured: nothing is built, every root with content is counted as left out, and the
empty tree is still 48 bytes.

## API

```rust
pub struct Tree64 { /* roots grid, nodes: Vec<[u32;4]>, leaves: Vec<u32> */ }
impl Tree64 {
    /// Build for the roots within `reach_cells` (cells) of `camera_cell` (in cells), from the
    /// tiles `tile(key)` returns, nearest root first, at most `cap_bytes`. `y_roots` limits the
    /// grid in y (root keys, inclusive range).
    pub fn build<'a>(camera_cell: [i64;3], reach_cells: i64, y_roots: (i32,i32),
                     tile: impl Fn(TileKey) -> Option<&'a Tile>, cap_bytes: usize) -> (Tree64, BuildReport);
    pub fn lookup(&self, cell: [i64;3]) -> u16;            // the block of the smallest node holding a cell, as Tile::lookup but in cells
    pub fn to_words(&self) -> Vec<u32>;
    pub fn byte_size(&self) -> usize;
    pub fn node_count(&self) -> usize;
    pub fn cast(&self, origin: [f64;3], dir: [f64;3], max_t: f64, footprint: f64, max_steps: u32) -> Option<Hit>;
}
pub struct BuildReport { pub roots: usize, pub left_out: usize, pub nodes: usize, pub bytes: usize }
pub struct Hit { pub t: f64, pub block: u16, pub axis: u8 /*0 x,1 y,2 z*/, pub sign: i8, pub level: u8, pub steps: u32 }
```
`cast` works in metres (cell = 0.5 m), world coordinates in metres (a cell `c` spans
`c * 0.5 .. c * 0.5 + 0.5`). `footprint` is metres per metre of distance (pixel angle x
footprint_px): a node is accepted without descending when `node_side_m <= t * footprint` (0 =
always descend to cells). A node with `block == 0` is sparse (fewer than 4 of its 8 children are
solid), so it is never accepted by footprint: the walk descends. Ray, per node: clip to the node
cube, DDA over its 4 x 4 x 4 children, skipping children whose mask bit is clear, descending into
an existing child; a solid-throughout node or an accepted node is a hit at its entry point with the
entry face's axis and sign. A solid-throughout root (mask 0, block != 0) is a hit at the grid's
entry into it.
`Hit.level` is the level that gave the block: 0 for a solid root, 1 to 4 for a node the walk
stopped at (its level), and 5 for a 0.5 m cell. `max_steps` counts DDA steps over all levels;
running out returns None.

## The shader-shaped march (`Tree64::cast_view`, f32)

Review (sonnet and the opus oracle, 2026-11-28) asked for the CPU reference to be the shader's
exact twin: f32, root-local, a minimal stack, no infinities, an exclusion for the full-detail
chunks, and no hit on air. `cast_view` is that; `cast` (f64, world metres) becomes a thin wrapper
that splits its origin into a root and an in-root part and calls it.

```rust
pub struct MarchView {
    pub cam_root: [i32; 3],        // the root key (512 m cube) holding the camera
    pub cam_in_root: [f32; 3],     // camera position inside that root, metres, 0..512
    pub t_min: f32,                // skip hits nearer than this (metres): the handover start
    pub max_t: f32,                // farthest hit, metres
    pub footprint: f32,            // metres per metre of distance; 0 = always descend
    pub max_steps: u32,            // DDA steps over all levels (the shader also caps at 256)
    pub exclude: bool,             // true: chunks inside the server's sphere are air to the march
    pub cam_chunk: [i32; 3],       // the view's centre chunk (absolute chunk key, 8 m chunks)
    pub radius2: i64,              // r * r, r = the view radius in chunks
}
pub fn cast_view(&self, v: &MarchView, dir: [f32; 3]) -> Option<Hit>   // dir need not be unit
```
`Hit.t` is the distance from the camera in metres (f32 widened to f64 in `Hit`).

**Frames.** Coordinates are root-local in f32. For a root with key `r`, the origin is
`(cam_root - r) * 512 + cam_in_root` per axis; every lattice plane is then an exact multiple of 0.5
m below 1024 m, so parent and child maths agree exactly. `t` is shared across roots (a distance).
A fixed stack of 6 frames (root + levels 1 to 4); a frame holds `(node words, level, lo: root-local
metres, child index at, virtual: Option<block>)`; the DDA state (`tmax`, `tdelta`, `step`) is
REBUILT from `(lo, side, at, origin, dir)` when a frame is entered or popped, not stored.

**No infinities.** `|d| < 1e-12` on an axis is replaced by `1e-12` (with its sign) so `tdelta` and
`tmax` stay finite (large). `tmax` comparisons use only `<`. The entry face of a child is the axis
just stepped (carried), and for the first child of a frame the face the parent was entered through;
the camera's own cell uses the largest entry-slab axis.

**Hits.** A node is a hit when: it is a cell (a level-4 child) with a set bit; or it is
solid-throughout (`mask == 0`, `block != 0`) and not excluded (below); or the footprint accepts it
(`child_side <= t * footprint`, `footprint > 0`) AND its representative `block != 0` AND it is not
excluded. **A node with `block == 0` is never a footprint hit: descend.** A solid-throughout ROOT
(mask 0, block != 0) is a hit at its entry. `t < t_min` cells are skipped as air.

**Exclusion (`exclude == true`).** Chunks (8 m = a level-3 node, aligned) with
`dist2(chunk, cam_chunk) <= radius2` are air. A level-3 child (child of a level-2 node) whose chunk
is inside is skipped. A child of level 0 to 2 (side 512, 128, 32 m) whose chunk box touches the
sphere (min chunk-distance2 to the box `<= radius2`) is neither a solid hit nor a footprint hit:
if solid-throughout it is pushed as a **virtual frame** (all 64 children exist, each solid
throughout with the same block; level-4 children are cells of that block); if it has children it
is descended normally. A virtual frame at level 3 is the chunk test again. Absolute chunk of a
point: `floor((root*512 + p) / 8)`.

**Bounds.** The inner loop is `for it in 0..512` independent of `steps` (NaN-safe); `steps`
counts as in `cast`; running out returns None.
