# Audit, 2026-12-19: the engine, the renderer, and the road to a top-down MORPG

- **Status:** analysis and recommendations. Nothing here is decided or built. The owner's decisions
  are flagged in section 5.10.
- **Branch:** `main` at `c9a8c530` (workspace version 0.8.5, Bevy 0.20.1).
- **Follows:** [audit-2026-12-05.md](audit-2026-12-05.md) (the engine, the look and vox.pet).
- **Question asked:** is this engine a good base for an action MORPG / MUD with a top-down or
  orbit camera and player-made areas, in the browser and on the desktop? Where does the frame go,
  and what must be built?

## 0. Summary

**Verdict.** The engine is a good base for the MUD half (rules, data-driven NPCs, laws, scripts,
the directory), a partial base for the MORPG half (no combat, no inventory panel, no quests), and
a weak base for many players in one place (every pose goes to every player). The renderer does
not need replacing or a Bevy upgrade. It draws a first-person, see-to-the-horizon world, and the
top-down camera that already exists never uses that work. Switching the engine to what the
camera can see is mostly small changes, and the first few are measured.

How the numbers are tagged in this document:

- **measured**: this audit, 2026-12-19, on one machine: a Radeon 890M iGPU, release build,
  1280x720, one run each (section 4). Constants and caps read from code carry the `path:line`
  and no tag.
- **measured-in-repo**: a number from an earlier document or code comment in this repository.
- **estimated**: arithmetic or judgement. Not run. Browser (wasm) numbers are all estimated:
  nothing was timed in a browser.

The seven findings that matter most:

1. **The default camera is first person** (`crates/vox-world/src/client/mod.rs:577`,
   `cam_mode: CamMode::First`). The comment "Diablo camera (the default)" at
   `client/controls.rs:156` is stale. The Diablo camera exists and works (zoom 4 to 45 m, tilt 38
   to 62 degrees). For the new product make it the default.
2. **On the planet, the far rings dominate a frame the camera cannot see them in.** Home,
   Diablo zoom 13, High: 28.1 ms with rings, 14.0 ms with `VOX_FAR_FAR=0` (**measured**); the
   timed main opaque GPU pass falls from 11.6 ms to 2.1 ms. The client sets no projection, so
   Bevy's 1000 m far plane holds. A far plane fitted to the zoom is a cheap fix; that it works
   by culling the rings is an **inference**, not yet tested. On hand-built levels (islands, sea,
   town, yard) the rings cost 0 to 0.6 ms, so this is a planet problem.
3. **Shadows plus post-processing are about half the frame on the iGPU.** High against Low:
   islands 16.5 -> 7.6 ms, sea 17.7 -> 8.0, town 8.5 -> 4.0, yard 7.7 -> 4.7 (**measured**).
   No CPU thread is saturated (render thread 36 %, main 18 %: **measured**). Resized windows
   settle the split (**measured**, islands, Diablo 13, `VOX_SCREENSHOT_SIZE` because measurement
   mode ignores `--render-scale`, `bins/vox-client/src/lib.rs:287-289`): High 29.3 ms at
   1920x1080 against 9.5 ms at 320x240; Low 11.3 against 5.3 ms. At 1080p High costs 18 ms more
   than Low, of which 0.7 ms is the main opaque pass: about 14 ms is **per-pixel** work outside the
   timed passes (4x MSAA targets and resolve, HDR, bloom, depth of field, grade, volumetric fog at
   High) and about 4 ms is resolution-independent (the three 2048-pixel cascades,
   `outdoors.rs:1981-1991`, are the likely part). The frame is **GPU-bound** on this iGPU; the
   repo's "CPU-bound, GPU nearly idle" premise holds only for the main opaque pass. The earlier
   render-scale rows were invalid and are not used.
4. **The frame log cannot say where the GPU time goes.** It times three passes
   (`bins/vox-client/src/measure.rs:392-394`, `perf.rs:33`). Add shadow, post and env-map
   columns first (item 1 of section 7): every later claim about shadows and post rests on it.
5. **The shared-material churn is a cheap fix, not the top bottleneck.** The cloud-shadow drift
   rewrites the one block material about 17 times a second (`outdoors.rs:2618-2636`), and Bevy
   0.20.1 re-extracts and re-specialises every mesh that uses it. The A/B showed nothing: town
   8.46 against 8.00 ms with the drift off, and the Home difference (28.1 against 30.8 ms) is
   smaller than that world's own drift in light between runs (**measured**). Fix it because it
   is small and right, not because it is first.
6. **Characters will be the wall once the far field is gone.** Each is 39 to 44 separate meshes
   with no skin, about 25 of them face and hand variants "hidden" by a zero scale and still
   submitted (`pose.rs:320-323`). Fifty players in view are about 2,000 mesh entities. Not
   measured; estimated at 4 to 8 ms a frame on a desktop. Near-size trees are also heavy: a
   full-grown oak is 123,166 quads on average (**measured**, a count, not a time).
7. **The server is the capacity risk.** `ToServer::Pose` is broadcast to every other player and
   every watcher with no interest filter (`bins/vox-server/src/world/message.rs:312`), 30 times a
   second per client, on a world thread that also runs weather, light, water, fire, scripts and
   agents in one 100 ms tick. AGENTS.md puts a world at 25 to 40 players. No load tool exists.
   Build the bot load test before anything depends on a population.

**Recommended order** (full list in section 7):

1. Measure: frame-log columns, a committed top-down bench, a bot load tester (items 1 to 3).
2. Cheap wins for the top-down camera: far plane fitted to the zoom, Diablo as the default, a
   top-down profile (rings off, dome hidden, no depth of field), cascades fitted to the zoom,
   the environment map filtered once, the post stack by tier, the material rewrites (items 4
   to 10). Expected on the planet: 28 ms toward 14 ms and below (measured for the rings; the
   rest estimated until item 1 lands).
3. Cheaper blocks and characters: shader by level, no job for a faceless chunk, hide face
   parts instead of shrinking them, the pose interest filter (items 11 to 14).
4. A column-shaped view (a protocol bump: owner's decision), plants, mesher, one mesh per
   character (items 15 to 21).
5. The MORPG core, in the gap analysis's order: combat, items, quests, authoring, a tick
   governor (items 22 to 28).
6. Freeze the orbit fall and the planet's far field for this product (section 6.7), pending the
   owner.

## 1. Scope and method

- **Commit:** `c9a8c530` on `main`. Release build on Linux (CachyOS), 24 threads, 55 GB RAM.
- **Who did what.**
  - `claude-fable-5-2` (the near-field rendering co-analyst) read the block path, characters,
    plants and shaders, and counted plant quads and glTF nodes with a scratch crate outside the
    repo. It produced work items W1 to W15.
  - `fable` (the far-field co-analyst) read the far field, sky, clouds, shadows, post
    processing, quality tiers and the frame log. It produced work items 1 to 15 (cited here as
    "far 1" to "far 15").
  - A `sonnet` gap analyst read the entity, combat, item, quest, authoring and server-capacity
    code against the MORPG / MUD target and wrote a phased roadmap and 15 work items (cited as
    "gaps 1" to "gaps 15").
  - The lead built and ran the real client in measurement mode on the Radeon 890M (section 4).
    **Those numbers override the analysts' estimates.**
  - This report was assembled by a `sonnet` run from the four notes, the measurements, and
    spot checks of the citations (list in section 8.3).
- **Corrections the lead made to the notes, applied here.**
  1. The gap note said the Diablo camera is the default. It is not (finding 1).
  2. The near-field note ranked the material churn as the top suspect. The measurement does not
     support it (finding 5).
  3. The wire `PROTOCOL` is 21 in code (`crates/vox-core/src/wire.rs:75`); AGENTS.md says 20.
- **What was not done.** No browser or wasm timing. No Tracy capture. No per-pass GPU split
  (the frame log lacks the columns). No run with many characters on screen. No server tick
  under N players (no tool). Every run was done once, with no repeats. Nothing was built or
  changed in the repo except this file. `knowledge/` was not read (AGENTS.md rule).

## 2. Architecture overview as it stands

Workspace version 0.8.5, edition 2024, Bevy 0.20.1 (`Cargo.toml:10-11,35`). Members `bins/*` and
`crates/*`; `bins/vox-launcher` is its own workspace (`Cargo.toml:4-6`). About 313,000 lines of
Rust. Line counts are **measured** (`wc -l` over `*.rs` for this audit).

### 2.1 Crates

| Crate | Files | Lines | Role |
| --- | --- | --- | --- |
| `crates/vox-core` | 134 | 65,459 | engine-free rules, wire, world, planet, octree and 64-tree |
| `crates/vox-world` | 117 | 63,157 | Bevy world rendering, client, HUD, input, voice |
| `crates/vox-art` | 25 | 7,281 | voxel art, recipes, plant growth |
| `crates/vox-format` | 15 | 7,258 | zones, regions, snapshots |
| `crates/vox-dist` | 10 | 5,299 | the launcher's downloads |
| `crates/vox-support` | 10 | 4,186 | support bundles |
| `crates/vox-voice` | 13 | 3,623 | voice codec and analysis |
| `crates/vox-graph` | 8 | 1,446 | the world graph |
| `crates/vox-settings` | 1 | 721 | settings files |
| `crates/vox-oauth` | 2 | 583 | OAuth token checks |
| `crates/vox-link` | 1 | 315 | a WebSocket kept open on its own thread |
| `bins/vox-server` | 169 | 69,353 | one world server |
| `bins/vox-directory` | 70 | 25,878 | accounts, economy, workspaces, releases |
| `bins/vox-stream` | 65 | 21,936 | Vox Stream avatar app |
| `bins/vox-launcher` | 21 | 13,417 | Tauri launcher (separate workspace) |
| `bins/vox-client` | 35 | 13,026 | the player client |
| `bins/vox-host` | 15 | 3,993 | many worlds in one process |
| `bins/vox-mcp` | 8 | 1,685 | the MCP server |
| `bins/vox-pack` | 1 | 1,538 | pack tool |
| `bins/vox-relay` | 3 | 1,119 | show relay |
| `bins/vox-convert` | 5 | 817 | level converter |
| `bins/vox-props` | 3 | 450 | prop builder |

The dependency direction in AGENTS.md holds: Bevy appears only in `vox-world`, `vox-client` and
`vox-stream`. The heavy centre is `vox-core`, `vox-world` and `vox-server` at 63,000 to 69,000
lines each. Files over 1,200 lines (the CI ratchet in
[modularization.md](modularization.md)) include `blocks.rs` (3,940), `outdoors.rs` (2,654),
`client/mod.rs` (2,339), `materials.rs` (1,770). Whether an allowlist exempts them was not
checked.

### 2.2 The client's schedule

Entry is `bins/vox-client/src/lib.rs`; `DefaultPlugins` at `:337-356`. Material plugins for
`BlockMaterial`, `WaterMaterial`, `FlameMaterial`, `SkyMaterial`, `FloorMaterial`,
`RainMaterial` and `PortalMaterial` at `:358-366`. Then the far-march plugin, voice, HUD, wheel,
menu, props, fluid, biomes, plants, fire, icicles, ambience, works sound (`:367`), agents,
looks, talk, cover, wildlife, ghosts (`:369-377`).

| Schedule | Systems | Where |
| --- | --- | --- |
| Startup | `blocks::setup`, `setup` | `lib.rs:417` |
| Update | pack swaps and fetches, UI faces | `:419` |
| Update, one `.chain()` | `load_me, walk, world::receive, world::attach, world::controls, world::remesh, world::far_rings, world::hide_far_chunks, world::hud, world::arrival_veil` | `:420-423` |
| Update, after `controls` | `world::camera`, `world::weather` | `:424` |
| Update, chained after `camera` | `outdoors::update`, `weather_look`, `relief_to_blocks` | `:425` |
| Update | `portals::update` (after camera and receive); `dress`, `pose::load_remotes`, `report`, `fit_ui_scale` (unordered) | `:426-427` |
| PostUpdate, before transform propagation | `world::send_pose`, `world::apply_others` (chained) | `:428-431` |

There is no `FixedUpdate`. The first chain is single-threaded in effect, because almost every
system takes the one `WorldClient` resource (`client/mod.rs:229-490`). Meshing runs as jobs on
the async compute pool (`client/jobs.rs`, `chunks.rs`) under one shared `MeshBudget`. Each
plugin in `vox-world` registers its own systems; they were not all enumerated.

### 2.3 The server's world thread

- One dedicated OS thread per world (`bins/vox-server/src/lib.rs:747-750`) runs
  `state.run(rx, stats)`. Its input is one `mpsc::channel(4096)` of `Event`s (`:744`).
- A tokio task sends `Event::Tick` every **100 ms** into the same channel (`lib.rs:752-759`):
  10 Hz. Fire and the sim have their own 500 ms step inside `sim_step` (`sim.rs:20`).
- The loop is `while let Some(ev) = rx.blocking_recv()` (`bins/vox-server/src/world.rs:130-132`).
  Connections (tokio tasks in `connection.rs`) send join, message, watch, promote, leave,
  ticket, editor, portal, far-built, border, ghosts, wants, air events.
- A tick (`world.rs:143-217`) runs: border edits, air and ghost export, ghost expiry, the weather
  step and its keyframes, a save if 3 s have passed (`lib.rs:361`), then `build_step`,
  `light_step`, `sim_step`, `script_step`, `agent_step`, `agent_send`, `talk_check`,
  `owner_step`, `light_drain`, `light_send_step`, `broadcast_states`, `stream_step`,
  `limbo_step`, health, the door checks, resume, send_plan, refunds, and stats every 10 s.
- Per-tick budgets are in `world/consts.rs`: `CHUNKS_PER_TICK = 512` (`:152`),
  `BUILD_PER_TICK = 4,096` (`:174`), `STATE_PER_TICK = 2,048` (`:187`), borrowed ground 4 ms
  (`:205`).
- Other threads: far-tile builders (`far.rs:52`), the light worker (`light.rs:686`), signed
  pack fetches, the Luau VM (`scripting.rs`).
- The risk is plain: edits, sim, light, scripts, agents and streaming share one thread and one
  100 ms tick. The tick time is measured and published (`sim_ms`) but nothing sheds load by it.
- **Doc drift in the code:** `light_send_step` is called twice in a row (`world.rs:172-173`),
  probably a duplicate.

### 2.4 Network

- WebSocket with postcard. `PROTOCOL = 21` (`crates/vox-core/src/wire.rs:75`). `ToServer` has
  about 29 variants (`wire.rs:356`), `ToClient` about 43 (`wire.rs:527`); counts are rough.
  The message kind is read from postcard's first byte (a varint), so the enums need under 128
  variants (`world.rs:282+`).
- `vox-link` (315 lines) runs one thread per socket, reconnecting with backoff from 0.5 s
  doubling to 10 s (`crates/vox-link/src/lib.rs:4`). The browser uses `client/web_link.rs`.
- Server output goes through a per-player bounded `mpsc::Sender`; a player who cannot keep up
  is dropped. Poses, weather, voice and agent acts are droppable; the rest are not.
- Worlds link to neighbours on `/link` (`LINK_PROTOCOL` 3, not re-verified).

### 2.5 Persistence

SQLite through `rusqlite`. `world/persist.rs:26 save()` writes dirty chunks, chunk state, the
edit log, entities, scripts and meta in one transaction, skipped when nothing is dirty; every 3 s
and on shutdown. `snapshot()` (`snapshot.rs:140`) writes content-addressed zone and region
manifests (`<db>.snapshots/`, optionally Oxen), and a final one on close (`world.rs:277`).
Planet tiles store only edits. The directory also uses SQLite with Litestream to R2 in
production.

## 3. The rendering pipeline in depth

### 3.1 How a frame is built

The camera is a `Camera3d` with Bevy's default perspective: 45 degrees vertical, near 0.1 m,
far 1000 m (`bevy_camera` defaults). **The client never sets a projection**: there is no
`PerspectiveProjection` in `bins/vox-client/src/lib.rs` or `crates/vox-world/src/client/`
(measured by grep; `portals.rs:833` only copies the main camera's near plane). At Medium and
High it adds HDR, bloom, colour grading and a gaussian depth of field (`lib.rs:700-702`);
tonemapping is TonyMcMapface (`lib.rs:685-695`). MSAA is Bevy's default 4x except at Low and on
the Deck (`lib.rs:705-709`). The browser starts at Medium (`detail.rs:432-437`), so a browser
runs HDR, bloom, depth of field, 4x MSAA and three shadow cascades by default.

**Systems per frame** (the first four rows are the main chain of section 2.2):

| Order | System | What it costs | Evidence |
| --- | --- | --- | --- |
| 1 | `world::receive` | drains the link and decodes on the main thread until the mesh budget is spent; marks a chunk and up to six neighbours dirty | `client/receive.rs:449`, `:540`, `:688`, `:710-719` |
| 2 | `world::controls`, `attach` | body physics, raycast, input | `client/controls.rs`, `avatar.rs:8` |
| 3 | `world::remesh` | despawns dropped chunks, spawns finished meshes, starts jobs; one budget shared with the far rings | `client/chunks.rs:337`, `:419-434`, `:681`; `jobs.rs:55-77` |
| 4 | `world::far_rings`, `hide_far_chunks` | ring planning and jobs; `hide_far_chunks` walks every chunk mesh every frame | `client/far_rings.rs`, `:800-831` |
| 5 | `world::camera`, `weather` | camera transform; weather step 4 times a second (a task on desktop, in the frame on wasm) | `client/camera.rs:28`; `client/hud.rs:8`, `:34-40` |
| 6 | `outdoors::update`, `weather_look`, `relief_to_blocks` | sun, cascades, sky material, env map, `DistanceFog` re-inserted every frame (`:2215`), 12 pooled point lights, writes to shared materials | `outdoors.rs:1775`, `:2307`, `:2589`, `:75`, `:2229-2298` |
| 7 | plants, cover, wildlife, props, agents, fire, icicles | scan their cell lists every frame | `plants.rs:612-704`, `cover.rs:265-340`, `agents.rs:622` |
| 8 | `send_pose`, `apply_others` | writes every node of every remote player every frame | `client/avatar.rs:57`, `:77-113`; `pose.rs:300-325` |
| 9 | `fluid::adopt` | iterates every glTF mesh entity with no `Added` filter and compares material names | `fluid.rs:86-95` |
| 10 | Bevy: animation, transform and visibility propagation, `check_visibility` per view, extract | proportional to mesh entities times views | engine |
| 11 | render sub-app: specialise, bin, prepare, encode | proportional to changed entities times views, plus one draw per bin (browser) or batch set (native) | engine |

**Entities and meshes.**

| Thing | Entities | Notes | Evidence |
| --- | --- | --- | --- |
| Chunk (32 blocks, 8 m) | 1 parent plus 1 child per part (solid, glass, flame, water) | a chunk with no visible face gets no mesh | `client/chunks.rs:681-703`, `blocks.rs:1045-1069` |
| Chunks in a desktop view | 8,957 held, 2,046 meshed (landing tile, 128 m) (**measured-in-repo**, `load-performance.md`) | | |
| Far rings | about 11,500 on the planet's ground (**measured-in-repo**, okf `status/orbit-fall-capture-2026-12-09`) | one block material shared with the chunks | `client/far_rings.rs:352-356` |
| Tree or shrub | 1 parent and 1 to 2 children per size; the far size is always held | shared per (species, variant, size, look) | `plants.rs:93`, `:109-114`, `:663-689` |
| Ground cover | at most 800 plants, 1 to 2 entities each | | `cover.rs:32`, `:324-334` |
| Prop | 1 entity, shared mesh, at most 50,000 quads | | `props.rs:72`, `:795-801` |
| Character | 41 to 44 nodes, **39 to 44 meshes, no skin**, 2 or 3 materials (**measured**, glTF JSON of four models) | `assets/models` is 71 files, 214 MB; each model embeds 105 to 129 clips | `pose.rs:322` |
| Wild animal | root plus one child per rigid part, at most 24 meshes in all | | `wildlife.rs:8-14` |
| Sky dome, rain rig, floor, 12 point lights | 1 each | | `outdoors.rs:1956-1978`, `:2336-2395` |

Every chunk, plant, cover tuft and prop also carries a `Name` built with `format!`
(`chunks.rs:684`, `plants.rs:680`, `cover.rs:325`, `props.rs:800`, `far_rings.rs:342-350`): an
allocation per spawn that only an inspector uses.

### 3.2 Materials and pipelines

| Material | Used by | Notes |
| --- | --- | --- |
| `BlockMaterial` (`ExtendedMaterial<StandardMaterial, BlockExt>`), **one handle** `blocks.world_solid` | every chunk's solid part and every far ring's | packed 24-byte vertex (position f32x3, slot u32, face u32, light u32): `blocks.rs:805-829`, `:935-958`; standard position-only layout in shadow and prepass pipelines (`:2176-2205`); 3 array textures and 1 table texture (`:2124-2161`) |
| `WaterMaterial` (`Blend`, double-sided) | water parts | `blocks.rs:1986-2007`; 48-byte vertex, faces never merged (`:924-931`, `:1449`) |
| `StandardMaterial` glass | glass parts | `blocks.rs:2008-2017`; 64-byte vertex |
| `FlameMaterial` (additive, no prepass, no shadows) | flames | `blocks.rs:2216-2235` |
| Vertex-colour `StandardMaterial` | plants, cover, props | `plants.rs:549-553`, `cover.rs:207-214`, `props.rs:333`; 40-byte vertex |
| glTF `StandardMaterial` with a palette texture | characters | per model |

The texture arrays (colour sRGB, normal RG, data: height, roughness, glow) have one layer per
material, full mips and **8x anisotropy** (`materials.rs:180-186`, `:972-978`). Size by profile:
512 px desktop, 256 browser and Deck, 128 phone (`detail.rs:116`, `:180`, `:205`, `:230`).

### 3.3 Passes and draw calls

- **Shadows.** One directional light, **3 cascades, 0.1 to 70 m, the first ending at 7 m**
  (`outdoors.rs:1981-1991`). The shadow map is Bevy's default 2048 squared per cascade; the
  client never sets a `DirectionalLightShadowMap`. On at Medium and High (`outdoors.rs:1996`).
  Every solid, glass, plant, cover, prop and character mesh casts. Only water, the dome, the
  rain and ghosts opt out (`blocks.rs:1058`, `outdoors.rs:1961`, `ghost.rs:110`). Far rings
  cast too. A shadow-casting entity is therefore tested against four views: the camera and
  three cascades (`bevy_light-0.20.1/src/lib.rs:408-470`).
- **Environment map.** A 64-pixel sky cube, desktop only, handed to Bevy's
  `GeneratedEnvironmentMapLight` (`outdoors.rs:2154-2171`). In Bevy 0.20.1 the filtering systems
  run for every probe every frame with no change test (`bevy_pbr-0.20.1/src/light_probe/generate.rs:746-760`,
  `:846-870`). The source cube changes only every 0.1 game hours (`outdoors.rs:2143-2153`). The
  cost is **estimated** at 6 to 8 million texture samples a frame.
- **Post.** HDR, bloom (threshold 1.6), gaussian depth of field focused at 12 m with
  `max_depth` 12 (`lib.rs:668-677`), tonemapping and grade. Volumetric fog at High only: 40
  steps, with the key light and all 12 pool lights marked volumetric (`outdoors.rs:2462-2463`,
  `:2508-2521`).
- **Sky dome.** An opaque material with clip depth forced to the far plane (`sky.wesl:922`).
  `sky.wesl` is 1,153 lines; above the horizon it marches 12, 22 or 32 cloud steps. Below the
  horizon it is a gradient (near zero). There is no depth prepass anywhere in the client, and
  Bevy's opaque phase is binned, not depth-sorted, so whether the dome is shaded before the
  terrain is not guaranteed (not verified).
- **Portal echoes.** One extra camera per doorway within 34 m, with HDR, half size, its own sun
  with 2 cascades, its own dome and env map (`portals.rs:59`, `:560-571`, `:659-671`,
  `:806-812`). The echo's sky hard-codes cloud quality 2 (`outdoors.rs:1611`; `portals.rs:651`).
- **Draw calls, native (Vulkan, DX12, Metal).** Bevy's GPU preprocessing puts chunk solids that
  share a vertex slab in multi-draw batch sets (`bevy_render:render_phase/mod.rs:2305`). Draw
  calls are few; the per-entity cost is CPU bookkeeping.
- **Draw calls, browser.** The only web backend built is WebGPU
  (`bins/vox-client/Cargo.toml:59`). Multi-draw culling needs
  `INDIRECT_FIRST_INSTANCE | IMMEDIATES`, which browsers do not offer
  (`bevy_render:batching/gpu_preprocessing.rs:1563-1565`), so only instances of the same mesh
  batch. Every chunk part is its own mesh, so it is one draw per chunk part per view. Plants,
  cover and props that share a mesh batch.
- **Transparent items** (water, glass, flames, portals) are sorted back to front, one draw each
  (`core_3d/mod.rs:431-443`).
- **Skinned meshes** are not batched in Bevy 0.20.1 (`bevy_pbr:render/mesh.rs:95`, `:182`).

### 3.4 Where the work runs

| Where | What |
| --- | --- |
| Main thread, every frame | everything in 3.1; message decode; `chunk_job` (clones up to 27 chunks, `chunks.rs:560-575`); `spawn_meshes`, including `into_packed_mesh` and `bounds()` over every vertex (`blocks.rs:935-966`, `:1046`); plant growth and meshing (`plants.rs:663-672`); prop meshing in a 3 to 5 ms budget (`props.rs:80-82`, `:672`) |
| Async compute threads (native: half the threads, at most 12, `lib.rs:1681-1684`) | `mesh_chunk` jobs, at most 2 per thread in flight (`client/jobs.rs:43-52`); far-ring jobs; the weather step |
| Render thread (native; Bevy's pipelined rendering) | extract, specialise, bin, prepare, encode |
| **Browser: one thread** | all of the above. `Work::start` meshes in place (`client/jobs.rs:20-29`) inside a 5 ms budget (`detail.rs:191`) |
| GPU | 3 shadow cascades, main opaque (MSAA), transparent, bloom, depth of field, tonemap and grade, UI; the far-march pass is registered and off in every profile (`detail.rs:104`) |

### 3.5 Meshing, jobs and packed vertices

- A chunk job copies the chunk and its neighbours (up to 27) and an 83,232-cell region
  (34 x 72 x 34: a water face reads 16 blocks down and a top reads 24 up, `chunks.rs:530-535`,
  `:563`), remaps it and scans for a seal (`:588-623`). A chunk with no face still pays for the
  copy and the scan before it returns `None`; an all-air chunk takes the same path
  (`receive.rs:710`).
- `MeshData` builds normal, UV, tangent and colour arrays for every opaque vertex and then
  discards them: the packed mesh keeps position, slot, face and light (`blocks.rs:873-893`,
  `:935-958`, `:1583-1587`). Merge candidates go through a `HashMap` on every `set`, `get` and
  `remove` (`blocks.rs:1802-1848`).
- Mesh cost **measured-in-repo**: 0.80 ms per chunk on the sea, 0.47 islands, 0.20 Limbo, with
  `mesh_cells` 64 to 87 % of it (`render-hot-path.md`); about 1.2 ms per surface chunk on the
  planet (`load-performance.md`). A prototype bit-mask mesher is 3.3x (yard) to 4.6x (islands)
  faster on land levels and failed the 3x rule only on the sea (1.5x); it has no corner
  shading (`binary-greedy-mesher-2026-12.md`, **measured-in-repo**).
- A one-block edit dirties its chunk and edge neighbours (`client/mod.rs:2025-2027`) and the
  chunks at y - 1, y - 24 and y + 16 (`receive.rs:766-772`): three to six whole-chunk remeshes.
  An arriving chunk dirties each neighbour with faces; its light dirties it again
  (`client/mod.rs:1911-1928`). 1.1 meshes per chunk after the December fixes, 1.8 before
  (**measured-in-repo**).
- `note_chunk_lights` runs for every arriving chunk: a `retain` over every lamp the client knows
  (`client/mod.rs:2103`), then 32,768 `get` calls unless the chunk is air (`:2104-2117`).

### 3.6 The block shader (`assets/shaders/block.wesl`)

Per solid-block pixel: 3 table loads (`:295-319`); a parallax march of up to 14 height samples
(`:213-250`, `:321`) through the 8x anisotropic sampler; colour, data and normal samples
(`:340`, `:346`, `:372`); on natural tops, three `relief_depth` calls of 2 noises x 4 lattice
points x 3 hashes: **72 integer hashes** per pixel (`:199-205`, `:393-418`); with cloud shadows
20 more hashes, 5-octave value noise (`:115-135`, `:507-513`); then Bevy's PBR with a cascaded
shadow lookup, clustered point lights and the environment map (`:521-538`). Texture fetches
per pixel: 8 to 21 (**estimated**, from the code).

- **Parallax has no distance fade**: the far rings at 2 km march too. The largest shift is
  about 2.2 cm (`:226`), which is under two pixels at the default zoom and under one beyond 25 m
  (**estimated**, geometry).
- **Relief** fades when a pixel covers more than 0.3 block (7.5 cm). A top-down pixel covers 1 to
  3 cm, so relief is on for the whole screen (**estimated**, geometry).
- Water (`water.wesl`) evaluates a 4-wave swell with 8 noise lookups in the vertex stage at
  levels 1 and 2 (`:94-128`), and open tops shade twice (the sea bed with the block shader,
  then the water). Three water levels exist and are the right tool (`detail.rs:291-295`).
- `block_vertex.wesl` is cheap (`:58-100`). Nothing to do there.
- Opaque bins are unordered and there is no prepass, so a hidden block pixel can run the whole
  shader. Top-down depth complexity is low (**estimated** 1.2 to 1.5), so a prepass is not
  worth a fifth view's submissions in the browser. Make the shader cheap instead.

### 3.7 The far field, sky, fog, water

- **Far tiles.** The server builds 256 m columns as an octree to 0.5 m: about 7 s of CPU for
  one column (**measured-in-repo**, `load-performance.md`); up to 256 MB of encodings held for
  a planet (`bins/vox-server/src/far.rs:70-75`); rebuilt 3 s after an edit (`far.rs:32`). On
  the wire: `far_kbps` 4,000 on desktop, 768 in the browser (`detail.rs:113`, `:202`). On the
  client: decode on the main thread (`client/far.rs:90`); store capped at 64 MB desktop, 16 MB
  browser (`detail.rs:114`, `:203`).
- **Rings.** Up to 16,384 ring chunks (`client/rings.rs:67`), planned on the main thread on
  every camera chunk crossing (8 m) and far-store change (`far_rings.rs:601-630`; a replan is
  "a frame's worth of work" on four slow cores, **measured-in-repo**, comment `:594-597`).
  Meshed by the same mesher and the same material as near chunks (`far_rings.rs:314-331`,
  `:335-380`). Reach: desktop 4 rings = 128 m x 2^4 = 2 km; browser 3 rings = 512 m; phone 2
  rings = 128 m (`detail.rs:94-96`, `:188-189`, `:213-214`). **Measured-in-repo:** about 11,500
  ring entities took the ground from 110-140 fps to 30-37 fps on a 24-thread desktop.
- **Far march and the 64-tree.** Registered, off in every profile; 5.6 to 9.1 ms GPU on the
  890M when on (**measured-in-repo**, `far-bench-2026-11-28.md`). Its probes (ADR 0021) are
  proposed and not on screen: `crates/vox-core/src/probes.rs` is the engine-free reference and
  nothing in `vox-world` calls it.
- **Sky and clouds.** The dome (`sky.wesl`); a stylised cumulus deck, cirrus, storm cells and
  client-side lightning ([clouds.md](clouds.md), "Not measured on a real GPU yet"). Cloud
  shadows on blocks are on by default on desktop and High (`detail.rs:120`, `:150`).
- **Fog.** `DistanceFog` is inserted on the camera every frame (`outdoors.rs:2215`). The
  volumetric fog box is centred on the camera's x and z with its floor at camera height minus
  8 m (`:2465-2466`). The rain rig is three cylinders of radius 2.5, 5 and 9 m, 16 m tall,
  centred on the camera (`:233-239`). From a camera 10 to 41 m up, rain falls round the lens
  and never reaches the visible ground, and the fog sits above the scene: a correctness
  problem for a top-down camera before it is a cost.
- **Water.** Tops are never merged (`blocks.rs:1404`, `:1449`); each is a quad with a per-corner
  depth scan (`:1311-1328`). The sea level has 1.1 million water faces (**measured-in-repo**).
  An all-water 64 m view is about 206,000 quads, 40 MB of vertices (**estimated**, geometry).

### 3.8 Lighting and culling

- **Lighting.** Authored light values, a server-computed sky and block light per cell sent
  beside chunks and meshed into the vertex (+1.02 ms of frame on the 890M, **measured-in-repo**,
  `light.md:680`), one directional light, 12 pooled point lights chosen within 40 m of the body
  (`outdoors.rs:75`, `:2255`), and optional cascaded shadows. No screen-space occlusion.
- **Culling.** Bevy frustum and `VisibilityRange` (used for plants and cover). The view is a
  **sphere** of chunks: `wire::View` is a centre, a radius, rings and a bandwidth
  (`wire.rs:494-504`), and the server and client both use `dist2 <= r^2`
  (`bins/vox-server/src/interest.rs:102-115`; `client/far_rings.rs:763-770`;
  `client/mod.rs:1231-1247`). Hidden chunks are skipped only by "no visible face".
  `hide_far_chunks` walks every chunk mesh every frame (`far_rings.rs:816`).
- Bevy 0.20.1 offers occlusion culling (`bevy_render:occlusion_culling/mod.rs:73`) and
  GPU-driven multi-draw on native. Occlusion needs a depth prepass and the native culling mode,
  and a top-down view has almost nothing to occlude. **Do not adopt.**

### 3.9 CPU-bound or GPU-bound

The repo's premise, in [light.md](light.md) and [teardown-look-and-light.md](teardown-look-and-light.md),
is that the frame is CPU-bound with the GPU nearly idle (1.9 ms of a 14.4 ms frame). On the
890M that holds for the **main opaque pass** only: 1.2 to 5.7 ms in most runs, 11.6 to 17 ms on
Home with the rings in (section 4). It does not hold for the frame:

- `--quality low` halves the frame (islands 16.5 -> 7.6 ms, **measured**) and the removed work
  (shadows, HDR, bloom, depth of field, MSAA) is not timed by the frame log.
- No CPU thread is saturated (render 36 %, main 18 %, compute about 15 % each, **measured**).
- Resizing the window settles it (section 4.3, **measured**): High is 29.3 ms at 1920x1080 and
  9.5 ms at 320x240. The frame is GPU-bound on this iGPU, mostly on per-pixel post and MSAA
  work outside the timed passes (about 14 ms at 1080p), with about 4 ms that does not scale with
  pixels (likely the shadow cascades). Item 1 of section 7 still matters: it names each pass.

### 3.10 Wasm and desktop budgets

| | Desktop | High | Deck | Browser | Phone |
| --- | --- | --- | --- | --- | --- |
| Full-detail radius | 128 m | farther (`--detail high`) | 64 m | 64 m | 32 m |
| Far rings | 4 (2 km) | 4 | 3 | 3 (512 m) | 2 (128 m) |
| Far link kbps / store | 4,000 / 64 MB | | | 768 / 16 MB | |
| Mesh budget per frame | 8 ms | | | 5 ms | 3 ms |
| Meshing | async threads | | | in place, one thread | in place |
| Default level | High | | Medium, auto | Medium | |
| Texture size | 512 | 512 | 256 | 256 | 128 |
| Animated agents | 64 | | 16 | 16 | 8 |

(`detail.rs:82-236`, `:432-437`; AGENTS.md for the mesh budgets.) Every browser figure in this
document is derived from native numbers.

### 3.11 Ranked bottlenecks

Ranked by the measurements where there are any, then by certainty. "Cost" carries its tag.

| Id | Finding | Evidence | Cost | Fix | Effort |
| --- | --- | --- | --- | --- | --- |
| B1 | Far rings (11,500 entities, the far plane at 1000 m) are drawn, culled and shadowed for a camera that cannot see them. **Planet only.** | `client/receive.rs:480-490`; `far_rings.rs:352-356`; no projection set (grep) | Home Diablo 13, High: 28.1 -> 14.0 ms, main opaque GPU 11.6 -> 2.1 ms (**measured**). Islands 16.5 -> 15.9, sea 17.7 -> 17.8, town 8.5 -> 8.4 (**measured**: nothing) | far plane fitted to the zoom; rings 0 for Diablo (items 4 and 6) | S |
| B2 | Shadows plus post (HDR, bloom, depth of field, MSAA, env-map filter) are half the frame on the iGPU and untimed | `outdoors.rs:1981-1991`, `:2154-2171`; `lib.rs:668-677`, `:700-709`; `measure.rs:392-394` | High vs Low: islands 16.5 -> 7.6, sea 17.7 -> 8.0, town 8.5 -> 4.0, yard 7.7 -> 4.7 ms (**measured**); the split is unknown | item 1 first; then cascades fitted to the zoom, env map once, post by tier (items 7 to 9) | S to M |
| B3 | The view is a 128 m sphere: 8,957 chunks held, 2,046 meshed (landing tile) for a camera that sees at most about 52 m from the player | `interest.rs:102-115`; `wire.rs:494-504` | counts **measured-in-repo**; a column of 8 chunk radius and 6 tall is 1,206 chunks (**estimated**, geometry), 6 to 8 times fewer meshed | column view (item 15); no job for a faceless chunk (item 12) | M, protocol bump |
| B4 | A character is 40 meshes; face parts are hidden by `scale = 0`; every remote node is rewritten every frame | `pose.rs:300-325`, `:320-323`; `client/avatar.rs:77-113`; `fluid.rs:87-95` | 50 characters: about 2,100 entities, 4 to 8 ms a frame desktop, more in a browser (**estimated**) | hide, write less (item 13); one mesh per character (item 21) | S then L |
| B5 | Near-size plants: one quad per voxel face at 6.25 cm, built on the main thread | `plants.rs:284-337`, `:663-672` | oak 123,166 quads mean, 190,796 worst seed (**measured**, count); one new oak variant about 50 ms (**estimated**) | middle size, off-frame builds (item 16) | M |
| B6 | Block fragment shader: parallax with no distance fade, 72 relief hashes per top pixel, cloud-shadow noise | `block.wesl:213-250`, `:393-418`, `:507-513` | main opaque pass 1.2 to 5.7 ms, 11.6 ms on Home with rings (**measured**); matters most on iGPU, Deck, phone | by level and footprint (item 11) | S |
| B7 | The shared block material is rewritten about 17 times a second | `outdoors.rs:2618-2636`; `bevy_pbr-0.20.1/src/material.rs:735-746`, `:912-937` | **no visible effect in the A/B**: town 8.46 vs 8.00 ms; Home 28.1 vs 30.8 ms is inside that world's own light drift (**measured**) | origin and velocity into the shader (item 10) | S |
| B8 | Browser: one thread, meshing in place within 5 ms, one draw per chunk part per view | `client/jobs.rs:20-29`; `detail.rs:191`; `gpu_preprocessing.rs:1563-1565` | not timed in any browser; 500 meshed chunks x 4 views is about 2,000 draws before a character (**estimated**) | fewer chunks (B3), fewer views (B2), no rings | M |
| B9 | Mesher builds and discards side arrays; `HashMap` per merge candidate | `blocks.rs:873-966`, `:1802-1848` | 0.2 to 0.8 ms a chunk (**measured-in-repo**) | packed-only output; dense grid (item 19) | M |
| B10 | Water tops never merge; 48-byte vertices; blended double-sided | `blocks.rs:924-931`, `:1311-1328`, `:1449` | 1.1 million faces at sea level (**measured-in-repo**) | merged packed tops (item 19) | M |
| B11 | Pose relay is a full broadcast; one thread does everything | `world/message.rs:312`; `world.rs:130-217` | players x (players - 1) x 30 messages a second; about 297,000 a second at 100 players (**estimated**); not measured | pose interest, bots, tick governor (items 3, 14, 28) | M |
| B12 | Small per-frame waste: weather step on the wasm frame (about 2 ms, 4 times a second); portal echoes (a second scene per doorway); auto quality steps only level and never back up; camera-anchored rain and fog miss the ground | `client/hud.rs:5-7`, `:34-40`; `portals.rs:560-571`; `detail.rs:483-490`, `lib.rs:598-629`; `outdoors.rs:233-239`, `:2465-2466` | the weather figure is **measured-in-repo** (comment); echoes **estimated** | items 6, 17, 18 | S |
| B13 | Main-thread chunk intake: `Chunk::decode`, `note_chunk_lights` scan | `receive.rs:688`; `client/mod.rs:2101-2118` | tens of microseconds a chunk (**estimated**) | item 12 | S |

One unexplained number: Home Diablo at zoom 45 is 18.5 ms against 28.1 ms at zoom 13
(**measured**). The cause was not isolated. It may be the far-plane effect of the camera height
on the rings; do not assume it.

## 4. Measurements

All numbers in this section are **measured**: 2026-12-19, `main` at `c9a8c530`, Radeon 890M
(RADV STRIX1, Mesa 26.3.2, Vulkan), 24 threads, 55 GB RAM, Linux, window 1280x720 (UI scale
1.25), release build (`cargo build --release -p vox-server -p vox-client -p vox-host`, 4 min).

### 4.1 Method and commands

The real client in measurement mode (`VOX_FRAME_LOG`, `bins/vox-client/src/measure.rs`), vsync
off, an 8 s warm-up, then 600 frames. The bench scripts were written in `/tmp/vox-audit/` and
are **not in the repo**; item 2 of section 7 commits them. The shape of one run:

```bash
# hand-built levels: one vox-server per level
./target/release/vox-server --listen 127.0.0.1:$port --name $level --db $scratch/$name.db \
  --seed data/levels/$level.json --no-snapshots --trust-moves &
env $ENV VOX_NO_INTRO=1 VOX_FRAME_LOG=$out/$name.$label.csv VOX_FRAME_LABEL=$name/$label \
  VOX_FRAME_FRAMES=600 VOX_FRAME_WARMUP=8 VOX_MEASURE_DO="$cmds" \
  ./target/release/vox-client --world ws://127.0.0.1:$port/ws --name Bench $ARGS

# generated worlds: the planet's landing tile and the Town, one vox-host
./target/release/vox-host --listen 127.0.0.1:7979 --data $data --world home@7981 \
  --world town@7987 --trust-moves --keep home
#   client --world ws://127.0.0.1:7979/w/7981/ws   (home)   or   /w/7987/ws   (town)
```

Camera and config per run: `VOX_MEASURE_DO` = `camera:diablo;zoom:13` or `zoom:45`, or
first person `look:0:-3` (hand-built levels also `goto:0:40:0`); `ARGS` = `--quality high|low`
or `--detail browser --quality medium` (the browser profile run natively); `ENV` =
`VOX_FAR_FAR=0` (no rings), `VOX_FAR_VIEW_M=64`, `VOX_FAR_CLOUD_SHADOWS=0`; `--render-scale`
0.5 or 0.25 (see 4.3).

### 4.2 Results

Frame time and the one timed GPU pass. `fp` = first person, `diablo13` and `diablo45` = the top-down
camera at that zoom in metres.

| run (world.config) | frame ms median | frame ms p95 | GPU main-opaque ms median | frames over 16.7 ms (of 600) |
| --- | --- | --- | --- | --- |
| home.diablo13_browser | 13.107 | 15.716 | 5.688 | 23 |
| home.diablo13_farOff | 14.045 | 18.615 | 2.090 | 101 |
| home.diablo13_farOff_view64 | 13.109 | 14.919 | 2.948 | 2 |
| home.diablo13_high | 28.052 | 32.659 | 11.640 | 600 |
| home.diablo13_low | 12.283 | 20.635 | 7.653 | 109 |
| home.diablo13_noCloudSh | 30.764 | 45.168 | 8.794 | 596 |
| home.diablo45_high | 18.533 | 25.773 | 5.475 | 352 |
| home.fp_high | 30.095 | 33.844 | 14.211 | 600 |
| home.fp_noCloudSh | 34.053 | 38.022 | 17.019 | 600 |
| islands.diablo13_browser | 10.810 | 12.145 | 2.519 | 1 |
| islands.diablo13_farOff | 15.891 | 17.112 | 2.559 | 76 |
| islands.diablo13_high | 16.489 | 17.680 | 2.814 | 212 |
| islands.diablo13_high_rs0.25 (invalid, see 4.3) | 15.972 | 17.186 | 2.696 | 85 |
| islands.diablo13_high_rs0.5 (invalid, see 4.3) | 16.592 | 17.656 | 2.728 | 257 |
| islands.diablo13_high_rs1 (invalid, see 4.3) | 16.632 | 17.919 | 2.834 | 271 |
| islands.diablo13_low | 7.589 | 8.428 | 2.231 | 1 |
| islands.diablo45_high | 13.817 | 15.207 | 1.578 | 4 |
| islands.fp_farOff | 18.732 | 20.045 | 2.810 | 595 |
| islands.fp_high | 18.710 | 19.829 | 2.857 | 598 |
| sea.diablo13_browser | 13.165 | 14.461 | 3.212 | 0 |
| sea.diablo13_farOff | 17.774 | 18.905 | 3.260 | 569 |
| sea.diablo13_high | 17.709 | 18.855 | 3.137 | 577 |
| sea.diablo13_low | 7.955 | 9.211 | 2.795 | 0 |
| sea.diablo45_high | 17.295 | 18.285 | 2.532 | 512 |
| sea.fp_farOff | 27.313 | 34.586 | 2.800 | 600 |
| sea.fp_high | 21.516 | 22.968 | 3.410 | 598 |
| town.diablo13_browser | 8.002 | 8.759 | 2.268 | 0 |
| town.diablo13_farOff | 8.376 | 10.017 | 2.413 | 0 |
| town.diablo13_farOff_view64 | 8.399 | 10.113 | 2.385 | 3 |
| town.diablo13_high | 8.462 | 10.021 | 2.421 | 2 |
| town.diablo13_low | 4.048 | 5.017 | 1.693 | 0 |
| town.diablo13_noCloudSh | 8.000 | 8.811 | 2.257 | 0 |
| town.diablo45_high | 7.855 | 9.389 | 2.433 | 0 |
| town.fp_high | 9.093 | 10.249 | 4.802 | 0 |
| town.fp_noCloudSh | 8.834 | 9.894 | 4.604 | 1 |
| yard.diablo13_browser | 9.290 | 10.541 | 1.907 | 0 |
| yard.diablo13_farOff | 9.507 | 10.889 | 1.919 | 0 |
| yard.diablo13_high | 7.682 | 8.728 | 1.725 | 0 |
| yard.diablo13_low | 4.744 | 5.510 | 1.315 | 0 |
| yard.diablo45_high | 7.672 | 8.675 | 0.672 | 0 |
| yard.fp_farOff | 18.398 | 20.178 | 3.506 | 584 |
| yard.fp_high | 16.600 | 17.940 | 3.266 | 271 |
| yard.smoke | 8.067 | 10.468 | 1.451 | 0 |

Capture journal (`VOX_PERF_CAPTURE=10`, islands, Diablo zoom 13): High averaged 16.0 ms (62.5
fps, 1 % low 44.8 fps), GPU 2.59 ms; Low 8.1 ms (123 fps), GPU 2.13 ms. RSS maximum 590 MB and
542 MB. Thread load (`top -H`, islands, Diablo 13, High, 3 s): render thread 36 %, main thread
18 %, compute threads about 15 % each. No thread is saturated.

**Caveats.** One run each, no repeats. The planet's clock follows the wall clock, so Home runs
made minutes apart differ in light. The last two yard runs (`diablo13_browser`, `fp_farOff`)
overlapped other client runs on the same machine and are suspect. The frame log times only three
GPU passes (main opaque, far march, main transparent): not shadows, post, the MSAA resolve or the
env-map filter. No wasm run.

### 4.3 What the numbers say

1. **Top-down is already cheaper than first person on hand-built levels**, and the engine does
   not use it: yard 16.6 -> 7.7 ms, islands 18.7 -> 16.5, sea 21.5 -> 17.7, town 9.1 -> 8.5.
2. **On the planet the far rings dominate.** Home Diablo 13 High: 28.1 -> 14.0 ms with
   `VOX_FAR_FAR=0` (-50 %); the timed main opaque pass 11.6 -> 2.1 ms (-82 %). With rings off,
   a 64 m view radius takes it to 13.1 ms with 2 frames over 16.7 ms (from 101). The camera
   cannot see the rings. The mechanism is an **inference**: Bevy's 1000 m far plane holds
   because the client sets no projection, so ring chunks whose boxes lie in the frustum below
   the visible ground are still drawn (vertex work, depth-rejected fragments). A far plane
   fitted to the zoom would cull them; that is the cheap test (item 4).
3. **Shadows plus post are half the frame on the iGPU**: islands 16.5 -> 7.6 ms at Low, sea
   17.7 -> 8.0, town 8.5 -> 4.0, yard 7.7 -> 4.7. No CPU thread is saturated. The likeliest
   causes, by elimination, are the three 2048-pixel cascades and the per-frame env-map filter.
   The `--render-scale` rows in the table are **invalid**: `lib.rs:287-289` sets
   `render_scale = None` when `VOX_FRAME_LOG` is set, so they were one configuration. The
   re-test resized the window instead (`VOX_SCREENSHOT_SIZE=<w>x<h>`, `lib.rs:276-281`, with
   the frame log; islands, Diablo 13, 600 frames):

   | quality | window | frame ms median | p95 | GPU main opaque ms |
   |---|---|---|---|---|
   | High | 1920x1080 | 29.28 | 33.99 | 5.81 |
   | High | 320x240 | 9.54 | 10.92 | 0.39 |
   | Low | 1920x1080 | 11.27 | 14.20 | 5.09 |
   | Low | 320x240 | 5.31 | 6.48 | 0.28 |

   So the frame is GPU-bound and scales with pixels. At 1080p High costs 18.0 ms more than Low,
   only 0.7 ms of it in the main opaque pass; at 320x240 the gap is 4.2 ms. About 14 ms of High's
   extra cost at 1080p is per-pixel post and MSAA work, and about 4 ms is resolution-independent
   (most likely the shadow cascades). Low at 1080p is still 11.3 ms with a 5.1 ms opaque pass, so
   the block shader matters at full HD on an iGPU too. (A first attempt with `VOX_PERF_CAPTURE`
   ran with vsync on, `lib.rs:309`, and capped every run at 16.7 ms; it is not used.)
4. **The cloud-shadow material churn did not show up.** Town 8.46 -> 8.00 ms with cloud shadows
   off; Home Diablo 28.1 -> 30.8 ms (the sign is wrong, so it is noise from that world's
   drifting light); Home first person 30.1 -> 34.1 ms (also the wrong sign). Keep the fix, it is
   cheap, but it is not the top item.
5. **The browser profile run natively** (64 m view, 3 rings, Medium) is 8 to 13 ms on these
   levels on this iGPU. That is not a wasm number.
6. **Zoom 45 against 13:** islands 13.8 vs 16.5, Home 18.5 vs 28.1, town and yard flat. The
   cause on Home was not isolated.
7. **Rings off helps only on the planet.** On islands, sea, town and yard, `VOX_FAR_FAR=0`
   changes the Diablo frame by -0.6 to +2.0 ms (islands 16.5 -> 15.9; sea 17.7 -> 17.8; town 8.5
   -> 8.4; yard 7.7 -> 9.5, a suspect run). Hand-built levels have little ring geometry.

**Not measured:** wasm and browser frame times; the per-pass GPU split (needs frame-log
columns); many characters on screen; server tick under N players.

## 5. Rendering redesign for the top-down and orbit camera

### 5.1 What the camera sees

`CamMode::Diablo`: zoom 4 to 45 m (`client/controls.rs:314`, `:370`), tilt 38 degrees close in
to 62 degrees far out (`client/camera.rs:85-91`), 45 degree vertical field of view, default zoom
13 (`client/mod.rs:578`). The top edge of the screen is always 13 to 40 degrees below the
horizon. **The sky, the horizon and the far field are never on screen.** On flat ground, 16:9
(**estimated**, geometry from `camera.rs:85-91`; the two co-analysts' tables agree):

| Zoom | Tilt | Camera height above ground | Nearest ground ray | Farthest ground ray (corner) | Farthest ground from the player |
| --- | --- | --- | --- | --- | --- |
| 4 m | 38 degrees | 3.7 m | 4 m | 17 m | 14 m |
| 13 m (default) | 43 degrees | 10 m | 11 m | 34 m | 26 m |
| 25 m | 50 degrees | 20 m | 21 m | 53 m | 38 m |
| 45 m (max) | 62 degrees | 41 m | 41 m | 78 m | 52 m |

Downhill the reach is longer, uphill shorter. Nothing past about 52 m from the player is on
screen unless the ground falls away. A free orbit camera that can pitch shallower than about 30
degrees below the horizontal brings back one ring (256 m) and the sky dome for that pitch range.
Clamp the pitch at about 30 degrees and everything below holds.

### 5.2 What to cut, and what it should buy

Each row is a setting or a small change. The expected effects are **measured** only where the
row says so.

| Cut or change | Why it is safe | Expected effect | Effort |
| --- | --- | --- | --- |
| **Far plane fitted to the zoom** (a perspective projection set by the camera system) | nothing farther than the ray lengths of 5.1 is on screen | likely culls ring and far chunk geometry below the visible ground (**inference**); test with item 4 | S |
| **Far rings off** while Diablo (`Detail::far = false`, rings 0; the switch exists, `detail.rs:41`, `receive.rs:480-490`) | never on screen | Home Diablo 13: 28.1 -> 14.0 ms (**measured**); also 4 Mb/s of far tiles and 64 MB of client store not used (`detail.rs:113-114`) | S |
| **Sky dome hidden**, clear colour = fog colour, while the pitch is steeper than about 30 degrees | no sky pixel is on screen | removes the dome's cloud march risk (**estimated** 0 to 2 ms on an iGPU) | S |
| **Cascades follow the zoom**: desktop 2 cascades over about 0.5x to 2x the zoom, browser and Deck 1, phone none (a blob under each character) | cascade 0 (0.1 to 7 m) holds nothing the camera sees from a zoom of 8 m up; at zoom 45 the corners (78 m) are past the 70 m limit and lose shadows | one or two fewer 2048 views for every caster (**estimated** 1 to 3 ms on an iGPU; shadows are the largest untimed share, section 4.3) | S |
| **Rings and cover do not cast** shadows; small plants likewise | tufts of 91 quads under a steep sun | up to 2,400 fewer casters per cascade (**estimated**) | S |
| **Env map filtered once per change**, or flat ambient on Medium and below | the source cube changes every 0.1 game hours | removes a fixed per-frame GPU cost (**estimated** 0.2 to 1.5 ms on an iGPU or Deck) | S |
| **Depth of field off** | focus 12 m, `max_depth` 12 (`lib.rs:668-677`): nothing past 12 m is blurred, so from 13 m up the pass changes nothing | two fullscreen passes (**estimated** 0.3 to 1 ms on an iGPU) | S |
| **MSAA off with FXAA or SMAA** on iGPU, browser, phone (`bevy_anti_alias` 0.20.1 has both) | a top-down voxel image has few long diagonals | fewer and smaller targets, no resolve (not measured) | S |
| **Volumetric fog off**; keep distance fog, end it at the view radius | seen from above it is a tint (`outdoors.rs:2465-2466`) | 40 steps with 13 lights (not measured) | S |
| **Parallax by footprint and level**; relief and cloud shadow by level | parallax shifts at most 2.2 cm, under two pixels at 13 m | 2 to 15 fewer anisotropic samples per pixel (**estimated**) | S |
| **Rain and fog re-anchored** on the player and the visible ground | rain falls round the lens today | correctness | S |
| **Column view** instead of a sphere (5.3) | the camera needs a disc of ground and a band of height | 6 to 8 times fewer meshed chunks, 7 to 14 times fewer held (**estimated**) | M, protocol bump |
| **Portal echoes**: one live at most, throttled; cloud quality from the device | a doorway seen from 40 to 60 degrees above is foreshortened | up to a scene render per doorway (**estimated**) | S |

After these the near field is roughly 250 to 350 chunk meshes, no rings, a few hundred
plants at the far size, props, and the characters, which then dominate (5.5). That is
**estimated**.

### 5.3 A column view and chunk management

- **Shape.** `View { centre, radius, up, down }` (appended fields, a wire change: protocol 22;
  `wire.rs:494-504`, `interest.rs:84-115`, `client/mod.rs:1137-1150`, `:1231-1247`).
  Suggested: desktop 64 m radius, browser 48 m with the zoom capped near 32 m, phone 32 m;
  `up` 3 chunks (24 m), `down` 2 chunks, widened by the server where the surface lies outside
  the band (it has the heights). A column of 8 chunks radius and 6 tall is 1,206 chunks; the
  landing tile held 8,957 (**measured-in-repo**) and a full radius-16 sphere is 17,157
  (**estimated**, geometry). Do this only with the owner's agreement (5.10).
- **No job for a chunk that cannot have faces**, worth doing before and without the protocol
  change: an all-air chunk, or a uniform opaque chunk with six uniform opaque neighbours, needs
  no mesh and can be answered from the stores without cloning 27 chunks or copying 83,232
  cells (`chunks.rs:420-434`, `:588-623`). Likewise `note_chunk_lights` can ask the palette
  first (`client/mod.rs:2101-2118`). Effort S.
- **A world says its view.** `vox-server --view-rings 0` already exists
  (`bins/vox-server/src/flags.rs:28`, `:96-101`) and a client `--far-far 0` (`detail.rs:341`),
  but a top-down world should say it in its own settings, not in host flags (far 13).
- **Region merging: not yet.** Merging chunk meshes into columns would cut the browser's draws
  but makes every edit rebuild more. With a column view the count is about 300. Measure the
  browser after the cuts and decide then.
- **Vertex format.** 24 bytes is fine. A chunk-local 8-byte vertex would cut GPU memory by two
  thirds and fix f32 precision far from the origin, but memory does not limit the frame. Later.
- **Edits.** Keep whole-chunk remeshing. Skip the y - 24 and y + 16 fan-out (`receive.rs:766-772`)
  when those chunks hold no top face or no water. Small gain; matters in the browser.

### 5.4 Shadows fitted to the zoom

A pure `cascades_for(mode, zoom, level)` gives the cascade count, bounds and map size, and a
system applies it when the zoom moves by more than 10 %. The visible ground at each zoom (5.1)
must lie inside the range: that is the unit test. Start from: desktop 2 cascades at 2048,
browser 1 at 1024 or 2048, Deck 1 at 2048, phone none. These are starting points for item 1's
columns to confirm, not results. Also set `DirectionalLightShadowMap` explicitly: the client
never sets it today.

### 5.5 Characters

Characters are the MORPG's real load (B4).

1. **Hide, do not shrink (S).** Face and hand variants not in use get `Visibility::Hidden`, not
   `scale = 0` (`pose.rs:320-323`). About 40 instances become about 15 per character. Write a
   transform only when it changed; apply remote poses only in view and at a reduced rate with
   distance, as agents already do (`detail.rs:82-88`, `agents.rs:435-510`); give `fluid::adopt` an
   `Added<Mesh3d>` filter.
2. **One mesh per character (L, asset pipeline).** The `tools/assets` builders emit one mesh
   with a joint index per vertex (rigid skinning, no blend weights) and the face as a few small
   swap meshes or an atlas offset. Pose streaming is unchanged: the joints are still the named
   nodes it reads. Bevy 0.20.1 does not batch skinned meshes, so it is one draw per character per
   view: 100 characters x 3 views is 300 draws against about 12,000 instances now
   (**estimated**). Ship the clips once per rig, not once per model (105 to 129 clips are
   embedded in each of 71 files, 214 MB, **measured**).
3. **True instancing (L, only past about 200 characters on screen).** A custom material reading
   per-instance joint matrices from a storage buffer. Not needed for the first product.

LOD: beyond about 40 m from the lens freeze the pose (agents already do) and drop the face
parts; on phones a blob shadow instead of a cascade. Props are already one entity with a shared
mesh; add `NotShadowCaster` under a size threshold and a `VisibilityRange` for small props.

### 5.6 Plants

Near-size plants are the heaviest meshes in the client. **Measured** (a scratch count with the
same rule as `plants.rs:284-337`, full grown, mean of four seeds):

| Species | Voxels | Near quads | Triangles | Vertex + index MB |
| --- | --- | --- | --- | --- |
| Oak | 63,490 | 123,166 (one seed 190,796) | 246,333 | 19.7 + 3.0 |
| Autumn maple | 48,167 | 98,175 | 196,350 | 15.7 + 2.4 |
| Acacia | 35,336 | 69,720 | 139,441 | 11.2 + 1.7 |
| Swamp tree | 28,209 | 63,162 | 126,324 | 10.1 + 1.5 |
| Birch | 25,422 | 47,461 | 94,922 | 7.6 + 1.1 |
| Pine | 21,396 | 45,497 | 90,995 | 7.3 + 1.1 |
| Palm | 2,971 | 6,921 | 13,843 | 1.1 + 0.2 |

The far size (block size) is 893 to 7,283 quads. The near range is 18 m plus or minus 2 m of the
**camera** (`plants.rs:38-40`, `:73-82`), and each near tree is drawn in the camera view and
every cascade it reaches. Growing one oak took 24 ms and the face scan 18 ms in the scratch
crate; a new oak variant is a hitch of about 50 ms or more (**estimated**). A plain greedy merge
only halves the count (190,796 -> 92,641 for one seed, an upper bound): crowns are noise, so the
fix is the size policy. In top-down mode use a **12.5 cm** middle size (about a quarter of the
quads, an oak near 30,000, **estimated**), keep the block size beyond 30 m, merge coplanar
same-colour faces, and grow and mesh off the frame through `Work<T>` (`client/jobs.rs:17-39`).
Past a zoom of 20 m everything is already the far size, by accident.

### 5.7 Roofs and crowns

A top-down camera must see inside buildings. The editor's layer slice already cuts every block
face above a height in the shader (`block.wesl:326-328`, `editor/slice.rs:93-113`), and the cut
geometry still casts shadows, which is what a roof cut wants. Reuse it as a per-player cut
height when the player is under a roof. It is a uniform on the shared material, so step it,
do not animate it every frame (that is B7 again). Crowns between the lens and the player fade
(plant entities whose bounds cover the player on screen) or take a screen-space cut-out.

### 5.8 Quality tiers

The two knobs stay: `Profile` / `Detail` for distances and budgets (`detail.rs:92-236`) and
`Level` for passes (`lib.rs:700-708`, `outdoors.rs:1996`, `:2463`). The proposal is a second
set of `Detail` rows chosen while the camera is top-down, not new machinery. Every number is a
**starting point to measure** (item 1 and 2), not a result.

| | Phone (wasm) | Browser (wasm) | Deck | Desktop | High |
| --- | --- | --- | --- | --- | --- |
| View (column) | 32 m, zoom up to 20 m | 48 m, zoom up to 32 m | 48 to 64 m | 64 m | 64 to 96 m |
| Far rings, sky dome | 0, hidden | 0, hidden | 0, hidden | 0, hidden | 0, hidden (1 ring only if the pitch is unclamped) |
| Shadows | none; blob under characters | 1 cascade, 1024 to 2048 | 1 cascade, 2048 | 2 cascades, 2048 | 2 to 3 cascades, 2048 |
| Anti-aliasing | none | FXAA | none | MSAA 4x or SMAA | MSAA 4x or SMAA |
| HDR, bloom | off | bloom only if measured affordable | on | on | on |
| Depth of field | off | off | off | off | off (tilt-shift optional) |
| Block shader | no parallax, relief or cloud shadow | same | no parallax | relief; parallax within 1 cm footprint | parallax, relief, cloud shadow |
| Cloud shadows | off | on (shader drift) | off | on | on |
| Environment map | flat ambient | flat ambient (as now) | flat ambient | filtered once per change | same |
| Volumetric fog | off | off | off | off | off |
| Water level | 0 | 1 | 1 | 2 | 2 |
| Texture px, anisotropy | 128, 2x | 256, 4x | 256 | 512, 8x | 512, 8x |
| Plants | block size, 24 m | block size, 12.5 cm within 16 m, 40 m | | same, 64 m | same, 96 m |
| Cover | off | 400, no shadows | | 800, no shadows | 800 |
| Point lights | 6 | 12 | 12 | 24 to 32 | 32 or more |
| Portal echoes | still image | 1 live, throttled | 1 live, throttled | 1 to 2 live | live |
| Animated agents | 8 | 16 | 16 | 32 to 64 | 64 |
| Weather step | server keyframes only | 1 Hz or coarse grid | as desktop | as now | as now |
| Auto quality | on, steps back up | on | on | opt-in | off |

Today's auto quality only steps `Level` down, never `Detail`, and never back up
(`detail.rs:483-490`, `lib.rs:598-629`), though the Deck notes say the frame went to `Detail`
(`detail.rs:152-158`). With tiers this far apart it should also choose a tier from the adapter
name at start.

### 5.9 What to use in Bevy 0.20.1, and what to leave

- **Use:** the existing `VisibilityRange` for props and character face parts; `NotShadowCaster`;
  `Visibility::Hidden`; `Projection::Perspective { far }`; `CascadeShadowConfigBuilder` and
  `DirectionalLightShadowMap`; `Msaa::Off` with the `bevy_anti_alias` FXAA or SMAA; Bevy's
  native multi-draw (nothing to build); the existing `Work<T>` job type for plants and
  replans.
- **Do not adopt:** occlusion culling (needs a depth prepass and the native culling mode; a
  top-down view has almost no occlusion); a depth prepass (not worth a fifth view's
  submissions in the browser; make the shader cheap); a Bevy upgrade (nothing here needs one).
  Region merging and instanced skinning are deferred (5.3, 5.5).
- **Check before relying on it:** that Bevy keeps the filtered env-map textures when
  `GeneratedEnvironmentMapLight` is removed (item 8's first step).

### 5.10 Owner decisions flagged

1. **A protocol bump** (to 22) for the column `View`. Everything else in 5.2 needs none.
2. **The character asset format**: rigid-skinned single mesh, clips once per rig. It changes
   `tools/assets`, `pose.rs` rig discovery, the avatar workflow and the review bot's checks.
3. **ADR 0021 (indirect-light probes) conflicts with far field off.** The probes trace the
   64-tree, which the client builds from far tiles (`far_tree.rs:235-340`). A top-down world with
   zero rings has no far tiles and no tree. Either the tree is built from near chunks or the ADR
   is parked for top-down worlds. Not an audit finding to act on.
4. **Parking the orbit fall, the sky station and the planet's far field** for this product
   (section 6.7).
5. **Making Diablo the default camera** and where building goes (a build-mode toggle).

## 6. Gaps for the MORPG / MUD direction

This section condenses the gap analysis (a `sonnet` read of the code against the target; "built"
means code was found, "designed" means only a doc says so). Nothing in it was measured; capacity
claims come from code reading and AGENTS.md's own estimate.

### 6.1 Entities and NPCs

- **Exists.** Entity components `Portal, Spawn, Objective, Settings, Prop, Node, BiomePaint,
  Trigger, Agent, Waypoint` (`crates/vox-core/src/entity.rs:293-305`; the order is wire and
  format). Agents with a def, a nav profile, a brain, dialogue, needs and moods, and roles
  (`agent.rs:61-85`, `:316-325`). Behaviour trees as data in a closed node list (`brain.rs:59-65`)
  with `strike` as an intent the server decides (`brain.rs:198`, `:484`, `:1052`). Nav: block A*
  with a chunk-corridor search. A server module (`bins/vox-server/src/agents/*`, 5.2k lines): 10
  Hz tick (`agents/mod.rs:69`), wake radius 64 m, at most 128 awake (`:46`, `:48`), at most 256
  placed per world and 64 per zone (`:65-67`), persistence, per-account memory, taming,
  carrying and selling, laws. Per-player agent interest (`agents/tick.rs:88-90`, `:341-391`).
- **Missing.** Agent health and death ([ai-navigation.md](ai-navigation.md) says "Agents have no
  health yet"); ranged attacks, abilities, aggro, loot, respawn timers, spawners; authoring an
  agent in-game (defs, brains, dialogue are files in a world folder, `vox-format/src/level.rs:183-196`;
  the signed-pack `Kind` list has no agent kind, `signed_pack.rs:79-94`); a Luau agent API
  (`data/scripting/vox.d.luau:50-125` has no `vox.agents`); an editor panel for agents; Builders
  (plot owners) cannot place an agent (`edit.rs:452`, `:536`; a Builder gets `NotYours`).
  256 agents a world cannot hold a MUD city.
- **Approach.** Add `hp`, `attack`, `loot`, `respawn` to `AgentDef` (data, validated by
  `AgentDefs::parse`); a server `hit_agent` gated by the `harm` law, reach and ray, built on
  `Intent::Strike` and `land_strikes`; an editor Agent panel; a Builder-level "plot NPC" from a
  whitelist of profession defs with a per-plot cap. Risk: pathing is on the world thread
  (off-thread pathing is only designed); `agent_send` is O(players x agents) per tick.
- **Effort:** L (combat on agents M, authoring M to L). **Verdict: keep.** This is the MUD engine.

### 6.2 Combat and action

- **Exists.** `vox-core/src/health.rs` (half-hearts, `MAX_HP = 20`, opt-in `"damage": true`,
  fall, heat, breath); server `world/health.rs`; Luau `vox.players.damage` and `heal`; the law
  verb `harm` (a sanctuary can refuse damage); the camera modes `First, Behind, Diablo`
  (`client/camera_modes.rs:6-14`) with click-to-move on Diablo (`controls.rs:156-158`,
  `:450-465`); controller bindings and hints; HUD hearts, hotbar, wheels; a server move check
  (distance budget at 11 m/s sideways, 9 m/s up, `moves.rs:11-16`; `--trust-moves` turns it off).
- **Missing.** Any hit message: no `ToServer::Attack`, `Cast`, `Hit` or `UseItem`
  (`wire.rs:356-466` is the full list); no hit detection, projectiles, cooldowns or status
  effects; player-versus-player and player-versus-NPC damage; **server-authoritative player
  movement** (`ToServer::Pose` is the client's claim, accepted if plausible,
  `world/message.rs:232-340`); latency compensation (only the last pose and a velocity
  estimate, `message.rs:285-294`); target selection, combat HUD, floating numbers, death and
  respawn mechanics beyond Limbo; stats and progression. In Diablo mode left click is walk and
  right click is build (`controls.rs:156-158`): a MORPG needs left click as attack or interact.
- **Approach.** A pure `vox-core::combat` module in the style of `health.rs` and `moves.rs`, an
  ability table in JSON (like `data/reactions.json`), a `ToServer::Ability { id, aim }`
  resolved **on message arrival** against the server's own positions (the 100 ms tick is too
  coarse for hits), using `ray`, `sweep` and `body` boxes. A ring buffer of about 250 ms of
  positions for rewind. Keep client movement authoritative for now and run `Body::travel` on the
  server for PvP only (agents already do, `agents/steer.rs`). A `Combat` camera preset: Diablo at
  a fixed three-quarter tilt, left click targets, building behind a toggle.
- **Risk.** The biggest correctness risk in the project: spoofed melee within the speed budget.
- **Effort:** L for a usable loop, M for movement authority. **Verdict: build; this is the core.**

### 6.3 Inventory, items, shops, trade

- **Exists.** `data/items.json` (80 items) read by `vox_core::item::Items`; agent bags on the
  blackboard; the shop (dialogue effect `Shop`, `dialogue.rs:63-76`, `agents/shop.rs`): a
  `player_bag(account, item, count)` table, coins as `coin_copper`, a 100-coin starter purse,
  one transaction per trade so a modified client cannot mint (`shop.rs:31`, `:45`, `:59-90`);
  the directory's economy (Authority, per-world currencies, a ledger, plots, raids,
  entitlements: `bins/vox-directory/src/game.rs`); law fines in a currency; hotbar and block wheel
  (block palette only).
- **Missing.** A server inventory: the design lists `ToClient::Inventory`, `ToServer::MoveItem`,
  `UseAgent` ([items.md](items.md) section 3) and none is in `wire.rs`. Equipment, item use,
  world item entities (`Component::Drop` is not in `entity.rs:293`), pickup, loot, crafting. A bag
  panel (the bag shows only as "You have N coins" in the talk panel). Player-to-player trade
  (`Verb::Trade` exists in the laws; "cast, summon, trade and take have no message of their
  own yet", `world/laws.rs:7-8`). A bridge between the world's `coin_copper` and the directory's
  per-world currency (two unconnected wallets). Guests have no bag. No `vox.items.*` for Luau.
  Shop authoring (prices are fixed formulas in `trade.rs`).
- **Approach.** Promote `player_bag` to slots with `Inventory` and `MoveItem/UseItem/Drop`
  messages, reusing the single-transaction pattern; decide one source of truth for gold; append
  `Component::Drop`, capped like props; a two-sided confirmed swap for trade; a pack kind for
  items so creators can add them.
- **Effort:** L inventory, UI and drops; M trade; S Luau give and take. **Verdict: keep and extend.**

### 6.4 Quests, dialogue, memory

- **Exists.** Dialogue graphs of up to 64 nodes, 4 choices and 4 effects per node
  (`dialogue.rs:25-34`), conditions `flag, not_flag, hours, mood, chance`, effects `Remember,
  Forget, Emote, Gossip, Shop` (`dialogue.rs:63-76`); per-world NPC memory in an `agent_memory`
  table, 32 flags a row, 65,536 rows, 180-day expiry (`agents/memory.rs:1-20`, `:54-70`);
  waypoints; an objective for dungeon completion; raids and parties through the directory.
- **Missing.** Any quest model (not a line of code; only a design mention); dialogue conditions
  and effects on items, coins, counters, levels, factions; memory per placed NPC (it is per
  def); a per-player key-value store (Luau `ctx.state` is per trigger, `vox.d.luau:33-37`);
  progress that travels between worlds; quest authoring in the editor.
- **Approach.** A closed JSON grammar in `vox_core::quest` shaped like `dialogue.rs` (steps:
  kill, fetch, talk, reach, flag), a `player_state(account, key, value)` table beside
  `agent_memory`, new dialogue conditions and effects (`quest_step`, `give_item`, `take_item`,
  `give_coins`, `start_quest`), `ToClient::Quests` and a journal panel.
- **Effort:** L (grammar M, persistence S, client UI M, editor UI M). **Verdict: build.** Without
  a model every creator will invent quests from `remember` flags and nothing will be queryable.

### 6.5 User-authored content

- **Exists.** Luau triggers (`scripting.rs`, `script_host.rs`, `triggers.rs`; events `enter,
  leave, use, state, signal, tick, after, verb`; a sandbox with 20,000 interrupt points a call,
  2 ms CPU a tick for all scripts, 32 calls a tick, 8 MiB per VM, 24 MiB a world,
  `scripting.rs:71-84`, `triggers.rs:34`; [scripting.md](scripting.md)); laws and zones with
  five dials (`vox-core/src/rules/`, `world/laws.rs`); the editor (7,987 lines in
  `vox-world/src/editor/` and the site's panels: boxes, fill, copy and paste, templates, stamps,
  portals, props, nodes, biome paint, undo, scripts); generators and templates; signed packs
  (`Blocks, Shapes, Reactions, Materials, Texture, Prop, Model, Sound, Font, Image, Data,
  Circuits`, `signed_pack.rs:79-94`); the directory's workspaces, listings, releases, sessions,
  invites and review queue.
- **Missing.** Editor panels and upload messages for the MORPG nouns (NPC, shop, quest, item,
  ability, loot table, spawner); Builder-tier creation of anything but portals and props
  (`edit.rs:356-404`); Luau reach into agents, items, quests, per-player storage; a script budget
  per area (it is world-wide: 2 ms and 32 calls for everyone); pack kinds for agents, dialogue,
  items and scripts (the design allows a `script` kind, `signed-packs.md:46-47`; the code has
  none); a zoning of one world into areas with separate rights and budgets (plots are 16 x 16 m
  only); content-level moderation of live edits; [one-world.md](one-world.md) is "nothing built".
- **Approach.** Treat each creator area as **a world in a workspace**: the directory already
  models listing, release, session, portals and tickets. A separate world thread gives isolated
  script and AI budgets for free, at the cost of one `vox-host` world per area; `--idle-stop`
  makes an idle area free. Add a single `PutData { kind, name, json }` upload validated by
  `AgentDefs::parse`, `brain::validate`, `Dialogue::parse` and stored as world blobs (the
  `PutScript` and `vox-format::script` pattern); editor panels on top; `vox.agents`, `vox.items`
  and a capped per-world and per-player `store` in the host API; pack kinds `Agents`, `Dialogue`,
  `Items` (data only).
- **Risk.** Free-form creators will hit the caps (4 choices, 64 nodes, 256 agents, 4,000
  entities a zone: `edit.rs:16`, `dialogue.rs:25-34`, `agents/mod.rs:65`).
- **Effort:** L (editor and upload M each, Luau API M, pack kinds S to M). **Verdict: keep, and this
  is the creator story.**

### 6.6 Server capacity and netcode

- **Exists.** One OS thread per world, many worlds per `vox-host` process routed by path
  (`lib.rs:747-751`, `world.rs:130`); interest management for blocks and far tiles
  (`interest.rs:1-12`) and for agents; per-player bounded queues with droppable kinds; token
  buckets for edits, use and voice; `max_players` default 100 (`lib.rs:352`); shards by planet
  tile region (`vox_core::shard`, `vox-host/src/shard.rs`); SQLite with 3 s flush, snapshots,
  Litestream, restore; postcard with a 64 KiB frame cap and untrusted-input checks everywhere;
  resume tokens and promoted sockets; a witness test client (`tools/witness/`).
- **Missing or weak.** **The pose relay is a full broadcast**: `world/message.rs:312` sends
  every `Pose` to every other player and every watcher at 30 Hz (`proto.rs:23`); no distance cull,
  no rate scaling, no delta. About 297,000 messages a second at 100 players (**estimated**; AGENTS.md
  itself says 25 to 40 players a world, from the 2026-11-28 audit). Everything shares one
  thread with no tick governor (`sim_ms` is published, nothing sheds by it). `agent_send` and
  `talk_check` are O(players x agents). The tick event goes through the same 4,096 queue as client
  messages (`lib.rs:754-757`). **No load tool exists.** No position history for combat. The wire
  carries opaque pose blobs the server does not read, so it cannot see facing or "attacking".
  No chat text message at all in `ToServer`; no guilds, mail or auction. A busy town has no
  horizontal scale.
- **Approach.** Measure first with a bot client (the link code plus the witness runner); then a
  pose interest filter (full rate within 32 m, 10 Hz to 96 m, none beyond, using the per-player
  interest and the `AgentChange` near and far split as the pattern); optional subsystems
  (weather, light, water, fire) behind per-world settings and a tick governor; keep "one area =
  one world = one thread" and use instancing (`--instances`) as the relief valve.
- **Effort:** M (pose interest and bots), M to L (governor, off-thread pathing), L for a
  multi-process area (avoid). **Verdict: keep the model; fix the broadcast before any population.**

### 6.7 Keep, drop, freeze

**Superseded in part (2026-12-19, the owner):** the planet stays and grows to Earth size or larger
([ADR 0024](../decisions/0024-planet-scale.md), [planet-scale.md](planet-scale.md)); the orbit
fall, the station, the far march and the probes are archived out of the mainline engine as a
research track. The far field is off in the top-down
profile and replaced in first person by a generated horizon. The project is now an engine with
realms ([ADR 0023](../decisions/0023-engine-realms-and-identity.md)). The table below is the
original recommendation.

| Keep | Drop, freeze or gate |
| --- | --- |
| The world server's structure (authoritative edits, laws, entities, triggers, persistence) | **Orbit fall and the sky station** (`vox-core/src/travel.rs:154-175`, the `orbit` world, `sky-station.md`, `outdoors::station`, the station code in `sky.wesl`) |
| Agents, brains, nav, dialogue, shops, laws, zones | **Planet-scale generation and its edges** (generator, tectonics, tile edges, ghosts, `neighbours.rs`, `LINK_PROTOCOL`, planet shards) and **the 256 m far field** (`octree`, `tree64`, `probes`, `far_march`, `far_rings`, `far_tree`, `client/far*.rs`): the gap note counts about 9,000 lines each; keep a flat or template generator with a modest view |
| The directory: workspaces, listings, releases, sessions, currencies | Weather, lightning, water, fire and snow, light propagation: **gate by world setting**, do not delete |
| Signed packs, the editor, Luau, the Diablo camera | Vox Stream, `vox-relay`, `vox-voice` analysis: outside the direction |
| Portals, tickets, `vox-host` routing (the "areas" model) | |
| `vox-core::body` and `moves`, the editor, the shop, laws | |

All of the "drop" column are the owner's to decide. The first-person, planet and far-march work
exists, is tested, and may still serve other products; freezing is cheaper than deleting.

## 7. Prioritised recommendations

One merged list, de-duplicated. Order: measurement, cheap wins, then structure, then the MORPG
core. Sizes: S under a day, M a few days, L a week or more. Each item is small enough to hand
to a writer; **(new)** marks a test or script the item adds. Sources: near `W#` (the near-field
note), far `#`, gaps `#`.

**Filed as beads:** epic `vox-p2k` (label `audit-2026-12-19`); item *n* is `vox-p2k.<n>`.
Items 1 to 10 are P1, 11 to 21 P2, 22 to 28 P3. Related open beads, not duplicated: item 3 and
`vox-6iq.1.17` (bot load test), item 14 and `vox-6iq.1.16` (poses by interest), item 6 and
`vox-9qu` (ring entities), item 9 and `vox-21n.2` (no MSAA at Low and mobile).

**1. Frame log: every pass, the entity counts, and a render scale in measurement mode.** (S)
Source: W1, far 2.
- Files: `bins/vox-client/src/measure.rs` (`:12`, `:259-264`, `:392-394`), `bins/vox-client/src/perf.rs`
  (`:33` `RENDER_SPANS`), `bins/vox-client/src/lib.rs:287-289`.
- Steps: (1) add columns for the shadow passes, bloom, depth of field, tonemapping,
  `lightprobe_*` (the env-map filter) and volumetric fog; (2) add counts of `Mesh3d`, chunk
  parts, ring, plant and character entities; (3) let `--render-scale` take effect when
  `VOX_FRAME_LOG` is set (an explicit flag only); (4) update the header test.
- Acceptance: `cargo test -p vox-client measure` -> pass; a run of `tools/dev/perf_bench.sh
  ~/.cache/voxtmp/perf baseline` -> a summary with the new columns filled and the render-scale
  runs differing in `frame_ms`.

**2. Commit the top-down bench.** (S) Source: far 1, W1.
- Files: new `tools/dev/topdown_bench.sh` (from the lead's `/tmp/vox-audit/bench.sh` and
  `bench_host.sh`; models `tools/dev/far_bench.sh`, `perf_bench.sh:59-67`).
- Steps: views `camera:diablo;zoom:13` and `zoom:45` on the islands, sea, yard, and (through
  `vox-host`) Home and Town; configs default, `VOX_FAR_FAR=0`, `VOX_FAR_VIEW_M=64`,
  `VOX_FAR_CLOUD_SHADOWS=0`, `--quality low`, `--detail browser --quality medium`; one
  `VOX_PERF_CAPTURE=30` run per view for all passes; a summary table in the style of 4.2.
- Acceptance: `bash -n tools/dev/topdown_bench.sh` -> pass; a run on a machine with a display
  writes one `*.summary.txt` per view and config.

**3. A bot load tester.** (M) Source: gaps 2.
- Files: new `bins/vox-bots/` (or `tools/loadtest`) using `vox-link` and `vox_core::wire`;
  `tools/dev/loadtest.sh`; `bins/vox-server/src/world/stats.rs` (read only).
- Steps: connect N guests to a `--trust-moves` local world, random-walk, send `Pose` at 30 Hz,
  poll `Stats`, write a CSV of `sim_ms`, bytes out and dropped messages against N.
- Acceptance: `tools/dev/loadtest.sh --players 50 --secs 30` -> a table and exit 0 with no
  dropped reliable message.

**4. A far plane fitted to the zoom.** (S) Source: lead's measurement; far 5 (part).
- Files: `crates/vox-world/src/client/camera.rs:28-91` (and the camera spawn at
  `bins/vox-client/src/lib.rs:685-713`).
- Steps: a pure `far_for(mode, zoom, pitch)` giving the camera-to-ground ray length of 5.1 with a
  margin (start from twice the table's farthest ray: 34 m at zoom 13, 78 m at 45; measure, do not
  assume); set `Projection::Perspective { far, .. }` when it changes by more than 10 %; first
  person keeps 1000 m. Mark the mechanism as an inference in the commit.
- Acceptance: `cargo test -p vox-world far_plane_fits_zoom` (new: every visible ground distance
  of 5.1 is inside the far plane at zoom 4, 13, 25, 45) -> pass; `tools/dev/topdown_bench.sh`
  Home `diablo13_high` -> frame median clearly under the baseline 28.1 ms and main opaque GPU
  under 11.6 ms.

**5. Make Diablo the default camera, and fix the stale comment.** (S) Source: lead's ruling 1.
- Files: `crates/vox-world/src/client/mod.rs:577`, `crates/vox-world/src/client/controls.rs:156`.
- Steps: the default `cam_mode` becomes `CamMode::Diablo` for the new product (a `--camera`
  start option or a world setting keeps first person for the others); correct the doc comment.
- Acceptance: `cargo test -p vox-world cam_mode_default` (new) -> pass; `cargo check -p
  vox-client --target wasm32-unknown-unknown` -> clean.

**6. A top-down render profile, and the sky re-anchored.** (S) Source: W3, far 5, far 10.
- Files: `crates/vox-world/src/detail.rs:92-240`, `crates/vox-world/src/client/mod.rs:1137-1150`
  (`view_now`), `crates/vox-world/src/client/receive.rs:475-490`,
  `crates/vox-world/src/outdoors.rs:1952-1967` (dome), `:2376-2412` (rain), `:2465-2466` (fog),
  `bins/vox-client/src/lib.rs:668-708`.
- Steps: (1) a pure `Detail::for_camera(mode)` giving the 5.8 rows while Diablo (rings 0, a
  smaller radius, volumetric fog off, depth of field off); (2) the dome hidden and the clear
  colour set to the fog colour while the pitch is steeper than about 30 degrees; (3) rain and
  the fog box centred on the camera's focus at ground height.
- Acceptance: `cargo test -p vox-world for_camera` (new) -> pass; `cargo test -p vox-world
  topdown_sky` (new) -> pass; bench: Home `diablo13_high` -> `far_rings` 0 and frame median
  near the measured 14.0 ms.

**7. Cascades and casters fitted to the camera.** (S) Source: W6, far 6, far 7.
- Files: `crates/vox-world/src/outdoors.rs:1981-2005`, `crates/vox-world/src/cover.rs:324-334`,
  `crates/vox-world/src/plants.rs:679-689`, `crates/vox-world/src/client/far_rings.rs:335-380`.
- Steps: (1) a pure `cascades_for(mode, zoom, level)` applied on change; (2) `NotShadowCaster`
  on rings, cover and small plants; drop the formatted `Name` in release; (3) an explicit
  `DirectionalLightShadowMap` (1024 for the browser tier).
- Acceptance: `cargo test -p vox-world cascades_for` (new: zoom 4, 13, 45 inside the range)
  -> pass; item 1's bench: islands `diablo13_high` GPU shadow column below baseline.

**8. Filter the environment map once per change.** (S) Source: far 4.
- Files: `crates/vox-world/src/outdoors.rs:2140-2172`, `crates/vox-world/src/portals.rs:806-812`.
- Steps: check first that Bevy keeps the filtered textures when the generator component goes;
  take `GeneratedEnvironmentMapLight` off a few frames after it is inserted and keep the
  `EnvironmentMapLight`; re-insert when stale; the echoes likewise.
- Acceptance: `cargo test -p vox-world env_map` (new) -> pass; a capture (needs a display)
  shows no `lightprobe_*` time in steady state.

**9. The post stack by camera and tier.** (S) Source: W13, far 8.
- Files: `bins/vox-client/src/lib.rs:603-628`, `:679-713`, `crates/vox-world/src/detail.rs:432-448`,
  `crates/vox-world/src/materials.rs:180-186`, `:972-978`.
- Steps: no depth of field while top-down; `Msaa::Off` with FXAA for the browser and phone
  profiles; anisotropy by tier; a tier picked from the adapter at start; decide the browser's
  Medium (the 2026-12-05 audit's open question, `audit-2026-12-05.md:120-122`).
- Why it ranks here: the window re-test (section 4.3) puts about 14 ms of High's 18 ms extra
  cost at 1080p in per-pixel post and MSAA work on the 890M (**measured**); this is the largest
  lever left on hand-built worlds once the rings are gone.
- Acceptance: `cargo check -p vox-client --target wasm32-unknown-unknown` -> clean; `cargo test
  -p vox-world detail` -> pass.

**10. Stop writing shared materials on timers.** (S) Source: W2, far 3.
- Files: `crates/vox-world/src/outdoors.rs:2589-2638`, `:2414-2458`;
  `assets/shaders/block.wesl:63-66`, `:115-135`; `crates/vox-world/src/blocks.rs:2145-2148`.
- Steps: send the cloud drift as an origin and a velocity and let the shader add
  `velocity x globals.time`; compare the water's waves and the flame's wind with a tolerance
  instead of `!=`; a test counts material writes over simulated frames.
- Acceptance: `cargo test -p vox-world steady_clouds_do_not_touch_the_block_material` (new)
  -> pass; the bench with this change against baseline on the planet -> no worse (the effect is
  expected to be small: section 4.3, finding 4).

**11. The block shader by level and footprint.** (S) Source: W7.
- Files: `assets/shaders/block.wesl:213-250`, `:321`, `:393-418`, `:507-513`;
  `crates/vox-world/src/blocks.rs:1973`, `:2125` (`params.z` is unused; carry the level there);
  `crates/vox-world/src/client/chunks.rs:358-367`.
- Steps: parallax only when the footprint is under about 1 cm and the level is High; relief and
  cloud shadow by level.
- Acceptance: `tools/dev/state_shots.sh /tmp/shots` (pictures unchanged at High, by eye) and
  item 1's `gpu_main_opaque_ms` at Medium below baseline.

**12. No job for a faceless chunk; cheaper intake.** (S) Source: W5.
- Files: `crates/vox-world/src/client/chunks.rs:419-434`, `:580-623`;
  `crates/vox-world/src/client/mod.rs:2101-2118`; `crates/vox-world/src/client/receive.rs:705-719`.
- Steps: skip air, or uniform sealed with uniform sealed neighbours, before `chunk_job`;
  `note_chunk_lights` asks the palette first and keeps lights per chunk; size the region copy to
  what the chunk needs (no water: no 16 below).
- Acceptance: `cargo test -p vox-world job_tests` -> pass, with a new test that a buried chunk
  starts no job.

**13. Characters: hide instead of shrink, and write less.** (S to M) Source: W8.
- Files: `crates/vox-world/src/pose.rs:300-325`, `crates/vox-world/src/client/avatar.rs:77-113`,
  `crates/vox-world/src/fluid.rs:86-95`, `crates/vox-world/src/agents.rs:435-510`.
- Steps: face masks set `Visibility`; write a transform only when it differs; hold remote poses
  beyond the view or the animated cap; an `Added` filter on `adopt`.
- Acceptance: `cargo test -p vox-world pose` -> pass, with a new test that a masked part is
  hidden and an unmasked one visible.

**14. A pose interest filter.** (M) Source: gaps 1.
- Files: `bins/vox-server/src/world/message.rs:305-315`, `bins/vox-server/src/world.rs`
  (`broadcast`), `bins/vox-server/src/interest.rs`.
- Steps: a per-player position and chunk; `broadcast_near(pos, radius_m, msg, except)`; full rate
  inside 32 m, 10 Hz to 96 m, none beyond; `Joined` stays global or enters with interest; a test
  with N players far apart.
- Acceptance: `cargo test -p vox-server pose_interest` (new: a far player gets no `Pose`, a near
  one does) -> pass; item 3's run shows `sim_ms` lower at the same N.

**15. The view's shape: a column, and a world that says its view.** (M, protocol bump; owner's
decision) Source: W4, far 13.
- Files: `crates/vox-core/src/wire.rs:494-512`, `bins/vox-server/src/interest.rs:84-115`, `:214-224`,
  `crates/vox-world/src/client/mod.rs:1137-1150`, `:1231-1247`,
  `crates/vox-world/src/client/far_rings.rs:763-770`, `bins/vox-server/src/flags.rs:87-102`.
- Steps: `up` and `down` on `View`, clamped by `sane`; the server's wanted set and the client's
  drop rule use the column; a world setting `"view": {"radius_m", "rings", "camera"}` replacing
  host flags; tests for both shapes.
- Acceptance: `cargo test -p vox-core wire` and `cargo test -p vox-server interest` -> pass;
  `cargo test -p vox-server flags` -> pass.

**16. Plants: a middle size, off-frame builds, fewer quads.** (M) Source: W10.
- Files: `crates/vox-world/src/plants.rs:36-58`, `:62-95`, `:284-337`, `:663-672`.
- Steps: a 12.5 cm size in place of 6.25 cm when top-down; grow and mesh through `Work<T>`;
  merge coplanar same-colour faces.
- Acceptance: `cargo test -p vox-world plants` -> pass, with a new test that an oak's middle
  mesh is under 40,000 quads (the baseline is 123,166).

**17. The browser frame: weather and portal echoes.** (S) Source: far 11, far 12.
- Files: `crates/vox-world/src/client/hud.rs:8-40`, `crates/vox-world/src/portals.rs:560-571`,
  `:651`, `:780-783`.
- Steps: step the weather at 1 Hz in wasm or split a step over frames; at most N live echo
  cameras, nearest first, rendered every k-th frame while top-down; pass the device's cloud level
  into the echo's sky uniform.
- Acceptance: `cargo test -p vox-world weather` and `cargo test -p vox-world echo` (new)
  -> pass; `cargo check -p vox-world --target wasm32-unknown-unknown` -> clean.

**18. Auto quality that steps `Detail`, and back up.** (S to M) Source: far 9.
- Files: `crates/vox-world/src/detail.rs:470-490`, `bins/vox-client/src/lib.rs:598-629`.
- Steps: a pure step function over (view radius, cascades, level) with hysteresis; steps back up.
- Acceptance: `cargo test -p vox-world auto_` -> pass.

**19. Mesher: stop building what is thrown away; merged packed water.** (M) Source: W11, W12.
- Files: `crates/vox-world/src/blocks.rs:873-966`, `:1238-1548`, `:1578-1608`, `:1802-1890`,
  `:924-931`, `:1311-1328`, `:1449-1497`; `assets/shaders/water.wesl:138-190`;
  `crates/vox-world/tests/mesh_bench.rs`.
- Steps: packed-only opaque output written in the job, bounds included; a dense per-slice grid
  in place of the patch `HashMap`; rerun the bench on land and in wasm and decide on the
  bit-mask prototype for pure-cube chunks; deep, still, level water tops merge into quads of up
  to 4 x 4 blocks with a packed vertex.
- Acceptance: `cargo test -p vox-world mesh_equality_tests` -> pass;
  `cargo test --release -p vox-world --test mesh_bench -- --ignored --nocapture` -> milliseconds
  per chunk below the recorded baseline; `MESH_PROFILE_LEVELS=sea cargo run --release -p
  vox-world --example mesh_profile` -> water faces at least 8 times fewer than 1,107,090.

**20. A roof and crown cut for the camera.** (M) Source: W14.
- Files: `crates/vox-world/src/editor/slice.rs:93-113`, `assets/shaders/block.wesl:326-328`,
  `crates/vox-world/src/plants.rs:679-689`.
- Steps: a pure `cut_height_for(body, cells above)`; applied in steps through the existing
  uniform, not every frame; plants over the player fade.
- Acceptance: `cargo test -p vox-world cut_height_for` -> pass.

**21. One mesh per character, clips once per rig.** (L, asset pipeline; owner's decision on the
format) Source: W9.
- Files: `tools/assets/build_animals.py` and the other model builders, `crates/vox-world/src/pose.rs`
  (rig discovery), `crates/vox-world/src/clips.rs`, `crates/vox-world/src/wardrobe.rs`,
  `docs/avatar/avatar-workflow.md`.
- Steps: the builder emits a rigid-skinned single mesh and face swap parts; one clip file per
  rig; the review bot's checks follow.
- Acceptance: a script that prints, per `.glb`, mesh-node count at most 6 and no embedded
  animations for models -> all pass; `cargo test --workspace` -> pass.

**22. Agent health, damage and death.** (L) Source: gaps 3.
- Files: `crates/vox-core/src/agent.rs`, `crates/vox-core/src/health.rs`,
  `bins/vox-server/src/agents/{mod,tick,laws}.rs`, `bins/vox-server/src/world/laws.rs`
  (`land_strikes`), `crates/vox-core/src/wire/agents.rs`, `crates/vox-world/src/agents.rs`.
- Steps: `hp` in defs and a live hp; a world-side `hit_agent(player, agent, dmg)` gated by the
  `harm` law, reach and ray; death removes the agent and schedules a respawn from def data; the
  change goes to players in range.
- Acceptance: `cargo test -p vox-server agent_damage` (new) and `cargo test -p vox-core wire` ->
  pass.

**23. An ability table, `ToServer::Ability`, and rewind.** (L) Source: gaps 4, 5.
- Files: new `crates/vox-core/src/combat.rs`, `data/abilities.json`, `crates/vox-core/src/wire.rs`
  (a protocol bump), `bins/vox-server/src/world/message.rs`, new `bins/vox-server/src/world/combat.rs`,
  `bins/vox-server/src/lib.rs` (`Player`).
- Steps: a data grammar (reach, arc or projectile speed, damage, cooldown, cost, target kind);
  cooldown and rate checked on the server with the token-bucket pattern; resolve on arrival with
  `ray` and `sweep`; apply through `hurt` and `hit_agent`; keep about 8 timestamped positions per
  player and agent (250 ms), clamp the rewind to 200 ms.
- Acceptance: `cargo test -p vox-core combat` and `cargo test -p vox-server ability` (new: a
  refused cooldown, out of reach, a no-damage world, a sanctuary zone) and `cargo test -p
  vox-server rewind` (new) -> pass.

**24. A combat camera preset and HUD.** (M) Source: gaps 6.
- Files: `crates/vox-world/src/client/{camera_modes,camera,controls}.rs`, `input/bindings.rs`,
  `hud.rs`.
- Steps: `CamMode::Combat` (fixed tilt, screen-relative WASD), left click attacks or targets,
  right click is the context action, building behind a toggle; a target frame and an ability bar.
- Acceptance: `cargo test -p vox-world client` -> pass; a `tools/dev/screenshots.sh` capture.

**25. A server inventory, item drops and loot, trade.** (L) Source: gaps 7, 8, 9.
- Files: `bins/vox-server/src/agents/shop.rs`, new `bins/vox-server/src/world/inventory.rs` and
  `trade.rs`, `crates/vox-core/src/wire.rs` (`Inventory`, `MoveItem`, `UseItem`, `Drop`,
  `Trade*`), `crates/vox-core/src/item.rs`, `crates/vox-core/src/entity.rs` (append
  `Component::Drop`), `bins/vox-server/src/world/laws.rs:7-8`, `crates/vox-world/src/hud.rs`, a new
  client panel.
- Steps: slots and stacks validated by `Items`, every mutation in one SQLite transaction
  (`shop.rs:59-90`), delta messages, a session-only bag for guests; one source of truth for
  gold; drops capped like props; a two-sided confirmed swap with the `Verb::Trade` law check.
- Acceptance: `cargo test -p vox-server inventory` (new: over a stack cap refused, double spend
  refused), `cargo test -p vox-server shop` (existing), `cargo test -p vox-core entity` and
  `cargo test -p vox-server player_trade` (new: a modified-client mint refused) -> pass.

**26. Quests.** (L) Source: gaps 10.
- Files: new `crates/vox-core/src/quest.rs`, `crates/vox-core/src/dialogue.rs`,
  `bins/vox-server/src/agents/{talk,memory}.rs` (a `player_state` table), `wire.rs` (`Quests`),
  `crates/vox-world/src/talk.rs` and a journal panel, `crates/vox-format/src/level.rs`.
- Steps: a closed grammar of steps (kill, fetch, talk, reach, flag); dialogue effects
  `start_quest`, `give_item`, `give_coins` and the condition `quest_step`; progress events from
  agent death, pickup and place reach; a journal.
- Acceptance: `cargo test -p vox-core quest` and `cargo test -p vox-server quest` (new: a quest
  survives a world restart; a guest cannot hold one) -> pass.

**27. Authoring: a validated upload, editor panels, a Builder plot NPC, the Luau API.** (L)
Source: gaps 11, 12, 13, 14.
- Files: `crates/vox-core/src/wire.rs` (`PutData { kind, name, json }`),
  `bins/vox-server/src/world/entity_edits.rs` (like `store_script`, `:162`),
  `bins/vox-server/src/agents/cache.rs`, `crates/vox-world/src/editor/bridge.rs`,
  `apps/site/src/features/editor/` (agent, dialogue, shop panels), `crates/vox-core/src/edit.rs`
  (the Builder arm at 356-404), `bins/vox-server/src/script_host.rs`,
  `crates/vox-core/src/trigger.rs`, `data/scripting/vox.d.luau`.
- Steps: accept defs, brains, dialogue and quests from Editors, validate with `AgentDefs::parse`,
  `brain::validate`, `Dialogue::parse`, store as world blobs, hot-load; editor panels; a Builder
  may place a whitelisted-profession agent inside their own plot with a per-plot cap;
  `vox.agents`, `vox.items` and a capped `store` in the host API, charged like existing calls.
- Acceptance: `cargo test -p vox-server put_data` (new: an invalid tree refused, a valid one
  runs), `cargo test -p vox-core edit` (new Builder cases), `cargo test -p vox-server
  script_host_definition_file_matches` (existing) and `cd apps/site && bun test && bun run
  build` -> pass; `tools/test/editor_e2e.py` with a placed agent.

**28. Subsystem switches and a tick governor.** (M to L) Source: gaps 15.
- Files: `bins/vox-server/src/world.rs:143-217`, `bins/vox-server/src/world/sim_tick.rs`,
  `bins/vox-server/src/world/settings_rules.rs`.
- Steps: per-world settings to turn off weather, lightning, light propagation, water and fire;
  each step's time into `Stats`; if `sim_ms` exceeds the budget for k ticks, skip the optional
  steps and log. While there, remove the duplicate `light_send_step` (`world.rs:172-173`) if it
  is one.
- Acceptance: `cargo test -p vox-server tick_governor` (new) -> pass; `tools/dev/loadtest.sh`
  shows `sim_ms` flat as N grows.

**Parked, not numbered:** meshing in a Web Worker (W15, L; only if items 12, 15 and 19 leave the
browser short: acceptance `tools/dev/build_web.sh` and `tools/test/web_e2e.py`); ring replans
off the frame (far 14; only if rings stay for first-person worlds); a larger unshadowed light
pool for the desktop (far 15; `crates/vox-world/src/outdoors.rs:75`, `:1969-1979`,
`:2233-2275`); a chunk-local 8-byte vertex; region merging.

## 8. What is not known, and where the documents and the code disagree

### 8.1 Not known

- **The frame's GPU split.** Shadows, bloom, depth of field, the MSAA resolve, the env-map
  filter: untimed (item 1).
- **Which post pass costs what.** Resolution is now settled (section 4.3: per-pixel work
  dominates High at 1080p); which of MSAA, HDR, bloom, depth of field and volumetric fog takes
  the 14 ms is not (item 1).
- **Whether a far plane culls the rings.** An inference from the missing projection; the test
  is item 4.
- **Why Home at zoom 45 is faster than at zoom 13** (18.5 against 28.1 ms).
- **Any wasm number**: meshing time, draw submission, frame time. Every browser figure is
  derived.
- **Characters**: no frame time with many on screen; zero-scale face parts are believed drawn
  from the code, not seen in a capture.
- **Whether the sky dome is shaded before the terrain** in Bevy's binned opaque phase.
- **Server tick under N players**: no tool. The 297,000 messages a second figure is arithmetic.
- **Plant counts** come from `Species::grow` at full size, four seeds each, not a running
  client.
- **The Home world's drift between runs**: the planet's clock follows the wall clock, so the
  Home A/Bs carry a light difference. One run each, no repeats.
- **The cost of the cloud march, volumetric fog, the env-map filter and an active echo.**

### 8.2 Documents and code that disagree

- **`PROTOCOL` is 21** (`crates/vox-core/src/wire.rs:75`). AGENTS.md says 20 in its conventions.
- **AGENTS.md says "a packed 20-byte vertex"**; it is 24 bytes with the light word
  (`blocks.rs:805-829`).
- **AGENTS.md's ADR line** stops at 0020 (and says 0001-0017 in a second sentence); ADRs 0021
  (indirect-light probes) and 0022 (one pack format) exist.
- **The stale comment** "Diablo camera (the default)" at `client/controls.rs:156`; the default
  is `CamMode::First` (`client/mod.rs:577`). The gap note's "Diablo is the default" repeats it.
- **"CPU-bound, GPU nearly idle"** ([light.md](light.md) line 44 area,
  [teardown-look-and-light.md](teardown-look-and-light.md) line 34 area, and the 2026-12-05
  audit) holds for the main opaque pass only (section 3.9).
- **`render-hot-path.md`** describes `spawn_chunk` and a per-frame sort of the dirty set; the code
  has jobs and a heap (`client/chunks.rs:66-103`, `:540-580`). Its 64-byte vertex with a CPU copy
  for glass, water and flame is GPU-only now, and water is 48 bytes (`blocks.rs:911-931`). Its
  follow-up beads `.28` (water) and `.30` (fewer entities) are not done.
- **`binary-greedy-mesher-2026-12.md`** cites `blocks.rs` lines "about 998, 1199, 1217"; those
  functions are now at about `:1158`, `:1449`, `:1503`.
- **`lib.rs:668-677`** documents the depth of field for a camera 3.4 m behind the head; the
  client also has a camera 4 to 45 m away for which it does nothing.
- **`light_send_step` is called twice in a row** in the tick (`world.rs:172-173`).
- **AGENTS.md's layout table** omits `item.rs`, `dialogue.rs`, `agent_*.rs`, `rules/`,
  `blueprint.rs` and the server's `agents/` folder, which exist (reported by the gap
  analyst; not re-checked file by file).
- **The measurement mode ignores `--render-scale`** (`bins/vox-client/src/lib.rs:287-289`),
  by design ("pictures and measurement runs keep the window they ask for"); the audit's render
  scale runs did not know.
- **The `docs/design` index in AGENTS.md** does not list this file or [audit-2026-12-05.md](audit-2026-12-05.md)'s
  successor; add this document when it is accepted.

### 8.3 How the citations were checked

About 35 `path:line` citations were re-read for this report and found correct, including:
`client/mod.rs:577-578` (default `CamMode::First`, zoom 13), `client/controls.rs:156` (the stale
comment), `wire.rs:75` (`PROTOCOL = 21`), `wire.rs:494-504` (`View`), `outdoors.rs:1981-1991`
(cascades), `:2618-2636` (the drift write), `:2154-2171` (the env map), `:2084-2086` (the drift
rate), `:75` (12 lights), `:2215` (fog insert), `:233-239` (rain rig), `:2465-2466` (fog box),
`client/camera.rs:85-91` (tilt), `pose.rs:306-323` (rewrite and zero scale),
`fluid.rs:86-95`, `measure.rs:12` and `:392-394` (the timed spans), `bins/vox-server/src/lib.rs:744-759`
and `world.rs:130-132` (the loop and the 100 ms tick), `world.rs:172-173` (the double
`light_send_step`), `interest.rs:102-115` (the sphere), `client/chunks.rs:358-367`,
`blocks.rs:1030-1038`, `lib.rs:417-431` (the schedule), `plants.rs:36-42`,
`client/receive.rs:480-490` and `:766-772`, `lib.rs:668-678` and `:700-709`,
`portals.rs:804-813`, `client/hud.rs:34-40`, `bevy_pbr-0.20.1/src/material.rs:735-746`, and
`bins/vox-client/Cargo.toml:59` (`webgpu`). One new finding came out of the check:
`lib.rs:287-289`. Bevy-source line numbers other than `material.rs:735-746` were taken from the
co-analysts' notes and not re-read.

## 9. Related documents

In okf: `status/engine-rendering-audit-2026-12-19` (this audit), `status/topdown-frame-measurements-2026-12-19`
(the numbers in section 4). Beads: epic `vox-p2k`.

- [audit-2026-12-05.md](audit-2026-12-05.md): the previous audit (engine, look, vox.pet).
- [render-hot-path.md](render-hot-path.md): measured meshing costs.
- [far-bench-2026-11-28.md](far-bench-2026-11-28.md): the far-march bench and why it is off.
- [load-performance.md](load-performance.md): loading a world, measured.
- [teardown-look-and-light.md](teardown-look-and-light.md): the look, and the Low-quality A/B.
- [light.md](light.md): authored light, grading, the per-cell light field.
- [clouds.md](clouds.md): the sky's clouds and the cloud-shadow option.
- [binary-greedy-mesher-2026-12.md](binary-greedy-mesher-2026-12.md): the mesher prototype.
- [modularization.md](modularization.md): the file-size ratchet and the world-thread split.
- [ai-navigation.md](ai-navigation.md): agents, brains, nav, dialogue.
- [items.md](items.md): the item catalogue and the shop.
- [scripting.md](scripting.md): Luau triggers and their budgets.
- [health.md](health.md): half-hearts, damage and death.
- [world-editor.md](world-editor.md): the editor as built.
- [one-world.md](one-world.md): areas, portals and instancing (proposed).
- [../decisions/README.md](../decisions/README.md): the ADRs, including 0021 (indirect-light probes).
