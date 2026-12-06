# Design: the planet graph, generated markers, weather by presence, and refinement by Claude

Status: **proposed** · 2026-12-05 · nothing built. Bead: `vox-d7v`.

Related: [world-graph-and-art.md](world-graph-and-art.md) (nodes, detail levels, recipes,
`vox-forge`; this note is its missing link to the planet), [planet.md](planet.md) (the generator,
places, edits-only storage, seeing across edges), [biomes.md](biomes.md),
[world-editor-workshops.md](world-editor-workshops.md) (review before public worlds change),
[ADR 0008](../decisions/0008-the-planet-and-limbo.md).

## Summary

The planet generator learns to say **what stands where**, not only what the ground is. As a pure
function of the seed and the planet map, like the ground itself, it places **sites**: groups
(a settlement, an outpost, a camp) and inside them members that each carry a **role**. A site is
a world-graph node at `intent` detail: a marker. It costs no storage and comes out the same on
every machine.

The generator itself knows **no game's words**. It knows terrain (water, coast, slope, height,
climate, biome tags), structure (a group of so many members round an anchor, spaced so far
apart) and sizes. Each world names a **vocabulary**: its group types and roles, what each needs
from the land, its stock recipe, and a description that gives Claude its intent. The home planet's
vocabulary has villages and smithies; a desert colony's could have domes, water traps and a
fabricator, using the same generator and different data.

Every role has a **stock recipe**, so a marker is never empty: a smithy is drawn at once as a plain
workshop. **Claude refines** markers ahead of players into recipes of their own, through the
tools `vox-forge` was already designed to offer. A refined recipe is checked like any player's
input, reviewed, and then **stored once for the planet**. From then on every server and client
expands it locally and no model is called again.

The role is a gameplay fact in `vox-core`, whether or not its art has been refined. The game can
know where the smithy is before anyone has drawn it.

**Weather** follows the same pattern of a cheap function everywhere and detail only where it's
needed. The planet's weather formula covers the whole planet and costs nothing until it is read.
A tile runs its own local simulation **only while players are in it**. Which simulation (its
**regime**) depends on the area, chosen by the world's vocabulary. Sites read the formula's
climate when they are planned, so a snowy village gets steep roofs.

```
seed + planet.ron + the world's vocabulary.json       (pure, same everywhere, never stored)
  └─ planet map (40 ms) ─ sites::plan (generic) ─ groups ─ members with roles  ── markers
                                                                    │
           stock recipe per role (from the vocabulary) ─────────────┤  drawn at once
                                                                    │
  vox-forge refine (Claude) ─ checks ─ review ─ planet store ───────┘  drawn once accepted
                                                (atlas-<id>.db, a few KB a building)
```

## Decisions

Taken with the owner on 2026-12-05:

| Question | Decision |
| --- | --- |
| Does the planet emit graph nodes? | Yes: a **planet graph**, one per tile, made by the generator. |
| A blacksmith: a new `Kind` or a role? | A **role** on the node (`role: "smithy"`); `Kind` stays the shape vocabulary. |
| Whose words are the roles? | The **world's**: a vocabulary file each world names. The generator is generic and reads only needs, counts and sizes. |
| What is drawn before Claude has worked? | The role's **stock recipe** from the vocabulary, seeded per site. |
| Where do Claude's results live? | Frozen into the graph, stored **per planet**, never regenerated. |
| When does Claude run? | **Ahead of players**, in a background tool, never on the world thread. |
| Who accepts a result? | A **person at first**, in a review queue; automatic acceptance only later, per role. |
| What is the role for, beyond art? | A **gameplay fact** in `vox-core`, known from generation. |
| When does local weather simulate? | **Only on tiles with players in them.** Everywhere else the planet formula stands in. |
| Can areas have different weather? | Yes: each tile runs a **regime** the world's vocabulary picks for its area; seams meet on the formula. |

Choices this note makes that the owner can still change:

- Buildings stand on ground that is already nearly flat, on a foundation, with the air above their
  floor cleared. The ground generator (`planet::column`) is **not changed**, so its cost (about
  70 ns a column), its golden tests and `planet::VERSION` stay as they are.
- A settlement lies wholly inside one tile, at least 32 m from each edge.

## What exists today

| Piece | Where | State |
| --- | --- | --- |
| Graph nodes: kind, detail, footprint, parent, params, recipe, seed | `crates/vox-graph/src/node.rs` | Built |
| Detail levels `intent → layout → massing → structure → dressing` | `node.rs:42-55` | Built |
| Kinds: house, tower, wall, road, bridge, well, tree, garden, plaza, village, island, other | `node.rs:22-37` | Built; closed, append-only |
| Links: contains, next_to, faces, connects, portal_to | `crates/vox-graph/src/link.rs` | Built; only `contains` is checked |
| Placement rules (caps, children inside parents, siblings apart) | `crates/vox-graph/src/constraints.rs` | Built |
| `expand`: a node's recipe to block cells, at most 32,768 | `expand.rs`, `vox_art::export::level::MAX_BUILD_CELLS` | Built |
| Recipe ops: lathe, legs, part, box, roof, cut, openings, trim | `crates/vox-art/src/recipe/ops/mod.rs:27-36` | Built (no `weather` op yet) |
| A world's node entity and the editor's Build | `vox-core::entity::Node`, `vox-server` `Edit::Build` | Built; the entity has no `params` |
| The planet map: height, downstream, flow, rivers, temperature, moisture, distance to the coast | `crates/vox-core/src/planet/` | Built |
| Places: hand-made worlds laid over a tile, at most 64 | `planet/mod.rs:181`, `MAX_PLACES` | Built |
| Laying places: on tile open, into borrowed chunks, into far tiles | `vox-server/src/world.rs` (`planet_ground`, the borrowed-chunk and far-tile jobs) | Built |
| `vox-forge`, `vox-library`, review page `apps/forge` | world-graph-and-art.md | Not built |

The planet has **no graph** today. Places shape the ground and lay a hand-made world. They don't
describe buildings, and there can only be 64 of them.

## The planet graph

One graph per tile, made on demand by `vox-core::planet::sites` from the map, the seed and the
world's vocabulary. With the home planet's vocabulary a village looks like this:

```
village  (container: no recipe; footprint up to the tile, inside a 32 m margin)
 ├─ plaza  (the open ground the village faces; laid as a path surface)
 ├─ well          role "well"
 ├─ house × n     role "house"
 ├─ house         role "smithy"     ← the marker you asked for
 └─ road × m      Connects plaza ↔ buildings, and towards the next settlement downstream
```

- **Ids are stable.** A site's id is a hash of the planet's seed, `sites::VERSION`, the
  vocabulary's hash, the tile, the role's id and the site's slot in the tile. A refinement is keyed to that id, so it survives a restart and can
  be found from any tile.
- **Containers may be larger.** `vox_graph::node::MAX_SIDE` (64 blocks, 16 m) exists because a node
  builds at most `MAX_BUILD_CELLS`. A node that holds no recipe and only contains others never
  builds, so a village may span up to a tile (1,024 blocks). The new constant
  `MAX_CONTAINER_SIDE` applies only to kinds that cannot carry a recipe (`village` first).
  `constraints::check` enforces both.
- **Buildings keep the 64-block cap.** A building's footprint is at most 64 × 64 blocks
  (16 × 16 m) and its expansion at most 32,768 cells, exactly as the editor's Build allows today.
- **Graph caps hold.** A tile's graph is far under `MAX_NODES` (4,096): see *Budgets*.
- **The planet graph is not the world's entity list.** Generated sites aren't entities, so they
  aren't stored, sent on change or undone. The editor shows them read-only (phase 6).

### Vocabularies

The generator plans with **generic terms only**. Everything a player or Claude would call by name
comes from the world's vocabulary.

| Generic (in `vox-core`, fixed) | From the vocabulary (per world, data) |
| --- | --- |
| A **group**: an anchor, members on rings, a spacing, a size class | Group types: `village`, `outpost`, `camp`, … with their sizes and which roles they hold |
| A **member** with a footprint range, a `Kind` (shape) and **needs** | Roles: `smithy`, `fabricator`, `water_trap`, … with descriptions and style notes |
| **Needs**, a closed list: `water`, `river`, `coast`, `flat`, `slope`, `high`, `low`, `biome_tag`, `near_anchor`, `near_road`, `min_group` | Which needs each role and group has, and how strongly |
| **Scores** from the planet map (`flow`, `is_river`, `coast_cells`, `temperature_dc`, `moisture`, height) | Liveable bands of temperature and moisture per group type |
| **Stock recipe** slot, expanded by `vox_graph::expand` | The recipe file for each role |
| **Intent text** handed to Claude | The role's `about` and `style` lines |

A vocabulary is one file, `vocabulary.json` in the world's folder beside `world.ron`
(`data/worlds/home/vocabulary.json`), named by `world.ron`. It can also arrive in a signed pack,
so a community world can bring its own vocabulary. One entry of the home planet's vocabulary:

```json
{
  "id": "home-v1",
  "groups": [
    { "id": "village", "kind": "village", "members": [6, 12], "needs": { "water": 3, "flat": 2 },
      "climate": { "temp_dc": [0, 260], "moisture": [250, 900] },
      "holds": [ { "role": "well", "count": 1 }, { "role": "smithy", "count": 1, "min_group": 6 },
                 { "role": "house", "fill": true } ] }
  ],
  "roles": [
    { "id": "smithy", "kind": "house",
      "size": { "min": [24, 16, 20], "max": [40, 28, 32] },
      "needs": { "near_road": 2 },
      "stock": "recipes/smithy.recipe.json",
      "about": "A forge and an anvil; where tools are made and mended.",
      "style": "Stone lower walls, timber above, a wide door to the road, a chimney." }
  ]
}
```

- **Generic enough.** The planner reads only `kind`, `size`, `needs`, `climate`, `members` and
  `holds`. `id`, `about` and `style` are passed through untouched: to the graph node (`role`), to
  the game (gameplay facts) and to Claude (intent). A new game needs a new file, not new code.
- **Tuned per world.** Every number a world might want different is in the vocabulary or in
  `planet.ron`. Two worlds with the same seed and different vocabularies get the same ground and
  different settlements.
- **Checked like any untrusted file.** Size caps (a vocabulary is at most 64 KiB, 32 group types,
  128 roles), ids are short snake_case, every `kind` must be a `vox_graph::Kind`, sizes must fit
  `MAX_SIDE` and `MAX_CONTAINER_SIDE`, needs come from the closed list, and every stock recipe
  must expand within its role's smallest footprint. A bad vocabulary is refused whole and the
  world starts with no sites, never half of them.
- **Versioned by content.** A vocabulary's identity is the BLAKE3 hash of its canonical form (as
  signed packs name files). A tile records the hash it was made with, so editing the vocabulary
  changes only tiles made afterwards (see *Storage and versions*).
- **Append, don't renumber.** Site ids hash the role's `id`, not its position, so adding a role
  moves nothing. Removing or renaming one is a new vocabulary.
- The graph node gains `role: Option<String>` (`#[serde(default)]`, so stored graphs still read).
  The world's node entity gains it when the editor needs it (`entity::Node::VERSION` 1 → 2, phase 6).
- The home planet's first vocabulary: `well`, `house`, `smithy`, `mill` (needs a river), `dock`
  (needs a coast), `shrine`, in hamlets, villages and towns. Every stock recipe uses only existing
  ops. Sizes are in blocks (0.25 m): a smithy of 24–40 × 20–32 blocks is 6–10 × 5–8 m.
- Without a vocabulary a planet has no sites, so every world opts in.

## Where sites go

Everything is integer arithmetic over the planet map, as in the rest of `planet`. Every number
below is a starting value, kept in `planet.ron` and clamped by `Params::sane`.

1. **Score each map cell** (at the default 200 × 200 tiles, one cell is one tile, 256 m):
   land, not ice cap; gentle slope (height difference to the 8 neighbours); fresh water close
   (`is_river`, or `flow` at least the river threshold in a neighbour) or the coast close
   (`coast_cells`); temperature and moisture inside a liveable band
   (`temperature_dc`, `moisture`).
   The weights of these come from each group type's `needs` and `climate`, so a desert vocabulary
   can prefer dry, hot cells and a river vocabulary the wettest.
2. **Pick groups** where a cell's score for some group type beats all 8 neighbours (a local
   maximum) and a hash of the cell is under `settlement_permille`. This spaces groups at least a
   tile apart without a search across the map, and any tile can work it out alone. The group type
   is the one that scored highest.
3. **Size it** within the type's `members` range from the score. On the home vocabulary: a hamlet
   (a well, 2–4 houses), a village (6–12 buildings, a smithy) or a town (a mill or a dock, more
   houses).
4. **Lay out inside the tile.** The plaza goes at the flattest point found by sampling `column`
   on a 16-block lattice inside the margin. Building slots go on rings round it, each footprint
   tested for flatness (at most 2 blocks between its lowest and highest corner columns). A slot
   that fails is skipped, so steep ground gives smaller settlements. Roles are handed out from the
   type's `holds` in the order written (counted roles first, honouring `min_group`, then `fill`),
   and each slot goes to the role whose `needs` it meets best.
5. **Keep clear of places.** No site within a place's footprint and blend margin. Hand-made places
   win.

Planning a tile samples a few hundred columns: well under a millisecond at about 70 ns each.

### Laying a building

- **Foundation:** from the building's floor down to the ground under each footprint column, filled
  with the role's foundation block (stone by default).
- **Clearance:** air from the floor up through the building's height inside the footprint, so a
  slope never cuts into a room. Unlike places, sites may clear: a carve box is what planet.md says
  a cellar would need.
- **Expansion:** `vox_graph::expand` of the recipe (stock or refined) with the site's seed.
- The lay step runs in the **same three paths that lay places today**: a tile's ground on open,
  borrowed chunks of a neighbour's ground, and far tiles. All three call one function, so the
  three views of a site can't differ. It runs after places.

## Storage and versions

- **Stock sites store nothing.** They are made again on every open, like the ground.
- **A tile records `sites::VERSION` and its vocabulary's hash**, as it records the planet's other
  versions. A tile made before sites existed records neither and gets no sites, so nobody's yard
  grows a smithy overnight. New tiles get the current pair. Changing the planner raises the
  version; editing the vocabulary changes its hash. Either way, old tiles keep what they record,
  so a world keeps every vocabulary its tiles name (they are small and content-addressed).
- **Edits win, as now.** A chunk is stored whole once edited, and a stored chunk replaces the
  generated one, site included. A player who knocks a hole in the smithy keeps the hole.
- **Refinements are stored per planet**, in the planet's own database (`<data>/atlas-<id>.db`,
  which already lists the tiles made), keyed by site id:
  `refinement(site, sites_version, detail, recipe, seed, recipe_hash, by, reviewed_by, at)`.
  A neighbour's borrowed chunks and far tiles must lay the same building, and a per-tile store
  would make them ask the neighbour.
- **When a refinement shows.** If none of the footprint's chunks are stored (unedited), the
  refined recipe replaces the stock one at the tile's next open, or straight away if no player
  can see the site. If any footprint chunk is stored, nothing changes by itself. The site's owner
  (or the world's editors) can apply it as an ordinary Build, which is undoable.
- **Far tiles.** `far::identity` gains the site version, the vocabulary hash and a hash of the refinements that touch
  the tile, so the far-tile cache never serves a stale building.
- **Size.** A recipe is at most 16 KiB (`MAX_RECIPE`); real ones are a few KB. Ten thousand
  refined buildings are tens of megabytes at most.

## Refinement by Claude

Claude never places blocks and never runs on a world server. It writes recipes, which are data,
through the `vox-forge` tools world-graph-and-art.md defines (`graph_summary`, `node_refine`,
`node_set_recipe`, `node_accept`, `library_search`).

1. **Choose what to refine.** `vox-forge refine --planet home` reads the tiles made and where
   players are (worlds already report presence to the directory once a minute). It picks stock
   sites in and next to busy tiles, nearest first, up to a budget per run.
2. **Reuse before asking.** If the library has an accepted recipe for the same vocabulary, role,
   size class and biome, the site takes it with its own seed. Most sites should never need a request.
3. **Give Claude the context.** The role's `about` and `style` from the vocabulary (the intent:
   Claude learns what a "fabricator" is from the world that defines it, not from the code), the
   marker (kind, role, footprint, seed), its settlement (size,
   the plaza, which way the road runs), the place (biome, temperature, moisture, slope, river or
   coast), the accepted neighbours in the same settlement (to keep one style), the allowed block
   names, the recipe JSON Schema generated from the Rust types, and the nearest library examples.
4. **Check the answer.** Parse with the caps (`MAX_RECIPE`, `deny_unknown_fields`), expand within
   `MAX_BUILD_CELLS` and the footprint, run `constraints::check` against the settlement, then the
   structure checks (doors reachable from the road side, nothing floating; to build: `vox-art`'s
   checks today are for props). Problems go back to Claude as structured reasons, at most three
   rounds, then the site stays stock and is logged.
5. **Render** a contact sheet with `vox-art::render` (no GPU) for the review page.
6. **Review.** A person accepts or rejects in `apps/forge`. An accepted recipe goes into the planet
   store and the library. Automatic acceptance is a later decision, per role, once that role's
   reviews show it is safe.

### Safety and cost

- **Claude's output is untrusted input.** It gets exactly the checks a player's Build gets, plus
  review. A recipe can't do anything the interpreter doesn't offer.
- **No model call on any game path.** A world never waits for Claude. If refinement stops, the
  world keeps its stock and accepted buildings.
- **The API key lives only in the refinery's environment file**, like the other secrets
  (`VOX_WORLD_SECRET` and the rest), never in the repository or in a world server.
- **Context is generated data**: no player-written text goes to the model in this design. If
  player text is ever added (a sign, a requested name), it goes as quoted data, never as
  instructions.
- **Spend is bounded** by the per-run budget, by library reuse, and by refining only near players.
  Which model to use stays a setting of the tool.

## Weather

### What is built today

- **The planet formula** (`vox-core::planet::sky`, behind `PlanetWeather`): climate, season, time
  of day, wind bands, moving highs and lows, rain, snow, storms and blizzards, as a deterministic
  function of map column and planet time. Nothing runs until something reads it.
- **The local simulation** (`vox-core::weather`): each planet tile's air on a grid of at most
  64 × 64 columns (`MAX_FORCED_SIDE`), pulled towards the formula's sky every 10 s, with open edges
  that take the formula's air. It drives fog, cloud, rain, snow on tops, wet ground, lightning and
  the wind that flames and water follow.
- **Catch-up** (`Weather::catch_up`): a tile that wakes walks from when it was saved to now in
  600-second steps, reading the sky on a coarse 4 × 4 grid, at most a week. A week takes about
  27 ms (planet.md).
- **The gap.** A running world steps its weather on every tick, every 0.5 s (`WEATHER_STEP`),
  whether anyone is there or not (`world.rs`, `Event::Tick`). `vox-host --keep` tiles (the landing
  tile, Limbo) and tiles inside their `--idle-stop` grace simulate air nobody is breathing. The
  measured cost is about 530 ms for 100 forced steps of a 32 × 10 × 32 grid (planet.md), about
  5 ms a step. At two steps a second that's around 1% of a core per tile: an estimate from that
  test, to measure on the host.

### Three modes, by presence

Each running tile's weather is in one of three modes:

| Mode | When | What runs | Cost |
| --- | --- | --- | --- |
| **Live** | At least one player is in the tile | The full local simulation, stepped every 0.5 s, keyframes every 15 s (`KEYFRAME_EVERY`) | About 1% of a core (estimate) |
| **Coarse** | The tile runs but has no players: kept, watched, or in its idle grace | Once a minute, `catch_up` from the last reading to now, then one keyframe | Far under the 27 ms a week costs |
| **Stopped** | The world isn't running | Nothing; it catches up on the next open, as now | None |

- **Presence means players, not watchers.** A watcher (the front page's live view) sees the
  Coarse field, which is always current to within a minute. Raising a watched tile to Live is a
  setting for later if the picture needs it.
- **Hysteresis.** A tile goes Coarse 60 s after its last player leaves, so walking out and back in
  doesn't flip it. Going Live first runs `catch_up` to now (milliseconds), then fine steps resume,
  so a player never arrives into stale air.
- **The block-state simulations follow.** Snow on tops (`snow.step`) and wet ground (`wet.step`)
  read the weather. In Coarse they run once a minute with the coarse field. Snow cover is caught
  up as on waking. Wet ground isn't caught up today (planet.md), so it holds still while Coarse:
  the same known gap, no new one.
- **Lightning** needs a Live tile. Strikes are rolled once a second of simulation time, and with
  nobody there to see a strike or the fire it lights, an empty tile gets none. This also means no
  fire starts unseen in an empty village.
- **Neighbours and the far field read the formula, not the simulation.** A player looking across
  a tile edge sees the neighbour's ground, but the weather around them is their own tile's. The far
  field's clouds don't read the sky yet (planet.md). Nothing about presence changes either.

Cost then scales with **occupied tiles, not the planet's size**. Simulating all 40,000 tiles of the
default 200 × 200 planet would be hundreds of cores by the estimate above. Fifty occupied tiles is
around half a core, and the rest of the planet is a function nobody pays for until it's read.

### Regimes: different simulations for different areas

A **regime** is how a tile's local weather is simulated. As with sites, the engine is generic and
the choice is data.

- **The engine has a closed, append-only list of models.** The first is `standard`, today's
  `vox-core::weather` physics. Later models are appended, never renumbered, and each must take the
  same forcing and keep the same open edges. Candidates are dust (dry, windy deserts), ash fall
  (the ash wastes biome) and sea spray (coasts and the dark sea). None is designed yet.
- **A regime is a model plus its numbers**: grid cell size and height (within `MAX_FORCED_SIDE`),
  step interval, how hard the forcing pulls, and which effects run (snow on tops, wet ground,
  lightning, lightning fires). Every number has a range and is clamped like `Params::sane`.
- **The world's vocabulary maps areas to regimes**, in a `weather` section:

```json
"weather": {
  "regimes": [
    { "id": "temperate", "model": "standard" },
    { "id": "alpine", "model": "standard", "step_s": 1.0, "effects": ["snow", "lightning"] },
    { "id": "still", "model": "standard", "step_s": 2.0, "effects": [] }
  ],
  "areas": [
    { "when": { "biome_tag": "mountain" }, "regime": "alpine" },
    { "when": { "group": "village" }, "regime": "temperate" },
    { "when": {}, "regime": "temperate" }
  ]
}
```

- **One regime per tile**, chosen deterministically: the first `areas` rule that matches the tile,
  read from the dominant biome over the same 4 × 4 coarse grid catch-up uses, and from whether a
  group of a given type stands in the tile. Rules are tried in order and the last one should match
  everything. A world without a `weather` section runs `standard` everywhere, which is today's
  behaviour.
- **Seams meet on the formula.** Neighbouring tiles may run different regimes because each
  tile's open edges already take the formula's air, so the formula is the common boundary. When
  neighbours start swapping edge columns over the link (`vox-7jh.2`, not built), they swap only
  between tiles of the same model and fall back to the formula across a regime change.
- **Hand-built worlds** keep their single periodic grid and climate, as now.
- **Clients follow the tile.** The tile's regime id goes in the settings the client already reads
  for the planet, so the client forces its keyframes with the same model. A client that doesn't
  know a model id keeps the keyframe's air unforced, as it already does for a grid that's too big.

### Weather and sites

- **Climatology from the formula.** When a tile is planned, `sites::plan` samples the formula at
  the tile's centre over one planet year: 12 months × 4 times of day, 48 reads. From those it keeps
  the mean temperature, the share of snow, the mean rain, the share of storms and the mean wind.
  It's deterministic, because the formula is.
- **New needs, appended to the closed list:** `snowy`, `wet`, `dry`, `windy`, `stormy`, each a band
  over that climatology. A vocabulary can then place a windmill where it is `windy`, or keep camps
  out of `stormy` cells.
- **Stock variants by climate.** A role may list variants (`{ "when": { "snowy": true }, "stock":
  "recipes/house-snow.recipe.json" }`), so the stock drawing already suits the place before any
  refinement.
- **Claude gets the climatology** with the marker's context, in words and numbers ("snow a third of
  the year, storms in summer, wind from the west"), so it can choose steep roofs, raised floors,
  shade or walls against the wind.
- **Buildings are blocks, so the weather already reaches them.** Snow settles on roofs, rain wets
  ground, icicles hang from snowy eaves, and lightning can strike the tallest top. Whether a
  generated building may catch fire from lightning is an open question below: generated
  settlements are not plots, so today's `may_burn` rule would let them burn.

### What changes in code

- `vox-server` `world.rs`, `Event::Tick`: step the weather (and lightning) only in Live; in Coarse,
  run `catch_up` once a minute and send a keyframe; switch on player join and leave, with the
  60-second hysteresis. This needs no sites and can ship first.
- `vox-core::weather`: a `Regime` (model id plus clamped numbers) taken by `with_grid` and the
  forcing, with `standard` matching today's numbers exactly, so existing tests and timings stand.
- The vocabulary's `weather` section, its checks, and the per-tile choice in `vox-core` (used by
  the server and the client).
- `sites::plan`: the climatology, the new needs, stock variants.

## Gameplay

The role belongs to `vox-core`, so the server knows it whether or not the art is refined:

- `planet::sites::at(tile)` and `nearest(role, from)` answer "where is the smithy" for the server,
  scripts (a future host API function) and, later, maps, quests or traders.
- Nothing in this note adds gameplay. It makes sure the fact exists, is the same everywhere and
  never depends on the art.

## Budgets (targets, to measure)

| What | Target |
| --- | --- |
| `sites::plan` for one tile | < 1 ms |
| Laying a tile's sites on open | < 20 ms (the open must stay inside planet.md's 50 ms wake budget) |
| Buildings per tile | at most 32 (plus their roads); a graph far under 4,096 nodes |
| `planet::column` | unchanged (about 70 ns): sites don't touch it |
| Weather, Live tile | about 1% of a core (estimate from planet.md's measured test; to measure) |
| Weather, Coarse tile | one `catch_up` a minute: well under 1 ms |
| Climatology for a tile's plan | 48 formula reads: well under 1 ms |
| Settlements on the default 200 × 200 planet | a few per hundred tiles, from `settlement_permille` |

## Testing

- **Goldens:** the sites of fixed seeds (ids, roles, footprints) hashed and checked natively and in
  wasm32, like `planet::golden`.
- **Agreement:** a site laid by a tile, by its neighbour's borrowed chunk and by a far tile gives
  the same blocks.
- **Generic:** two vocabularies on one seed give the same ground and different sites; a made-up
  vocabulary (no medieval words) plans and lays with no code change; a bad vocabulary is refused
  whole with every reason listed.
- **Rules:** no site inside a place or its blend, none within 32 m of a tile edge, none on ice cap
  or sea; every footprint passes `constraints::check`; containers have no recipe.
- **Versions:** a tile recorded without `sites::VERSION` gets no sites; one with version N keeps
  N's sites after the code moves to N + 1.
- **Edits:** a stored chunk wins over a stock or refined building.
- **Refinement:** recipes from the model that break each check fail with the expected reasons;
  nothing unreviewed reaches the planet store.
- **Weather modes:** a tile with no players makes no fine steps and no lightning; one coarse
  catch-up a minute keeps it within a minute of the formula; a joining player's first keyframe
  matches a tile that stayed Live (within a tolerance); the 60-second hysteresis holds.
- **Regimes:** `standard` gives bit-identical results to today's simulation; a regime change between
  two tiles shows no jump at the shared edge beyond what the formula has; an unknown model id is
  refused in the vocabulary and kept unforced on the client.
- **Pictures:** `planet_map` gains `sites.png` (settlements over the biome map) for review.

## Phases

Weather by presence (W1) needs nothing else here and is the first thing worth building: it saves
host time today.

- **W1. Weather by presence:** Live, Coarse and Stopped in `vox-server`, the hysteresis, lightning
  in Live only, tests. No change to the simulation itself.
- **W2. Regimes:** `Regime` in `vox-core::weather` with `standard`, the vocabulary's `weather`
  section, the per-tile choice, the client following it.
- **W3. Climate in sites:** the climatology, the new needs, stock variants, Claude's context
  (with phases 1 and 4 below).
- **W4. New models:** dust, ash fall, sea spray, each designed on its own when a world wants it.

Sites and refinement:

1. **Sites in `vox-core`:** `planet::sites` (needs, scoring, groups, layout), the vocabulary
   format and its checks, the home vocabulary, `sites::VERSION`, the new `planet.ron` numbers,
   goldens, `sites.png`, and a second made-up vocabulary in the tests.
2. **Stock buildings drawn:** stock recipes for the first roles, `role` on graph nodes,
   `MAX_CONTAINER_SIDE`, the lay step in the three paths, the tile's recorded version, `far::identity`.
3. **The planet store:** refinements in `atlas-<id>.db`, when a refinement shows, Build for edited
   footprints, the far-tile hash.
4. **`vox-forge refine` with Claude:** the tools, the context, the checks, the contact sheet, and a
   minimal review page.
5. **The library:** reuse by role, size and biome; the recipe embedder from world-graph-and-art.md.
6. **The editor:** markers shown read-only, the role on node entities, owners asking for a
   refinement of their plot's site.

## Open questions

- Does a watched tile (the front page) need Live weather to look right, or is Coarse enough?
- May lightning set a generated building on fire? Generated settlements aren't plots, so today
  `may_burn` allows it. Options: a vocabulary flag per role, a world setting, or treating site
  footprints like plots for strikes only.
- With `weather: Simulation` (planet.md's later global simulation), Coarse tiles would read the
  global field instead of the formula. The modes don't change.
- Settlement density and sizes: set by looking at `sites.png` on a few seeds, as biomes were.
- Is the closed list of needs enough? It grows by appending, like `Kind`. A need that only one
  game wants (near lava, under a cliff) is the test case.
- Should a vocabulary also name block substitutions (the stock smithy's "stone" as "sandstone" in a
  desert world), or is that the recipe's job?
- Roads between settlements cross tiles. Each tile can compute its share of a road
  deterministically, but the design is for later.
- Who may ask Claude to refine a public site: only the operator, a world's owner, or players
  through a moderated request (the same question world-graph-and-art.md leaves open)?
- Interiors: are a smithy's forge and anvil props inside the recipe, or props placed by the role?
  Props have no `use` behaviour yet (props.md).
- The `weather` op world-graph-and-art.md shows isn't built. Dressing-level refinements wait for it.
