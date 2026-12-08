# Design: settlements on the planet (farms, hamlets, villages, cabins, ruins)

Status: **proposed; gate GO WITH CHANGES applied (opus, 2026-12-08)** · 2026-12-06 · nothing built. Bead: `vox-2gt.1`.

The gate's changes: no planet `VERSION` bump (section 5); the skip list is made at run time, not by
hand before the tag (section 5); a smaller first cut, v1, with villages and the rest in v2
(sections 1 to 4); the owner's questions have defaults this goal proceeds with (section 9).

Related: [planet.md](planet.md) (the generator, places, edits-only storage),
[procgen.md](procgen.md) (version 3 features and the legacy mask),
[planet-graph.md](planet-graph.md) (sites with roles; this note is its first step, without the
vocabulary file or Claude), [world-graph-and-art.md](world-graph-and-art.md) (recipes),
[props.md](props.md), [block-scale.md](block-scale.md),
[ADR 0008](../decisions/0008-the-planet-and-limbo.md).

## Summary

The owner's direction (2026-12-06): "the world needs a lot more buildings". The planet gets a
small farm on most land tiles and scattered cabins and ruins; villages follow in v2. They are
generated, a pure function of the seed and the tile, and never stored; only player edits are
stored, as for the ground. Prefab structure parts are a separate, later feature.

**v1 and v2.** v1 is standalone farmsteads (a house and a well), cabins and ruins, the pad, plants
and ground cover that skip sites, the switch in `Params`, and the skip list made at run time.
v2 is villages (the super-cell search), hamlets, paths, fields and fences, barns, towers and a
cache on `Planet`. Sections below mark what is v2.

The plan in one paragraph. `vox-core::planet::settlements` plans each tile's sites from hashes and
the ground's heights, and builds each site's blocks from a `vox-art` recipe. The chunk pass that
writes ground (`chunk_column`) also levels each site's pad and stamps the buildings, so the server,
the borrowed chunks and the far field agree. A site never crosses a tile edge. Tiles made before
settlements existed are listed at run time and get no sites.

## 1. The density, in numbers

A tile is 1,024 blocks (256 m) across (`terrain.rs:18`). Per land tile (the tile has land and is
not ice cap), v1:

| Thing | Chance or count | Notes |
| --- | --- | --- |
| Farmstead | 700 in 1000 | a house and a well |
| (none) | 300 in 1000 | |
| Cabin | 0 to 2: one at 400, two at 150 in 1000 | one room, any biome with land |
| Ruin | one at 350, two at 50 in 1000 | a house with blocks missing |
| Village (v2) | one per 4 × 4 tiles, 750 in 1000 | would replace that tile's farmstead; 8 to 12 buildings |
| Hamlet (v2) | 250 in 1000, taken from the farmsteads | 3 to 5 houses round a well, short paths |

A site that finds no suitable ground is dropped, so expect about 55 to 60 percent of land tiles to
show a farmstead. These numbers are data (`data/settlements.json`, v1's kinds only), starting
values to tune by looking, as biomes were.

What a building is, at 0.25 m blocks (a player is 7.2 blocks tall: `body.rs:41`, `block-scale.md:15`):

| Part | Blocks | Metres |
| --- | --- | --- |
| Door | 4 wide, 8 high | 1 × 2 |
| Window | 4 × 4, sill 4 | 1 × 1 |
| Storey, floor to floor | 12 (10 clear) | 3 (2.5 clear) |
| Wall | 2 thick | 0.5 |
| Stair step | 2 high | 0.5 (`STEP_UP` is 2.1 blocks: `body.rs:46`) |
| Cabin | 24 × 20 | 6 × 5 |
| House | 32 to 44 × 24 to 32 | 8 to 11 × 6 to 8 |
| Well | 12 × 12, rim 3 high | 3 × 3 |
| Barn (v2) | 48 × 32, roof to 20 high | 12 × 8 |
| Tower (v2) | 20 × 20, 4 storeys | 5 × 5, 12 high |
| Field (v2) | 64 × 48 | 16 × 12 |

A recipe grid is at most 64 blocks a side (`scale.rs:20`), so no building is wider than 16 m. All
blocks are full cubes in v1 (no stairs, slabs or door blocks from `data/shapes.json`); a doorway
is a hole and a staircase is boxes two blocks high.

## 2. Placement

**Margin.** Every site's pad, plus its blend, lies at least 32 blocks inside its tile. So a site
belongs to exactly one tile, and any chunk, including a neighbour's borrowed chunk, asks only the
tile its map position is in. Nothing crosses an edge in v1; the cost is a 64-block gap between
tiles' sites. Roads between tiles are for later (`planet-graph.md:504`).

**Candidates.** A tile is cut into a 4 × 4 grid of 256-block cells. Each cell has one point,
jittered inside it by `mix(seed, tile, cell)` and kept out of the margin. A tile roll (the same
hash) gives the wanted list: a farmstead or none, then cabins, then ruins. Each item takes the
next suitable candidate in hash order. (v2: a village looks first in its 4 × 4 super-cell, tile
indices divided by 4, at up to four tiles in hash order, and takes the first that has a suitable
candidate.)

**Suitability.** Sample the pad's rectangle and an 8-block apron on an 8-block lattice with
`Planet::column` (`ground.rs:237`, about 70 ns a column: `planet.md:157`) and `water_at`
(`ground.rs:244`). Refuse the candidate when:

- any sample's height is more than 8 blocks (2 m) from the median (v2: more than 4 for a field);
- any sample has water, is a river (`Column::river`), or is under `SEA` + 1 (`terrain.rs:20`);
- the biome is sea, deep ocean, beach, ice cap, space or ash wastes (tundra and alpine take cabins
  and ruins only);
- `nearest_place` (`ground.rs:308`) reaches any sample: a place's footprint and blend win;
- `Planet::strength` (`features.rs:33`) is below full: nothing within the legacy blend of a legacy
  tile.

**Pad.** The pad is the footprint plus a 2-block apron, levelled to the median sampled height, so
cut and fill balance. It eases back to the natural ground over a 12-block blend by the same
smoothstep a place uses (`ground.rs:76`, `ease`). The pad is applied in `chunk_column`
(`chunk.rs:322`) to the layers, not in `column`: `column` is the hot path (the budget is 200 ns,
`procgen.md:84`) and stays untouched. The steep-rock rule (`chunk.rs:352`) reads the same ring, so
the pad is applied to the ring too, and a pad column is never "steep".

**Paths (v2).** In a village or hamlet, a 3-block-wide strip runs from the well to each door, as
an L with one bend. The strip repaints the top block of the ground (`Layers.top`, `chunk.rs:117`):
gravel on the main street, `gritty_dirt` on the rest. It follows the natural ground and needs no
cells. v1 has no paths: a farmstead is a house and a well on a pad.

## 3. Kinds and recipes

v1 builds the house, cabin, ruin and well. The barn, tower and field rows are v2.

A recipe is `vox-art`'s closed list: `box` (solid or hollow), `roof` (flat, gable, stepped), `cut`,
`openings`, `trim`, `part` (`ops/mod.rs:27`). At world scale one voxel is one 0.25 m block
(`scale.rs:7`; the comment at `recipe/mod.rs:76` that says 0.5 m is stale), and a build is at most
32,768 cells (`export/level.rs:11`). `vox-core` already depends on `vox-art` (`Cargo.toml:16`) but
not on `vox-graph` (it depends on `vox-core`), so `settlements` builds a `Recipe` value from a
`Spec` in code and calls `vox_art::recipe::eval` and `export::level::level_cells`, as
`vox_graph::expand` does (`expand.rs:26`). It does not need the graph.

| Kind | Recipe, in ops |
| --- | --- |
| House | `box` foundation (1 high); `box` walls, then `cut` the inside (2-thick walls); `roof` gable with 2-block eaves, ridge along the long side; `openings` for windows on both long faces; `cut` the door 4 × 8; `trim` corner posts |
| Cabin | the house, one room, no windows on the back; walls log |
| Barn (v2) | house walls 20 high, a double door 8 × 8, gable roof, no windows, a `box` of `straw_bale` inside |
| Tower (v2) | hollow box walls, four storeys of floor `box`; a stair of 2-high `box` steps round the inside; stepped roof; windows |
| Well | ring `box` of `cobblestone`, a 4 × 4 shaft of `water` sealed on its sides (generated lakes are plain source blocks: `procgen.md:223`) |
| Field (v2) | `box` rows alternating `gritty_dirt` at ground height and `dirt` one block lower; a fence of 1-block posts (`log`, 4 high) every 4 blocks joined by a `planks` rail |
| Ruin | the house recipe (v2: or a tower), then a deterministic decay: for each cell, hash `(seed, x, y, z)`; walls lose height by a per-column hash (30 to 90 percent kept), the roof 70 percent, and some stone becomes its mossy twin |

Seed parameters: `Spec` takes the site's hash for size within its range, roof direction, window
spacing, which storey count, and the material set.

| Biome | Walls | Posts and trim | Roof |
| --- | --- | --- | --- |
| meadow, forest, swamp, jungle | `planks` or `birch_planks` or `spruce_planks` | the matching log | `straw_bale` or `tile` |
| mountain, alpine, tundra | `stone_bricks` or `cobblestone` | `log` | `slate` |
| desert | `sandstone_bricks` | `sandstone` | `sandstone` |
| savanna | `acacia_planks` | `acacia_log` | `straw_bale` |

All these names are in `data/blocks.json`, and I checked that each appears in `home`'s palette
(`world.ron:5`). A name the palette lacks is silently left out of a chunk (`chunk.rs:63`), so a
test asserts every settlement block is in each planet world's palette.

## 4. Generation path

`vox-core::planet::settlements` holds two pure functions, no engine, integers only.

- `plan(planet, tile) -> Vec<Site>`: kind, footprint, pad level, door side, seed. It reads
  hashes and about 300 columns, so it takes about 1 to 2 ms (a budget; the timing test prints it,
  as `timing_surface_chunks` does, `chunk.rs:997`). The client can call it too.
- `build(site, palette) -> Cells`: the recipe, the decay for ruins, and the cells bucketed by
  chunk. Server only, in practice. Budget: at most 50 ms a tile natively, measured by an ignored
  test; the recipe cap is 32,768 cells a building.

v1 has no cache: `plan` takes about 1 to 2 ms, so measure before adding one. v2 may add a small
cache on `Planet` of the last 16 tiles' plans and cells (about 2 MB a tile at 14 bytes a cell),
behind a `Mutex` locked with `unwrap_or_else(|e| e.into_inner())`; equality and clone would ignore
it, so `Planet`'s derives hold.

**Writing.** `Planet::chunk` (`chunk.rs:374`) and `fill_with` (`chunk.rs:397`) both call
`chunk_column`; the server's three paths use them: the open (`terrain::fill`, called from
`planet_ground`, `open_helpers.rs:31`), borrowed chunks (`margin.rs:139`) and far tiles
(`far_build.rs:109`, `Detail::Far`). The hook is in those two functions, so the three agree and
nothing else needs to change. Order: the pad in the layers, `fill_chunk`, then the building
cells stamped over the result, then arches and caves (a cave may cut a cellar; fine). Far tiles
carry the buildings at their usual resolution. The far cache's identity hashes `planet.params`
(`far.rs:280`), so a new parameter starts a fresh cache.

**Plants.** The client and server both place plants with `plants::place_cell`, which already skips
a place's footprint (`plants.rs:81`, `biome.rs:347`). A new `Source::in_settlement(x, z)` does the
same for a pad plus its blend, from `plan` alone (no recipes, so cheap in wasm; it reads
`settlement_permille` and `settlement_skip` from the planet's params in the tile's settings). Add the call
beside `in_place` in `plants.rs:81` and in `cover.rs:140`. The server's `flora.rs:159` and the
client reach it through `place_cell`.

**Wasm.** Integers only, no clock, no threads. A goldens test of its own pins the chunks of a tile
with a site (the existing golden pins do not move, because the switch is off in them), and
`tools/dev/wasm_golden.sh` checks wasm32 gives the same.

## 5. Tiles already made, and no version bump

**No `planet::VERSION` bump.** A bump from 3 to 4 would silently break 0.5.x clients. The server
rewrites every tile's `planet` settings to the current `VERSION` each time the tile opens
(`with_tile_keys`, `open_helpers.rs:42-58`; `terrain.rs:125`), and a client refuses a planet of
another version: `planet_source` returns none when `version` differs (`biome.rs:389`), so the
client would lose that tile's biomes, plants, planet clock, river flow and sky. `planet_below`
checks the same (`biome.rs:431`), so orbit would lose its map until `world.ron` changed. The
protocol stays at 18, so nothing would tell the player to update. If a bump is ever wanted, it
comes with `PROTOCOL` 19, so old clients are told to update.

Settlements change nothing a client computes: `column`, the biomes and `water_at` stay as they are.
Pads and buildings live only in `chunk_column`, which the server runs; clients receive the result
as chunks. So the switch is a `Params` field instead: `settlement_permille` (0 to 1000, `#[serde(default)]`
of 0), turned on in `data/worlds/home/planet.ron`. With 0 the output is exactly today's, and a test
holds that. `Params` has no `deny_unknown_fields`, so a 0.5.x client ignores the new fields; its
only difference is cosmetic, plants it puts inside a pad (it has no `in_settlement`). The pad and
building chunks are pinned by a goldens test of their own.

**The skip list.** Tiles with stored edits cannot take sites, because a stored chunk replaces its
generated one whole (`procgen.md:310`), so a building would be cut at an edited chunk and the pad
would not match its ground. The `legacy` list is the wrong tool: it turns the v3 features off, and
tiles made after 0.5.0 have them. So a second list, `Params.settlement_skip: Vec<[i32; 2]>` (serde
default empty), names tiles that get no site. A site is dropped when its tile is in the list or in
`legacy`. Because a site never crosses a tile edge, no blend is needed.

The list comes at run time, not from the operator's databases (they are in R2; the lead cannot read
them before the tag, and `vox-host --list-tiles` lists tiles made, not tiles with stored chunks):

- On the first start of the new build, `vox-host` takes every tile already listed in
  `atlas-<id>.db` (the table `tiles`, written by `Atlas::record`, `vox-host/src/lib.rs:210`; read
  by `list_tiles`, `lib.rs:221`) and records it in a second table of the same file as made before
  settlements. Later starts read that table and do not rebuild it, so a tile made after the first
  start is never added. This happens where the host builds the planet (`vox-host/src/main.rs`,
  near line 199), before the `Planet` is shared in an `Arc`.
- The host sets the set as `Params.settlement_skip`. Tiles take it in their settings
  (`Tile::settings`), so clients get it and can answer `in_settlement`. The far cache's identity
  hashes `planet.params` (`far.rs:280`), so the new fields start a fresh cache.
- Tiles made later get sites before anyone edits them. A later edit stores the whole chunk,
  building included, which is consistent.
- This is conservative: a tile made but never edited is skipped too. It needs no access to the
  operator's data.
- The list is capped at 256, as `legacy` is (`mod.rs:58`). Above 256 the host cannot pass the set,
  so it logs a warning and leaves
  `settlement_permille` at 0 for that planet: no sites anywhere, never sites cut by an edit. If
  production is near the cap, raise it in D3a rather than ship the fallback.

The yard's tile (39, 154) is in `legacy` already (`planet.ron:19`), and its two places
(`world.ron:188-208`) are refused by `nearest_place`; `strength` also keeps sites out of the 512
blocks round that tile, so nothing near the yard changes.

Why not "only on tiles not yet made": a tile's version lives in that tile's settings
(`terrain.rs:125`), and tiles share one `Planet`, so a neighbour's borrowed chunk could not know
it (the reason procgen gives, `procgen.md:322`). The runtime list answers this: it is part of the
shared `Planet`.

## 6. D2: the scale of the old structures

`data/levels/yard.json` has a brick house (hollow, 2 thick, 36 × 14 footprint, 12 high: line 127)
whose doorway is an `air` box from `[-2,0,-28]` to `[1,5,-27]` (line 168). Level boxes include
both corners (`level.rs:265`), so the door is 4 wide and 6 high: 1 m × 1.5 m. A player is 7.2
blocks tall, so the door looks too low. Measure before changing: `tools/dev/screenshots.sh
docs/screenshots yard`, or a witness script that walks to the door (`tools/dev/witness.sh`;
scripts are in `tools/witness/`), and a screenshot beside the player. If the door is wrong, raise
the doorway to 8 blocks in `yard.json`, re-run `vox-convert --all`, and check the stored yard
edits do not hide the change: a chunk a player edited is stored whole and wins over the laid
place (`open_helpers.rs:31`, `procgen.md:310`), so list the yard's stored chunks first.
Check the other place, the crypt gate, the same way. This is a separate step and
does not block D3.

**Measured (2026-12-08).** The doorway was 4 blocks wide and 6 high (1.5 m) against a 7.2-block
(1.8 m) player: [before](../screenshots/settlements/yard-door-before.png), from 5 blocks out, the
opening ends well below eye level. It is now 8 high (2 m), with the planks behind it raised to match
and 4 blocks of wall left above: [after](../screenshots/settlements/yard-door-after.png)
(`tools/witness/yard-door.witness`). On vox.fail the yard's tile has stored chunks; where a player
edited the door's chunk, the stored chunk wins and the old door stays until that chunk is rebuilt.

## 7. Relation to other work

`planet-graph.md` plans groups, roles, a vocabulary file and Claude's refinement. This note is its
first step: the groups are a farmstead, hamlet or village, the roles are the kinds above, and the
recipes are stock recipes with no refinement. Differences, on purpose: the pad and paths go in the
layers (that note lays a foundation and clearance in blocks, `planet-graph.md:214`), and the
runtime skip list and the `Params` switch replace its per-tile `sites::VERSION` for the reason in
section 5. A later vocabulary
file can replace `data/settlements.json` and the `Spec` tables.

A building's inside is not an instance in v1: it is ordinary blocks in the tile, open to the
weather and to every player. Instancing interiors is later work (the "G6" of the task list; the
only G6 in `docs/design` is `modularization.md:95`, about something else).

## 8. Steps

Each step is one writer bead, in this order; D2 runs in parallel with the others. Everything
after D3a stays off until D3c's switch is turned on in `planet.ron`.

| Bead | Work | Files | Acceptance |
| --- | --- | --- | --- |
| D3a | `settlements::plan`, `Params` fields (`settlement_permille`, `settlement_skip`, serde default), strength and skip rules, the runtime skip list in `vox-host`. Tests: deterministic, inside the margin (pad, blend and steep-rock ring included), off water and places, cross-wrap, permille 0 gives no sites | new `crates/vox-core/src/planet/settlements.rs`, `planet/mod.rs`, `bins/vox-host/src/lib.rs`, `bins/vox-host/src/main.rs` | `cargo test -p vox-core settlements`; `cargo test -p vox-host` |
| D3d | `Source::in_settlement`; plants and cover skip it | `crates/vox-core/src/biome.rs`, `plants.rs`, `crates/vox-world/src/cover.rs` | `cargo test -p vox-core plants` |
| D3b | `Spec`, the house, cabin, ruin and well recipes and the ruin decay, `data/settlements.json`, a palette test, an ignored timing test | `settlements.rs` (or `settlements/recipes.rs`), `data/settlements.json` | `cargo test -p vox-core settlements`; every kind within the cell cap |
| D3c | The hook in `chunk_column`, `chunk`, `fill_with`; tests: chunk equals fill, far equals full, a goldens pin for a tile with a site; no `VERSION` bump; the switch on in `data/worlds/home/planet.ron` | `planet/chunk.rs`, `planet/mod.rs`, `bins/vox-server/src/far/cache_tests.rs`, `data/worlds/home/planet.ron` | `cargo test -p vox-core -p vox-server`; chunk equals fill; far equals full |
| D4 | Witness script and screenshot shots of a farmstead, a cabin and a ruin; tuning notes in this file | `tools/witness/settlements.witness`, `tools/dev/screenshots.sh` | `tools/dev/witness.sh` runs; `tools/dev/check_links.sh` |
| D2 | Measure the yard door, fix if wrong | `data/levels/yard.json`, then `vox-convert --all` | `cargo test -p vox-convert`; a screenshot with the door and a player |

The v2 list: villages and hamlets, paths, fields and fences, barns, towers, and the cache on
`Planet`.

## 9. The owner's questions: defaults this goal proceeds with

The opus gate agreed with all three recommended answers. The goal proceeds with them as defaults;
**the owner may veto** any of them.

1. **The yard's door.** If it measures as too low, D2 raises the doorway to 8 blocks; nothing else
   in the yard moves. *Owner may veto.*
2. **Fire.** Generated buildings are not plots, so lightning and fire may burn them
   (`planet-graph.md:494`). A burnt building becomes stored edits like any other, and its tile
   then never regenerates the building. Revisit if storms burn too many. *Owner may veto.*
3. **Who may break them?** The same rules as the ground. They are scenery you can build on and
   mine, not property. *Owner may veto.*

## As seen (D4)

The real client, run with `tools/dev/witness.sh --start <tile>` and the scripts in `tools/witness/`
(`settle-*.witness`), on the sites `cargo run -q -p vox-core --example settlement_find` lists for the
tiles near the landing tile (seed 7, `settlement_permille` 1000). Coordinates are tile-local blocks.

- **Farmstead house**, tile `atlas-home-37-151`, house centre at local x 103 z 395 (pad 26), seen up
  close from the south: [farmstead.png](../screenshots/settlements/farmstead.png). A planks wall with
  three windows on a cobblestone foundation.
- **Its well**, from above the house, looking north: [farmstead-well.png](../screenshots/settlements/farmstead-well.png).
  The cobblestone ring stands on its levelled pad among grass (the house is behind the camera).
- **Ruin**, tile `atlas-home-37-153`, local x -165 z -172 (pad 18), in the desert:
  [ruin.png](../screenshots/settlements/ruin.png). Sandstone-brick walls broken to uneven heights over
  a cobblestone foundation, on a pad cut into the dunes.
- **Cabin**, tile `atlas-home-36-151`: not shown. Its site is in a dense forest and the trees hide it
  from the views tried; the next pass of this section should find a clearer cabin.

Seen and noted for tuning: the pads read as flat terraces with a step down at their edge where the
ground falls away (the blend is 12 blocks), which looks right in the desert and a little stark on
grass.
