# Block state, collision, fire, snow and icicles (release 0.2)

Status: design for goal `mx19h17g-j2m6ul`, 2026-11-29, revised after the opus oracle review
(its changes are all adopted; the one that departs from the goal's wording is marked **design decision**; it was made by the lead and the oracle, not by the owner, and the owner may reverse it). Builds on ADR 0001
(`docs/decisions/0001-simulation-in-the-voxel-octree.md`, decision 3: sparse per-block state and
the awake-only scheduler) and on the plant-collision recommendation in
[biomes.md](biomes.md). Beads: epic `vox-v02`, with `vox-1lp.2`, `.3`, `.5` as its base.

## What is in 0.2 and what waits (triage)

| bead | 0.2 | note |
| --- | --- | --- |
| `vox-cti.9` `.10` | in | draw-distance setting, matched fog; `.10` is the review of streaming |
| `vox-cti.28` `.30` `.31` `.32` | in | water faces, entities for far chunks, remesh queue, remap fold |
| `vox-cti.29` (with `.15`) | in, narrowed | speed up `mesh_cells` (no per-chunk nested hash maps); `.15`'s binary-greedy benchmark is its first step; a full rewrite only if it wins by 3x |
| `vox-cti.33` | in | depth early-out for the march; half-resolution march deferred |
| `vox-cti.35` `.36` `.37` `.38` `.39` `.40` `.41` `.42` | in | far-march follow-ups |
| `vox-cti.34` | deferred to 0.3 | per-root slab uploads: the march is off by default; revisit if `.33` makes it default |
| `vox-cti.16` `.17` | deferred to 0.3 | off-thread meshing and cave culling need the measurements `.28`/`.29`/`.30` produce first |
| `vox-cti.1` | deferred | needs Chrome numbers: owner step |
| `vox-1lp.2` `.3` `.5` | in | block state, awake-only scheduler, weather leaves wetness and snow |
| `vox-1lp.4` | in | review of the state work |
| `vox-1lp.1` `.6` `.10` `.11` | deferred to 0.3 | octree summaries and sampling index: 0.2 uses a plain awake list, which `.1`/`.10` can replace behind the same scheduler interface |
| `vox-1lp.7` `.8` `.9` | deferred | gravity setting, voxel objects, structural collapse: own ADRs |

## Decisions the review settled

- **Design decision, snow and icicles (departs from the goal's wording).** The goal says each is "a state kind". Per-block snow does not
  scale (every exposed top during a snowfall is a state, and the Void's floor is a shader, not
  blocks). So: **ground snow is a per-column weather field** (like the ground water already in the
  keyframe); **`Snow` is a per-block state kind only on leaf blocks and plant roots** (where it
  can fall off, which is what was asked); **icicles are derived on the client** in the mesher from
  roof-edge geometry, column snow and the temperature band, with no server state. If the owner wants
  per-block snow everywhere, this is the line to change. (0.2.0 also left out a wetness state;
  0.2.1 adds it, see below.)
- **Leaf blocks stay solid and standable.** "Colliding with foliage" means: *grown* plants (the
  biomes' trees, which today you walk straight through) get solid trunks; their canopy and ground
  cover only slow you.
- **`fire` blocks are inert hearths** (the sea pier has 10 and the islands 193, decoratively). Only
  the `Burning` state spreads. Ignition is an explicit act with build rights.
- **`Wet` is a state kind (release 0.2.1).** It sits beside the weather's ground-water field, which is
  unchanged: the field is per column (puddles), the state is per block top (the wet look and fire, §4).
- **State lives at world level**, not inside `Chunk`, so paletted storage, the encode cache,
  the octree and rescale stay untouched.

## 1. Collision (`vox_core::plants`, `vox_core::sweep`)

The server needs no collision change: it never tests solidity; `Moves::check` is a distance
budget, and reach, plots and doors use the checked position. Every rule here only blocks or
slows, and a push adds at most 1 m/s to a 6 m/s run under the 11 m/s cap, so a modified client
gains nothing. A test pins that `Moves::check` still accepts and refuses what it did.

- **Grown plants.** Both sides derive the plant list for a zone from `biome::plant` (placement hash)
  and `vox_art::grow` (shape): the server needs it for burning, the client for drawing and walking.
  A pure `vox_core::plants::cells(placed, plant) -> BTreeMap<Cell, Part>` (or its home next to
  `grow`) cuts the plant to 0.25 m cells; `Part` is `Trunk` (solid, up to head height) or
  `Crown`/`Cover` (slows). Trunk cells go into `body::Occupancy` beside `with_props` in
  `client/controls.rs`; `Body::slow(&self, overlap: impl Fn(Cell) -> f32) -> f32` gives the speed
  factor from the crown/cover cells the box overlaps (`vox_core::plants`: `CROWN_SLOW` 0.6, `COVER_SLOW` 0.9), and the walk
  multiplies by it. **Escape rule:** a body already overlapping a solid plant cell after a
  spawn, teleport or portal arrival is not blocked by that cell until it has left it (tested).
- **Data flag** `"foliage": <0..1>` on a block (speed factor) is read but set on no block in 0.2.
- **Props** already block through `Occupancy`: covered by a walk-through test.
- **Players against players**: a client-side nudge only: using the other player's latest received
  place, when boxes overlap by more than 0.1 m (dead zone) it adds a velocity of at most 1 m/s away
  from them, routed through `Body::travel` so solid cells and step-up are respected; off while
  flying or driving (ADR 0006). A velocity, not a constraint, so nobody is trapped.
- `sweep::sweep_box(from, to, half, solid) -> Option<Hit { t, normal, cell }>`: low priority; tested
  against brute-force stepping.

## 2. Per-block state (`vox_core::state`)

```rust
pub enum Kind { Burning = 1, Char = 2, Snow = 3, PlantChar = 4, Wet = 5 }   // u8; new kinds go last
```
`ChunkStates` = `BTreeMap<(u16 cell_index, u8 kind), u16 value>` (value 0 removes), held in
`World { states: HashMap<ChunkKey, ChunkStates> }`; cell index is `y*1024+z*32+x` as `world::index`.
Capped at `MAX_STATES_PER_CHUNK = 4096`. Absent state costs nothing.

- Values: `Char` = 1..=255 (how burnt); `Snow` = depth in 1/16 blocks up to the block's `snow_hold`. `Wet` = wetness in 1/16 block up to the
  block's `soak` (§4), 0 when dry.
  `Burning` = the fire's end tick **mod 2^16**, read with a wrapping difference: a cell is burning at
  tick `now` while `(end.wrapping_sub(now) as i16) > 0`. The stored value is never 0 (0 means no
  state), so an end that is 0 mod 2^16 is stored as 1 (one tick late). A fire lasts at most 16
  minutes (1920 sim ticks of 500 ms), far under the 32768-tick half range, so the difference cannot
  wrap the wrong way. The sim tick is kept in `meta` as `sim_tick`, written in the same flush
  transaction as the states. (Design: the server has no sim tick yet.)
- `PlantChar`, and a plant's `Snow`, sit on the **ground block under the plant's root** (root y - 1),
  not on the root: the root is the first free block above the ground, which is air.
- **Non-air only:** a state exists only on a non-air block. `set_cell_state` (server) refuses an air
  cell and a set that changes nothing. Ground-block states ride in the chunk that holds that block,
  which the join and streaming paths send with its `Chunk`.
- **Invariant:** a change of a cell's block id clears every state at that cell, in vox-core
  `World::set` (so server edits, fire's own edits and client-predicted edits agree, with no message).
  `World::drop_chunks` and `predict::View::chunk` drop or replace the chunk's states.
- **Wire (protocol 13, with the snow field):** `ToClient::Chunk` resets that chunk's states;
  `ToClient::ChunkState { key, data }` immediately follows every `Chunk` that has states, at all three
  chunk-sending sites (join, `broadcast_chunk`, `stream_step`); `ToClient::State(Vec<StateChange
  { cell, kind, value }>)` is sent once per tick, per player, filtered like edits
  (`Interest::wants_edit` / `holds`); watchers get the same. Changes are **coalesced** by
  `(cell, kind)` (a key queued twice goes out once), each carries the state's value at send time (0
  when a block change cleared it since), and at most **2048 keys a tick** go out world-wide
  (`STATE_PER_TICK`), in cell order; the rest wait for the next tick. Caps on decode: data
  <= 64 KiB, count <= the cap, unknown kind skipped, value 0 rejected in a blob. `Wet` (5) is known from 0.2.1 without a protocol
  bump: a reader that predates it skips it. Fire's own block
  changes (leaves to air, planks to char) are ordinary `Applied` edits with a seq and a **reserved
  player id**, `wire::FIRE_PLAYER` (`u32::MAX - 1`; `u32::MAX` is the watchers' number), that no
  real player has (clients do not treat them as their own confirmations), logged as "fire". The `Keyframe` also gains `snow: Vec<u16>` per column (below): thousandths of a block-depth, 0 to 1000. Old protocols are
  refused by the version check, so the server, the site's wasm and the desktop clients ship
  together for 0.2.
- **Persistence:** `chunk_state(x, y, z, data BLOB)` beside `chunks` in `flush` (parameterised SQL,
  `IF NOT EXISTS`, an empty blob deletes the row). A snapshot restore clears the table and memory:
  it sets a flag that the next `flush` acts on inside its transaction (the table is emptied first,
  and the flag clears only after the commit). States are re-derived by fire and weather. On open, a
  row for a chunk with no blocks is left out (logged), and its row stays.
- Far tiles carry no state in 0.2 (distant char and snow are a follow-up bead). (Char since 0.5.0, see Far tiles below)

## 3. The scheduler (`bins/vox-server/src/sim.rs`)

- A sim tick every 500 ms (`sim_tick: u64`). The wall clock only decides *when* `step(tick)` runs;
  every rule uses `tick` and `roll(seed, tick, cell, salt) -> u8` (a splitmix of the world-name
  hash, tick, cell and salt, top byte). No wall clock, no RNG, no float in a rule. A stall catches
  up at most 4 ticks (`SIM_CATCH_UP`); the time beyond that is not owed, and the clock is set to now.
- **Env** is quantised integers per chunk per tick, from `Weather::air` at the chunk centre:
  temperature in tenths of a degree, humidity percent, wind in dm/s (x, z), rain in tenths of mm/h,
  `snowing`. A world with no air (orbit, `weather: none`) gets a constant dry Env, so fire
  burns out there without spreading. Tests inject Env sequences.
- **Fire**: every `Burning` cell has its burnout checked each tick, so a tick costs O(burning) and
  that part is not capped. At most `fire_cap` burning cells spread per tick (default 256, so at most
  ~2.5k neighbour checks). When more burn, the window rotates by `fire_cap` each tick, so every
  burning cell rolls within ceil(n / cap) ticks. **Double-buffered**: changes are computed from the
  start-of-tick state and then applied, so there is no directional bias. At most `MAX_BURNING`
  (16384) cells burn at once in a world; ignition and spread refuse a new fire at that count. On load
  only `Burning` cells are woken, and with fire off they are put out. Flags: `--fire off|on` (default
  on), `--fire-cap N` (1 to 4096).
- **Exposure** (can rain reach this cell): a lazily cached per-(x, z) highest solid y from held
  chunks, cleared every tick so edits are seen. A cell is exposed when `y >= top`, so the highest
  solid block is exposed; unloaded above counts as exposed. Only asked when it rains, so dry weather
  never scans a column.

## 4. Rules

Block data `"burn": { "ticks": N, "spread": 0..255, "leaves": "char" | "air" }`,
`"snow_hold": 0..16` and `"soak": 0..1` (a fraction, read as a float and turned into sixteenths). Flammable: `leaves`, `log`, `planks`, plant roots (species data); not `fire`
(a hearth), `snow`, `ash`, stone, metal.

- **Ignition:** an explicit act only: placing a `fire` block against a flammable face (the existing
  edit path; needs build rights at that cell, so `Why::Claimed` applies), or `ignite(cell)` for a
  future tool or lightning. The `fire` block itself never spreads or expires.
- **Spread** each tick, for each burning cell: 6 neighbours plus the 4 above-diagonals, tried from a
  rolled start (roll salt 13) and wrapping through all ten, so the cut at two ignitions has no
  direction. A flammable, unburning neighbour ignites when
  `roll < min(255, spread * f(temp) * g(wind) / h(humidity))`, at most 2 ignitions per burning cell
  per tick. `f` is 0.5 at -10 C rising to 1.5 at 35 C. `g` is 24/16 (1.5) downwind, 16/16 (1.0)
  sideways and 10/16 upwind; downwind and upwind mean the wind along the spread is more than 2 m/s
  either way. `h` is `1 + humidity/50`. A water block next to the neighbour sets its spread to 0.
  **Fire never spreads into a plot its igniter cannot build in** (the ignition records its account;
  the plot check is the edit check's). A woken fire (after a reopen) has no igniter, so it spreads
  into no plot's cells.
- **Rain** puts a fire out only when the cell is exposed (§3) and `Env.rain_tenths >= 5` (0.5 mm/h):
  a roll below 80 each tick removes the state and sets `Char` to 128 (a burnout sets 255).
- **Charred blocks** (`Char` above 0) do not catch again: ignition and spread refuse them, so a log or
  plank that has burnt or rained out stays in place.
- **Fire's edits and plots:** the block changes fire makes (leaves to air, a log or plank charring)
  are ordinary edits by the server, and the plot rule above is the only check on spread. So fire can
  char or burn away builds that no one has claimed. A snapshot restore undoes those changes like any
  other edit, since each is logged as "fire".
- **End:** at the end tick `leaves: "air"` removes the block (an ordinary edit), logs and planks
  keep the block and gain `Char = 255`, a grown plant's root gets `PlantChar` and the client
  draws it burnt, with only its trunk left to collide with (its crown and cover are gone, `plants.rs`).
  A block placed into a burning cell clears it
  (the invariant).
- **Ground snow (field):** per column, in the weather keyframe, as a cover from 0 to 1: `+` when the
  lowest layer's air is at or below 0.5 C and rain falls faster than 0.05 mm/h (`weather.rs`,
  `snowpack`), `-` when warmer than 0.5 C.
  Drawn by `block.wesl` on exposed top faces (a mesher-computed sky-exposed bit), from the field
  alone: ground snow ignores the block's `snow_hold` (only the leaf and plant-root state uses it).
  Glass and water get none. Rain at 0.5 mm/h fills a column in twenty minutes (`SNOW_RAIN`,
  `SNOW_FILL_SECS`: a column's rate is rain / 0.5 / 1200 s). Warm air melts a full cover in about
  fifteen minutes at +5 C.
- **Weather at start:** a world settles its weather forward `VOX_WEATHER_PRESTEP` seconds when it
  starts (120 when unset; 0 to 3600, so a typo cannot hold up the first connection), in
  `bins/vox-server/src/world.rs`. Snow and puddles are then already there.
- **Snow on leaves (state):** a leaf block, or the ground under a tree's or snag's root (`snow.rs`,
  `snow_plant`), with `snow_hold` gains `Snow` only where `Env.snowing`: rain of at least 0.3 mm/h at
  0.5 C or colder (`sim::Env::from_air`). The ground field needs only 0.05 mm/h, so light snow
  whitens the ground before it whitens the leaves. Each tick, an exposed top gains a sixteenth on a
  roll below 90 (of 256); air above 0.5 C takes a sixteenth off on a roll below 120, exposed or not,
  so a thaw melts a roof's snow too; a gust of >= 60 dm/s takes all of it off an exposed top on a roll
  below 40. A burning cell holds none, and a `Snow` state on a block that holds none is cleared.
  The sweep reads four chunks a tick, and a chunk's read covers every tick since its last read. The
  rolls for those ticks are counted in expectation, not made one by one, so a chunk's rates do not
  depend on how many chunks the world has. A chunk's first read covers one tick. No cap is needed:
  a read costs the same over any gap, and the gap is about the chunk count over four. The snow that
  falls adds to the ground column's field below. The client adds a small particle puff when a
  `Snow` state disappears while visible.
- **Wetness (state):** a top (a block with air directly above, a plant's ground included) with a `soak`
  gains `Wet` a sixteenth on a roll below 120 (of 256) per tick while rain reaches it: at least 0.3 mm/h,
  exposed (`sim::exposed_in`), and not snowing (`Env.snowing`: rain at 0.5 C or colder is snow). Otherwise it dries a sixteenth on a roll below
  40, or below 110 in air of 15 C or more at 60 % humidity or less, exposed or not. Snow does not wet and
  dries like dry weather. Snow on the block clears `Wet`. A burning block keeps its wetness (rain can wet
  it), and at `Wet` 8 (half a block) the fire goes out as rain would put it out (`Char` 128). A block at
  `Wet` 4 or more (a quarter) cannot catch fire, from a spread or a lit `fire` block, and a plant whose
  ground is that wet does not catch. Wood (planks, logs, leaves) has no `soak` in `data/blocks.json`, so
  it never gets `Wet`: this rule acts on plant anchors (their ground block, which has a soak) and on any
  block the data gives a soak. The sweep (`wet.rs`) reads the chunks the snow sweep reads, on the
  same rotation and catch-up, and at most 1024 tops of a chunk per read, the highest first (the top
  layer, then z and x), so the surface is read before what lies under it. A chunk already holding more
  than 3072 states takes no new wetness (the refusals are counted with the full chunk's). The
  ground-water field (puddles) is separate and unchanged. Flag `--wet off|on` (default `on`).
- **Decay (0.5.0, `bins/vox-server/src/decay.rs`):** a burnt plant's `PlantChar` counts down, and the value is
  the clock. Each plant's ground cell has its own beat, one tick in every 256 (`PERIOD`, phase from the roll with
  salt 60). On a beat, a roll with salt 61 below 128 (`REGROW_CHANCE`) lowers the value by 16 (`STEP`), down
  to 0; 0 removes the state, and the plant is drawn whole again. The rolls are `sim::roll` on the world's seed
  and the tick: no clock, no float. A plant at 255 takes about 68 minutes, and one that rain put out (128)
  about 34. The sweep reads chunks as the snow and wet sweeps do, a world that is asleep does not count its
  ticks, and an anchor that is `Burning` is left alone, as is one with `Char` above 0 (scorched ground, below).
  Charred logs and planks keep their `Char`; only `PlantChar` counts down. Flag `--decay off|on` (default `on`).
- **Scorch (0.5.0, `sim.rs`):** when fire burns out a plant whose ground is `grass`, the ground becomes `dirt`
  with `Char` 255, and the plant gets `PlantChar` 255 on that ground, in that order (a block change clears the
  cell's states). In a claimed plot the ground stays grass, but the plant is still charred. A fire that rain
  put out (`PlantChar` 128) does not scorch.
- **Green row (0.5.0, `data/reactions.json`, `scorched_dirt_greens`, salt 111, `chance` 1):** dirt with `Char`
  above 0 and grass among the ten cells fire uses (`where` `ten`) turns to `grass` on a roll of 1 in 256 a tick.
  The patch greens from its edge in: about 2 minutes on average next to grass, about 20 minutes across a patch
  10 blocks wide. The block change clears the cell's states, so the plant returns with its grass. The mud row
  (`dirt_turns_to_mud`) now takes only dirt with no `Char`, so scorched dirt does not turn to mud when wet.
- **Far tiles (0.5.0, `crates/vox-core/src/octree.rs` for the format and `bins/vox-server/src/far.rs` for the server side, version 2):** a far tile whose blocks have `Char` carries a
  layer of 8 x 8 block patches at three levels, and the far rings draw it, so burnt ground reads charred at a
  distance. Only `Char` is sent. `PlantChar`, snow and wetness stay near-only. A char change or a block edit
  updates its patch (`FarField::note_mood`, `bins/vox-server/src/far.rs:514`), and a tile with no char is written as version 1, as before.
- **Icicles (client):** an icicle hangs in an air cell directly under a solid cell whose top is
  exposed, and only where at least one of its four horizontal neighbours is air (a sealed cavity
  gets none). It needs the column's snow at 4/16 or more (250 of 1000) and the keyframe temperature
  between -6 and 2 C. A cell hash gives each edge cell a base length of 0..=8 quarter-metre steps,
  and about one edge in three is a gap. From -2 C the length tapers, reaching none at 2 C; colder air
  never makes it shorter (`vox-core::icicle`). Only air (block 0) holds an icicle: glass and water
  are neither air nor roof (`icicles.rs`). Outside the two bands nothing is scanned at all.

## 5. Drawing (`vox-world`)

- **Mood bits** in the packed vertex `face` u32: bits 28-31 hold 2 bits char (0, then thirds of
  1..=255), 1 bit sky-exposed top and 1 bit snow; bits 3-4 hold the wet level (0 dry, 1 to 3:
  `chunks::wet_level`, from `Wet` 1..=5, 6..=11, 12..=16). The mesher's mood byte is six bits
  (bits 0-3 to 28-31, bits 4-5 to face bits 3-4: `blocks::with_mood`). `block_vertex.wesl` passes
  char and wet in `color.g` as (char + 4 * wet) / 15, and `block.wesl` reads them back by rounding;
  `color.b/a` carry sky and snow. (`block.wesl` multiplies the base colour by `in.color.rrr`.)
  `mesh_cells` takes a `mood(cell) -> u8` closure beside `get`, and mood joins the merge key, so a
  wet top does not merge with a dry one. Only top faces carry the wet level: `blocks.rs` clears it on
  the sides, so sides of wet and dry blocks still merge. `block.wesl` darkens and soots by char (and
  kills glow). A wet top (the normal points up, `up > 0.5`) is `wet = level / 3 * (1 - snow cover) *
  (1 - char)`, so not under snow and not on char. Its colour is up to 65 percent darker
  (`bc.rgb * (1 - 0.65 * wet)`), then pushed away from its grey by up to a quarter (a mild saturation
  boost), and its roughness moves toward 0.55 by `wet`. Reflectance is unchanged (the default, 0.5). A
  glossier top (roughness 0.35, reflectance 0.25) lifted the patch through the sky's reflection and
  read barely darker than dry grass, so those were taken out. Snow whitens exposed tops by the column
  snow field (ground snow ignores `snow_hold`; leaf snow is the `Snow` state, which uses it), with a
  noisy edge. Unpacked materials (glass, water) ignore mood.
- **Flames:** a per-chunk **fire overlay** entity (flame quads for `Burning` cells), rebuilt from
  state without remeshing the opaque mesh; `Burning` cells also enter `w.lights` as `LightKind::Fire`.
  The opaque mesh remeshes when a cell's char level, its snow flag or its wet level changes
  (`state_marks`), and when a chunk arrives holding any char, snow or wet (`arrival_marks`), not for
  burning. The fire overlay (`fire_draw.rs`) is scanned only after a change (`FireDirty`: a burning
  state, fire arriving with a chunk, an edit), so a quiet world does no per-frame work. State
  messages coalesce into the existing `dirty` set and budget.
- **Icicles:** a small mesh per chunk (`icicles.rs`), rebuilt when the chunk is remeshed or the air's
  snow or temperature moves to another bucket; none for chunks without eligible edges. Their
  sideways offset has its own hash (`vox-core::icicle::cell_hash` with another salt).
- **Known limitation (sky bit):** a top's sky bit reads the 24 blocks above it. A server edit remeshes
  the chunks holding the tops up to 24 blocks below it (`receive.rs`). A predicted edit of your own
  does not, so the floor under a roof you have just placed keeps its sky bit until the server's edit
  arrives. Icicles under it follow the same rule.
- Screenshots of a burning tree, burnt ground, snowy leaves, snow on the ground and icicles on the
  real GPU are part of the acceptance and are judged by looking at them.

## 6. Order of work, determinism, cuts

1. **Spike A, plant identity:** the server lists a chunk's grown plants (root cell, species,
   flammability) and a test shows it matches the client's `plants.rs` exactly (paints, regrow,
   atlas included). Burning trees, `PlantChar` and trunk collision depend on it.
2. **Spike B, mood bits:** vertex to `color.gba` to `block.wesl`, shown on a real-GPU screenshot.
3. Collision (trunks, crown/cover slow, escape rule), then the state table, invariant, wire 13 and
   persistence, then fire, then the snow field, then drawing, then push-apart last.
4. The `vox-cti` follow-ups run first (they touch `blocks.rs` and `mesh_cells`, which the mood
   bits also touch): sequence them before spike B.
- **Determinism:** the same seed and the same injected Env sequence give identical `ChunkStates`
  and block bytes after 600 ticks (a test compares encodings); a restart continues identically.
- **Decay (0.5.0):** for a fixed seed and read schedule the sweep gives identical states (a test compares
  the bytes). It is not exact across a reopen: each chunk's last read is kept in memory only, so the beats
  between that read and the restart are not counted. Regrowth after a restart is a little slower, never wrong.
- **Cut from 0.2, built in 0.5.0:** char decay and regrowth, and state in far tiles (the rules above, and
  [char-decay-and-far-state.md](char-decay-and-far-state.md)). The swept-box helper beyond its tests and
  damage to players were cut too; that page does not cover them.
