# Light: the authored values, the grading pass, and a light field

Status: design for goal `mx9semid-82kioj`, written 2026-12-04, **reviewed by the opus oracle on
2026-12-04: PASS WITH FIXES, every fix applied** (the vertex arithmetic, the bound, lighting old
worlds, the wire's caps and checks, the merge key's decision rule, the bead splits and the omitted
subsystems; see "Settled by the review" at the end). It builds on
[teardown-look-and-light.md](teardown-look-and-light.md) (the measured costs and the four tiers)
and [natural-light-art-direction.md](natural-light-art-direction.md) (the art director's second
opinion, whose finding reorders the work). Parts 0 and 1 are built (0.4.3's `main`); part 2 is not.

Three parts ship separately, in this order, each as its own PR:

| Part | What | Where it lives | Cost |
| --- | --- | --- | --- |
| **0** | The authored values: ambient, the yard's hour, the sky's colours, biome fog | `outdoors.rs`, `data/levels/`, `data/worlds/`, `data/biomes.json` | an afternoon, data only |
| **1** | Grading and framing: exposure, a grade, bloom on emissives, depth of field, palette anchors | `bins/vox-client/src/lib.rs`, `assets/shaders/`, `data/materials.json` | days, GPU only |
| **2** | Sky light and block light: a per-cell light field, propagated, stored, sent, meshed | `vox-core`, `vox-format`, `vox-server`, `vox-world` | weeks, protocol 18 |

Part 0 and part 1 are reversible in a commit. Part 2 is not: it changes the wire protocol and the
zone format. The order is deliberate — if part 0 takes back most of the perceived distance, part 2
is a gameplay feature with a lighting benefit rather than a lighting feature with a gameplay cost.

## Where things stand (read, 2026-12-04)

- Blocks are 0.25 m (`vox_core::BLOCK_M`), chunks 32³ = 32,768 cells (`vox_core::world::CHUNK`),
  stored paletted with a run-length encode on the wire (`Chunk::encode`, `world.rs:211`).
- The world vertex is 20 bytes: `ATTRIBUTE_BLOCK_SLOT` (the material row) and
  `ATTRIBUTE_BLOCK_FACE`, which already holds the face index (bits 0-2), the wet level (3-4), a
  shaped flag (5), a charged flag (6), **the corner shading in bits 8-15**, the place across the
  face (16-27) and the mood (28-31: char, sky-exposed top, snow). Bit 7 is free; nothing else is.
- The mesher takes the block ids and a `mood: impl Fn(IVec3) -> u8` closure
  (`blocks::mesh_cells`, `blocks.rs:1154`), and merges neighbouring faces that agree
  (`merge: true`).
- Per-block state is **sparse**: a `BTreeMap<(cell, kind), u16>` per chunk
  (`vox_core::state::ChunkStates`), sent as `ToClient::ChunkState` and `ToClient::State`.
  Burning, char, snow, plant char, wet and charge live there.
- `outdoors.rs` owns the sky, sun and fog: `sky_at(style, hour)` returns a `SkyLook`
  (`lux`, `light`, `horizon`, `visibility`, `ambient`), earth's colours are the constants at
  `outdoors.rs:597-602`, and each world's `sky`, `time` and `clouds` come from its settings.
- There is **no sky light and no block light** (AGENTS.md, "Known gaps"). All the light a surface
  gets is the sun, a global ambient, and the baked corner shading.

Measured, one client on the islands, 600 frames, release, a Radeon 890M iGPU: 14.4 ms mean frame,
of which the GPU draws the world in 1.9 ms. **The renderer is CPU-bound**, so GPU work is cheap
here and CPU and memory work is not. Meshing costs 0.80 ms a chunk on the sea, 0.47 on the
islands ([render-hot-path.md](render-hot-path.md)).

---

# Part 0: the authored values

No new systems, no new data, no protocol. Every number below is a constant or a settings field
that exists today.

## 0.1 The ambient fill

The finding that reorders this whole plan:

| world | ambient today | where | proposed |
| --- | --- | --- | --- |
| earth (the yard, the planet) | `450.0 + 350.0 * day`, so ~800 at noon | `outdoors.rs:626` | `450.0 + 350.0 * day` kept for daylight, but tapered by sun altitude so dusk falls to ~300 (below) |
| the dark sea | `900.0` | `outdoors.rs:931` | `220.0` |
| the islands | `1600.0` | `outdoors.rs:962` | `350.0` |

The worlds that are written as dark and mysterious are filled about twice as brightly as a sunny
afternoon. That is why the islands' three coloured moons (the pale one keys at `lux: 2200`) cannot
key anything, why a lamp means nothing, and why everything reads flat.

For earth, replace the `day`-weighted fill with an altitude-weighted one, so the fill fades with
the sun rather than with the clock:

```rust
// outdoors.rs, earth_with_sun
ambient: 250.0 + 550.0 * smooth(0.0, 0.5, alt),
```

The arithmetic, with `alt` the sine of the sun's elevation. (The first draft of this note said
`450.0 + 350.0 * smooth(-0.1, 0.3, alt)` and claimed it lands near 300 at dusk. It cannot: its
floor is 450. The writer of bead `vox-lo1.1` caught that, and these are the numbers that hold.)

| the sun | `alt` | today | proposed |
| --- | --- | --- | --- |
| noon | 0.95 | 800 | 800 |
| 18° up (the yard's old hour) | 0.31 | 800 | 622 |
| 5° up (the yard's new hour) | 0.087 | 655 | **294** |
| night | below 0 | 450 | 250 |

Noon is unchanged, dusk falls to about a third of it, and the night fill falls with it, which is
the point: a night darker than an afternoon.

**Risk.** Interiors. With the fill down, the inside of the yard's brick house is too dark to read,
because nothing propagates light through a doorway. The authored answer for part 0 is a placed
fire or lamp in every interior (the levels already hold `fire` hearths and `lamp` blocks); the
real answer is part 2, and this is the honest argument for it.

## 0.2 The yard's hour and cloud cover

`data/levels/yard.json`: `"time": 16.5` (line 7) and `"clouds": 0.45` (line 11).

At 16.5 hours the sun stands about 18° up, so the `dusk` weight in `earth_with_sun` is
effectively zero: the pale-blue horizon `[0.6, 0.76, 0.95]` sits under a vivid zenith
`[0.16, 0.36, 0.88]` with a near-white sun at nearly full 6,500 lux. That is the stock engine
picture, and the yard is the first real place a player sees.

Proposed: `"time": 17.6`, `"clouds": 0.25`. At 17.6 the sun is 5-6° up, the horizon lerps toward
`[1.1, 0.48, 0.22]`, the sun light toward `[1.0, 0.5, 0.26]` and the lux down to roughly 1,500:
long shadows, a warm key against a cool sky, the snow on the hill picking up blue in shade. The
cloud cover comes down because 0.45 reads as overcast and fights a low sun for the same sky.

Each other world keeps its own hour unless a screenshot says otherwise; the islands and the sea
are mood worlds and their fix is 0.1, not the clock.

## 0.3 The sky's own colours

`outdoors.rs:597-598` (the day pair of the six constants at 597-602):

```rust
let day_zen = Vec3::new(0.16, 0.36, 0.88);   // -> 0.30, 0.46, 0.78
let day_hor = Vec3::new(0.6, 0.76, 0.95);    // -> 0.72, 0.78, 0.86
```

A real sky between 20° and 40° of sun altitude has a warm band above the horizon and a
desaturated zenith; ours has a polarised-photograph zenith and a cold horizon. Warming the horizon
is what the eye reads as air; desaturating the zenith stops the sky competing with cloth and
emissives for the viewer's colour attention. The dusk and night constants are already good and
stay.

## 0.4 The biome fog, used harder

`data/biomes.json` already gives each biome an air tint (forest `[0.86, 0.95, 0.86]`, swamp
`[0.82, 0.90, 0.76]`, ash wastes `[0.82, 0.74, 0.70]`). They are mixed in too weakly to notice.
Multiply the mix factor by about 1.25 (or the tint's distance from white by 0.8, whichever the
code expresses) so that walking from meadow into forest turns the air green and into ash wastes
turns it bronze. The ground tinting the air above it is the strongest "real place" cue we can buy
for nothing.

## 0.5 What part 0 must show

- `cargo test --workspace` passes; `outdoors` tests that pin the sky constants are updated with
  the values and a comment saying why.
- `tools/dev/screenshots.sh` run before and after, every world, same spots, committed under
  `docs/screenshots/` as the script does, and both sets attached to the PR for the owner.
- The avatar app is untouched: it has its own lighting (`bins/vox-avatar/src/scene/lighting.rs`),
  and its visual suite must not change.

---

# Part 1: grading and framing

All of this is on the camera and the materials. The GPU has about 12 ms of slack per frame on the
iGPU measured above; these passes cost a fraction of a millisecond.

## 1.1 Exposure and the grade

Today the client sets `Tonemapping::TonyMcMapface`, `Hdr` and `Bloom::NATURAL` at Medium and above
(`bins/vox-client/src/lib.rs:520-536`). Add:

- An **exposure** chosen per `SkyLook` rather than left implicit, so dusk is genuinely darker
  than noon rather than tonemapped back to the same mid grey. This is the piece that makes part 0's
  ambient cut visible rather than compensated away.
- A **colour grade**: a small 3D LUT, or a lift/gamma/gain in a post-process shader, authored per
  sky style (earth, sea, islands, orbit, limbo). A LUT is nicer to author and costs a texture
  sample; the choice is the implementer's, and the bead names both.

## 1.2 Bloom on what glows

`Bloom::NATURAL` blooms everything bright, which is why a white wall in sunlight glows like a
lamp. Emissive materials are already few and deliberate (`lamp_brass` 6.0, `lumen_plaster` 2.2,
`crystal_ice` 3.5, `magma_lava` 7.0, `fire_hearth` 8.0 in `data/materials.json`). Raise the bloom
threshold so only emissives and the sun pass it, and keep the emissive values where they are. Any
future proposal to make more blocks glow should be refused unless the block has a reason to.

## 1.3 Depth of field

A near-plane defocus only, weak, off at Low. It reads as a camera being present. The avatar app
already solves DOF per set (`architecture/rendering-and-output`); the game's is simpler and need
not share code.

## 1.4 Palette anchors

The first draft of this note said the palette has no anchor black and only cloth as an anchor
light, and asked for two new materials. **Measured over all 148 rows of `data/materials.json`, that
is wrong**, and the anchors are already there:

| end | material | luminance |
| --- | --- | --- |
| dark | `obsidian_dark` | 0.011 |
| dark | `cloth_black`, `stucco_black`, `clay_black` | 0.017 |
| light | `stucco_white`, `cloth_white`, `clay_white` | 0.871 |
| light | `tile_white` | 0.939 |

So no new material is added. What the measurement does show is the saturation: the colour sets run
to 0.82 in sRGB HSV where the median over all 148 rows is 0.384, and with no bounced light a fully
saturated surface reads as a sticker, because nothing around it picks up its hue.

The change is therefore one line of arithmetic applied to the colour sets' tints: **pull each 15 %
toward its own luminance**, which keeps the luminance exactly and takes the saturation down (orange
0.82 to 0.67, red 0.77 to 0.68; over the 39 rows it touches, the range falls from 0.22-0.82 to
0.20-0.72). It covers the three sets whose blocks draw from their material — `cloth_`, `stucco_`
and `clay_` — and the three gem blocks, whose blocks do the same. The greys (white, light grey,
grey, black) keep their tints: they carry no saturation to lose, and two of them are the anchors
above.

**Glass and ice are not in it, and this is worth knowing.** A glass block names
`material: "glass_red_tint"` but `top: "glass_red"`, and a face whose name is not a material is a
legacy tile drawn from the atlas (`blocks.rs`, the tile path), so the manifest tint is never read:
changing it would have changed nothing on screen while making the manifest disagree with the tile.
The tiles themselves are generated by `tools/assets/build_blocks.py`; bead `vox-lo1.23` pulls their
colours the same 15 % (`build_blocks::pulled`, applied to `AUTHORED_GLASS_COLOURS` and
`AUTHORED_ICE_SRGB`), regenerates the thirteen tiles that have any saturation to lose, and brings
the `glass_*_tint` and `ice_clear` manifest tints back in step with them.

A colour variant shares its base's texture and differs only by a linear tint, which the shader
multiplies in (`build_materials.py index`: a row's `average` is the base photo's linear average
times the tint). So this is a **data** change in `data/materials/sources.json` and the generated
`data/materials.json`: no map is rebuilt and no texture byte moves. The averages are recomputed
exactly as `index` computes them, from the base rows.

## 1.5 What part 1 must show

- `cargo test --workspace`, the wasm32 client check, and `clippy_new.sh` clean.
- Screenshots before and after again, every world.
- A frame-time run with `VOX_FRAME_LOG` on desktop, and in the browser if it can be measured, with
  the numbers in the PR whatever they say.
- The avatar's visual suite unchanged, or any change explained and traced to shared code.

---

# Part 2: sky light and block light

This is the part that needs a design rather than a list of values.

## 2.1 What it is

Two values per cell, each 0 to 15:

- **sky**: how much daylight reaches the cell. 15 under open sky; it falls by 1 a block through
  anything that blocks light, and does **not** fall going straight down through air (the usual
  block-game rule, so a shaft of daylight reaches the ground at full strength).
- **block**: the brightest nearby emitter, falling by 1 a block in every direction. A `lamp` is
  15, a `fire_hearth` 15, `lumen_plaster` 11, `magma_lava` 15, taken from the material's emissive
  strength, rounded into 0..15 by one table in `vox-core`.

The shader uses them as `max(sky * daylight, block)`, where `daylight` comes from the current
`SkyLook` so that sky light fades at dusk and block light does not. Block light carries the
emitter's hue (a lamp is warm, `crystal_ice` is cold); sky light carries the sky's.

Light is **not** simulation: it is a pure function of the blocks. Nothing about it is timed, so it
never needs the awake-list scheduler that fire uses.

## 2.2 Where it is stored

Not in `ChunkStates`: that is a sparse `BTreeMap<(u16, u8), u16>` for the few cells that burn or
hold snow (`state.rs:84-87`, capped by `MAX_STATES_PER_CHUNK` and `MAX_STATE_BLOB`), and light is
dense — every cell has it. Not in `world::Store` either: that is a palette plus packed indices
(`world.rs:64-84`), which is the right shape for 160 block ids and the wrong one for a smooth
scalar with 16 values.

A chunk's light is a plain dense array with a uniform fast path:

```rust
// vox_core::light
pub enum LightStore { Uniform(u8), Dense(Box<[u8; VOL]>) }   // VOL = 32,768
pub struct ChunkLight { store: LightStore }
impl ChunkLight {
    pub fn get(&self, idx: u16) -> (u8, u8);   // (sky, block), each 0..=15
    pub fn set(&mut self, idx: u16, sky: u8, block: u8);
    pub fn encode(&self) -> Vec<u8>;           // run-length, as Chunk::encode
    pub fn decode(data: &[u8]) -> Result<ChunkLight, LightError>;
}
```

One byte a cell, sky in the high nibble and block in the low one: 32 KiB dense, one byte uniform.
Most chunks are uniform — solid rock is `(0, 0)`, open air above the ground is `(15, 0)` — so the
dense form is the exception. The wire and disk forms are run-length encoded, which light suits
because it changes in bands.

**Browser memory.** The client holds the light in the same shape. A browser at a 64 m view holds
of the order of a thousand chunks; with the uniform fast path taking the sky and the rock, the
expected cost in view is a few MiB and the hard worst case (every chunk dense) is 32 MiB. The
measurement bead reports the real figure on a real world; if it is above about 8 MiB in a browser
view, the fallback is to drop the client's light to one nibble a cell (`max(sky * daylight,
block)` resolved on the server), which halves it and loses the per-source hue.

## 2.3 How it is computed

One module in `vox-core`, pure, used by the server:

```rust
pub fn sky_pass(world: &World, chunks: &[ChunkKey], out: &mut LightMap) -> Relit;
pub fn block_pass(world: &World, emit: &dyn Fn(u16) -> u8, chunks: &[ChunkKey], out: &mut LightMap) -> Relit;
pub fn edit(world: &World, emit: &dyn Fn(u16) -> u8, at: Cell, out: &mut LightMap, budget: &mut Budget) -> Relit;
```

- **Sky**, per column: from the top of the world's bounds downwards, 15 while nothing blocks, 0
  after the first blocking cell; then a breadth-first spread sideways, falling by 1 a block, which
  is what lights the mouth of a cave.
- **Block**: seed at every emitter cell with its strength, spread falling by 1.
- **An edit**: placing a block removes light (un-light the affected cells, then re-spread from the
  boundary); removing one spreads light in. The standard two-phase block-game algorithm.

**The emitter table is not vox-core's.** `vox-core` does not know `materials.json`; emissive
strengths live in `vox-world::materials` and the server's palette. The table is built where block
ids are resolved (the world's palette load) and passed in as the `emit: &dyn Fn(u16) -> u8`
closure above, so `vox-core` stays free of materials and of Bevy.

**At generation**, a planet tile is lit inside the job that generates it, off the world thread,
before it is ever sent. A tile lit afterwards would visibly light up in rings.

## 2.3a Light follows the players (decided 2026-12-06, after the measurement in 2.5)

The first design lit **every chunk a world holds**. The measurement below killed it: a planet tile
wants 17,453 chunks, needs 5.7 GB and does not finish in seven minutes. The unit of work is wrong.
A world has no bounded size; a player's view does. So:

> **The lit set is what players can see, not what the world holds.** Light is computed for the
> chunks inside the streaming radius, carried forward as players move, and dropped with the chunk.

This is the only shape a bigger world cannot defeat, and it reuses the machinery that already
decides what to send (`interest`) and the queue that already paces light (`LIGHT_CELLS_PER_TICK`).

### The unit is a column, not a chunk

Sky light is computed down a column from the top of the bounds, so a chunk cannot be lit without
what is above it. The unit of work is therefore a **column of chunks** at one `(x, z)`: eight
chunks on a 256-block world and **272 on a planet tile**, whose bounds are
`[-512, -512, -512] .. [512, 8192, 512]` — 8,704 blocks of sky above the ground, for the fall from
orbit (`world.rs:831`, ADR 0008). Nearly all of that is empty air, which matters twice below: it is
why the lit set stays cheap in memory (an air chunk is `Uniform(15)`, one byte) and why the sky
scan must skip it rather than walk it.

```rust
pub fn light_column(world: &World, emit: &dyn Fn(u16) -> u8, col: (i32, i32), out: &mut LightMap, budget: &mut Budget) -> Relit;
```

**The listed set, not a second pass, is what heals the border.** `spread` writes only into the
chunks it is given (`light.rs:452-475`, `open_to` checks `listed(..)`), so `light_column` lists
**its own chunks and those of the adjacent already-lit columns**. A lamp five blocks inside a new
column then spreads across the border naturally, in the one pass, because the neighbour's chunks are
writeable. No separate border pass exists, and `edit`'s un-light phase is not used here: adding a
column only ever raises light, so the spread converges and cannot oscillate.

A column beside an **unlit** one still has its border light clipped — there is nothing to spread
into. It heals when that neighbour is lit, because the neighbour lists *this* column in turn. A
column's listed set is up to nine columns wide, but **the neighbours are only raised, never
recomputed**: the passes reset the levels of the chunks they are given, so listing a lit neighbour in
them would erase the light a *third* column had already given it. The column itself goes to the
passes; the wider set goes only to `spread`, which never lowers a level (bead `vox-lo1.29`, with a
test that fails on the other shape).

`light_column` takes **no budget**. A column is lit whole on the light worker, which has no tick to
miss; the per-tick budget is for edits on the world thread. The honest cost of a column is what the
measurement must report.

### Which columns, and when

- **On a player's arrival**, the columns inside the streaming radius, **nearest first** — the same
  order `stream_chunks` already uses, so light arrives with the chunks rather than behind them.
- **As a player moves**, the columns that enter the radius. A column already lit is not relit.
- **On an edit**, the existing incremental `edit` fill (2.4), unchanged.
- **Dropped with the chunk.** When a chunk leaves every player's radius it is evicted from the
  server's light, exactly as the client evicts it (`WorldClient::stream`). Light is a cache of the
  view, not a second copy of the world. Eviction uses the streaming's own hysteresis —
  `interest::KEEP_BEYOND` = 2 chunks (`interest.rs:17`) — so a player walking back and forth over a
  boundary does not relight the same columns. The queue's cap is global and drops the *request*,
  not light already computed, so a world full of players degrades into lighting the nearest columns
  rather than into a relighting loop.

### Lighting the first view: off the world thread, and skipping the air

The oracle's review (2026-12-06) found the pacing in the first draft of this section impossible, and
in doing so explained the seven-minute pass measured in 2.5. `ChunkRelight::Columns`
(`vox-core/src/light.rs:1188-1210`) charges **one budget cell per Y level** of the sky scan. On a
planet tile that is 8,704 levels for every one of a column's 1,024 `(x, z)` cells: **8.9 million**
budget cells for one column. At `LIGHT_CELLS_PER_TICK` = 4,096 that is 2,176 ticks — 218 s — **for a
single column**, and 66 hours for a view radius. Even a 256-block world would take two hours. The
old whole-world pass was paying exactly this, which is why it never finished.

Two changes, and both are required:

- **Skip empty chunks in the sky scan.** Where a whole chunk at a Y level is absent from the world,
  the scan advances 32 levels at the cost of one, instead of walking 32 empty cells. A planet
  column falls from 8.9 M budget cells to of the order of **20 K**. This is a change to
  `ChunkRelight::Columns`, not to the design's shape, and it is the single biggest win available.
- **Initial columns are lit off the world thread.** The per-tick drain
  (`LIGHT_CELLS_PER_TICK`) is for **edits only** — the thing that must never make the world thread
  late. The columns a joining player needs are lit on the light worker (a column-scoped version of
  the `LightJob` thread that already exists), which has no tick to miss, and are handed back as
  they finish, nearest first.

**Measured, 2026-12-06 (release, one thread, a planet tile's bounds with ground round y = 0).** One
column: **9.2 ms** after bead `vox-lo1.31` (15.6 ms before it), so a 128 m desktop view radius
(1,089 columns) is **9.0 s** and a 64 m browser radius (289 columns) is **2.4 s** — lit nearest first, so the ground a player is standing on is lit
in well under a second and the far edge of the view is last. Before the two changes below the same
column took **1.66 s** (30 minutes for a view radius), which is the whole-world pass's seven minutes
in miniature:

- the sky scan crosses a chunk of air in one step instead of walking its 32 levels, in
  `ChunkRelight::Columns` **and** in `sky_pass`'s own phase 1;
- a column lights only the chunks that are really there, with one above and below each, instead of
  all 272 of a planet tile's. The air above has no chunk, so it is served open anyway (2.5) and
  needs no light of its own — lighting it would also store about 8 MB of `Uniform(15)` a column.

Where the time went: `sky_pass` was most of it, and inside it the spread's seeding loop, which asked
`level_of` for every cell and each of its six neighbours — a map lookup each
(`out.get(ChunkKey::of(c))`). Bead `vox-lo1.31` holds the chunk across the cells it covers, so a
neighbour inside the same chunk costs nothing. Measured back to back on the same machine:

| | before | after |
| --- | --- | --- |
| one planet column | 15.1 ms | **9.2 ms** (best of five 8.2 ms) |
| of which `sky_pass` | 12.2 ms | **7.7 ms** |
| a 128 m view radius (1,089 columns) | 16.4 s | **9.0 s** |

That brings a desktop view radius under the ten-second target this section sets, on one thread and
lit nearest first.

**The target is the view radius lit within about ten seconds of joining**, with the world served
open until each column lands (§2.5). That target is a hypothesis until measured: the first code bead
after the end-to-end check must report the real per-column cost with the air skipped, on both a
256-block world and a planet tile. **If a view radius cannot be lit in about ten seconds, this shape
is wrong too and the design comes back here** rather than shipping something that quietly serves
open for ever — which is the failure this whole section exists to correct.

### The bound, restated for this shape

| quantity | value | why |
| --- | --- | --- |
| columns inside a 128 m radius | 33 × 33 = **1,089** | 128 m is 512 blocks is 16 chunks |
| chunks held lit, 256-block world | ~8,700 | 1,089 columns × 8 |
| of those, dense rather than uniform | measured, expected under a third | solid rock and open sky are both `Uniform` |
| memory at that rate | ~**80-95 MB** | the oracle's arithmetic: 2,900 dense chunks x 32 KiB ~= 93 MB. The 5.7 GB above was 17,453 dense chunks plus the pass's copies |
| cells a tick | `LIGHT_CELLS_PER_TICK` = 4,096 | unchanged; columns queue, the drain paces them |
| chunks held lit, planet tile | ~12,000-17,000 | 1,089 columns, but only the ~33 chunks of Y near the ground are dense; the sky above is `Uniform(15)` |
| columns **queued** at once | `LIGHT_COLUMNS_MOST` = 2,048, **global** | past it the furthest *request* is dropped — never computed light — and re-queued if it is still wanted |

Nothing here runs on the world thread beyond the drain it already has, and nothing scales with the
world's size — only with the view, which is a constant.

### What this costs us

- **A freshly generated planet tile starts open, not lit.** `light_tile` ran inside the generation
  job so a tile would not light up in rings (the paragraph above 2.3a). That worry goes with it:
  columns are lit nearest-first round the player who is standing there, which is the order a ring
  artefact would need to violate. A new tile is served open (§2.5) and settles as its columns land.
- **`light_tile` and the whole-world pass go.** `LIGHT_MAX_CHUNKS`, `light_failed`, `light_pending`
  and the pre-pass thread from beads `vox-lo1.14`, `vox-lo1.25` and `vox-lo1.26` are deleted. Their
  store, passes, budget, queue, wire and vertex work all stand.
- **Light is no longer a property of a saved world.** Zone format 3 still carries light for the
  chunks that have it (a zone written while lit keeps it, and is served without recomputing), but a
  cold world now lights itself from the view instead of from a pre-pass. That is strictly less
  work, and the "serve open until it lands" rule in 2.5 is unchanged.
- **A watcher** (the front page's live view) has a view radius like anyone else, so it lights what
  it looks at.

### The first bead is an end-to-end check

The bead that opens this rewrite is not code but a test: **join a running world, stand in a cave,
assert the frame is dark** — and, before the rewrite, assert that it *fails*. Every bead of part 2
passed review while the feature did nothing, because nothing tested the join of the pieces. That
must not be possible twice.

## 2.4 The bound, which is the part that matters

Two outages on 2026-12-04 were unbounded work in the world thread
([0.4.2 notes](../releases/0.4.2.md)). Light must not be the third, and the first draft of this
design got the bound wrong, so the arithmetic is spelled out here.

**The worst case is not a lamp.** Placing one block at the top of a tall air column cuts the
daylight shaft under it: every cell down to the first obstruction loses its sky light, and each
one drags its 15-block horizontal halo with it. The default world is 256 blocks tall
(`world.rs:147-152`, bounds `[-512, -64, -512] .. [512, 192, 512]`); a planet tile may be deeper.
One placed block can therefore touch of the order of 256 × 31² ≈ **246,000 cells** — seven times
one chunk.

So the bound is **not** per edit. It is:

- **A per-tick drain, and nothing else.** `LIGHT_CELLS_PER_TICK`, in the shape of `BUILD_PER_TICK`
  (4,096, `world.rs:225`) and `STATE_PER_TICK` (2,048, `world.rs:238`). The world thread spends at
  most that many cells a tick on light, whatever is queued.
- **Resumable work, not capped work.** A fill that does not finish in a tick keeps its frontier
  queue and continues next tick, the way `BuildJob` continues a build. Nothing is dropped, so the
  light always converges; it may take a second.
- **Stale light still renders.** A chunk whose light is out of date keeps its old value and draws
  with it. Light is never on the path of an edit: the edit applies and is confirmed at once, and
  the light follows. A room that brightens a tick late is invisible; an edit that waits for a fill
  is not.
- **Every producer spends from the same budget.** A player's edits (`Bucket`, `EDIT_RATE` = 10 a
  second, `lib.rs:114`), a box fill (up to `FILL_CELLS_PER_MINUTE` = 262,144 cells,
  `lib.rs:120`), a Build, and a script's `set_block` (`ScriptBuckets`) all enqueue light work into
  one queue with one per-tick drain. A fill or a Build enqueues **the chunks it touched, once
  each**, not a fill per cell: a 64³ fill is at most 512 chunk entries, not 262,144 edits.
- **The queue is capped in length**, with the oldest dropped and the chunk marked for a full
  relight rather than an incremental one, so a flood of edits degrades into "relight that chunk"
  instead of growing memory.

The measurement bead must include the tall-shaft scenario, not only a lamp in a dark room, and the
test suite must contain the arithmetic as an explicit test: N placements in a tick, the tick's
light work still at most `LIGHT_CELLS_PER_TICK`.

### Built and measured, 2026-12-05 (beads `vox-lo1.10`, `vox-lo1.11`)

`LIGHT_CELLS_PER_TICK` is **4,096**, the same as `BUILD_PER_TICK`, so a tick spends about as much
on light as a build already spends on blocks. The queue's length cap is **4,096** edits (48 KiB,
about seven minutes of one player at the 10-edits-a-second limit); past it the oldest edit is
dropped and its chunk, with the six round it, is queued for a whole relight.

Measured by the tests, in budget cells:

| case | cells | calls | most in one call |
| --- | --- | --- | --- |
| a 230-deep daylight shaft cut at the top | 193,077 | 48 | 4,096 |
| 256 stones placed under open sky at once | 287,383 | 72 | 4,096 |
| 4,146 edits in one chunk (the cap trips) | 139,919 | 35 | 4,096 |

The tall shaft comes in near the design's estimate of 246,000 cells and settles in about 4.8 s at a
100 ms tick, not the "may take a second" this section first guessed. That is the honest number: the
light trails the edit by a few seconds in the worst case, and by nothing anyone will notice in the
ordinary one.

Two things the review caught and the code now does: the per-item work (sorting the chunk list,
making the map entries) is **charged to the budget** rather than running free, so a flood of no-op
edits cannot do unbounded map work in a tick; and a whole-chunk relight **reads the light of its
listed neighbours** at the border, so a degraded edit does not leave a seam.

## 2.5 Existing worlds, and the zone format

`FORMAT_VERSION` in `vox-format` is 2 today, with 1 still readable (`zone.rs:44-46`). Light makes
it **3**, with 1 and 2 still readable. A snapshot written at 3 restores on a 3 server; one written
at 1 or 2 restores on a 3 server and is lit as below.

**Not lit on read.** A zone is 16×16 chunk columns — on a 256-block world, 2,048 chunks and about
67 million cells. Lighting that on the world thread when a player walks into it is precisely the
shape of the two outages. Instead:

- **Written with light from the first write.** A zone that changes after the upgrade is written at
  version 3, with its light. Reads never pay.
- **A background pre-pass**, off the world thread, in the shape of the borrowed-chunk worker
  (`BORROWED_PER_TICK`, 4 ms a tick, `world.rs:251`) or of planet-tile generation, works through
  the zones near the spawn and near the players.
- **Until a chunk's light arrives, it is served open**: sky 15, block 0. The first look at an
  unlit old world is slightly too bright and settles within a moment. That is the right way round:
  too bright and settling is unremarkable, where dark-and-brightening reads as a bug.

### Measured on a planet tile, 2026-12-06: this does not work, and why

The pass as built lights every chunk a world holds. On the yard's own planet tile
(`atlas-home-39-154`), started by `vox-host` with one player joining:

| what | number |
| --- | --- |
| chunks the pass wants to light | **17,453** |
| the cap it is refused by (`LIGHT_MAX_CHUNKS`) | 8,192 |
| peak RSS with the cap raised to 400,000 | **5.7 GB** |
| time to land, same run | **did not finish in 7 minutes** |

So on the world the game actually ships, `light_step` logs *"too many chunks to light in one pass;
the world serves open light"*, sets `light_failed`, and no light is ever computed, sent or drawn.
Every link after it behaves correctly given that: no light to send, so no `ChunkLight`, so the
client reads open, so a cave looks exactly as it did. An instrumented run confirmed the server
sends zero light messages.

The cap is not the bug; the cap is the safety rule from §2.4 doing its job. The bug is the shape of
the work: **a whole-world pass does not fit a planet tile**, and raising the cap makes it worse
(5.7 GB and still running). The ways out, for the owner to choose:

1. **Light by view radius**, not by world: light the chunks players can see and carry a frontier as
   they move. Bounded by construction, and the per-tick queue already exists to carry it. This is
   the lead's recommendation: it is the only option a bigger world cannot defeat.
2. **Light per zone as zones load**, which matches the storage's own unit and keeps each job small.
3. **Raise the cap and pay for it** — ruled out by the numbers above.

Until that is settled, parts 0 and 1 (merged, and visibly working) are the light the game has.

## 2.6 The wire

`PROTOCOL` goes 17 to 18 (`wire.rs:50`), its comment gains a line saying what 18 added, and the
version test is updated. Two new `ToClient` variants, **added last** in the enum as every previous
addition was, so older messages keep their postcard discriminants:

```rust
ChunkLight { key: ChunkKey, data: Vec<u8> },   // beside ToClient::Chunk, except when uniform-open
Light(Vec<LightChange>),                        // in the protocol, not sent by the server: see below
```

With them, in the shape `state.rs:158-181` already sets:

- `MAX_LIGHT_BLOB`: 64 KiB, the same as `MAX_STATE_BLOB`; the dense form is 32 KiB, so this holds
  the worst run-length encoding with room.
- `MAX_LIGHT_CHANGES`: 4,096, the same as `MAX_STATE_CHANGES`, with a `sane_light_changes` helper
  the receiver calls before use, as `sane_changes` is called today.
- `ChunkLight::decode` checks before it allocates: the total run length must be exactly `VOL`, each
  run's length must fit, each value's nibbles must be below 16, and there must be no bytes after
  the last run. A bad blob is an error, not a panic, and refuses the chunk, not the connection.
- A `LightChange`'s cell must be inside the chunk and its values below 16; anything else is
  dropped with a note, as a bad state change is.

**A settled fill sends whole chunks, not cell batches (decided 2026-12-06, bead `vox-lo1.18`).**
The first plan was for `Light(Vec<LightChange>)` after every fill. Two things settled against it
when the bead was written:

- **`vox_core::light` does not report cells.** A fill's `Relit` names the chunks it moved;
  `set_level` drops the cell. Sending cell changes would need the server to keep a second copy of
  every held chunk's light to diff against — the memory shape that killed the whole-world pass.
- **The arithmetic does not favour it.** A chunk's light blob measures 1,354 to 2,580 bytes (2.8);
  a `LightChange` is at most 11 bytes on the wire. A chunk is therefore worth roughly 120 to 230
  changed cells, and a lamp in a room moves far more than that. Batches cost *more* for every fill
  that matters, and less only for the smallest.

So a settled fill sends each moved chunk's light once, to the players holding it, at most
`LIGHT_SENDS_PER_TICK` (16) chunks a tick. The pacing is not optional: a fill can move hundreds of
chunks, each send encodes 32k cells and then the message again per holder, and doing all of that on
the tick a fill settles is exactly the unbounded world-thread work of the two outages. Stale light
draws fine (2.4), so a chunk that goes out a tick late costs nothing.

`ToClient::Light`, `LightChange`, `MAX_LIGHT_CHANGES` and `sane_light_changes` stay in the protocol
and the client still applies them: they are built and tested, and single-cell changes may yet want
them. Nothing on the wire was removed.

**Which chunks send nothing, corrected 2026-12-06 (bead `vox-lo1.17`).** The first draft said a
chunk is sent "only when its light is not uniform-dark". That is the wrong way round, as the writer
of that bead worked out: the client's default for a chunk it has no light for is **open**
(sky 15, block 0), chosen in §2.5 so an unlit old world is a little too bright and settles. So the
server skips a chunk whose light is uniform **open** — the default already says it — and **sends**
uniform dark, because sealed rock must not draw as open sky. A uniform chunk is a byte on the wire
either way.

**Portal echoes.** `ToClient::Prepare` pre-fetches the next world's chunks for the doorway's echo;
`ChunkLight` rides with those chunks, or the echo is lit differently from the world behind it.

## 2.7 How it reaches the screen

- The client keeps the light beside the chunk and hands it to the mesher as a closure, as `mood`
  is handed in today (`mesh_cells(cells, get, mood, ..)`, `blocks.rs:1154`). The closure's return
  widens from `u8` to `u16`. **The avatar app calls the same mesher** (`bins/vox-avatar`
  re-exports `vox-world::blocks`) and passes `|_| 0`: its stage sets have no light field and keep
  today's look. That is part of the vertex bead, not a separate one.
- **The vertex.** `ATTRIBUTE_BLOCK_FACE` is full: face 0-2, wet 3-4, shaped 5, charged 6, shading
  8-15, place 16-27, mood 28-31, with only bit 7 free (`blocks.rs:814-818`). Cutting shading from
  8 bits to 4 frees bits 12-15; with bit 7 that is five bits, and sky plus block need eight. **The
  first draft's "take shading to four bits" does not fit.** Two ways that do:
  - **Preferred: move the per-cell quantities off the vertex.** Wet (3-4), char (28-29) and the
    sky-exposed top (30) are properties of the cell, not of the corner, and the shader is about to
    read a per-cell light value anyway. Moving them into that lookup frees five more bits; with
    shading at four, there is room for 4+4 light and two spare.
  - **Fallback: a third `u32` attribute**, and the vertex grows from 20 to 24 bytes — about 20 %
    more vertex memory, roughly 60 MB more on the sea's 288 MB.
  The bead implements the preferred layout and falls back only if the per-cell lookup costs more
  than the measurement allows. Either way the choice is made in bead 12a, with numbers.
- The shader (`assets/shaders/block.wesl`, `block_vertex.wesl`) applies
  `max(sky * daylight, block)`, where `daylight` comes from the current `SkyLook`, so sky light
  fades at dusk and a lamp does not. Sky light carries the sky's colour, block light the emitter's.

### What running it taught, 2026-12-06

Every bead of part 2 passed its review and the whole workspace was green while the feature did
nothing. Three things stood between that and light on screen, none of which a unit test was going
to find:

1. **A face must take the light of the air in front of it**, not of its own cell. Light stops *at* a
   blocking cell, so a wall's own cell is always dark: lit from itself, every wall in a lamplit room
   draws black. The mesher reads `mood(n)` for the neighbour `n` the face looks into.
2. **A block's `glow` is not a light level.** `glow` in `data/blocks.json` says how brightly a
   block's own face burns — the brightest is fire at 8 — and taking it raw gave a lamp a six-block
   reach. It is scaled by `LIGHT_PER_GLOW` (15/8) so the brightest block fills the nibble: fire 15,
   magma 13, lamp 11, torch 9, lantern 8, crystal 7, lumen 4, generator 2.
3. **Light must follow a column that lands late.** It is sent beside a chunk, so a player already
   holding the chunk when its column is lit never saw it. `broadcast_light` sends the light alone.

Measured by `tools/test/light_test.py` (a sealed room with a lamp in its ceiling, drawn by the real
client against a real server): mean brightness **10.2 before, 39.7 after**. The same test's sealed
room with no lamp stays at 26.2 and its roof at noon stays at 180.1, so nothing else moved. Across
the eight worlds of `tools/dev/screenshots.sh` the means change by at most 1.2 — an outdoor scene
under open sky is sky 15 and looks as it did, which is the point.

### What it costs, measured 2026-12-06 (release, Radeon 890M iGPU)

| | main | with light | change |
| --- | --- | --- | --- |
| frame, islands, 600 frames, mean | 15.37 ms | **16.39 ms** | **+1.02 ms (+6.6 %)** |
| the same, p99 | 16.84 ms | 18.02 ms | +1.18 ms |
| GPU main opaque, mean | 2.41 ms | 2.88 ms | +0.47 ms |
| server RSS, planet tile, one player, 3 min | 1,226 MB | 1,137 MB | none measurable |

The frame cost is real and is the price of the field: a 24-byte vertex instead of 20 (bead
`vox-lo1.20` measured the meshing side) and the light branch in the fragment shader. The GPU's share
of it is half; the rest is meshing and upload.

The server's memory did **not** measurably rise. That is not the same as "light is free": the
run-to-run spread on a planet tile is wider than the roughly 80-95 MB the lit set was estimated to
cost, so the measurement cannot resolve it. What it does rule out is a repeat of the whole-world
pass's 5.7 GB.

### Snapshot and cold start (bead `vox-lo1.27`)

On the shipped Limbo seed (`data/worlds/limbo`), light build against main:

| | main | with light |
| --- | --- | --- |
| cold start to serving | 0.85 s | **0.81 s** |
| RSS after 15 s | 17 MB | 18 MB |
| save and stop | 0.02 s | 0.01 s |
| database | 77,824 B | 81,920 B |

No cost worth the name. **This is the shipped seed, not vox.fail's grown Limbo**, which the agent has
no copy of: the bead asked for "real Limbo data" and this is the nearest honest substitute. The one
real difference is the database, 4 KB larger, which is zone format 3 carrying light.

### What to watch in production (the oracle's final review, 2026-12-06: PASS)

The review found no blocker, major or minor, and checked every path from an edit, a fill, a join, a
view move, a restore and a panic for unbounded work on the world thread. What it asked to be watched
once real players are on it:

1. **RSS on a planet tile.** Each player's lit set is their own, and the 80-95 MB estimate is still
   unresolved against run-to-run variance. Watch `vox-host` on the planet with several players.
2. **The light thread under a crowd.** A column is about 9 ms and the thread works serially, so many
   players joining at once push the furthest columns well past the ten-second target. The near ones
   still land first.
3. **`light_sends` depth after a big fill.** 32 chunks a tick (two steps of 16), so a fill that moves
   500 chunks takes about 1.5 s to go out. By design the light is stale, not wrong, meanwhile.
4. **The far field is not lit.** The near field is; the seam lives in the fog, and on a clear day
   with a wide view it may show.
5. **A light-thread panic clears the whole thread's map.** `catch_unwind` is correct, but the blast
   radius is every computed column in that world, not just the one that panicked. Watch for
   "panicked" in a world's light log.

The sixth, that a content pack's lamp gave no light, is **fixed** rather than watched: the light's
rules are now built from the merged palette and the packs' block definitions
(`WorldState::light_rules`), as the simulation's rules already were, with a test.

## 2.8 Face merging, and the first bead

Faces merge today when their material row, shading and mood all agree
(`blocks.rs:1343-1348`, `merge: true`). Light varies across a wall, so fewer faces will merge:
more vertices, more meshing time, more memory. How much is unknown, so **the first bead of part 2
measures it**, before any of the rest is written.

Bead 6 adds a synthetic light field to `cargo run --release -p vox-world --example mesh_profile`
and reports, for the sea, the islands and the Void, and for both merge keys:

| merge key | what it means |
| --- | --- |
| full | faces merge only when all 8 bits of light agree |
| quantised | faces merge when the top 2 bits of each agree; the vertex still carries 4+4 |

It reports faces, vertex bytes and milliseconds a chunk against today's numbers (0.80, 0.47 and
0.20 ms a chunk), and the encoded size of the light field over a real world's chunks.

**The decision rule, set before the measurement so the numbers settle it:** ship **quantised**
unless it is within 10 % of full on faces, in which case ship full and keep the simpler shader.

### Measured, 2026-12-05 (bead `vox-lo1.6`)

Means per chunk, one run per level, against (a) today's key. Opaque faces are the ones the key
acts on; water, glass and flame never merge, so the all-faces column dilutes it.

| level | key | opaque faces | change | vertex bytes | change |
| --- | --- | --- | --- | --- | --- |
| sea | today | 106.7 | — | 138,778 | — |
| sea | full | 130.4 | +22.2 % | 140,674 | +1.4 % |
| sea | **quantised** | 111.8 | **+4.8 %** | 139,189 | +0.3 % |
| islands | today | 508.3 | — | 43,033 | — |
| islands | full | 592.7 | +16.6 % | 49,787 | +15.7 % |
| islands | **quantised** | 525.9 | **+3.5 %** | 44,438 | +3.3 % |
| void | today | 25.3 | — | 2,105 | — |
| void | full | 75.9 | +200.2 % | 6,153 | +192.4 % |
| void | **quantised** | 35.6 | **+41.0 %** | 2,933 | +39.4 % |

**The rule says quantised**: against full it saves 14.3 % of the opaque faces on the sea, 11.3 % on
the islands and 53 % in the Void, all outside the 10 % band. The islands are closest to the line.
**So: the merge key is the top 2 bits of each nibble, and the vertex carries all four.**

The millisecond column is not reported here on purpose. The harness groups cells and calls the
mesher once per group, so it pays for work a real merge key would not; the reviewer asked that the
decision rest on faces and bytes, and it does.

### The field's size, measured on the same run

| level | chunks | mean bytes a chunk | worst chunk | share of the dense 32 KiB |
| --- | --- | --- | --- | --- |
| sea | 2,179 | 1,354 | 11,915 | 4.1 % |
| islands | 716 | 2,580 | 16,524 | 7.9 % |
| void | 124 | 1,677 | 11,157 | 5.1 % |

The 32 KiB worst case is never approached: the heaviest chunk measured is about half of it, and the
mean is a few per cent. The browser's budget in §2.2 is therefore comfortable.

**What these numbers are not.** The field is synthetic — a daylight gradient under each column's
top plus one point source in every eighth chunk — so they bound the cost for band-shaped light,
which is the shape real light takes. A face also takes its own cell's light here, where the real
mesher will take the air in front of it. Both are noted so bead 12a can check them against the
real field.

## 2.9 What part 2 touches that is easy to forget

| Thing | What happens |
| --- | --- |
| Box fills (`ToServer::Fill`) | The fill enqueues each chunk it touched once, not each cell; the per-tick drain is unchanged |
| Build (`BUILD_PER_TICK`) | The same: light is enqueued per batch and per chunk, never per block |
| Scripts (`SCRIPT_PLAYER`, `ScriptBuckets`) | Script edits spend from the same light queue and the same per-tick drain; a script cannot buy more light work than a player |
| The far field (`ToClient::FarTile`, the march) | Far tiles keep today's shading in 0.5. The near field is lit and the far field is not, and the seam lives inside the fog. Lighting the far tiles is a later release, named here so nobody is surprised |
| Props (`data/props`) | A prop samples the light of the cell it stands in and shades uniformly by it. Per-voxel light inside a prop is not in this release |
| The avatar app | Passes `|_| 0` for light and keeps its own lighting; its visual suite must not change |
| Planet tile borders (`vox-server::neighbours`) | Light stops at the tile's bounds. A sky-light difference across a border is hidden by the fog at that distance; an edge exchange is a later release |
| Snapshots and `--restore-at` | A zone at version 1, 2 or 3 restores on a 3 server; a restored old zone is lit by the background pre-pass like any other |
| The browser | Same storage shape, expected a few MiB in view, hard worst case 32 MiB; the fallback is one nibble a cell |

## 2.10 What part 2 must show

- `cargo test --workspace`, `cargo check --workspace`, the wasm32 client check, `clippy_new.sh`
  with 0 on added lines.
- A test that the world thread's light work in a tick is at most `LIGHT_CELLS_PER_TICK`, however
  many edits, fills or script writes arrive, with the tall-shaft case among them.
- A test that a light blob with a bad length, a bad run or an out-of-range value is refused, and
  that the connection survives it.
- `mesh_profile` numbers before and after, and the chosen merge key with its numbers.
- `VOX_FRAME_LOG` on desktop and, where measurable, the browser: mean, p99 and RSS, reported
  whatever they say.
- Screenshots again, with at least one interior and one cave, the pictures that should change most.

---

# Order and beads

| # | Bead | Depends on | Acceptance |
| --- | --- | --- | --- |
| 1 | Part 0: the ambient values; earth's altitude taper | — | `cargo test -p vox-world outdoors` |
| 2 | Part 0: the yard's hour and clouds; the sky constants; the biome fog mix | 1 | `cargo test --workspace`, screenshots |
| 3 | Part 1: exposure and the grade | 2 | `cargo test -p vox-client`, the wasm32 check |
| 4 | Part 1: bloom threshold and depth of field | 3 | the same |
| 5 | Part 1: palette anchors and cloth desaturation, regenerated | 3 | `tools/assets/build_materials.py`, the block tests |
| 6 | Part 2: **measure first** — a synthetic light field through `mesh_profile`, both merge keys, the encoded size | — | the numbers, written into §2.8 |
| 7 | Part 2: `vox_core::light` — the store, encode, decode, the checks | 6 | `cargo test -p vox-core light` |
| 8a | Part 2: the sky pass | 7 | `cargo test -p vox-core light` |
| 8b | Part 2: the block pass and the emitter closure | 8a | the same |
| 8c | Part 2: the incremental edit fill (place and remove) | 8b | the same |
| 8d | Part 2: the queue, `LIGHT_CELLS_PER_TICK`, the arithmetic test | 8c | the same |
| 9a | Part 2: zone `FORMAT_VERSION` 3, reading 1, 2 and 3, writing 3 | 7 | `cargo test -p vox-format` |
| 9b | Part 2: the background pre-pass worker, serve-open until it lands | 9a, 8d | `cargo test -p vox-server` |
| 9c | Part 2: lighting during planet-tile generation | 8b | `cargo test -p vox-server` |
| 10a | Part 2: protocol 18, the two variants, their caps and `sane_*` helpers (receiver side) | 7 | `cargo test -p vox-core wire` |
| 10b | Part 2: the fill queue in the world thread's tick | 8d, 10a | `cargo test -p vox-server` |
| 10c | Part 2: `ChunkLight` sent on join and after a fill settles | 10b | the same |
| 10d | Part 2: `Light` batching and its per-tick cap | 10c | the same |
| 11 | Part 2: the client stores light and hands it to the mesher | 10a | `cargo test -p vox-world` |
| 12a | Part 2: the vertex packing (and the avatar's `|_| 0`) | 11, 6 | `cargo test -p vox-world`, `cargo test -p vox_avatar` |
| 12b | Part 2: the shaders read it | 12a | the wasm32 check, screenshots |
| 13 | Release 0.5.0: notes, README, okf, the measured numbers | all | the release workflow |

Beads 1 to 5, 6, 7, 11 and 13 are a haiku's size. The split ones (8a-d, 9a-c, 10a-d, 12a-b) came
out of the oracle review, which judged the originals too big for a 100k context.

# Settled by the review (2026-12-04)

The first draft ended with five open questions. The opus oracle answered them, and its answers are
the design:

1. **Server-sent light, not client-computed.** Faces merge on light, so a client value that drifts
   as the view edge moves would re-mesh whole walls; the server needs the dark/light distinction
   for its own rules later; and the client is already the bottleneck.
2. **The vertex: move the per-cell quantities off it** (wet, char, sky-top) rather than squeeze;
   the "4-bit shading" idea alone is three bits short. 24 bytes is the fallback.
3. **Quantise the merge key** (2 bits each), keep 4+4 at the vertex, with the 10 % rule above.
4. **Not lit on read.** Written with light from the first write, plus a background pre-pass, and
   served open until it lands. Lighting a zone on the world thread would be the next outage.
5. **Part 0 ships now, not with part 2.** A dark interior reading as dark is the point; a hearth
   in each one is good level design regardless.

The review's full text is [light-oracle-review-2026-12-04.md](light-oracle-review-2026-12-04.md); its factual corrections (line ranges, the storage
shape, where the emitter table lives) are already folded into the sections above.
