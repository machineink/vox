# Design: procedural generation on the planet (0.4.3)

Status: **approved, building (0.4.3)**. Nothing here is built. Wire protocol stays 18 and gets no new
message (see "Wire and storage").

Related: [planet.md](planet.md) (the generator this extends), [biomes.md](biomes.md),
[far-field-octree.md](far-field-octree.md), [health.md](health.md) (no damage yet), [witness.md](witness.md)
(screenshots), [water.md](water.md) (owns water flow and drawing).

## Summary

The planet already has continents, plate ranges, erosion, straight-line rivers, biomes and grown trees. It has no caves,
lakes, cliffs, arches or animals. This release adds landforms (sharper mountains, plateaus, valleys, arches), a connected
cave network with hillside mouths, meandering rivers that always fall to the sea plus lakes, better plant placement with
visible ground cover, and ambient wildlife drawn by the client with no server entities and no wire messages.

The terrain, cave, river, lake and wildlife-placement rules are integer arithmetic over map-wide coordinates, so tiles
agree at their edges, the client and server agree, and wasm32 gives the same answer.

## What exists today

- **The map:** a grid of cells `k` tiles square (`k = ceil(longest side / 2048)`), so a cell is one tile, 1,024 blocks
  (256 m), on the 200 × 200 planet (`planet.md:122`, `planet/mod.rs:257-275`). Per cell it keeps the filled height, the
  downstream cell, the flow, the plate ridge strength, temperature, moisture and coast distance (`planet/mod.rs:142-175`).
- **A column** is `Planet::column(x, z)`: top solid height, water top, biome, river, ice (`planet/ground.rs:30-43`,
  `:201`). `natural_column` (`:278`) blends the four nearest cells with smoothstep, adds hills (about 40 and 12 blocks,
  doubled on ridges, faded in over the first 32 blocks above the sea: `:291-295`) and 3 blocks of bumps, then cuts river
  channels. It costs about 70 ns (`planet.md:148`).
- **Rivers are straight lines.** Each river cell (flow at least `river_cells`, 60 by default, `planet/map.rs:355`) draws
  one line to its downstream cell's centre. Width is `8 + 2·√flow` blocks, 8 to 64 (`ground.rs:342`). The surface is the
  cell blend under the nearest point, minus 2, never under sea level (`ground.rs:345`). The hills fade out within three
  widths of a bank and the ground eases to the bank over four widths (`ground.rs:350-372`).
- **No lakes.** Routing runs on each land cell's height plus 0 to 2 blocks of hash (`routing_heights`, `map.rs:77-83`).
  The erosion pass fills every pit by priority flood with an epsilon of one block and stores the filled height as the
  planet's height (`map.rs:101-107`, `:218-224`), so a basin becomes flat dry land.
- **Chunks** are made from columns: top block, under block, deep block, water above the ground up to the water top
  (`planet/chunk.rs:1-9`; the water write is `:126-131`). A chunk wholly below the under layer is one block through a fast
  path (`fill_chunk`, `chunk.rs:98-110`). A chunk is 32 blocks (`world.rs:8`); a block is 0.25 m.
- **Far tiles** are built from `Planet::fill` a column at a time (`planet.md:184-207`; first tile of a column about 3.5 s,
  later ones 0.3 s). The far build calls it in `build_far_column` (`bins/vox-server/src/world.rs:689`). The octree's
  finest cell at depth 9 is 2 blocks (`octree.rs:19-21`). The far cache key holds the planet's seed, `planet::VERSION`,
  size, an identity of the params and places, and the tile (`far.rs:212`, `:250-262`).
- **The client never makes chunks.** The server sends them as `ToClient::Chunk`, borrowed ones included
  (`planet.md:184-190`). The client only calls `column` (biomes, plants), through `Source::Planet` (`biome.rs:276-285`),
  which the world's settings feed with seed, size, version, `params` and places (`terrain.rs:121-131`).
- **Plants:** placed in 4 m cells (`biome::CELL = 16`) from the seed and the biome of the cell (`biome.rs:531-556`,
  `plants.rs:63-100`), rooted on the real top block by scanning down (`plants.rs:108-140`, so a root follows whatever the
  ground is). Twenty species are grown by `vox-art` (`grow.rs:101-123`). Biomes also list `cover` (grass, flowers, ferns)
  that is read but **not drawn** (`biome.rs:88-90`; `biomes.md:247-256`).
- **Versions:** the build makes only its own planet version and refuses a world file naming another
  (`vox-format/src/level.rs:411-425`). A client given another version makes **no planet at all**: `planet_source` and
  `planet_below` return `None` (`biome.rs:385`, `:426-428`). `home` says `version: 2` (`data/worlds/home/world.ron`,
  `generator`), and so does orbit's `planet_below` (`data/worlds/orbit/world.ron:203`). Atlas tiles are made on first
  visit and only edits are stored (`bins/vox-host/src/lib.rs:149-170`, `:582-605`; `planet.md:158-165`).

## Decisions

| Question | Decision |
| --- | --- |
| Existing tiles | They keep today's ground. `Params.legacy` lists the tiles made before 0.4.3; new features fade to nothing inside them and fade in over 512 blocks outside. |
| Version | `planet::VERSION` becomes 3 (bead pgn.23). With every switch at 0 the ground equals version 2's; a test holds that. |
| Switches | New `Params` numbers, each 0 to 1000, 0 meaning off: `landform_permille`, `cave_permille`, `lake_permille`, `wildlife_permille`. They default to 0 while the features are built (so every bead leaves the ground as it was) and to 1000, 300, 1000, 1000 in bead pgn.24. |
| Far field | One path. Far tiles come from the same chunk fill, so mountains, rivers, lakes and arches agree. Caves deeper than 6 m (24 blocks) under the surface are skipped in far builds (not visible), mouths kept. |
| Lakes | The map keeps the pre-fill (routed) height; a basin deeper than `LAKE_DEPTH` is a lake at its pour-point level. A lake cell is a lake, whatever river line crosses it. |
| Water interface | `Planet::water_at(x, z) -> Option<WaterCol { level, kind, flow }>`; generated water is plain `water` source blocks; `water.md` owns flow and drawing (see "Water: the interface"). |

## Determinism and budgets

- Noise is `wnoise` (periodic integer value noise, `planet/mod.rs:210-245`) and its new 3D twin `wnoise3`. Hashes are
  `terrain::mix`. Lattice indexes are taken modulo the map's width, so features wrap east to west (`planet.md:39-42`).
  `wnoise` snaps its step to a divisor of the width (`divisor_near`, `mod.rs:210-224`) so the period closes; `wnoise3`
  does the same in x and z. Any lattice of this design (caves, arches) uses a power-of-two cell, which divides every width
  (`1,024 × tiles`), and a test crosses the wrap.
- **Floats:** none in anything the terrain, caves, rivers, lakes or arches depend on. Plant placement already uses `f32`
  (`biome.rs:536-545`) and stays as it is. Wildlife placement is integer; its time is `planet_time` (an `f64`,
  `sky.rs:58`) cut once to whole milliseconds, and the flee is cosmetic and local.
- Every feature is a function of map position and seed, never of the tile asking. Per-feature output is scaled by a
  **strength** in 0..=1024 (the legacy mask below); a feature with its switch at 0, or at strength 0, gives version 2's
  output exactly.
- **Budgets** (targets, to be measured; the 0.28 ms chunk and 70 ns column are today's figures, `planet.md:148`):

| What | Today | Target |
| --- | --- | --- |
| `column` | about 70 ns | at most 200 ns (the strength lookup is one array read in most places) |
| Surface chunk, no cave | about 0.28 ms | at most 0.6 ms |
| Chunk with caves or an arch | none | at most 2.5 ms |
| Whole tile `Planet::fill` | not measured | at most 3 s |
| First far tile of a column | about 3.5 s | at most 5 s |
| Map build, 200 × 200 | about 40 ms | at most 60 ms (lakes add a flood) |
| Client wildlife per frame | none | at most 0.3 ms, at most 48 animals |

Timing tests are ignored by default like today's (`column_cost`, `timing_surface_chunks`) and print their figures. Cave
work only runs for a chunk whose y range meets the cave band (below).

## 1. Landforms

New file `planet/landform.rs`. It adds a height delta to `hills` in `natural_column`, next to the regional hills and
**before** the river fade (`ground.rs:291-295`, `:350`), so a river's banks flatten the new relief as they flatten the
hills. The delta is scaled by the same ramp as the hills, `(map - sea).min(32) / 32`, so all three effects vanish at the
shore and a shore stays where the map put it. A 3D pass in the chunk fill makes the arches.

**Height delta**, in blocks, all scaled by `landform_permille` and the strength:

- **Ridged crests.** Four octaves at steps 512, 256, 128 and 64 blocks of `1 - |2n - 1|`, squared, weighted by the plate
  ridge (`ridge`, 0..1024, blended as now). Sharp crests where the map already has ranges, nothing on the sea floor. Peak
  addition is capped at `mountain_m / 3` metres.
- **Plateaus and cliffs.** A mask noise at step 1024 picks mesa country. Where it is high the height is pulled towards the
  nearest multiple of 64 blocks (16 m) by a weight that rises sharply near the step edge, so flat tops end in cliffs of 16
  m or more.
- **Valleys.** A second ridged noise at step 1024 is inverted and subtracted along its zero lines, with a smoothstep
  U-shaped cross section up to 40 blocks deep.
- The final clamp in `natural_column` (`ground.rs:375-379`) stays, so nothing exceeds the range the params allow.

**Steep ground shows rock.** `layers` (`chunk.rs:84-97`) gives a column the biome's `deep` block as its top when its
height differs by more than 2 blocks from a neighbour's. The chunk's column pass reads one extra ring of columns (34 × 34)
for this. The rule is multiplied by the same gate as the landforms: it applies only where `landform_permille > 0` and
strength is 1024. Inside a legacy tile, or with the switch at 0, steep grass stays grass, as in version 2.

**Arches and alcoves** (`planet/arch.rs`) are the only overhangs. A lattice of 256-block cells hashes 8 candidate points
each. A point qualifies when, along an axis chosen by hash:

- the ground at the point is at least 40 blocks above sea and at least 30 blocks above the ground 24 blocks to each side
  (a ridge crest or a cliff lip);
- the carved opening's floor `y_c` is at most 4 blocks above the ground on both exits (arch) or on one exit (alcove), so
  the opening leaves through the slope;
- 6 blocks of roof remain over the opening; and
- no column with `water > height` lies within 24 blocks of the opening (probed every 8 blocks).

The opening is an ellipse 24 to 40 blocks wide and 16 to 28 high, carved along the axis through the rock (an arch), or 16
to 32 blocks into the cliff (an alcove). Strength is read **at the candidate point** and must be 1024, so every chunk the
arch touches makes the same decision. An arch also must not be within a place's reach (`nearest_place`, `ground.rs:251`).
Both only carve air out of rock the column function already made, so nothing floats. Free-floating ledges are not built:
they would need a density field and would leave loose blocks.

## 2. Caves

New files `planet/noise3.rs` (the 3D noise), `planet/caves.rs` (the graph, pure), `planet/carve.rs` (ceiling and stamping)
and a carving step in `chunk.rs`.

**The graph.** A 3D lattice of cells 128 × 64 × 128 blocks (32 m × 16 m × 32 m), global in x, y, z. The width of any map
is a multiple of 1,024, so 128 divides it and x wraps with no seam (a test compares the graph at `x` and `x + width`).
Each cell holds one **node** at a hashed offset. Two neighbouring cells (6-neighbourhood) are **linked** when the hash of
the pair, taken in a fixed order so both cells agree, is under `100 + cave_permille` in a thousand (400, so 40 %, by
default; a `cave_permille` of 0 skips caves altogether). Bond percolation on a cubic lattice has its threshold near 25 %,
so at 40 % most nodes join one network. A few pockets stay cut off; that is fine and a test counts them. A node is a
**cavern** with probability 1 in 12 (radius 10 to 18), else a tunnel junction (radius 3 to 7). A tunnel's radius wobbles
by a smooth 3D noise of ±2. **Strength** is read at a node's own (x, z): a segment is kept only when both its nodes have
strength 1024, so a cave is whole or absent and chunks agree across faces.

**The band.** Caves exist only between `height - 200` and the **ceiling** (below) of a column, so at most 50 m deep. A
chunk is a cave candidate only when its y range meets `[min_height - 200, max_height - 12]` over its 32 × 32 columns,
which `chunk_column` already has (`chunk.rs:148-160`). Most of a tile's chunks (the deep stone) skip all cave work and
keep the fast path (`fill_chunk`).

**Carving by stamping.** For a candidate chunk, take the nodes in the lattice cells within one cell of any cell the chunk
touches (a segment joins adjacent cells, so one that meets the chunk has an end that close), list the segments whose
bounding box meets the chunk grown by the largest radius, and for each walk along it in 2-block steps, clearing a rough
sphere into a 32³ buffer clipped to the chunk. The same segment gives the same stamps in the next chunk, so chunks agree
across faces; a test holds this. Cost is the stamped volume, not 32,768 distance tests.

**Ceiling and water.** The ceiling of a column is `height - 12`. Water is handled so a cave can never open into, or flood
from, the sea, a river or a lake:

- On an 8-block grid **anchored to world coordinates** (multiples of 8, not of the chunk), over the chunk and one cell
  beyond, find every column with `water > height`. Within 24 blocks of such a column the ceiling is `bed - 8`, where `bed`
  is the lowest `height` among those wet columns. This is conservative: it also keeps a cave under a river from touching
  the river's banks.
- Under the sea the same rule applies, so deep ocean floors keep 8 blocks of rock over any cave.
- A stamp is clipped to the ceiling of the column it falls in. No carved cell is a face neighbour of a generated water
  cell, and a test checks this over a sample of tiles.

**Mouths.** About 1 in 6 nodes whose y is 8 to 32 blocks below the ground over the node may have a **mouth**: from the
node, a segment goes in a hashed horizontal direction, rising 1 block per 3 along it, in steps of 8 blocks, at most 12
steps (96 blocks), until the ground column is passed. A mouth that has not left the ground by then is dropped. The reach
is at most 96 plus the largest radius (20), under one 128-block cell, so the one-cell node scan above finds every mouth
that meets a chunk. The mouth is kept only where the exit column and its neighbours at 24 blocks are dry, above sea level
plus 4 blocks, outside every place's reach, and strength at the exit is 1024. A mouth segment ignores the ceiling in its
last 36 blocks only. The tail is 36, not 20: with 20, the body's roof (12 blocks under the ground) and the tail's foot left a gap, and 112 of 185 test walks were shut. A mouth is also dropped when a water probe lies within 24 blocks of its body or cut, or when the ground over the cut is less than 11 minus the tail's radius (a slope that rises toward the exit). The test planet (seed 7, the 8192-block square) keeps 165 mouths, and none is shut (`a_mouth_walk_is_open_air`). Mouths prefer hillsides because the slope makes the segment meet the ground sooner; flat land seldom
has one. Because a mouth is part of the graph, it joins the network by the node it starts from. A mouth needs the ground (dry exit, sea level, places), so `carve.rs` makes mouths from a `&Planet`; the pure graph in `caves.rs` has no ground inputs.

**Not built:** cave light (there is no sky or block light), cave plants, collapse.

## 3. Rivers and lakes

### Rivers

The drainage graph is global already: each river cell has a downstream, set once at `Planet::new` and cached with the
planet (`map.rs:154-224`, `planet.md:122`). Every tile reads the same arrays, so rivers meet at tile edges. Version 3
changes the **shape**, not the graph.

- **Meander.** A river line from cell centre A to centre B becomes a polyline of 4 pieces, each about 256 blocks on a
  1,024-block cell. The 3 inner vertices are pushed sideways by up to `cell / 16` (64 blocks, 16 m; a river is 8 to 64
  blocks wide, so that is up to one width of the widest river) by a hash of `(A, B, k)`, scaled by the strength and by
  `landform_permille` (at 0 the line stays straight and the surface below is version 2's). The ends stay at the cell centres, so one cell's line starts
  where the last one ends. The search in `natural_column` (nine cells, `ground.rs:313-346`) now tests four pieces a cell
  instead of one; a push of 64 blocks never leaves the nine cells.
- **Monotone surface.** The surface along a river is `lerp(hA, hB, ease(t)) - 2`, with `t` the share of the polyline's
  length, `hA > hB` the two cell heights (the map guarantees a strictly lower downstream: `map.rs:16-17`). The old surface
  read the cell blend under the nearest point (`ground.rs:345`), which is not monotone along a diagonal. The new one
  cannot rise downstream. It is still never under sea level, so a mouth meets the sea.
- Width, banks and the hill fade stay as they are (`ground.rs:342-372`).

### Lakes

- In the last erosion pass the map keeps `bed[c] = routing_heights(&height, &jitter)` of the last `route` call
  (`map.rs:77-83`, `:218-224`): the routed height before the fill, jitter included. The stored height is the filled one,
  so `filled[c] - bed[c]` is exactly the depth the flood added. (It is **not** the height before jitter: that would count
  every cell with jitter 2 as wet.) A land cell with `filled - bed >= LAKE_DEPTH` is a **lake cell**. The flood also
  raises a flat cell one block per step from its outlet, so `LAKE_DEPTH` is a constant that starts at 4.
- Lake cells that touch form a lake. Its **level** is the lowest `filled` among its cells: the pour point (the flood gives
  each step away from the pour point one more block, `map.rs:101-107`, so the lowest value is the true spill height).
- A column whose cell is a lake cell takes its ground from the blend of `bed` (instead of `filled`) in lake cells, and its
  water top is the lake's level wherever the ground is under it. Elsewhere it is shore.
- **Lake over river.** In a lake cell the lake wins: the column is `Lake` at the lake's level whatever river line passes
  through it, and river columns exist only outside lake cells. A river entering a lake ends at its level; one leaving it
  starts at the pour cell's height minus 2, at or under the level. So "a river's `level` never rises downstream" holds,
  and the cave rule treats both as water.
- `lake_permille` below 1000 turns a share of the lakes back into dry basins by a hash of the lake's lowest cell index (0
  gives version 2).
- The build measures the lake share. A test asserts that home has at least one lake and that lake cells are under 5 % of
  its land cells; if not, the bead raises `LAKE_DEPTH` and says so.

### Water: the interface

`water.md` owns how water flows, how it is drawn, and what a player's edit does to it. The generator's part is only to say
what water is there:

```rust
pub enum WaterKind { Sea, Lake, River }
pub struct WaterCol { pub level: i32, pub kind: WaterKind, pub flow: [i8; 2] }
impl Planet { pub fn water_at(&self, x: i32, z: i32) -> Option<WaterCol>; }
```

- `water_at` is `None` where the column is dry (`water <= height`). There is no `None` kind. `Column` gets no new field:
  `water_at` calls a private helper that `column` also uses, which returns the kind and flow beside the `Column`. (A new
  field would break the `Column { .. }` literals in `vox-world/src/outdoors.rs`.)
- `level` is the top water block, the column's `water`. The chunk fill writes plain `water` blocks from `height + 1` to
  `level` (`chunk.rs:126-131`). It writes no state, no level and no source flag: **a generated water cell is a source at
  its column's level** and `water.md` decides what that means (it treats generated cells as sources until an edit wakes
  them).
- `kind` is `Sea` (the sea, under sea level), `Lake` (a column in a lake cell) or `River` (a column in a channel outside
  lake cells). For a `River`, `flow` is the downstream direction of the nearest polyline piece, **rounded per axis**: an
  axis is `±1` when its share of the piece's length is at least a half (`4·d² >= len²`, integers) and `0` otherwise, so an
  axis-aligned piece gives one non-zero axis and a diagonal gives two. It is `[0, 0]` for `Sea` and `Lake`.
- The generator guarantees: bed below `level`; a river's `level` never rises downstream; a lake's level is the same in
  every column of it; caves keep clear of all of it (section 2).
- If `water.md` chooses a different form, only `water_at` and the chunk's water write change.

## 4. Plants

Plants are placed already, by biome (section "What exists today"). The root is found by scanning the real blocks, so
mountains, cliffs, lake beds and arches need no change to be planted on. Three changes:

1. **Slope.** In `place_cell` (`plants.rs:63-100`) a cell whose middle column and the four columns 4 blocks away differ by
   more than 6 blocks in height grows nothing. Heights come from the `Lookup` (`src.height`, `biome.rs:516`: the planet's
   own `column`, a pure function), **not** from loaded blocks, whose lookups differ between the server (`flora.rs:158`)
   and the client (`vox-world/src/plants.rs:395`). Both sides then agree. Trees do not grow on cliffs.
2. **Banks.** A cell within 24 blocks of a water column (`water_at` through the `Lookup`'s `Source::Planet`) takes a
   density multiplier of 2 in `biome::plant` (`biome.rs:536`; a new `plant_boosted` that the old function calls with 1),
   and none in the water. Rivers get green banks.
3. **Cover.** The `cover` entries (grass tufts, flowers, ferns) are drawn near the player. A new `vox-world/src/cover.rs`
   places them per 4 m cell with `vox_art::grow::place` (`grow.rs:941`), draws them inside 24 m, and uses the same cap and
   rooting rule as trees. They are not solid and not stored, as `biomes.md:169-172` says.

No plants in caves, on water, or on a place's ground (`plants.rs:76` already skips places).

## 5. Wildlife

**Decision: client-side ambient life.** Server entities (`Component::Creature`: persisted rows, edit checks, ticks,
appended wire messages) are too much for ambient life nobody owns, and server-simulated unstored animals cost a tick and
bandwidth per animal for every player. Client-side and deterministic costs the server nothing, adds no wire, and is cheap
in the browser with a cap. **Chosen.** An animal is a pure function of the planet seed, a 64 m **territory cell**, an
index and the planet time (`planet::planet_time`, `sky.rs:58`). Every player sees the same animals in the same places
until they come close. It cannot be hurt, hit, stored or tamed. If a later release wants that, animals become an appended
entity variant (`entity.rs:3-4`).

Rules (`vox-core/src/wildlife.rs`):

- **Placement.** Each 64 m cell, by hash and the biome at its middle, gets 0 to 3 animals of species listed in the biome's
  new `fauna` field (`[["deer", 0.3], ...]`, read with `#[serde(default)]` beside `plants` and `cover`, `biome.rs:88-90`;
  existing biomes load unchanged). `wildlife_permille` scales the counts.
- **Species:** `rabbit` (meadow, forest), `deer` (forest, meadow, savanna), `goat` (mountain, alpine), `bird` (flies; any
  land biome), `fish` (river, lake, sea), `crab` (beach).
- **Wander.** Each animal has a home in its cell. Time is cut into legs of 20 to 40 s by hash. At the start of leg `n` it
  picks a waypoint inside 12 m of home by `hash(cell, i, n)`, walks to it in the first part of the leg and rests for the
  rest: a function of `(cell, i, t)`, no state. A waypoint on water, on ground steeper than 2 blocks a step, or in an
  unloaded chunk is skipped (it rests). Birds fly circles 12 to 24 m up; fish keep to water columns, 1 to 4 blocks under
  the surface; crabs stay within 6 m of the shore. Height comes from the client's loaded blocks
  (`vox-world/src/plants.rs:398`); over an unloaded column an animal is not drawn.
- **Flee.** Inside 10 m of you an animal moves away at twice its walking speed and returns after you leave. It is cosmetic
  and local, so players need not agree on it.
- **Caps.** Drawn only inside the draw radius (64 m browser, 128 m desktop); at most **48** live, nearest cells first;
  meshes shared per species and variant.
- **Look.** Original voxel creatures from `vox-art/src/creature.rs`, built from a seed at the plant voxel size (6.25 cm),
  each a few rigid parts swung by a small integer gait table. They do not use the character models (clothes and props,
  `data/characters.json`). They are generated code with no outside art, so there is nothing to licence. No sound this
  release.

## Wire and storage

- **No new wire message.** Protocol stays 18. `planet.params` in the world settings (`terrain.rs:121-131`) gains the new fields
  (`#[serde(default)]`: a missing key is the old behaviour) and `planet.version` becomes 3. A client of another version
  builds **no planet** (`biome.rs:385`): no biomes or plants from it, and orbit's view of the planet is gone.
- **Params** (`planet/mod.rs:54-100`), appended: `landform_permille`, `cave_permille`, `lake_permille`,
  `wildlife_permille` (each clamped 0..=1000 by `sane`), `legacy: Vec<[i32; 2]>` (tiles; `sane` drops entries outside the
  map and entries past the 256th) and `legacy_blend` (blocks, 0..=1024, default 512). They are not `Copy`: `Params` is
  only `Clone` (`mod.rs:52`), so a list is fine. They are part of the far cache identity and the client's planet key
  already, because those hash the params (`far.rs:250-262`, `biome.rs:461-466`). The list is at most 256 pairs, so a few
  kilobytes in the settings JSON every client gets.
- **Existing tiles.** Chunks that a player edited are stored whole and win over generation (`planet.md:158-165`). If a
  generator change moved the ground under them, builds would hang in the air or sink. So tiles made before the release are
  listed as `legacy` in `home/planet.ron` (the lead reads them from `vox-host --list-tiles`, `planet.md:409`, before the
  tag), and:
  - **Strength** at a column is 0 inside a legacy tile and rises by smoothstep to 1024 at `legacy_blend` blocks outside it
    (integer distance to the nearest legacy tile's rectangle). Every feature multiplies its effect by it, so the ground is
    continuous. Caves, arches and mouths read it at a node, a candidate point or an exit, never per chunk, and need 1024.
  - **Cost.** `Planet::new` builds a byte per map tile: 0 legacy, 1 within one tile of a legacy tile, 2 otherwise. A
    column reads one byte; only a byte of 1 looks at the eight neighbours. The blend is at most 1,024 blocks, one tile, so
    no tile farther away matters. With no legacy tiles it costs one comparison.
  - A tile made after the release has no legacy entry and gets everything. New tiles that touch a legacy tile have a soft
    seam of one half tile.
  - Why not a per-tile version: tiles share one `Planet`, and borrowed chunks across edges come from the planet
    (`planet.md:184-190`), so two versions would meet in a cliff. The mask keeps one function.
- **Orbit.** `planet_below` builds its own planet from `seed`, `size` and an optional `params`, else the defaults
  (`biome.rs:431-435`), which carry no legacy list, so orbit would disagree with home over the legacy tiles. Choice:
  orbit's `planet_below` gets a `params` key with the same `legacy` list (a partial object is enough: the struct has
  `serde(default)`), and a `vox-format` test checks it equals home's. The other option, keeping `legacy` out of `Params`,
  needs a second settings key and constructor path; this one reuses the key, the cache identity and the check that exist.
  The list sits in two files and the test catches a drift.
- **Deploy** (bead pgn.23). `home/world.ron` and orbit's `planet_below` say `version: 3`, the list goes in
  `home/planet.ron` and orbit's `params`, and `tools/assets/build_orbit.py`, which writes orbit's settings (`:259`), says
  the same. Without the list the yard's tile would change.
- **Far cache and chunk bytes.** `planet::VERSION` is in the cache key, so version 3 starts a fresh cache. A cave chunk is
  no longer one block through; a bead measures its bytes, and the cave band (a constant) can be narrowed.

## Plan

Run the beads in number order unless `Deps` allow otherwise. A bead that adds a `planet/*.rs` file also adds its `mod` line to `planet/mod.rs`. One writer at a time on a file: `ground.rs` (pgn.3, 4, 8, 9),
`chunk.rs` (pgn.5, 11, 15, 17) and `biome.rs` (pgn.18, 21) are shared. Every writer bead gets a reviewer. Until pgn.24
every new default is 0, so the existing goldens (`ground.rs:647`, `mod.rs:591`, `map.rs:478`) do not move and each new
test sets its switch; pgn.24 re-pins them. The lead runs `tools/dev/wasm_golden.sh` at the end. Each bead reads at most
eight files or ranges, and its change list holds every file its acceptance depends on.

### A. Foundations

**pgn.1 Params and the legacy mask.** Deps: none.
Read: `planet/mod.rs:45-130`, `:257-300` (`Planet::new`), `:468-480` (`golden`), `:590-605`,
`ground.rs:201-215`.
Change: `planet/mod.rs` (the new fields: `landform_permille`, `cave_permille`, `lake_permille`,
`wildlife_permille` default 0, `legacy`, `legacy_blend` 512; `sane`; the `legacy_grid` built in
`new`; `golden_with(seed, size, &Params)`, which `golden` calls with the defaults, `mod.rs:474`),
new `planet/features.rs` (`Planet::strength(x, z) -> i64`, 0..=1024, "Existing tiles"; and
`V2_GOLDEN: [u64; 5]`, today's `golden(7, [64, 32])`). No output change; `VERSION` stays 2.
Acceptance: `cargo test -p vox-core planet::` -> pass; new tests
`legacy_mask_is_zero_inside_and_full_far_out`, `legacy_mask_is_continuous_at_tile_edges`,
`legacy_mask_wraps_east_to_west`, `params_sane_clamps_the_new_fields` (and drops the 257th
legacy tile), `golden_equals_v2_golden` (`golden_with(7, [64, 32], &Params::default())` equals
`V2_GOLDEN`; the defaults are all 0 here).

**pgn.2 3D noise.** Deps: none.
Read: `planet/mod.rs:205-250`, `crates/vox-core/src/noise.rs` (header).
Change: new `planet/noise3.rs` (`wnoise3(seed, o, u, v, y, step, period)`, integer, snapping `step`
as `wnoise` does, periodic in `u`; `ridged(n)`), `planet/mod.rs` (`mod noise3;`).
Acceptance: `cargo test -p vox-core noise3` -> pass: same input same output, the period closes in
`u`, values in 0..65536, a pinned hash of 1,000 samples.

### B. Landforms

**pgn.3 Crests and valleys.** Deps: pgn.1, pgn.2.
Read: `ground.rs:278-300`, `:340-380`, `planet/features.rs`, `planet/noise3.rs` (signatures).
Change: new `planet/landform.rs` (ridged crests and valleys with the shore ramp, scaled by
`landform_permille` and `strength`), `planet/mod.rs` (`mod landform;`), `ground.rs` (one call that
adds to `hills`).
Acceptance: `cargo test -p vox-core landform` -> pass: `landform_zero_equals_version_2` (switch 0
gives `V2_GOLDEN`'s column hash), `heights_agree_across_tile_edges`, `heights_wrap_east_to_west`,
`shore_stays_put` (cells at or under sea level unchanged), `peaks_stay_under_the_clamp`.

**pgn.4 Plateaus and cliffs.** Deps: pgn.3.
Read: `planet/landform.rs`, `ground.rs:278-300`.
Change: `planet/landform.rs` (the mesa mask and the pull to multiples of 64 blocks).
Acceptance: `cargo test -p vox-core landform` -> pass: the pgn.3 tests, and `cliffs_exist` (some
neighbouring pair differs by 8 blocks or more in a 4,096-block window).

**pgn.5 Rock on steep ground.** Deps: pgn.3.
Read: `chunk.rs:60-110`, `:148-165`, `planet/features.rs`.
Change: `chunk.rs` (`chunk_column` reads a 34 × 34 ring; `layers` gives a steep column the deep
block as its top; gated by `landform_permille > 0` and strength 1024).
Acceptance: `cargo test -p vox-core steep_columns` -> pass: `steep_columns_show_rock`,
`steep_columns_unchanged_with_the_switch_at_0` (a window's chunks equal version 2's),
`steep_columns_unchanged_inside_a_legacy_tile`.

### C. Rivers and lakes

**pgn.6 Lakes in the map.** Deps: pgn.1.
Read: `map.rs:76-135`, `:195-230`, `:325-365`, `mod.rs:120-180`.
Change: `map.rs`, `mod.rs` (the `bed` array of section 3, `LAKE_DEPTH`, lake cells joined, each
lake's level, `Planet::lake_level(cell)`, the printed lake share).
Acceptance: `cargo test -p vox-core lake` -> pass: `lakes_are_basins_with_one_level`,
`home_has_a_lake_and_few_lake_cells` (at least one, under 5 % of land cells),
`rivers_still_run_to_the_sea`, `map_build_stays_deterministic`; `map_is_pinned` still passes (the
arrays it hashes are unchanged). The ignored `map_build_time` prints the build time.

**pgn.7 River geometry.** Deps: pgn.1.
Read: `ground.rs:305-350`, `map.rs:325-365`, `planet/features.rs`.
Change: new `planet/river.rs` (pure: the 4 pieces of a river line, the nearest piece and its
distance, the monotone surface, the rounded flow), `planet/mod.rs` (`mod river;`); `ground.rs` is
not touched.
Acceptance: `cargo test -p vox-core river::` -> pass: `pieces_start_and_end_at_cell_centres`,
`surface_never_rises_along_a_line`, `flow_rounds_per_axis` (one axis for an axis-aligned piece,
two for a diagonal), `meander_stays_inside_the_nine_cells`.

**pgn.8 Rivers and lakes in the ground.** Deps: pgn.6, pgn.7.
Read: `ground.rs:278-400`, `planet/river.rs`, `map.rs` (the lake arrays), `planet/features.rs`.
Change: `ground.rs` (four pieces in the nine-cell search; the surface from `river.rs`; lake cells
take their ground from `bed` and their water top from the lake's level; the lake wins over a river;
the meander and the monotone surface are scaled by strength and `landform_permille`, and with that
switch at 0 the old straight line and surface are used; the lakes are scaled by strength and
`lake_permille`).
Acceptance: `cargo test -p vox-core planet::` -> pass, with `meander_zero_equals_version_2`,
`river_surface_never_rises_downstream` (every river path in a 40 × 40 window),
`river_banks_sit_in_the_ground`, `river_columns_agree_across_tile_edges`,
`a_lake_column_is_flat_water_over_lower_ground`.

**pgn.9 The water interface.** Deps: pgn.8. (The bead `water.md` waits for.)
Read: `ground.rs:30-50`, `:278-400`, `planet/river.rs`, `chunk.rs:98-145`.
Change: `ground.rs` (`WaterKind`, `WaterCol`, `water_at`, the shared private helper; `Column` and
`column` keep their shapes). `chunk.rs` does not change: its water write follows the column.
Acceptance: `cargo test -p vox-core water_at` -> pass: the sea is `Sea`; a river column is `River`
with `flow` along the downstream direction; a lake column is `Lake` with the lake's level and
`[0, 0]`; dry land is `None`; a lake's level is constant; `water_at`'s level equals `column.water`
wherever it is `Some`.

### D. Overhangs, caves and the far field

**pgn.10 Arch candidates.** Deps: pgn.3, pgn.9.
Read: `planet/landform.rs`, `ground.rs:251-280`, `planet/features.rs`.
Change: new `planet/arch.rs` (pure `arches_near(aabb)`: section 1's search per 256-block cell,
strength at the candidate point, the water rule), `planet/mod.rs` (`mod arch;`).
Acceptance: `cargo test -p vox-core arch::` -> pass: `arches_are_deterministic`,
`an_arch_has_a_roof_and_two_exits`, `no_arch_near_water`, `no_arch_in_a_place_or_legacy_tile`.

**pgn.11 Carving arches.** Deps: pgn.10.
Read: `planet/arch.rs`, `chunk.rs:98-175`.
Change: `chunk.rs` (after the column fill, an ellipse test for each arch meeting the chunk; off
when `landform_permille` is 0).
Acceptance: `cargo test -p vox-core arch` -> pass: the pgn.10 tests, `arch_chunks_agree_across_faces`,
`arch_switch_at_0_equals_version_2`.

**pgn.12 The cave graph.** Deps: pgn.2.
Read: `planet/noise3.rs`, `planet/mod.rs:205-250`, `planet/features.rs`.
Change: new `planet/caves.rs` (section 2's lattice, links, caverns, radii, strength at a node;
`segments_near(aabb)`; no ground inputs), `planet/mod.rs` (`mod caves;`).
Acceptance: `cargo test -p vox-core caves::` -> pass: `graph_is_deterministic`,
`links_are_symmetric`, `graph_wraps_east_to_west` (nodes at `x` and `x + width` match),
`most_nodes_join_one_network` (largest component at least 80 % of a 24³ sample),
`segments_near_matches_a_brute_force_search`.

**pgn.13 Ceiling grid.** Deps: pgn.9.
Read: `ground.rs:30-50`, `chunk.rs:148-165`, `planet/features.rs`.
Change: new `planet/carve.rs` (`ceilings(planet, chunk) -> [i64; 1024]`: the world-anchored 8-block
grid, `water > height` probes, 24-block reach, `bed - 8`, `height - 12`), `planet/mod.rs`
(`mod carve;`).
Acceptance: `cargo test -p vox-core carve::ceiling` -> pass:
`ceiling_is_height_minus_12_on_dry_land`, `ceiling_drops_near_a_river_and_a_lake`,
`ceiling_agrees_across_chunk_faces`.

**pgn.14 Stamping.** Deps: pgn.12, pgn.13.
Read: `planet/caves.rs`, `planet/carve.rs`.
Change: `planet/carve.rs` (`stamp(segments, ceilings, chunk)` into a 32³ mask: 2-block steps along
each segment, rough spheres, clipped to the chunk and the ceiling; the chunk is not touched).
Acceptance: `cargo test -p vox-core carve::stamp` -> pass: `stamps_agree_across_faces`,
`nothing_is_carved_above_the_ceiling`, `no_segments_carve_nothing`.

**pgn.15 Carving caves into chunks.** Deps: pgn.11, pgn.14.
Read: `planet/carve.rs`, `chunk.rs:98-175`, `planet/features.rs`.
Change: `chunk.rs` (the candidate test from the column pass, `stamp` for candidate chunks, clear
the carved cells; off when `cave_permille` is 0), `planet/carve.rs` (`chunk_segments(planet,
chunk)`: today `caves::segments_near`, the one call `chunk.rs` makes, which pgn.16 extends).
Acceptance: `cargo test -p vox-core carve` -> pass: `cave_chunks_agree_across_faces`,
`no_cave_cell_touches_water` (20 tiles around a river and the sea), `cave_permille_zero_equals_version_2`,
`a_deep_chunk_keeps_the_fast_path`. The ignored `timing_cave_chunks` prints ms a chunk.

**pgn.16 Mouths.** Deps: pgn.15.
Read: `planet/caves.rs`, `planet/carve.rs`, `ground.rs:201-230`.
Change: `planet/carve.rs` only (section 2's mouths, made from a `&Planet` and added inside
`chunk_segments`, so `chunk.rs` and `caves.rs` keep their signatures: the 96-block cap, the
dry-exit test, the last-20-block ceiling exemption, strength at the exit).
Acceptance: `cargo test -p vox-core mouth` -> pass: `a_mouth_opens_to_the_air` (50 mouths found by
search), `no_mouth_near_water`, `a_mouth_joins_the_network`, `a_mouth_is_whole_in_every_chunk_it_crosses`.

**pgn.17 Far field and the far cache.** Deps: pgn.15.
Read: `chunk.rs:166-230`, `far.rs:200-270`, `far.rs:1830-1866`, `bins/vox-server/src/world.rs:660-700`.
Change: `chunk.rs` (a `Detail` argument, `Full` or `Far`, which skips caves deeper than 24 blocks
under the ground; `Planet::fill` stays `Full`, a new `fill_with` takes it),
`bins/vox-server/src/world.rs` (`build_far_column` calls `fill_with(.., Detail::Far)`), `far.rs`
(an identity test).
Acceptance: `cargo test -p vox-core fill_far && cargo test -p vox-server far::` -> pass: far and
full agree above 24 blocks under the surface; the identity changes with `landform_permille` and
with `legacy`. The ignored `measure_planet_column` (`bins/vox-server/src/world.rs`) prints the
first-tile time; record it in the report.

### E. Plants

**pgn.18 Slope and bank rules.** Deps: pgn.9.
Read: `vox-core/src/plants.rs:30-100`, `biome.rs:480-520` (`Lookup`), `:531-556`, `:770-785`.
Change: `plants.rs` (the slope test through `src.height`), `biome.rs` (`plant_boosted` with the
bank multiplier from `water_at`; `plant` calls it with 1).
Acceptance: `cargo test -p vox-core plants && cargo test -p vox-core biome::` -> pass:
`no_tree_on_a_cliff`, `banks_have_denser_trees`, `plant_is_unchanged_without_a_boost`,
`slope_rule_agrees_across_root_closures`.

**pgn.19 Ground cover drawn.** Deps: pgn.18.
Read: `vox-world/src/plants.rs:1-20`, `:201-265`, `:370-440`, `:589-end`,
`vox-art/src/grow.rs:930-960`.
Change: new `vox-world/src/cover.rs` (cover per 4 m cell inside 24 m, shared meshes, rooted on the
real top block, never on water), `vox-world/src/lib.rs` (the plugin).
Acceptance: `cargo check -p vox-world && cargo test -p vox-world cover` -> pass: placement is
deterministic and respects the cap.

### F. Wildlife

**pgn.20 Creatures.** Deps: none.
Read: `vox-art/src/grow.rs:20-100`, `:930-999`, `vox-art/src/rng.rs`.
Change: new `vox-art/src/creature.rs` (six species as rigid voxel parts from a seed; an integer
gait table), `vox-art/src/lib.rs`.
Acceptance: `cargo test -p vox-art creature` -> pass: same parts for the same seed, different for
another, non-empty, fits 2 m (a bird 1 m of wingspan or more).

**pgn.21 Placement and motion rules.** Deps: pgn.18 (shares `biome.rs`).
Read: `biome.rs:80-110`, `:531-556`, `data/biomes.json` (one biome's keys), `planet/sky.rs:55-80`.
Change: new `vox-core/src/wildlife.rs` (`animals_in_cell`, `position(seed, cell, i, t_ms, ground)`,
the caps), `vox-core/src/lib.rs`, `biome.rs` (`fauna`), `data/biomes.json` (append `fauna` to the
biomes in section 5; nothing else).
Acceptance: `cargo test -p vox-core wildlife && cargo test -p vox-core biome::` -> pass:
`same_seed_same_animals`, `an_animal_never_leaves_its_leash`, `a_fish_stays_in_water`,
`at_most_three_animals_a_cell`, `a_biome_without_fauna_loads`.

**pgn.22 Drawing wildlife.** Deps: pgn.20, pgn.21.
Read: `vox-world/src/plants.rs:370-440`, `:589-end`, `vox-world/src/lib.rs` (plugins),
`vox-core/src/wildlife.rs`, `vox-art/src/creature.rs`.
Change: new `vox-world/src/wildlife.rs` (live cells, one mesh a species, parts posed from the gait,
local flee inside 10 m, 48 cap, nothing drawn when `wildlife_permille` is 0), `vox-world/src/lib.rs`.
Acceptance: `cargo check --workspace && cargo test -p vox-world wildlife` -> pass.

### G. Release: version, defaults, tests, tuning, docs

**pgn.23 Version 3 and the data.** Deps: pgn.1. The lead pastes the `--list-tiles` output (the
tiles made before 0.4.3) into the bead.
Read: `vox-format/src/level.rs:405-430`, `:1020-1030`, `:1083-1098`, `data/worlds/home/planet.ron`,
`data/worlds/home/world.ron:168-176`, `data/worlds/orbit/world.ron:190-206`,
`tools/assets/build_orbit.py:250-265`, `vox-world/src/outdoors.rs:2490-2512`. (Do not read
`data/levels/orbit.json`: it is one huge line; change it by the script or with `grep -o`.)
Change (small, mechanical edits): `planet/mod.rs` (`VERSION = 3`); `data/worlds/home/world.ron`
(`version: 3`); `data/worlds/home/planet.ron` (`legacy: [...]`); `data/worlds/orbit/world.ron` and
`tools/assets/build_orbit.py` (`"version": 3` and `"params": {"legacy": [...]}` in
`planet_below`); `data/levels/orbit.json`, the source `vox-convert` reads (it holds
`planet_below` at version 2; regenerate it with `python tools/assets/build_orbit.py`, then run
`cargo run -p vox-convert -- --all` to rebuild `data/worlds/orbit` and check the round trip); `vox-format/src/level.rs` (`home_is_a_planet_...` at `:1027` expects version 3 and
`Some(Params { legacy: <the list>, ..Params::default() })`; `orbit_hangs_over_the_planet_...` at
`:1096-1097` expects `below["params"]` to deserialise to home's `Params`); `vox-world/src/outdoors.rs`
(the `"version": 2` literals at `:2495`, `:2509`, `:2572` become 3). Every switch is still 0, so
the ground equals version 2's.
Acceptance: `cargo test -p vox-core planet:: && cargo test -p vox-format planet && cargo test -p
vox-world outdoors::` -> pass; `grep -rnoE 'version"?: ?2\b' data/worlds data/levels
crates/vox-world/src/outdoors.rs tools/assets/build_orbit.py` -> no planet version hits (`-o`
keeps the huge JSON lines short).

**pgn.24 Switch the features on.** Deps: pgn.4, pgn.5, pgn.9, pgn.11, pgn.16, pgn.17, pgn.18, pgn.23.
Read: `planet/mod.rs:100-130` (`Default`), `:585-605`, `ground.rs:640-660`, `map.rs:470-485`,
`planet/sky.rs:420-430`.
Change: `planet/mod.rs` (defaults 1000, 300, 1000, 1000; the golden pins), `ground.rs` and `map.rs`
(their pins). Re-pin each golden that moves and name it in the report; the `V2_*` tests call
`golden_with` (pgn.1) with a `Params` whose four switches are 0, since `golden` now uses the new
defaults.
Acceptance: `cargo test -p vox-core` -> pass; `cargo test -p vox-core -- --ignored --nocapture
column_cost timing_surface_chunks` -> figures in the report, against the budgets.

**pgn.25 The wasm golden covers the new features.** Deps: pgn.24.
Read: `planet/mod.rs:468-520`, `examples/planet_golden_native.rs`, `examples/planet_golden_wasm.rs`,
`tools/dev/wasm_golden.sh`.
Change: `planet/mod.rs` (`golden` and `golden_with` return seven hashes, and `golden_equals_v2_golden`
compares only the first five with `V2_GOLDEN`: the five of today, a `water_at` hash over
256 × 256 sampled columns, and a hash of 16 fixed chunks, some with caves, a mouth and an arch,
found by search and written into the test), both examples, `tools/dev/wasm_golden.sh`
(`golden(0..5)` becomes `0..7`, "five" becomes "seven").
Acceptance: `cargo test -p vox-core golden` -> pass; `tools/dev/wasm_golden.sh` -> seven matching
hashes (needs node and the wasm32 target; say so if absent).

**pgn.26 Workspace fallout.** Deps: pgn.24.
Read: the failing tests' output (stop and split the bead if more than eight files fail). Files known to build `Planet` with the defaults:
`bins/vox-server/src/world.rs` (tests), `bins/vox-server/tests/planet.rs`, `tests/edge.rs`,
`bins/vox-host/tests/host.rs`, `crates/vox-world/src/far_march.rs`,
`crates/vox-core/src/{biome,plants,terrain,weather}.rs`.
Change: only the test expectations and pins that the ground change moves.
Acceptance: `cargo test --workspace` -> pass. Report any failure that is not a ground change.

**pgn.27 Finder example.** Deps: pgn.21, pgn.24.
Read: `vox-core/examples/planet_map.rs`, `vox-core/examples/planet_landing.rs`.
Change: new `crates/vox-core/examples/procgen_find.rs`: for a seed and one or more `--tile i,j`
(default the landing tile `39,154`) it searches those tiles only and prints per sight the tile,
tile-local x z and ground y: the highest peak, an arch, a cave mouth, a river a few cells from the
sea, a lake, a forest cell and a meadow cell with a deer (`none in these tiles` if absent); then a
slope histogram. A witness can only `goto` inside its tile and cannot cross to an unlisted tile
(`witness.md:206-214`, `:514-519`), hence the tile list.
Acceptance: `cargo run --release -p vox-core --example procgen_find -- --seed 7` -> seven sight
lines and a histogram, exit 0.

**pgn.28 Witness script.** Deps: pgn.19, pgn.22, pgn.27.
Read: `tools/witness/smoke.witness`, `witness.md:322-420`, the output of pgn.27.
Change: new `tools/witness/procgen.witness`: for each sight found in the landing tile a `goto`,
`look`, `wait` and `shot` (`mountain`, `arch`, `cave`, `river`, `lake`, `plants`, `animal`), the
coordinates also as comments. A sight in another tile is left out, named in a comment with the
`--witness-tile` the operator would list (`witness.md:517`).
Acceptance: `tools/dev/witness.sh tools/witness/procgen.witness` -> exits 0 and writes one `.png`
per `shot` line; the lead reads them. (Needs a display and a GPU.)

**pgn.29 Docs.** Deps: pgn.24.
Read: this file, `planet.md:1-60`, `docs/releases/` (latest file).
Change: `docs/design/planet.md` (a link here in Related and the open-questions list),
`docs/releases/0.4.3.md` (a short "Procedural generation" paragraph; the legacy list step in the
deploy notes).
Acceptance: `tools/dev/check_links.sh` -> `all links ok`.

The lead adds the `okf` notes and closes the beads after review. `water.md` names this plan's water bead: it is
**pgn.9**. Keep the unrelated working-tree edits (`bins/vox-server/src/world.rs`, `tools/dev/witness.sh`,
`tools/witness/portal-walk.witness`) out of the procgen commit.

Risks: mountains may come out too steep (pgn.27 prints a slope histogram); chunk bytes and time may rise (the cave
band is the lever); percolation leaves a few pockets you reach by digging.

Open questions for the owner: none. Numbers (cave density, arch frequency, mountain cap, `LAKE_DEPTH`) are starting
values, tuned from the witness pictures.
