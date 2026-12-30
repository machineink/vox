# The render hot path: what it costs and where it will not scale

Measured and read on 2026-11-27 for the far-field work (bead `vox-cti.22`; plan in
[chunk-streaming.md](chunk-streaming.md), decision in knowledge `decisions/far-field-octree-and-raymarch`).
The numbers below come from `cargo run --release -p vox-world --example mesh_profile` (all levels, one
thread, release build, on the machine this was written on; run it on yours). GPU frame times are not in this note: they are taken by the harness bead
`vox-cti.24`.

## The path, in the order a block takes

1. A chunk arrives or an edit lands: `WorldClient::mark` puts the chunk and its edge neighbours
   in `dirty` (`client/mod.rs`, `client/receive.rs`).
2. `client/chunks.rs::remesh` runs each frame: it copies `dirty` into a `Vec`, sorts it by
   distance to the camera, then meshes chunks until `Detail::mesh_budget_ms` is spent (at least
   one).
3. `spawn_chunk` copies the chunk and a one-block border (34^3 = 39,304 `u16`), remaps every
   server id to a local id (`w.local`), collects `(IVec3, u16)` for every non-air block, and calls
   `blocks::mesh_cells(.., merge = true)`.
4. `mesh_cells` returns four parts: opaque (merged, packed 20-byte vertex), glass, water and
   flame (not merged, 64-byte vertex). Each becomes a `Mesh` asset and a child entity of a
   `ChunkMesh` entity.
5. Bevy draws one call per chunk part, into the main pass and, for the solid, glass and flame
   parts (water is `NotShadowCaster`), into every shadow cascade the chunk reaches. `DistanceFog` and the sky come from `outdoors.rs`; the fog volume bakes 4 rows a frame (only while volumetric fog is on).

## Measured: meshing

The example runs the client's three stages per chunk: copy a padded 34^3 grid, remap and gather
cells, `mesh_cells` reading the grid, then convert to meshes (it first overstated `mesh_cells`
by reading the world through a hash map; fixed after review). Three runs on a quiet machine
agreed to within 3 %. MB below means 2^20 bytes.

| level | non-empty chunks | blocks (M) | mean ms/chunk | p95 | max | whole level |
| --- | --- | --- | --- | --- | --- | --- |
| sea | 2,179 | 34.0 | 0.80 | 1.3 | 2.9 to 3.5 | 1.75 s |
| islands | 716 | 3.2 | 0.47 | 1.4 | 1.7 to 3.2 | 0.34 s |
| void | 124 | 0.13 | 0.20 | 0.4 | 0.9 | 0.03 s |

Where the time goes (summed over all chunks):

| level | copy + remap + gather | `mesh_cells` | mesh conversion |
| --- | --- | --- | --- |
| sea | 12 % (213 ms) | **87 %** (1,520 ms) | 0.8 % |
| islands | 18 % (62 ms) | **76 %** (250 ms) | 6 % |
| void | 35 % (9 ms) | 64 % (16 ms) | 0.8 % |

Geometry, whole level:

| level | opaque faces | water faces | vertices | vertex MB | index MB | chunk parts with faces |
| --- | --- | --- | --- | --- | --- | --- |
| sea | 231,758 | **1,107,090** | 5.36 M | **288** | 31 | 3,215 |
| islands | 363,733 | 0 | 1.48 M | 29 | 8.5 | 808 |
| void | 3,134 | 40 | 12.7 k | 0.2 | 0.1 | 126 |

So:

- **Meshing is cheap in total and mostly `mesh_cells`.** At the desktop budget (8 ms) the sea
  fills in at about 10 chunks a frame, so about 220 frames (under 4 s at 60 fps); at the
  browser's 5 ms about 6 a frame, if wasm were as fast (it is not; unmeasured). The cost grows
  with surface area, so it is the number of chunks, not blocks, that decides.
- **Water dominates the sea's memory.** Water faces are never merged and use the 64-byte
  vertex: 256 bytes a face and 4.8 times as many faces as the opaque part. That is 288 MB of
  vertices for one world, and the non-opaque parts keep a CPU copy too
  (`RenderAssetUsages::MAIN_WORLD`).
- **The cell list is large**: 16 bytes a block, up to 485 KB for one chunk and 519 MB summed
  over the sea, allocated and freed chunk by chunk.
- **Meshes, assets and entities follow the loaded chunk count at any distance.** Nothing cuts
  off chunks beyond a view radius, so the sea keeps 2,179 chunk entities and 3,215 mesh parts.
  Draw calls are frustum-culled (opaque parts carry a hand-set `Aabb`, the others get Bevy's),
  but memory and per-frame entity work are not. `vox-cti.26` handles this for the far field.

## Read, not measured

- `remesh` rebuilds a `Vec` from the `HashSet` and sorts all dirty keys every frame while any
  are dirty: O(n log n) per frame with n up to the loaded chunks plus their empty neighbours
  (`receive.rs` marks all six face neighbours of every arriving chunk), though the loop stops
  after the budget.
- `spawn_chunk` remaps all 39,304 cells of a chunk through `w.local` (a `Vec` index, cheap) and
  then loops all 39,304 again to gather cells; the example measures this stage as 12 to 35 % of
  the total, so it is worth folding into one loop, but it is not the main cost.
- The merge step in `mesh_cells` keeps `HashMap<(face, slice), HashMap<(u, v), ..>>`: many small
  allocations and hashes per chunk. This is the likely reason it is 90 % of the time.
- Opaque chunks carry a hand-set `Aabb` so their data can live on the GPU only; glass, water and
  flame keep a CPU copy so Bevy can compute theirs.
- The sky dome is an opaque, depth-writing sphere of radius 450 m. Anything drawn beyond 450 m
  with a depth test fails against it: the far-field pass needs it moved to depth 0 (`vox-cti.25`).
- Bevy's `DistanceFog` is evaluated inside each material shader, not as a post-process, so any new
  pass has to reproduce it.
- Fog volume baking is already spread out (4 rows a frame; the code comment says about 0.6 ms,
  not re-measured here); it is not a hot spot.
- Shader cost (`block.wesl`, `water.wesl`, `sky.wesl`) and GPU frame time are not measured here;
  `vox-cti.24` takes them with `RenderDiagnosticsPlugin` on the local GPU.

## Follow-ups filed (none blocks the far field)

| bead | what | evidence |
| --- | --- | --- |
| `vox-cti.28` | Pack and merge water faces; drop the CPU copy of water, glass and flame meshes | 1.1 M water faces, 288 MB vertices in the sea |
| `vox-cti.29` | Replace the `(IVec3, u16)` cell list and nested hash maps in `mesh_cells` (binary greedy meshing, see `vox-cti.15`) | 64 to 87 % of meshing time; 519 MB of cells in the sea |
| `vox-cti.30` | Fewer entities and mesh parts: merge far chunks, or one multi-chunk mesh per column | 3,215 mesh parts and 2,179 chunk entities in the sea |
| `vox-cti.31` | `remesh`: keep a priority queue instead of sorting all dirty keys every frame | read from `chunks.rs` |
| `vox-cti.32` | Fold the remap and the cell gather into the copy loop | copy+remap+gather is 12 to 35 % of the per-chunk time |
| `vox-cti.33` | Far pass: read depth for early-out, and a half-resolution march with a depth upsample | a design note from the opus oracle review (knowledge `decisions/far-field-octree-and-raymarch`) |
| `vox-cti.34` | Far pass: per-root slab uploads with dirty ranges instead of one big buffer | the same oracle review |

Reproduce: `MESH_PROFILE_LEVELS=sea,islands,void cargo run --release -p vox-world --example mesh_profile`.
