# Loading a world: measured and made faster (2026-12-07)

Why a fast desktop took most of a minute to load the planet's landing tile, and what changed. The
numbers are from one machine: AMD Ryzen 7 9800X3D (8 cores, 16 threads), NVIDIA RTX 5080, 32 GB,
Windows 11, Vulkan. They come from `vox-host --world home@7781` and `vox-client` on the same machine,
standing at the landing spot of tile `atlas-home-39-154`, desktop profile (128 m of full detail, three
far rings), with a temporary per-second log (the remesh queue, jobs, light and far rings; not kept).

## What was slow

The GPU was never the limit: the main opaque pass took 1.0 to 1.4 ms a frame, loading or not. The
time went here:

1. **Buried rock was meshed.** The view is a sphere of 16 chunks, so it reaches 128 m into the ground.
   76% of all mesh calls made no face at all, and each cost as much as a surface chunk (about 1.2 ms),
   because the mesher looks at every cell's six neighbours.
2. **Meshing was on one thread**, inside an 8 ms budget a frame, and the far rings had a second 8 ms
   budget on the same thread: 300 to 370 chunks a second, and 40 to 50 frames a second while loading.
3. **The server paced chunks on a wrong guess.** A chunk not yet encoded counted as 2 KB; a chunk of one
   block throughout encodes to a few bytes. The 750 KB/s chunk share became 370 chunks a second, and
   the 8,957 chunks of the view took 23 s to arrive on localhost. Light and state messages were not
   counted at all.
4. **Chunks were meshed again and again**: each arrival marked its six neighbours, and each chunk's
   light arrived later and marked it again, buried rock included (1.5 to 1.8 meshes a chunk).
5. **Two far-tile builds at once per process**, each about 7 s of CPU for a 256 m column.
6. Smaller: chunks dropped past the view kept their meshes until the queue (nearest first) reached
   them, last; a face on a chunk's edge read the light of the wrong cell (its own chunk's, wrapped).

## What changed

- **Mesh jobs** (`crates/vox-world/src/client/chunks.rs`, `jobs.rs`). A chunk's mesh is made from a
  copy of what it reads (`ChunkJob`: the chunks round it via `vox_core::predict::View::region`, its
  states, its own and its six neighbours' light, the planet): on the async compute threads on the
  desktop, in place within the budget in the browser. The frame only takes the copy and uploads.
  A test checks a job meshes exactly what reading the world directly meshes.
- **Sealed chunks are skipped**: a chunk whose blocks, and the blocks against its sides, are all
  opaque full cubes (`MeshTables::seals`) has no face, and is not meshed.
- **Remeshing only where faces can change**: a chunk's light, or a neighbour's arrival, remeshes the
  chunks that have faces (or a job running); a neighbour only when the light on the shared side changed.
- **Far rings as jobs** too (`far_rings.rs`, tiles shared as `Arc` through `rings::TileSet`), and one
  main-thread budget for both kinds of mesh (`MeshBudget`).
- **Meshing order follows the camera**: chunks behind the heading wait as if twice as far.
- **The client takes a burst of messages over several frames** (the meshing budget), not in one.
- **The client's async compute threads**: half the threads, at most twelve (Bevy's default is four).
- **Server pacing** (`bins/vox-server/src/world.rs`, `interest.rs`): a uniform chunk counts as 8 bytes,
  what was really sent (chunk, light, states) is charged after, and a view takes at most 512 chunks a
  tick and never more than the connection's queue has room for.
- **Far builds at once**: half the machine's threads, two to eight (`VOX_FAR_BUILDS` overrides).
- **A `high` detail profile** (`--detail high`: 192 m of full detail, 1.5 km of far field, 4 MB/s)
  and **`--view-radius` / `--view-rings`** on the servers; `tools/dev/play-local.sh` grants 256 m.
  Public worlds keep 128 m.

## After

Same machine, same spot (seconds from the world being ready):

| | before | after |
| --- | --- | --- |
| all 8,957 chunks arrived | 23 s | 3 s |
| full detail meshed | 43 s | 5 s |
| far rings meshed | 48 s (100 s first visit) | 9 s |
| frames a second while loading | 40 to 50 | 74 to 280 |
| meshes a chunk | 1.8 | 1.1 (2,046 of the 8,957 have faces) |
| running at 6 m/s: chunks waiting | grew to 4,800 in 14 s | 0 |
| running at 6 m/s: frame median / p95 | 21.4 / 30.1 ms | 5.5 / 14.9 ms |

With `--detail high` against a world granting 256 m: about 17,500 chunks in reach, full detail meshed
in 13 s and the far rings in about 20 s, 92 frames a second or more while loading.

## Still to do

- The light pass lights about 150 to 200 chunks a second (one thread per world, 32 chunks fed a tick),
  so a view's light settles about a minute after its blocks. Each lit chunk with faces is remeshed.
- Near a planet tile's edge the ground past it is made on the world thread, 4 ms a tick
  (`BORROWED_PER_TICK`): about 45 chunks a second, which a fast walk outruns.
- The far rings remesh a few thousand ring chunks a second while you move (each chunk crossing replans).
- The server could send what is in front of the player first too; the view has no heading on the wire.
- The mesher itself: about 1.2 ms for a surface chunk. `binary-greedy-mesher-2026-12.md` is the next step.
- One run of the first visit saw the client reconnect once, about 20 s in; four more runs did not.
