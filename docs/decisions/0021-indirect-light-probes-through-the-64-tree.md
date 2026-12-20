# ADR 0021: Indirect light from probes traced through the 64-tree; the light field stays the baseline; Solari not now

- **Status:** archived (2026-12-19): moved out of the mainline engine with the far march and the
  64-tree's GPU use, as a research track ([ADR 0024](0024-planet-scale.md) decision 9)
- **Date:** 2026-12-07
- **Decider:** the owner
- **Builds on:** [light.md](../design/light.md) part 2 (sky light and block light, shipped in 0.5.0);
  [tree64.md](../design/tree64.md) and [far-march-pass.md](../design/far-march-pass.md) (the GPU
  64-tree and its march); [far-field-octree.md](../design/far-field-octree.md) (where the tree's
  tiles come from)
- **Amends:** [teardown-look-and-light.md](../design/teardown-look-and-light.md) §5 (Tier 3): the
  bounce comes from a probe field, not a per-pixel near-field cone trace

## Context

The owner asked which realtime global illumination fits Vox in Bevy, and accepted this order:
cheap propagated light everywhere first, then a bounce traced through our own voxel data, and
Bevy's ray-traced lighting (Solari) last. This record pins that down against the tree as it
stands.

What exists today:

- **The light field is built** (light.md part 2, 0.5.0): sky and block light, 0 to 15 per cell,
  computed by the server, sent beside chunks, and meshed into a third `u32` per vertex
  (`ATTRIBUTE_BLOCK_LIGHT`, a 24-byte vertex). The shader applies `max(sky * daylight, block)`.
  It costs +1.02 ms of frame on the Radeon 890M iGPU (light.md §2.7). With the per-vertex corner
  shading (`pack_face`, 8 bits), that is classic block-game light: caves are dark and lamps
  matter, but **nothing bounces**. A red wall does not tint the floor, and a sunlit floor does not
  light the ceiling.
- **The 64-tree is on the GPU** (`vox_core::tree64`, `far_tree.rs`, `far_march.wgsl`): 0.5 m cells
  in 512 m roots, built on the client from far tiles. It carries a linear-rgb colour per block and
  face, and it has an f32 CPU twin (`Tree64::cast_view`) that the shader's walk is tested against.
  The far march is off by default. It measured 5.4 ms of GPU on the iGPU at `march_m` 1024 and 160
  steps, and it lost to the mesh rings ([far-bench-2026-11-28.md](../design/far-bench-2026-11-28.md)).
- **Far tiles lag edits.** The server sends a changed tile no sooner than `REBUILD_EVERY` (3.0 s)
  after the change, through its own token bucket (far-field-octree.md).
- **The renderer is CPU-bound** on desktop (about 2 ms of GPU in a 14 ms frame). The browser's GPU
  budget is unmeasured. The wasm client is built with Bevy's `webgpu` feature.
- **Bevy 0.20.1's Solari** is still experimental. It needs `EXPERIMENTAL_RAY_QUERY` and bindless
  arrays, which wasm does not have. A `RaytracingMesh3d` must have exactly
  `{POSITION, NORMAL, UV_0, TANGENT}`, `Indices::U32` and `MeshMaterial3d<StandardMaterial>`, and
  Solari replaces shadow maps. Our chunks use the packed vertex and the block material
  (`block.wesl`, texture arrays, mood bits), so none of them qualify.

Forces on the decision:

1. The cost must not follow screen resolution or world size. The browser and the iGPU set the
   floor.
2. Edits must show up in the bounce within a frame or two, not after the 3 s far-tile rebuild.
3. Turned off, it costs nothing. The light field alone must stay correct on every profile.
4. Reuse what is built (the 64-tree, its walk and its CPU twin, the block colours, the light field)
   rather than add a second scene representation.
5. One renderer path for the world's blocks. Two mesh formats per chunk would double the work in
   the place that is already the bottleneck (meshing and upload).

## Decision

1. **The light field stays the baseline on every profile.** Sky light, block light and corner
   shading are the whole of the light on phone and browser, and on desktop when GI is off. Nothing
   below changes the field, the wire or the zone format.
2. **Indirect light comes from a world-space probe field** (in the manner of DDGI, Majercik et al.
   2019). It is centred on the camera and moves with it in probe-sized steps. It has two cascades:
   a fine one near the player and a coarse one beyond it. Each probe stores irradiance in a small
   octahedral map, and a mean and mean-squared distance map that is used for visibility. Probe
   spacing, counts and texel sizes are fixed by the first bead's measurement, inside a GPU budget
   of **32 MB on desktop and 8 MB in the browser**. Those two caps match `tree_mb` and light.md's
   browser threshold.
3. **Probe rays march the 64-tree we already have.** The tree walk in `far_march.wgsl` is factored
   into a shared module, and probe updates and the far march both use it. `cast_view` remains its
   test oracle. At a hit, the radiance is the block's face colour (already in `far_tree`'s colour
   table) times the light reaching it:
   - **phase 1:** sun visibility, from one more short march towards the sun, plus the sky term
     from `SkyLook`. This gives colour bleeding outdoors and in daylit rooms.
   - **phase 2:** block light from the light field, uploaded beside the near roots' leaves as one
     byte per 0.5 m cell (the brightest of its eight blocks). Lamps and fire then bounce.
4. **Updates are amortised.** A fixed number of probes is traced each frame: round-robin, with
   probes near an edit or a newly arrived chunk first. Results blend in with hysteresis. The cost
   is set per profile (`gi_rays` probes × rays a frame). It does not follow resolution or view
   distance.
5. **The near tree is patched on the client.** For roots inside the probe field, the client
   applies its own chunk edits to the tiles it holds with `Tile::update_cell`, which is engine-free
   in `vox-core`. It rebuilds only the affected 64-tree nodes, so the bounce follows an edit
   without waiting for the server's far tile. The server's tile still wins when it arrives.
6. **Shading.** `block.wesl` samples the eight surrounding probes with the normal offset and the
   distance-based (Chebyshev) weighting, and uses that in place of the flat `GlobalAmbientLight`
   fill. Probes whose centre lies in solid cells, found by a lookup in the tree, are switched off
   or nudged out so that quarter-metre walls leak less. The light field is the leak guard: indirect
   light on a face is limited by what the field allows that face. The exact rule is settled with
   screenshots (Open).
7. **Behind a flag, off by default.** A `gi` detail key (`off` | `probes`) and `--gi`, alongside
   `--bevel`. It turns on by default on desktop only after the gate in *Consequences* passes, and
   in the browser only after a browser measurement of its own. It is never on for phones.
8. **Solari is not adopted now.** It is reconsidered as an optional desktop "ultra" setting if any
   of these happens: Solari accepts custom vertex formats or materials; a spike on a discrete card
   shows a second, standard-format mesh path is worth its memory; or the probes fail their gate on
   desktop.

## Options considered

| | Option | Verdict |
| --- | --- | --- |
| A | Light field only (the status quo) | **Kept** as the baseline (1). Not enough alone: no bounce, so lit interiors read flat. |
| B | Probe field traced through the 64-tree | **Chosen** (2-7). Fixed, amortised cost; reuses the tree, its walk, its twin and its colours; works on WebGPU in principle. |
| C | Per-pixel near-field cone trace through the 64-tree, half resolution, alternate frames (Tier 3 as first written) | Rejected for now. Its cost follows resolution, the far march already takes 5.4 ms on the iGPU, and it needs a finer tree than the 0.5 m cells. It would give soft contact shadows, which probes do not (see *Consequences*). |
| D | A separate voxel clipmap (3D textures) with voxel cone tracing | Rejected. It duplicates the scene the 64-tree already holds, costs memory the browser cannot spare, and leaks light through thin walls. |
| E | Bevy Solari (ReSTIR, hardware ray queries) | Not now (8). Desktop only, experimental, and our meshes cannot feed it without a second `StandardMaterial` mesh per chunk. At 64 bytes a vertex beside the 24-byte one, that is roughly three times the sea's 288 MB of vertices again, and the bounces would lose the block material's look. |
| F | 3D radiance cascades | Rejected for now. The Bevy work is 2D, and 3D memory is still a research problem. Worth a look when a sparse 3D form exists. |
| G | Screen-space GI | Rejected as the main technique: it misses everything off screen and shimmers as the camera moves. It could complement B later for small-scale detail. |

## Consequences

- **Good:**
  - Light bounces: colour bleeds off big surfaces, sunlit floors light ceilings, and with phase 2,
    lamps light the room beyond their direct reach.
  - The cost is a fixed per-frame budget, independent of resolution and world size, and zero when
    off.
  - No second scene representation and no second mesh format. The 64-tree earns its keep near the
    player as well as far away.
  - The CPU twin keeps the traced part testable without a GPU.
  - A top-down or isometric camera, if the extraction mode adopts one, narrows the probe volume
    and makes it cheaper still.
- **Costs:**
  - GPU memory for the probe atlases (within the caps in 2) and for the near roots' light bytes
    (phase 2).
  - Client CPU to patch near tiles and rebuild affected nodes on edits. It must stay inside the
    mesh budget (`mesh_budget_ms`: 8 desktop, 5 browser).
  - Light lags by the hysteresis: a lamp's bounce fades in over a few frames.
  - Probe leaks and dark seams at 0.25 m geometry need tuning and screenshots per world.
  - **No soft contact shadows.** Sun shadows stay cascaded shadow maps. A screen-space contact
    shadow is a separate, later option.
- **Gate** (teardown §8, step 3): `VOX_FRAME_LOG` on a discrete card and on the 890M iGPU, with
  mean and p99 inside the desktop budget with `--gi probes` on and unchanged with it off. The
  wasm32 check builds and the shaders validate. The eight worlds of `tools/dev/screenshots.sh`,
  before and after, side by side for the owner.
- **Open:**
  - Probe spacing per cascade, and the octahedral map sizes.
  - The leak-guard rule that combines probe irradiance with the light field (6).
  - Whether phase 2's per-cell light byte should be the max or the mean of a cell's eight blocks.
  - Whether the browser gets probes at all, and at what `gi_rays`.
  - How GI interacts with the far march when both are on (the far field could sample the coarse
    cascade or stay unlit, as light.md §2.7 point 4 already notes).

## Follow-up beads

The engine-free groundwork lands with this record, in `vox_core::probes`: the starting layouts
(`ProbeLayout::desktop`, `::browser`, held to the caps by a test), scrolling cascades with
toroidal atlas slots, octahedral maps, per-frame ray directions, the scheduler (urgent first,
then round-robin), and the phase 1 CPU reference trace through `Tree64::cast_world` with its
irradiance and distance moments. Its tests check an open sky, a sealed room, a sunlit red floor
bleeding upwards, and a roof shading the bounce. Nothing draws it yet.

1. Measure first: a probe atlas at several spacings on the islands and the sea, giving GPU memory
   and update cost per probe on the iGPU. The numbers go into this record.
2. Factor the 64-tree walk out of `far_march.wgsl` into a shared module. The far march is
   unchanged and its tests pass.
3. The near tree patched on the client from local edits (`Tile::update_cell`, node rebuild), with
   a test that an edit shows in `cast_view` the same frame.
4. Probe update pass, phase 1 (sun and sky), round-robin with edit priority and hysteresis.
5. `block.wesl` samples probes in place of the ambient fill, with probe relocation and the leak
   guard. Screenshots.
6. The `gi` detail key, `--gi`, settings and menu entry, off by default.
7. Phase 2: the near roots' light bytes uploaded and used at hits. Screenshots of a lamplit room.
8. The gate run (desktop discrete and iGPU), then a decision on desktop default. Browser
   measurement as its own bead.

## Sources

- Majercik, Guertin, Nowrouzezahrai and McGuire,
  [*Dynamic Diffuse Global Illumination with Ray-Traced Irradiance Fields*](http://jcgt.org/published/0008/02/01/),
  JCGT 8(2), 2019: the probe field, octahedral maps and distance-based visibility.
- Amanatides and Woo, *A Fast Voxel Traversal Algorithm for Ray Tracing*, Eurographics 1987.
- Bevy 0.20 Solari: [`SolariPlugins`](https://docs.rs/bevy/latest/bevy/solari/struct.SolariPlugins.html)
  and [`RaytracingMesh3d`](https://docs.rs/bevy/latest/bevy/solari/scene/struct.RaytracingMesh3d.html)
  (required features, vertex attributes, `StandardMaterial`).
