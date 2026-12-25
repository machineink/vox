# Design: water, simulated and drawn

Status: **built (0.5.0)** (wire protocol 18, no new messages; the optional flow demo, bead 18, was not built; bead 17 is tools/witness/procgen-sights-lake.witness).

Related: [block-state.md](block-state.md) (the sim tick, awake sets),
[block-catalogue.md](block-catalogue.md) (block ids as variants), [planet.md](planet.md) (sea,
rivers, edits-only storage), [procgen.md](procgen.md) (the generator's water interface),
[ground-relief.md](ground-relief.md) (puddles), [chunk-streaming.md](chunk-streaming.md) (budgets),
[render-hot-path.md](render-hot-path.md) (meshing costs), [world-format.md](world-format.md),
[witness.md](witness.md) (screenshot scripts).

## Summary

Water today is a block that never moves, drawn with one tile and one opacity. This design makes
it a fluid you can dig into and build against, and a surface that shows how deep it is.

- **Simulation.** Eight levels, each a block id (`water_1` to `water_8`), stored, sent, edited and
  predicted like any block. The existing `water` becomes a **source**: full, permanent, generated
  for seas, lakes and rivers. A fixed integer pass on the server moves volume down, then
  sideways, twice in each 500 ms tick, on an awake set under a cell cap and a change cap.
  Players place finite water (`water_8`, one cell's worth); only editors place sources.
- **Drawing.** The mesher gives each water vertex its depth and a flow direction. The shader turns
  depth into colour and opacity, adds foam at shores and in fast water, scrolls ripples along the
  flow, and shows the surface from below. No scene-depth read and no refraction in 0.5.0, so it
  is the same on WebGPU, a phone and the desktop.

## 1. What we have today (checked in code)

- **Water is a plain block.** `data/blocks.json:20`: one `water` entry, `"liquid": true`, tags
  `liquid` and `conducts`. `BlockDef.liquid` means see-through, walked through, drawn with the
  water shader (`crates/vox-world/src/blocks.rs:76-78`). Nothing in `vox-core` or the server moves
  it. The server knows it as `Rules::is_water` (it stops fire, `bins/vox-server/src/sim.rs:216-218`,
  `816-818`) and the plant root scan skips it (`sim.rs:223`).
- **The planet writes still water.** `Column.water` is the top water block (`crates/vox-core/src/planet/ground.rs:33-44`):
  the sea up to sea level, a river's surface in its channel (`ground.rs:379-387`). `Planet::chunk`
  writes `water` up to it (`crates/vox-core/src/planet/chunk.rs:126-131`). `SEA = 8` blocks
  (`crates/vox-core/src/terrain.rs:20`); a river mouth meets the sea at its level (`ground.rs:344-345`).
- **Edits replace water.** `World::check` accepts any block over any block
  (`crates/vox-core/src/world.rs:464-476`). A hidden block "can still be placed by id"
  (`blocks.rs:107-110`). The default hotbar holds `water` in slot eight
  (`crates/vox-world/src/client/mod.rs:95`), and the Sea's and the Void's level hotbars name it
  (`tools/assets/build_sea.py:238`, `build_void.py:142`). The block wheel hides liquids
  (`crates/vox-world/src/wheel.rs:359`). There is no swimming: in a liquid the fall is held to a
  sinking pace (`crates/vox-world/src/client/controls.rs:484-487`).
- **Puddles are a shader** (`crates/vox-core/src/weather.rs:21-22`, `182-186`; `blocks.rs:1911-1914`).
  Wetness is the `Wet` state (`crates/vox-core/src/state.rs:24`), swept by `bins/vox-server/src/wet.rs`.
- **The mesh.** Liquid faces go to the water part (`blocks.rs:1305-1306`). A top with no liquid above
  sits 0.12 of a block below the cell's top (`blocks.rs:1279`, `1346-1347`). Water faces are not
  merged and use a 48-byte vertex: position, normal, UV, colour (`blocks.rs:900-903`). The sea
  has 1.1 million of them ([render-hot-path.md](render-hot-path.md), geometry table). Two callers
  build water: chunks (`crates/vox-world/src/client/chunks.rs:352`) and the far rings, on scaled
  cells with no neighbours beyond the ring (`client/far_rings.rs:263`); both draw it with `WaterMaterial`.
- **One texture, one opacity.** `WaterMaterial` is a `StandardMaterial` with the water tile as
  `base_color_texture`, a fixed tint (`WATER_TINT`, `blocks.rs:2022`), `AlphaMode::Blend` and one
  opacity looking straight down (`WATER_OPACITY`, `blocks.rs:2024`, `1764-1778`). The fragment gives
  alpha `mix(opacity, 1, fresnel)` (`assets/shaders/water.wesl:199-200`): the same at one cell deep
  as at fifty. A world may set tint, swell and opacity (`WaterLook`, `crates/vox-world/src/outdoors.rs:1239-1253`).
- **The waves are already good.** Five waves and gusts give the normal (`water.wesl:141-163`); a
  world's swell lifts top vertices (`water.wesl:61`, `107-130`) and paints crests (`165-198`). The
  vertex shader finds a top by its height, 0.12 below a cell edge (`102-105`); that test breaks once
  tops sit at other heights, so it is replaced.
- **Underwater is a fixed haze.** An eye in a block *named* `water` cuts visibility to 22 m, turns
  the fog blue-green (`outdoors.rs:1708-1722`) and muffles sound (`crates/vox-world/src/ambience.rs:158-163`).
  Both compare the name, so both must change.
- `crates/vox-world/src/fluid.rs:1-12` is the Brain's jar, not world water. It stays.

## 2. Goals and non-goals

Goals: water that falls (visibly), spreads, levels out on a floor, fills a dug hole, runs into a
tunnel and stops, the same on every machine; a settled world costs nothing and a flood a capped
amount of work and bytes; a surface with depth (shallow and clear, deep and dark, a soft shore,
foam); and no slower 64 m browser view (`crates/vox-world/src/detail.rs:69-74`).

Not in 0.5.0: lava, swimming, caustics, refraction, tides, water across a tile edge, levels in far
tiles, pumps and buckets, water in shaped blocks (a stair is a wall), and **communicating
vessels**: water never moves up, so two pools joined low do not level out (a pressure rule is
not worth its cost here).

## 3. The model

**Eight levels as block ids.** A water cell is one of:

| Block | Meaning |
| --- | --- |
| `water` (existing id) | a **source**: level 8, never changes, feeds its neighbours |
| `water_1` to `water_8` (new, appended) | **flowing** water holding that many eighths of a cell |

A flowing cell holds volume that moves and is kept; a source is an endless tap. Flow never makes a
source. **Who may place what:** players (builders) may place `water_8` only, one cell of finite
water. A source or a hidden `water_1` to `water_7` is placed by editors only (section 6, "Hand
placing"). So a lake you flood by hand is finite and drains or dries.

**Why ids and not a state kind** (as the shapes, [block-catalogue.md](block-catalogue.md), "Where
orientation lives"). A `Level` state kind would hit `MAX_STATES_PER_CHUNK`, 4096 (`state.rs:48`), in
one flooded tunnel; ride a second path, `ToClient::State`, capped at 4096 changes (`wire.rs:72-74`);
sit in `chunk_state`, a second table; and be missing from far tiles. Ids are `u16`, paletted, carried
by `Edits`, `Chunk` and the chunk blob, predicted as now, and have a class in far tiles. The cost is
eight more palette names; a saved world appends the names it lacks (block-catalogue.md, section 1,
item 5), so no id moves.

**Data.** `data/blocks.json` gets `water_1` to `water_8`, each `"liquid": true`, `"hidden": true`,
the same tags and tile as `water`, and a new field `"level": n`. A liquid with no `level` is a
source. `BlockDef` (`blocks.rs:76-110`) and `Rules::from_palette` (`sim.rs:164-242`) read it. The
reaction tags, fire's `water_next_to`, the plant root scan and the far field's "clear" flag
(`crates/vox-core/src/octree.rs:145-148`) read `liquid` or the tags, so the new ids join them
with no code change. The two places that compare the block name `water` use a level lookup instead
(section 7). Because the new ids carry `conducts`, the circuit solver sees every flowing cell (a risk, section 12).

**Height of a surface.** The top of an open cell of level *n* is `0.88 * n / 8` of a block. A source
and a level-8 cell give today's 0.12 dip, so existing lakes look the same. A cell with water above
it is full, as now.

## 4. The rules

A new module `crates/vox-core/src/flow.rs` holds the whole pass as a pure function with no Bevy, so
the server, the tests and anything else run the same code. It sees the world through a closure
`look(cell) -> Fill` (`Wall`, `Air`, or `Water { level, source }`), a `dice(cell, salt) -> u8` the
server supplies (`sim::roll`, `sim.rs:69`), and `enter(from, to) -> bool` (the plot wall, below).
Integers only; nothing reads a clock.

**A pass.** A cell holds 0 to 8 eighths; a source counts as 8 and never loses any. A pass takes the
awake cells (a set sorted by y, then z, then x) and works through them **bottom up** (lowest y
first), in place, on an overlay of changed cells over the world, which is untouched until the pass
ends. For one cell with volume *v* above 0:

1. **Down.** If the cell below is air or water with room, and `enter` allows it, move
   `min(v, 8 - below)` into it. Water moves **one cell down a pass**: the cell below was handled
   earlier in the pass, so what lands in it waits for the next. A stream is a column of cells that
   slides down 4 cells a second (1 m/s) and can be seen on the wire and on screen; a 4 m fall takes 4 s.
2. **Sideways.** If what is left, *v*, is above 0 and the cell is supported (the cell below is a
   wall, or water at level 8), look at the four neighbours in an order that turns with
   `(tick, pass)`. For each neighbour that is air or water with `v_n < v` (and `enter` allows it),
   move `(v - v_n) / 2` (rounded down). Differences of one eighth stay: a settled surface slopes by
   at most 1/8 per cell. A full cell with water above it spreads too, so a deep pool levels at its top layer.
3. **Nothing moves up.** There is no pressure rule: a U-tube does not level out, and a tunnel dug
   off the sea fills as a ditch does, level by level to about seven cells along a floor, further
   downhill. A shaft dug into the seabed fills to the sea's level from above.
4. **Walls.** Anything that is not air and not water is a wall: stone, glass, flame, a stair. A cell
   outside the world's bounds is a wall, so water stops at a tile's edge.

A source is a donor: rule 1 gives it away without losing any, and rule 2 gives to a neighbour until it is
within one level of 8. On a flat floor a source therefore spreads to a radius of about seven cells
(1.75 m), each step one eighth lower (a test; the doc and the test change together if the radius differs).

**Two passes a tick.** A sim tick is 500 ms (`sim::TICK_MS`, `sim.rs:20`), so a front moves a
block every 250 ms (1 m/s). The passes are numbered `2 * tick + k`; their changes are merged per
cell and sent once.

**Awake set.** A cell is awake when it, or a neighbour, changed. An edit wakes the cell and its six
neighbours (as `Reactions::wake` does, `bins/vox-server/src/reactions.rs:94`). A pass that changes a
cell wakes it and its neighbours for the next. A cell also **stays awake while it waits for a
roll**: a level-1 cell that meets the evaporation condition, and, while rain at or above the puddle
line falls, an open-top flowing cell below level 8 (as `reactions.rs` keeps waiting rolls awake).
Otherwise a cell that changes nothing drops out, so a settled lake has no awake cells. The cost of
waiting: a film dries in about 3 to 8 ticks (rolls below) and leaves the set; rain keeps its
cells while it lasts, at most the cell cap a pass (the window rotates), and the rescans of
section 6 put settled pools back in when it starts. Without this a settled film would never dry
and a settled pool never take rain.

**Evaporation and rain.** Both read the tick's `Env` (`sim.rs:81`), as the wetness sweep does
(`wet.rs`):

- A level-1 cell whose neighbours all hold at most 1 (air counts as 0), and that rain at or above
  the puddle line is not falling on (the test of the next item), dries (becomes air) with
  `roll < 32 / 256` a tick, and `roll < 96 / 256` when the air is 15 C or warmer and at most
  60 % humid (`wet.rs:31-33`). A fringe cell beside a level-2 does not dry.
- An open-top flowing cell below level 8 that rain reaches (`sim::exposed_in`, `sim.rs:825`) and
  where rain is at least 2.0 mm/h (the puddle line, `weather.rs:182`) gains one eighth with
  `roll < 24 / 256`. Rain tops up water that is already there. It never starts water.

These two are the only places volume is created or lost, besides sources and a solid block placed
over water (the water is gone). Everything else conserves volume exactly.

**Caps** (constants, set by flags):

| Limit | Value | Why |
| --- | --- | --- |
| Cells processed a pass | 2048 (`--water-cap`, 1 to 16384) | a pass is about 2048 times seven reads; fire's cap is 256 (`lib.rs:328`) |
| Changes a tick | 1024 (`--water-changes`, 64 to 8192) | each change is about 20 bytes to every viewer (section 6); a pass stops taking cells once the tick holds this many (one cell adds at most six, so it overshoots by at most five) |
| Awake set | 32768 | memory; a wake past it is dropped and its chunk goes to a rescan list (section 6) |

Cells past a cap wait: the window rotates from the first cell not taken, as fire's does
([block-state.md](block-state.md), section 3).

**Plots.** Water does not flow **from outside a plot into** it: `enter(from, to)` is false when a
plot holds `to` and does not hold `from`. Water inside a plot, and out of it, flows. This is not
`may_burn` (`world.rs:8094-8096`), which is false for every cell in any plot and would freeze water
there too. Without the wall a source next to a plot floods it.

## 5. Sources, the sea and rivers

**Seas, lakes and rivers are generated sources.** The planet writes `water` (a source) for every
water cell, as it does now (`chunk.rs:126-131`). No generated chunk joins the awake set, so a planet
tile costs nothing until someone edits near water. Reasons:

- A river keeps its generated slope. Its surface steps down the channel (`ground.rs:345-347`); a
  flowing pass would level it and drain it. A source cannot drain.
- A ditch dug off a river or the sea fills to the source's height. A shaft dug into the seabed
  fills to sea level; the flooded cells are flowing water, stored in the chunks
  ([planet.md](planet.md), "Storage: edits only").
- Where two river columns differ in height, the higher column's water has an air neighbour at its
  level. On the first wake there it spills and makes a short rapid, which settles within seven
  cells. Accepted.

**The interface to the procedural generation design.** [procgen.md](procgen.md) (section "Water: the
interface", bead pgn.9) provides `Planet::water_at(x, z) -> Option<WaterCol>`; `None` is a dry column:

```text
WaterCol { level: i32,         // y of the highest water block
           kind: Sea | Lake | River,   // no `None` kind: the Option is the none
           flow: [i8; 2] }     // downstream, each axis -1, 0 or 1; [0, 0] for still water
```

1. `Planet::chunk` writes a plain `water` block (a source here) for every y from the ground up to
   `level`, as it does now. No level and no flag are written.
2. A lake has one `level`. A river's `level` never rises downstream. A mouth meets `SEA`.
3. `flow` is the downstream direction **rounded per axis**, so a diagonal such as `[1, -1]` is
   valid; the mesher normalises it. Integers only, so a tile is the same in wasm (`ground.rs:20-22`).

Only the mesher's flow lookup (bead 9) changes if the form changes.

## 6. Storage and the wire

- **Zone format and the database.** Unchanged: a flowing cell is a block id in the chunk blob, zone
  blobs and snapshots ([world-format.md](world-format.md)). The palette gains eight names at its end.
- **Awake set is never saved.** `rebuild` makes it on open and after a restore (on a planet tile it reads only the
  edited chunks, chunks holding flowing ids, and the one-cell layer of a generated chunk beside an edited one, so
  the generated sea is never scanned): every flowing cell,
  and every source with a **fillable neighbour**: a neighbour at the same y or below (not above)
  that is air or flowing water below level 8. A flat sea with all chunks held wakes none (a
  test); counting "above" would wake about a million surface sources.
- **Overflow.** A wake dropped at the 32768 cap would leave water hanging until a restart. Its
  chunk goes on a `rescan` list instead; when the set has room, `rebuild` runs on those chunks.
  The same rescan runs for every chunk holding flowing ids on the tick rain starts and every 120
  ticks while it lasts (a chunk whose palette has no flowing id is skipped unread), so settled
  pools take rain.
- **Wire.** No new message and no change to an enum. Flow edits go out as `ToClient::Edits` with a
  reserved player id, `WATER_PLAYER = u32::MAX - 5` (the next after `SCRIPT_PLAYER`,
  `crates/vox-core/src/wire.rs:71`). `PROTOCOL` stays 18 and bead 4 adds a line to its doc comment
  naming the new palette names and the player id. An older client in a 0.5.0 world would get
  `liquid_of` false for `water_N` (`liquid_of`, `client/mod.rs`) and walk on it as a solid. That is
  accepted: the web client is served by the server, and the desktop client updates through the
  launcher before play.
- **Bytes of a flood.** An `Applied` is `seq u64, player u32, id u32, cell [i32; 3], block u16`
  (`wire.rs:356-366`), in postcard varints: about 4 (seq) + 5 (`WATER_PLAYER`) + 1 (id 0) + 6 to 9
  (cell) + 2 (block) = **about 20 bytes**. The change cap of 1024 a tick is 20 KB a tick, 41 KB/s,
  to each viewer holding the chunks, in one `Edits` message (2048 fit under `MAX_MESSAGE`, 64 KB,
  `wire.rs:228`; `FIRE_EDITS_PER_MESSAGE` is 2048, `world.rs:338`). Without it a pass's worst case
  is 2048 cells times six changes, twice a tick: about 24 K changes, 500 KB a tick.
  `Interest::edits_for` (`interest.rs:228`) filters by view but does not pace.
- **Whole chunks sooner.** A chunk changed by more than `WATER_BULK_CHUNK` = 128 edits in a tick
  (about 2.6 KB; fire's `BULK_CHUNK` is 256, `world.rs:328`) goes whole (`world.rs:3053-3062`).
  The chunk message's size is **unmeasured**: bead 4 measures a flooded chunk and sets the constant
  below the size of the whole message.
- **Water is not in the `edits` table.** Each logged edit is a row (`world.rs:1481`), pruned only
  when a snapshot is made, about weekly (`snapshot.rs:177`): at the cap that is about 2000 rows a
  second, near 300 MB an hour of flood. Water has no player to name. A restart reads the chunk
  blobs, saved in one transaction with `sim_tick`, and rebuilds the awake set, so it neither loses
  nor duplicates water. `seq` still advances for each change (the wire order), and gaps are
  harmless. The cost: `--restore-at` replays player edits only (`snapshot.rs:268`), so a restored
  world keeps the snapshot's water and settles from there. Restore is undoable; accepted.
- **Hand placing.** In the `ToServer::Edit` arm (`world.rs:5569`, beside the plot test), a block that
  is liquid and is not `water_8` is refused with `Why::NoSuchBlock` unless `role_of(account)` is
  `Role::Editor` (`world.rs:4018`). `role_of` is `None` when an editor's cached answer has lapsed
  (`EDITOR_CACHE`), and then a real editor is refused too until another path refreshes the cache;
  Fill asks the directory instead (`world.rs:4774-4779`), and this arm does not. Accepted: an editor
  who needs flowing water places it by Fill or a build.
  Scripts, builds and Fill (editors, `edit::check_fill`) go through other paths and are not
  affected. The reason is not a new `Why`: its variants are numbered on the wire.
- **Far field.** A flowing id has the water class (the `liquid` flag), so far tiles draw it as water
  (`octree.rs:46`, `74`). A level is not in a far tile.

## 7. The client

**No client simulation.** The client draws from the block ids it has; flow reaches it as edits, as
fire's burnt blocks do. Prediction is unchanged: a player's own edit (a block placed over water)
is predicted by `vox-core::predict`, and the flow that follows arrives a tick later.

**What it reads from a block id.** A new table in `WorldClient`, `water_level: Vec<u8>`, built from
the palette beside `liquid` (`client/mod.rs:523-525`): 0 for not water, 1 to 8 for a flowing id, 8
for a source. The mesher, the underwater tests and the sinking pace read it.

- The sinking pace applies at level 4 or more, not to a one-eighth film (`controls.rs:484-487`).
- "Eye under water" means the eye is inside a water cell and below that cell's surface height
  (section 3). It replaces the name test in `outdoors.rs:1713` and `ambience.rs:162`.

## 8. Drawing

**Where the data comes from.** The mesher already scans neighbours for each water face
(`blocks.rs:1279`). It now writes four things into the water mesh's colour attribute (four floats,
the AO shade that water does not need; `blocks.rs:900-903` keeps the 48-byte vertex):

| Component | Meaning |
| --- | --- |
| `x` | depth in **metres**: water straight down from this corner to the first non-water cell, at most 4 m (16 blocks) |
| `y`, `z` | flow direction, each -1 to 1, scaled by speed |
| `w` | bits: 1 open top, 2 side face, 4 falling, 8 foot |

- **Depth.** Counted per column, then averaged over the four columns that meet at a corner. Dry
  columns count as 0, so depth falls to near 0 at a shore across one cell. A scan of at most 16
  reads a surface cell: under 16 K reads for a flat chunk against a mean of 0.8 ms to mesh it
  (`render-hot-path.md`, mesh table). The chunk copy is padded by one block (`chunks.rs:293-295`);
  below that the `get` closure falls back to the world view (`chunks.rs:313`, slower and
  reading air for an unloaded chunk, so depth is short at the edge of what is loaded). An edit
  changes the depth of water up to 16 cells above it, so the client also dirties the chunk at
  `y + 16` (beside the sky-bit dirtying at `receive.rs:635-641`).
- **Bits.** All four vertices of a face carry the same `w`, so interpolating it gives the same
  value across the face; the fragment shader tests it with `floor(w + 0.5)`. Bit 4, falling:
  a side face against air of a cell with water directly above it (a stream; a lake's wall of water
  never stands against air). Bit 8, foot: an open top that has a water cell at `y + 1` on a
  horizontal side (where a fall or a step lands).
- **Flow.** For an open top it points down the surface, from level differences and towards an air
  neighbour that water spills into. A source in a lake has none. On a planet tile a river column takes `WaterCol.flow` (section 5)
  from the client's planet: `w.biomes.source` is `Source::Planet { planet, origin, .. }`
  (`receive.rs:704`), and the lookup adds `origin` to the tile-local x and z. It is done once per
  4 by 4 columns and cached per chunk.
- **Corner heights.** Open tops get a corner height that is the mean of the open-top water cells
  around the corner at that y. A shallow slope is a smooth ramp, not a staircase.
- **Side strips.** A side face between two water cells is drawn when the neighbour is the higher
  one, from the lower surface to the higher, so a step in level has no hole. A side face against air
  is drawn up to its surface, as now.
- **Ring water.** The ring mesher (`far_rings.rs:263`) has no neighbours to scan and scaled cells. It
  writes `x` = 4 m (deep), `y = z = 0`, and `w` = bits 1 and 2 as faces demand: flat deep water,
  no flow, no shore fade. Depth is in metres so the shader's `block_m` does not matter for it.
  The far detail beyond the full-detail radius has no foam at its shores; accepted.

**The material.** `WaterExt` (`blocks.rs:2007-2019`) gains three `vec4` uniforms: shallow colour
(binding 103), deep colour (104), and numbers (105: `k_a` and `k_c` per metre, foam width, quality
level). The water tile is no longer read. `pbr_input_from_standard_material` still builds the
lighting input; the shader then overwrites the base colour, so the colour attribute is not
multiplied in (the old shader multiplies it, so the mesher beads and the shader beads land together).

**Fragment colour and opacity** (`water.wesl`, replacing lines 199-202):

```text
d      = in.color.x                                // metres of water below this point
a      = 1 - exp(-k_a * d)                         // opacity: 0 at the shore, near 1 deep
col    = mix(shallow, deep, 1 - exp(-k_c * d))     // clear green-blue to dark blue
alpha  = mix(a, 1, fresnel)                        // as now, with depth in place of one number
```

`k_a` comes from the world's `opacity` setting `o` (clamped to 0.02 to 0.98), which today is the
opacity straight down at no stated depth: `k_a = -ln(1 - o)` per metre, so `o` is the opacity at
1 m. The default 0.55 (`WATER_OPACITY`) gives 0.8 per metre: 18 % at the 25 cm of a film, 55 % at
1 m, 96 % at 4 m. `k_c = 0.35` per metre. The deep colour is the world's tint times
`(0.35, 0.6, 0.8)`; the shallow is the tint (`WATER_TINT`, `blocks.rs:2022`). A world's `colour`
setting (`outdoors.rs:1266-1274`) moves both. **The Sea shows no depth gradient**: it sets opacity
1.0 (clamped to 0.98) and colour `[0.07, 0.11, 0.13]` (`data/worlds/sea/world.ron:186-194`), so `a`
is near 1 past 5 cm and the deep colour is that times `(0.35, 0.6, 0.8)`. The depth check is on a
lake (a `home` tile). The constants are starting points to tune by eye (beads 16 and 17).

**Regions.** One stretch of sea differs from the next in how rough it is and in its deep colour. It
is still one material: the shader reads two noise fields at the fragment's place (128 m cells,
`region_field` in `water.wesl`), which hold still. The uniform at binding 106 places the world in the
fields (`water_region`, `crates/vox-world/src/water.rs`): the tiles of a planet share one field, which
comes round with the map, so nothing changes at a tile's edge. The colour is a factor on the world's
own. A world's `regions` setting (0 to 1, default 1) says how strong they are. The fields are noise:
they do not know where the bays or the currents are.

**A planet's water.** A planet's `water` setting (its `world.ron`) reaches the tiles saved before it
was set or changed, at their next open (`with_planet_water`, `bins/vox-server/src/world/open_helpers.rs`).
A tile remembers what it last took (`look_water` in its meta) and takes a new one only while its own
`water` is still that: one its owner set stands. No other setting and no block is touched.

**Edge fade and foam.**

- The shore fades by itself (`a` is 0 at depth 0). Shore foam: `smoothstep(0.5, 0.0, d) * streak(p, t)`, a moving stripe of noise (reuse `vnoise`,
  `water.wesl:43`), pale like the crests (`water.wesl:165-198`).
- Flow foam: `smoothstep(0.4, 0.9, |flow|) * streak`, and the same on a face with bit 4 or 8: rapids,
  falls and the foot of a fall are white.
- The crest foam for swells stays.

**Waves and flow.** The wave sum (`slope`, `water.wesl:141-163`) is evaluated at
`p - flow * t * 1.5` (scrolled along the flow, speed in m/s) when `|flow| > 0`, plus a second,
shorter ripple octave whose strength grows with `|flow|`. Still water is unchanged. A face with
bit 4 scrolls downward. The scroll is in world space, so no cross-fade is needed.

**The swell's test.** The vertex shader no longer tests the height (`water.wesl:102-105`). It lifts
a vertex when `w` has bit 1 set (open top), so a flowing cell at any level rises and
falls with the swell. The lift fades out with distance as it does now (`swell_fade`,
`water.wesl:34`). A film (depth under 0.25 m) is not lifted: `lift *= smoothstep(0, 1, d)`.

**Underwater.** In place of the fixed haze (`outdoors.rs:1708-1722`):

- Colour: the deep colour times `exp(-k_c * depth_below_surface)`, times `1 - 0.7 * night` as now.
- Visibility: `vis = max(8, 22 - 1.75 * depth_m)`: 22 m at the surface, 8 m at 8 m down.
- From below the surface is the same mesh, back face (`is_front` false, `water.wesl:166`). Inside
  the window (`ndv` above 0.66, about 48 degrees from straight up) it is nearly clear
  (`alpha = 0.1`); outside it reflects the fog colour (`alpha = 1`). Sound is muffled as now.

**Refraction.** Not in 0.5.0: it needs a copy of the scene, which the browser and phone cannot
afford. A desktop-only one through Bevy's transmission pass can come later behind a `Detail` flag.

## 9. Profiles and the frame budget

`Detail` (`detail.rs:111-158`) gets `water: u8` (0 flat, 1 lite, 2 full) and an override key
`water`. `OVERRIDE_KEYS` (`detail.rs:29`) becomes 13, and so must `vox_settings::FAR_KEYS`
(`crates/vox-settings/src/lib.rs:39`), which a test holds equal (`detail.rs:383`) and whose reader
rejects unknown keys (`lib.rs:113`). The uniform at binding 105 carries the level, so one shader
serves all three.

| | Desktop (2) | Browser (1) | Mobile (0) |
| --- | --- | --- | --- |
| Depth colour and opacity | yes | yes | yes |
| Shore foam, flow foam | yes | yes | shore only |
| Waves in the fragment | 5 and gusts | 3, no gusts | 2 |
| Swell in the vertex shader | as the world asks | as the world asks | off |
| Flow scroll, second octave | yes | scroll only | no |
| Crest streaks | yes | no | no |
| Underwater window | yes | yes | haze only |

Mobile is the "flat" fallback: depth colour, fresnel, two waves, cheaper than the water of 0.4.2.

**Budget.** Targets (**unmeasured**): the water fragment pass at 1080p at most 1.0 ms on a mid
desktop GPU, 2.0 ms in the browser at the 64 m view. Depth is per vertex, free to interpolate.
Overdraw is about two layers: inner faces are culled (`blocks.rs:1279`). Beads 16 and 17 measure
with `VOX_FRAME_LOG`; a profile that is over drops one row of the table. A chunk remesh is 0.8 ms
on average against 5 ms in the browser (`detail.rs:74`): about six chunks a frame, and a flood
front spans a few a tick. The server pass is at most 2048 cells, about 15 K reads: under 2 ms a
tick as a target. Bead 4 measures a rainy flood.

## 10. Tests

`vox-core`, no GPU: **conservation** (a closed basin keeps its eighths over 500 passes, with
evaporation and rain off); **settling** (neighbours differ by at most one eighth and the awake set
empties); **fall** (a parcel over a 10-cell shaft is `k` cells down after `k` passes, mid-air cells
exist between passes, and it is on the floor after 10); **source reach** (seven cells on a flat
floor, no further); **no upward flow** (two columns joined by a low channel: the far column's cell
above the channel stays air); **walls and bounds** (stone, glass, a stair and the world's edge hold
water); **plot wall** (`enter` false: no water moves in, out is free); **determinism** (same
input, same changes; the awake set's input order does not matter; a hashed golden over 200
passes); **caps** (cell cap 16 never touches more than 16 a pass; change cap 64 stops a pass at
64 plus at most five; both end in the uncapped state); **evaporation and rain** (a settled film
stays awake and dries on a dry `dice`; a settled pool takes an eighth on a rain `dice` after a
rescan; with no rain it drops out). `vox-server`: a basin world, a wall block edited out,
`sim_run`, then `Edits` under `WATER_PLAYER` and the right ids in the world; **hand placing** (a
builder's `Edit` of `water` or `water_3` is `Refused`, of `water_8` accepted, an editor's of
`water` accepted); **restart** (save mid-flood, reopen, `rebuild`, the same final state and
volume); **no `edits` rows** (a flood adds none); **rebuild** (a 64 by 64 flat sea wakes no source;
a dropped wake lands on the rescan list); **overflow** (an awake set at 32768 drops a wake and
the rescan recovers it). `vox-world`: heights, corner smoothing, side strips, depth in the colour
attribute (in metres), bits 4 and 8, and **ring water** (cells scaled by 4 give `x` = 4 m, no flow).

## 11. Decisions

The owner delegated these; each is adopted here.

1. **Levels are block ids, not a state kind** (capacity, wire and storage work unchanged).
2. **`water` is the source; `water_1` to `water_8` flow.** Existing water keeps working.
3. **Flow never makes a source, and players place only `water_8`.** Sources are for editors and
   the generator (a server check, section 6); hand-made water is finite.
4. **The planet's water is generated, inert sources.** A tile costs nothing until edited.
5. **Two passes a tick, bottom up, one cell down a pass.** Falls are seen (1 m/s), spread is
   1 m/s, no state between ticks. Nothing moves up: no communicating vessels.
6. **No water across a tile edge or into a plot from outside.** Both are walls for now.
7. **Rain tops up existing water; puddles stay a shader.** Rain starts no water. Cells that wait
   on a roll stay awake.
8. **No wire change.** Edits carry the flow, under `WATER_PLAYER`, capped at 1024 changes a tick,
   and not logged to the `edits` table; chunks are the saved state.
9. **Depth comes from the mesher, per vertex, in metres.** No scene-depth read: the same on every
   device. Ring water is flat and deep.
10. **No refraction in 0.5.0.** Depth opacity, colour shift and the sky reflection instead.
11. **World water settings keep their names**; `opacity` reads as the opacity at 1 m.
12. **Shaped blocks are walls to water.** No partial cells in 0.5.0.

## 12. Risks and unverified

- Shaders compile only at run time (WESL); the witness beads are the first check.
- Eight more palette names against `MAX_MESSAGE` (block-catalogue.md says to count): bead 2 counts.
- Depth scans and corner smoothing add to meshing; bead 9 measures against 0.8 ms a chunk.
- A source on steep land can run far downhill. The caps bound work and bytes, not volume; a
  `--water off` stops the pass. Editors can still place sources and bring a flood.
- **Circuits.** `water` and `water_N` carry `conducts`, so each flow edit can change a circuit's
  network and re-solve it (`world.rs:2739`). Unmeasured; bead 4 counts solves in a flood by a lever.
- Structure paste by builders may place sources if it goes through `Edit`; bead 5 checks which path.
- A 1 m/s fall is slow for a tall drop; passes a tick is one constant to raise. The chunk
  message's size and the browser's cost of 41 KB/s of edits at the cap are unmeasured.
- The witness cannot edit (`witness.md`, section 3, "May not"), so the flow demo is built in.

## Plan

Each bead is one writer: about eight files to read at most, a few to change, one command at the
end. Each gets a `vox-reviewer`; the lead closes it. **Dependencies are in brackets.** Beads that
change the same file run one after another: `world.rs` (4, 5), `client/mod.rs` (6, 8), `blocks.rs`
(8, 9, 10, 11), `outdoors.rs` (11, 13, 14), `water.wesl` (11, 12, 13). Beads 8 to 12 change how
water looks and land on one branch: the old shader multiplies in the colour attribute the mesher
now writes, so the picture is right only after 12.

1. **flow.rs: the pure pass** [none]. Read: sections 3 and 4, `crates/vox-core/src/world.rs:1-20`,
   `crates/vox-core/src/lib.rs`. Change: new `crates/vox-core/src/flow.rs`, `lib.rs` (a `pub mod`).
   Steps: `Fill`, the `look`, `dice` and `enter` closures, `pass` (bottom up, one cell down, rotated
   sideways order, walls, source donors, cell and change caps with a rotating window, evaporation
   and rain from three integers of weather), returning changes, cells to wake and cells that stay
   awake; the `vox-core` tests of section 10. Acceptance: `cargo test -p vox-core flow` -> pass.
2. **Data and rules: `water_1` to `water_8`** [none]. Read: `data/blocks.json:15-25`,
   `blocks.rs:60-115`, `crates/vox-core/src/lib.rs:120-145`, `sim.rs:164-242`. Change:
   `data/blocks.json` (eight entries: hidden, liquid, `level`, the water tile), `blocks.rs`
   (`BlockDef.level`, `#[serde(default)]`), `sim.rs` (`Rules::water_level(block)`,
   `block_for_level(n)`, `hand_water(block)`: true for non-liquids and `water_8`). Steps: add the
   entries and lookups; fix tests that count blocks; add the tests `palette_has_eight_flowing_levels` (every flowing entry is liquid, hidden, level 1
   to 8; in `vox-core`), `water_blocks_resolve` (`vox-world`, `blocks`) and `rules_water_levels`
   (`vox-server`, `rules`: `water_level`, `block_for_level`, `hand_water`), and a count of the
   Welcome palette against `MAX_MESSAGE`; each filter below must match one of them. Acceptance:
   `cargo test -p vox-core palette && cargo test -p vox-world blocks && cargo test -p vox-server rules` -> pass.
3. **Server sweep: `water.rs`** [1, 2]. Read: `sim.rs:60-100`, `reactions.rs:80-130`, `wet.rs:1-60`,
   bead 1's `flow.rs`. Change: new `bins/vox-server/src/water.rs`, `lib.rs` (`mod water`,
   `cfg.water`, `water_cap`, `water_changes`). Steps: an awake `BTreeSet`, `wake`, `rebuild` (flowing
   cells; sources with a fillable neighbour, section 6), the `rescan` list, and `step(world, rules,
   tick, seed, env, exposed, enter)` (`enter: &dyn Fn(Cell, Cell) -> bool`; the tests pass an always-true one) running two passes and returning net `(cell, block)` changes; tests of
   section 10 on a small `World`. Acceptance: `cargo test -p vox-server water` -> pass.
4. **Server hook: tick and edits** [2, 3]. Read: `world.rs:2754-2775`, `2810-2860`, `3020-3062`,
   `800-830` and `1172` (open and restore), `4996` (the build path), `5270` (the player edit path),
   `wire.rs:56-76`. Change: `bins/vox-server/src/world.rs`, `crates/vox-core/src/wire.rs`. Steps:
   `WATER_PLAYER` and a `PROTOCOL` doc line; `water_one` after `wet_one` in `sim_run`; widen the
   `sim_step` guard; apply changes by the fire path (`reactions.wake`, `mark_dirty`, `far.edit`,
   `seq`, **no `log` row**, whole chunk past `WATER_BULK_CHUNK`); wake on player and reaction edits;
   `rebuild` on open and restore, the rain-edge and 120-tick rescans; tests: basin, restart,
   no `edits` rows. Measure a flooded chunk's message size and a flood by a lever (circuit
   solves). Acceptance: `cargo test -p vox-server water && cargo test -p vox-core wire` -> pass.
5. **Server rules: plot wall, hand placing, flags** [4]. Read: `world.rs:4018-4035`, `5569-5600`,
   `8094-8096`, `flags.rs:140-150`. Change: `world.rs`, `bins/vox-server/src/flags.rs`. Steps: the
   `enter` closure that bead 3's `step` takes, from `Plot::holds` (section 4; `water.rs` is not
   changed); the hand-placing refusal in the `Edit` arm (section 6); `--water
   on|off`, `--water-cap N`, `--water-changes N`; check whether structure paste uses `Edit`; the
   tests of section 10. Acceptance: `cargo test -p vox-server water` -> pass.
6. **Hotbars: `water_8`** [2]. Read: `client/mod.rs:90-100`, `tools/assets/build_sea.py:236-240`,
   `build_void.py:140-144`. Change: `crates/vox-world/src/client/mod.rs` (`HOTBAR` slot 8),
   `build_sea.py`, `build_void.py`, and what the builders and `vox-convert` regenerate:
   `data/levels/sea.json`, `data/levels/void.json`, `data/worlds/sea/`, `data/worlds/void/`. Steps: name `water_8`; run both builders and
   `cargo run -p vox-convert -- --all`; check the hotbar resolves a hidden name. Acceptance:
   `grep -n '"hotbar"' tools/assets/build_sea.py tools/assets/build_void.py` -> no `"water"` in
   either line (the other `"water"` matches, the sea's box and settings and the void's box, stay),
   and `vox-convert --all` reads back equal.
7. **`Planet::water_at`** [external: pgn.9, which needs pgn.8, which needs pgn.6 and pgn.7]:
   procgen's water interface bead, not repeated here. Check it has landed
   (`grep -n "pub fn water_at" crates/vox-core/src/planet/ground.rs`); if not, do that chain first
   (pgn.8 alone does not add `water_at`).
8. **Mesher: levels and the table** [2, 6]. Read: `blocks.rs:1180-1232`, `1270-1360`, `2480-2535`,
   `client/mod.rs:515-530`. Change: `blocks.rs`, `client/mod.rs` (`water_level`). Steps: surface
   height `0.88 * n / 8`, corner smoothing, side strips; update the water tests at `2491-2530`; tests
   for a level-3 cell and a step. Acceptance: `cargo test -p vox-world blocks` -> pass.
9. **Mesher: depth, flow, bits** [7, 8]. Read: `blocks.rs:880-930`, `chunks.rs:285-360`,
   `receive.rs:625-645`, `700-712`. Change: `blocks.rs`, `client/chunks.rs`, `client/receive.rs`.
   Steps: depth in metres, flow and bits 1, 2, 4, 8 into the colour attribute; a `flow_hint`
   closure fed from `Planet::water_at` (adding `origin`); the `y + 16` dirty; tests for a shore's
   depth, a falling face and a foot. Acceptance: `cargo test -p vox-world blocks` -> pass; report
   the Sea chunks' mesh time by the method of `render-hot-path.md`.
10. **Mesher: ring water** [9]. Read: `far_rings.rs:240-290`, `790-810`, `MeshTables` in `blocks.rs`.
    Change: `crates/vox-world/src/client/far_rings.rs`, `blocks.rs` (a `water_scan` field in
    `MeshTables`, false for rings). Steps: rings write `x` = 4 m, no flow, bits 1 and 2; the ring
    test of section 10. Acceptance: `cargo test -p vox-world far_rings` -> pass.
11. **Shader: material, depth colour, swell test** [10]. Read: `assets/shaders/water.wesl`,
    `blocks.rs:1760-1780`, `2005-2035`, `outdoors.rs:1239-1290`, `1915-1945`. Change: `water.wesl`,
    `blocks.rs` (`WaterExt`, bindings 103 to 105), `outdoors.rs` (`water_look` fills them). Steps:
    section 8's colour and opacity and the swell test; drop the texture read and the height test.
    Acceptance: `cargo check -p vox-world && cargo test -p vox-world outdoors` -> pass (shader
    errors show only at run time: bead 16 is the first run).
12. **Shader: foam, flow, from below** [11]. Read: `water.wesl`, section 8. Change: `water.wesl`
    only. Steps: shore, flow and fall foam; the flow scroll and second octave; the window from below.
    Acceptance: `cargo check -p vox-world` -> pass; say that the shader is not compiled until run.
13. **Profiles: `Detail::water`** [12]. Read: `detail.rs:10-160` and its tests,
    `crates/vox-settings/src/lib.rs:30-120`. Change: `detail.rs`, `outdoors.rs`,
    `crates/vox-settings/src/lib.rs` (`FAR_KEYS`), `water.wesl` (the table as constants). Steps: the
    field, three profile values, the override key, the number in binding 105. Acceptance:
    `cargo test -p vox-settings && cargo test -p vox-world detail` -> pass.
14. **Underwater by level and depth** [8, 13]. Read: `outdoors.rs:1700-1735`, `ambience.rs:150-175`,
    `controls.rs:478-490`, `client/mod.rs:515-530`. Change: those four files. Steps:
    `WorldClient::depth_below_surface(eye)`, the fog colour and visibility of section 8, the sinking
    pace at level 4 or more. Acceptance: `cargo test -p vox-world under` (a level-3 cell, an eye
    above and below its surface) -> pass.
15. **Help page** [5, 6]. Read: this document, `ls docs/help`. Change: `docs/help/building.md`. Steps: three short paragraphs (what water does, how a ditch fills and that your water
    is one cell's worth, `--water off`), every fact from this document or the code. Acceptance:
    `tools/dev/check_links.sh` -> `all links ok`.
16. **Witness: the Sea** [14]. Read: `docs/design/witness.md:322-420`, `tools/witness/portal-loop.witness`,
    `data/worlds/orbit/world.ron:205-220`, `data/levels/sea.json` (the `water` box's top y),
    `tools/dev/witness.sh:100-110`. Change: new `tools/witness/water-sea.witness`. The client starts
    in Orbit (`witness.sh:106`, port 7784), so: `until ready 30`; `expect not travelling`; `goto -23 0 0` (the `sea` portal's
    `at`); `wait 1`; `through sea`; `wait 1`; `until not travelling 60`; `until ready 60`; `expect
    status In`; `look 90 -10` and `shot water-sea-east` (the wreck's shallows, east); `goto` to the
    Landing's x and z, 4 blocks under the water box's top y; `look` straight up (the pitch that
    looks up; say which sign) and `shot water-sea-under`. Acceptance:
    `tools/dev/witness.sh tools/witness/water-sea.witness` -> exit 0 and two PNGs (needs a display
    and a GPU; say if not run). Read the pictures for the underwater window and the fog colour. The
    Sea has no depth gradient (section 8); do not look for one.
17. **Witness: a lake** [7, 16]. Needs pgn.9. Read: `portal-loop.witness`, pgn.9's `water_at`.
    Change: new `tools/witness/water-lake.witness`. Steps: a throwaway test in `vox-core` finds the
    first `Lake` column with depth 4 blocks or more near the landing and prints it; the script goes
    `through home` as `portal-loop.witness` does, `goto`s a block above that shore, shoots
    `water-lake-shore` (foam, a soft edge) and `water-lake-deep` (the depth gradient, from two
    blocks above the deep column). Acceptance: `tools/dev/witness.sh tools/witness/water-lake.witness`
    -> exit 0 and two PNGs (display and GPU; say if not run).
18. **Flow demo (optional; the lead decides)** [16]. A stone basin of sources on the Sea's pier with
    a one-block gap and a channel. Read: `build_sea.py`, `data/worlds/sea/world.ron:1-30`. Change:
    `build_sea.py`, `data/levels/sea.json`, `data/worlds/sea/` (by `vox-convert --all`),
    `water-sea.witness` (a `shot`). Acceptance: `cargo run -p vox-convert -- --all` -> reads back
    equal; the witness run shows water running down the channel.
