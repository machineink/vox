# World generators

Status: steps 1 (the trait, the layer stack, the registry) and 2 (templates and dress) built; the rest is proposed.

Today one thing makes ground that is not stored: the planet (`vox-core::planet`, ADR 0008). Its
pipeline (columns, then settlements, then arches, then caves) is fixed inside
`planet/chunk.rs`. This document says how to make that a general, pluggable thing, so a world's
spec can name what makes it (a dungeon, a city, a flat plain, a place built from a template), and
how worlds carry their own rules.

## The shape

A **generator** is pure and deterministic: the same spec, tile, palette and chunk key give the same
blocks on every machine, in wasm too, with integer arithmetic only. It gives any chunk on demand
(random access), so the server and the edge's far view agree without talking. Only edits are
stored, as for the planet.

```text
trait Generator { name, version, layers(tile, palette, detail) -> Layers, paint(tile, key) -> Option<Chunk>, fill(world, ...) }
Layers = [base] + [structure ...] + [dress ...]   // run in that order for every chunk
trait Layer { kind, plan(&mut ColumnPlan), paint(key, &ColumnPlan, &mut Chunk) }
```

- **ColumnPlan** is what the layers learn once per chunk column (32 × 32 blocks) and share with
  every chunk of it: the ground's surface, the highest y any layer will use (`top`, so a fill
  makes no empty chunks above it), the [`Footprints`](../../crates/vox-core/src/generator/mod.rs)
  taken so far, and anything a layer keeps for its own paint step.
- **Footprints** are the columns the structure layers took, as half-open rectangles in map
  blocks. A dress layer reads them to leave a building alone; a second structure layer reads
  them to keep clear of the first.
- **Base** layers make the ground and read nothing. **Structure** layers set works on it and
  publish footprints. **Dress** layers come last: carving, scatter, wear. Layers of one kind
  keep the order they were given.
- **Detail** (`Full` or `Far`) lets a layer leave out what a far view cannot show (the planet
  skips caves deeper than 24 blocks).
- The registry (`generator::build(name, args)`) turns a name into a generator. `world.ron`'s
  optional `generator` field is the spec: `Planet { seed, size, version }`, `Flat { block, height }`,
  `Void`. No field means a hand-built world, as before.

The module is `vox_core::generator`, not `gen`: `gen` is a reserved word in Rust 2024.

### What step 1 changed

The planet's pipeline now runs through the stack, unchanged in output (a test compares every chunk
of several tiles, under generators 3 and 4, with the old path kept under `#[cfg(test)]`):

| Layer | Kind | Does |
| --- | --- | --- |
| `planet-ground` | base | the columns (settlement pads laid in) filled into blocks |
| `planet-settlements` | structure | stamps the buildings; publishes their footprints |
| `planet-arches` | dress | cuts the arch openings |
| `planet-caves` | dress | cuts the caves |

Step 2 removed the one coupling step 1 left: the ground layer no longer reads the settlements'
sites. A settlement now *claims* its footprint with a `Pad` ground policy, and the ground layer
shapes its columns from the claims (below).

`flat` (one block to a height) and `void` (nothing) are the two trivial generators. They exist for
tests and for builders' worlds.

## Templates

A **template** is a small level folder that a generator, or a builder, can set into a world:

```text
<name>.template/
  template.ron      palette by name, size, material slots, anchors, ground policy, surround
  zones/*.blocks    the blocks, as zstd zone blobs (the world format, `vox-format::zone`)
```

- **Palette by name.** Blocks are named, not numbered, so a template works in any world whose
  palette has the names (ids are looked up per world, as the planet does).
- **Material slots.** A template says "wall", "roof", "floor", not "oak": a slot is filled from the
  place's biome or the generator's theme (a city's stone town and its timber village share one
  building). A slot has a default block, so a template alone still builds.
- **Anchors.** Named points: doors, spawn points, where a road meets it, where a portal goes.
  Generators connect templates by anchors; the editor shows them.
- **Ground policy**, how the template meets the land: `pad` (cut a level pad, ease the ground to
  it, as settlements do), `terrace` (step with the slope), `stilts` (pillars to the ground), `ignore`
  (set it where it is, floating or buried: for space stations and caves).
- **Surround**, what is done with the ground round it: `clear` (nothing within the footprint),
  `thin` (remove the trees and scatter), `blend` (ease the ground over a distance).

Geometry is not JSON. Zone blobs are the project's own compact format (run-length encoded,
zstd-compressed, hash-addressed); `template.ron` holds only the small description.

## Generators planned

1. **Trait and layers** (built).
2. **Templates and dress** (built, see "Step 2 as built").
3. **Dungeon**: rooms, corridors and doors from a seed, drawn from templates for rooms and
   decoration; a footprint per room so dress layers do not cut into one. Deterministic per
   chunk by planning on a coarse grid (as the planet's sites are), so a chunk needs only the
   cells round it. The Crypt (`data/levels/dungeons/`) is the model of what it must make.
4. **City**: a street graph and lots from a seed, buildings from templates, districts as zones
   with different laws (below). Reads the planet's ground through the base layer's surface.
5. **Editor: save as template**: a builder selects a region and saves it as a template (the
   editor already has selection, undo and the page bridge); templates a world owner makes become
   templates the generators can place.

Each step is its own pull request and keeps every earlier golden test passing.

## Step 2 as built

- **Claims.** `Footprints` now holds `Claim`s: a footprint, an apron, a skirt (`blend`), a level, a
  `GroundPolicy` (`Pad`, `Terrace`, `Stilts`, `Ignore`) and a `SurroundMode` (`Clear`, `Thin`,
  `Blend`). Every layer's `claim` runs before any layer's `plan`, so the ground (planned first)
  shapes itself to the structures' claims. `Footprints::shape` is the one rule for the ground under
  a claim (a pad takes its level and is dry, a skirt eases out by smoothstep, a terrace in steps of 4);
  `allow` is the one rule for what a dress layer may put down (nothing in a footprint or apron, by
  mode in a skirt). The planet's settlement pads are claims, so the planet and a template share
  the path; the output is unchanged (the layered-against-direct tests still pass, with the
  settlements in the window).
- **Templates.** `vox_core::generator::Template` (checked on construction: sizes, anchors, slots,
  ids) with `TemplateSpec` (`template.ron`), anchors (door, road, corridor, spawn, with facing), tags,
  ground policy, surround and material slots. A `Placement` sets one down at a point under a `Transform`
  (a quarter-turn count and a mirror, picked from a seed: all eight equally); anchors and facings move
  with it, and slot swaps replace a slot's block. `vox-format::template` reads and writes the folder
  (`template.ron` and zone blobs) with the same caps and checks as a world folder.
- **Layers.** `TemplatePlacements` (structure) stamps templates, claims their footprints and
  skirts, and for `Stilts` fills pillars from the ground to the floor in the `stilt` slot's block.
  `Scatter` (dress) puts one block on open ground by a hash of the map position, scaled by `allow`.
  The planet has no vegetation pass in its blocks (its plants are drawn by the client from the
  biome), so `Scatter` is used with the flat plain only and the planet is untouched.
- **`place` generator.** `generator::build("place", ..)` (and `world.ron`'s `Place { template, seed,
  block, height, scatter, permille }`): a flat plain, one template at tile `[0, 0]`'s origin turned
  by the seed, scatter round it. `data/templates/shrine` is the sample, written by the builder in
  `vox-format`'s template tests (`VOX_BLESS=1 cargo test` rewrites it).
- **Not yet:** a planet as the base for `place` (the planet's tile frame needs the template's
  claims in map blocks: the layer already takes a frame, the generator does not choose a tile
  yet); the host reading a `Place` spec's template folder (`Generator::build` takes the template
  from the caller); the editor.

## Step 3 as built

![Four dungeons: two layouts, two seeds each. Green is the spawn, red the goal, paler tones are higher floors.](world-generators-dungeon.png)

- **`dungeon` generator.** `generator::Dungeon` (`world.ron`'s `Dungeon((..))`, `DungeonParams`): rooms and
  corridors cut from solid rock in one box of `size` blocks, only tile `[0, 0]` has content. Layouts:
  `Rooms` (dropped at random, a spanning tree plus a few loops) and `Bsp` (the area split, a room per
  leaf, neighbours joined). Rooms have floors up to six blocks apart; corridors are three wide and four high and
  ramp one block a step, so a player walks every floor.
- **Plan first, whole.** `dungeon::plan::plan` makes the rooms, corridors, floors and markers once and the
  chunks read it. The plan is **checked solvable** (a walk from the spawn to the goal, up one or down three
  a step, over the air the plan carves) and re-rolled from `seed + attempt` up to `attempts` times; a straight
  line of rooms is the last resort. Tests walk the real blocks too, for both layouts over many seeds.
- **Templates.** Rooms are drawn from template pools by tag (`<pool>_entrance`, `<pool>_room`, `<pool>_goal`,
  `TemplatePools::from_templates`). A template needs a `Corridor` or `Door` anchor; its anchors are the doorways,
  and the corridor leaves each one straight out for two blocks before turning. Without a pool, or with no usable
  template, the room is procedural. Corridor pieces are always procedural (the reserved `corridor` tag is not read).
- **Markers.** `Generator::markers(tile)` returns spawn, goal, loot, mob and light points
  (`generator::Marker`); `to_components` turns spawn and goal into the world's `Spawn` and `Objective`
  entities. The goal room gets an altar block.
- **Rules.** `Generator::rules()` is the rules zone the spec names (`rules: "crypt"`). Carried, not read
  until the rules step.
- **Per-party copies.** A copy is the same spec with another `seed`. The host derives it from the party
  (`mix(base_seed ^ party_id)`), so a party always gets its own layout and the same one on a return; that wiring
  is step 3b (below). `data/worlds/dungeons/generated` is the sample, beside the hand-built Crypt, which is unchanged.
- **Not yet (3b):** the host handing a spec its template pools from `data/templates` and its markers to the
  server as entities, the per-party seed, and the planet entrance.

## Step 3b as built

- **Generated worlds are made by the server.** A world folder whose `generator` is `Flat`, `Place`,
  `Void` or `Dungeon` is made on its first open: `Level::generate` runs the generator over the
  zones the folder holds and returns the entities its markers stand for (a dungeon's spawn at the
  entrance, its objective at the altar). The server skips its default spawn when a generator put one.
  A dungeon's bounds come from its size. Planets are unchanged.
- **Template pools.** `vox-host` reads every folder under `data/templates` once (`vox_format::template::load_pools`:
  a bad folder is logged and left out) and hands the pools to every world's `Config`. A `Place` spec names
  its template; a dungeon draws rooms by tag. `data/templates/crypt_hall` (tags `crypt_room`, `crypt_entrance`)
  and `crypt_vault` (`crypt_goal`, an altar) are built by `vox-format`'s template tests
  (`VOX_BLESS=1 cargo test` rewrites them), and the generated crypt now uses them.
- **One dungeon per party.** A raid instance of a generated dungeon is the spec with a seed mixed from the
  instance's id (`DungeonParams::for_instance`): a party's copy has its own layout, and the same one for as long as
  the instance lives. A party may open three copies an hour; the directory's `--instances-per-hour <n>` raises that for testing.
- **Templates on a planet.** `planet.ron`'s `sites` lists `(template, tile, at, seed)`; `Planet::set_sites`
  resolves them against the pools (a site that cannot stand, such as an unknown template, a footprint off its
  tile or ground under water, is refused with a line in the host's log) and the planet's layers stamp them with the same structure layer a
  flat `place` uses. The ground under a site is padded flat by its claim, at the height the planet has at its
  middle. A planet with no sites is byte-identical (the layered-against-direct tests still hold).
- **Not yet:** a planet-side entrance to a generated dungeon (a portal in a template), vegetation scatter on a
  planet, a site that crosses a tile edge, and corridor pieces from templates.

## Step 4 as built

![A grid, a radial and an organic town from one seed each. Yellow is the hall, blue shops, red houses, paler squares the plaza, white dots door fronts.](world-generators-city.png)

- **`city` generator.** `generator::City` (`world.ron`'s `City((..))`, `CityParams`): a flat plain with a town on it,
  centred on the origin of tile `[0, 0]`. The plan (`city::plan::plan`) is made once, whole, from integers only.
  *Roads* are a bitmap from one of three patterns: `Grid` (streets at a spacing, every third an avenue), `Radial` (rings
  crossed by six spokes) or `Organic` (the grid bent by smooth integer noise). A plaza is paved at the hub.
  *Blocks* are the road-free regions; *lots* are cut from them by halving, a free rectangle pulled out of
  what is left (curved streets), and the rest packed greedily; a lot needs a third of one side within three
  blocks of a road, and that side is its street.
- **Buildings.** A lot's role comes from where it is: the largest lot by the plaza is the `hall`, the ring round it
  `shop`s, the rest `house`s with an odd shop. A building is a template from the pool tagged `<pool>_<role>` (`town_house`,
  `town_shop`, `town_hall`) that has a `Door` or `Road` anchor which one of the eight transforms can turn to the street,
  and that fits; otherwise a procedural building is made to fit (`city::house`: floor, plank walls, log corners, windows,
  a gable roof; the theme's blocks are `CityParams` fields). It is set flush toward the street with a block of margin and slid
  along it until its door front is within three blocks of a road. `data/templates/town_cottage` is the sample house.
- **Layers.** `city_layers` gives the three layers that put a plan on any ground: `CityGround` (a `Pad` claim over the whole
  city at one level, so the ground is flat under it, and the paving at that level), `TemplatePlacements` (the buildings, each
  claiming its footprint) and `CityDress` (lamp posts at the plaza). The standalone generator puts them on a flat plain.
- **On a planet.** `planet.ron`'s `cities` lists `(tile, at, city)`; `Planet::set_sites` plans each against the pools, at the
  planet's height at the city's middle (refused when any corner or the middle is under water, or it leaves its tile), and the
  planet's layers add the same three. No cities, no change: Home's output is byte-identical.
- **Markers.** A spawn on the plaza, a `guard` at each side of it, a `shopkeeper` at each shop's door front and a `mayor` at the
  hall's: the hooks the rules step gives roles to. `lamp` markers are where the posts stand.
- **Sample.** `data/worlds/town` (a `Grid` town of 256 blocks, rules zone `city`), which the host makes on first open with the
  pools from `data/templates`; a dungeon-style instance of it takes a seed from its id.
- **Checks (tests).** Determinism, the roads one network, every lot inside the plan on road-free ground with a building that does not
  overlap another, door fronts near a road, and, on the real blocks, a walk from the plaza to every building's door cell in all three
  patterns and with a template pool.
- **Not yet:** the road pattern's choice by a vocabulary (the planet's settlement `Kind` roles stay hard-coded: switching Home's
  settlements to this planner would change Home's output, so it needs a generator version or a planet switch of its own), second storeys,
  walls and gates, rivers and bridges, trees on empty lots, an entrance from the planet to a standalone town.

## Step 5 as built

Rules are `vox_core::rules` (`rules/mod.rs`, the dials in `rules/dials.rs`): engine-free, integer-only, wasm-safe.

- **Verbs.** `Harm, Cast, Summon, Trade, Build, Break, Take, Enter, Fly, Speak` (the doc's `strike`, `emote` became `Harm`, `Speak`).
  `Rules::check(actor, verb, at)` answers for any actor, player or NPC, so a guard asks the same question a player does.
- **Laws.** `Law { verb, effect, except: [Who], hook }`; `Effect` is `Allow | Refuse | Warn | Fine | Flag | Eject`. `Allow` is explicit,
  so a market square can allow trade inside a town that refuses it. `Who` is `Role | Faction | Item | Owner | Editor`; a law an actor is
  excepted from does not apply to them and the next one is tried.
- **Zones.** `Zone { name, area: World | Rect | Box, owners, preset, laws }`. The narrowest zone holding the cell that has an
  applicable law for the verb decides (box, then rectangle, then world; a later zone beats an earlier of equal width); the world's
  default preset decides where no zone does; with nothing anywhere the verb is allowed. A zone's own laws come before its preset's.
- **Presets.** Five dials (`Lethality`, `Magic`, `Economy`, `Lawfulness`, `Building`) expand to laws (`Dials::laws`). Named: `sanctuary`,
  `city`, `market`, `crypt`, `wild`. (`tech level` from the plan is not a dial yet: nothing reads it.)
- **In the world spec.** `world.ron`'s optional `rules: Some((preset: .., zones: [..]))` (`WorldFile.rules`). When a world opens
  (`Level::world_rules`) the generator adds its `rules()` name as the default preset when the file names none, and its `zones(tile)`
  after the file's: the city emits its plaza as the `market` zone. A preset name that does not exist is an error at open.
- **On the server.** `WorldState.laws` is read at every start (only blocks are saved). `ToServer::Edit` asks it first, with `Build`
  (or `Break`, for air): a refusal is `Why::Outside` plus a `Notice` with the reason ("Building is not allowed in market"), so the wire
  protocol stays at 20. `Owner`/`Editor` exceptions use the player's account and editor role. The town refuses a stranger's edit on its
  plaza; the crypt refuses everyone but editors.
- **Not wired in step 5.** Only building and breaking were checked; "Step 5b as built" gates the other actions, applies the
  consequences and adds the Luau hook.
- **Checks (tests).** Presets expand, precedence by area and order, owner/editor/role/faction/item exceptions, the market inside the
  town, unknown presets, a JSON and RON round-trip, the sample town and crypt's rules, and the server refusing an edit with its reason.

## Step 6 as built

- **Save a selection as a template.** `ToServer::SaveTemplate { id, name, tags, ground, anchors }` (appended last; answered with
  `ToClient::TemplateSaved { id }` or `EntityRefused`) writes the sender's clipboard (their last `Copy`) as a template folder,
  `<templates-out>/<name>/template.ron` plus zone blobs, the same format the generators read (`vox_format::template`). Editors only
  (`NotYours` otherwise), and only where the host was given `vox-host --templates-out <dir>` (`Unavailable` otherwise: it writes files,
  so it is off by default). The name is lowercase letters, digits and `_` (it is a folder name; anything else is `Invalid`); an
  existing folder is never overwritten (`Blocked`); the folder is written beside the target and renamed in. Only the blocks used go in
  the template's palette; the surround is radius 2, `Thin`. A running host does not reread its pools: a saved template is used at its
  next start. No wire protocol bump (the messages are appended; 20 stays).
- **Generator preview.** `Level::preview_ppm(pools, step)` makes a generated world as a server would and draws it top-down (colour from the
  block's name, shaded by height) as a PPM; `cargo run -p vox-convert --example preview -- data/worlds/town out.ppm [step]` writes one.
  The editor page does not draw it yet: the client has no place for a picture of a world it is not in.
- **The page's side.** The editor bridge has a `SaveTemplate { name, tags, ground, anchors, ref }` command (`vox-world::editor::template`),
  sent whatever tool is held (it needs the clipboard, not a box) and refused to the page with `Nothing` when nothing was copied; the
  page hears `TemplateSaved { ref }` or an ordinary refusal under its `ref`.
- **Not yet:** a gizmo in the world for placing anchors, and slots (materials a placement may swap), are not saved (see "Editor additions as built").

## Step 5b as built

The rest of the rules model: every action that exists is gated, consequences are carried out, and a law can ask a script.

- **The gate.** `WorldState::laws_gate` (`bins/vox-server/src/world/laws.rs`) runs first in `message()`; a world with no laws pays one
  `is_empty` test (Home: none). Which message is which verb: `Edit` and `Fill` are `Build`, or `Break` when the block is air; `Paste` is
  `Build` over the clipboard's reach and `Stamp` at its origin only (a blueprint's size is not known to the gate); `Through` is `Enter`
  at where the player stands; `Voice` and `Talk` are `Speak`; damage (`hurt`) is `Harm`. A box is judged where it meets each zone
  (`Rules::check_box`), so a fill whose corners are outside but which reaches into a no-build zone is refused. Refusals are answered as
  that message is (`Refused { Outside }` for an edit, `EntityRefused { NotYours }` for a fill, paste or stamp, `DialogueEnd` for a
  talk, nothing for voice) and a `Notice` gives the reason, at most once in 1.5 s. The wire protocol is unchanged.
- **Consequences.** `Refuse` and `Eject` stop the message; `Eject` also puts the player back at the world's spawn. `Warn` is told. `Flag`
  and `Fine` are told and recorded in a per-player `Standing` (`vox_core::rules::Standing`: flags by name with a count, fines owed by
  currency, a reputation that falls 5 per flag and 1 per fine), kept in the world's `meta` table as `standing:<account>` (a guest's
  record lives in memory and goes with them). No currency is charged: the directory owns the world currencies, so a fine is owed
  until something collects it (`WorldState::standing_of` reads it).
- **Guards.** A player with a flag is wanted; while anyone in the world is, every live agent whose `params` give it the `guard` role has
  `hostile = true` on its blackboard (false again when no one is), which its behaviour tree reads like any sense. Agents take
  `{"roles": [..], "factions": [..], "items": [..]}` from their `params` (`Actor::from_params`), so an NPC is asked the same verbs
  with the same exceptions (`WorldState::agent_verdict`).
- **The Luau hook.** A law's `hook` names a world trigger (an ordinary one, with any watch; its function is `on_verb` by convention,
  whatever `func` it names). When that law decides a verb the world calls the trigger with `ev.kind == "verb"`, `ev.player` the actor
  and `ev.arg == "<verb>|<zone>"` (lowercase). The last `vox.verdict(kind, text, amount)` of the call says what follows (`allow`,
  `deny`, `warn`, `flag`, `fine`, `eject`) and replaces the law's effect. The call runs under the trigger's usual sandbox and
  instruction budget and a 3 ms CPU deadline, with the trigger's own authority; a missing, switched-off, failing, runaway or silent
  hook leaves the law's effect. `vox.rules.ask(verb, player)` returns the laws' effect and reason for a player where they stand, so a
  script that makes a spell or a shop can obey the world: this is how the verbs with no message of their own reach the laws.
- **Still not wired.** `Cast`, `Summon`, `Trade` and `Take` have no action in the game to gate (scripts reach them through
  `vox.rules.ask`); `Fly` has no state the server sees (a pose does not say whether it is flying); `Use` of a prop or working block is
  not a verb. `Stamp` is judged at its origin. `Law.hook` is looked up by trigger name each time (a linear scan of the world's triggers).
  Fines are not charged; a pardon has no message (`Standing::pardon` exists for a script or tool to call). Guards turn hostile but no
  stock guard brain or town agents ship: the town's `guard` markers are positions, not agents.

## Step 7 as built

Claude-drawn templates for the places a generator had to draw itself. The path is the refinement path of
[planet-graph.md](planet-graph.md) at the scale of one world, and none of it runs on a game path: a world with no answer keeps its stock
buildings.

1. **Ask.** `City::requests()` and `Dungeon::requests()` (`vox_core::generator::request`) list the buildings or rooms the generator made
   itself because no template in the pool fitted, as `TemplateRequest { generator, role, tag, size, anchors, count, about }`: one per tag
   and size, counted. The stock building's own size and door are the request's box and anchors, and the tag is the one the pool is
   searched by (`town_house`, `crypt_room`). `cargo run -p vox-convert --example requests -- data/worlds/town out.json` writes them.
2. **Draw.** A person or Claude answers a request with a world-scale recipe (typed building operations, `vox-art`, data only) whose
   size equals the request's box and whose materials are block names. `vox_graph::draw_template` expands it under the usual caps, refuses
   a recipe that builds nothing or fills another box, and checks the request's door, corridor and spawn anchors: their cell and the cell
   above must be air, so what is drawn can be walked into. Problems come back as sentences for another try (the three rounds of the
   planet design are the caller's loop). `template_from_cells` makes the checked `Template`. `--example draw -- requests.json <n>
   recipe.json palette.json out/<name>` writes the folder.
3. **Use.** Put the folder under `data/templates`; the host reads the pools at start, and the generator draws the template where it
   fits and asks for fewer. `bins/vox-convert/tests/draw_loop.rs` runs the loop end to end: a city with no templates, the most wanted
   request, a recipe, the template saved and read back, the next city using it.

- **Not built:** the model call itself (no API key or network belongs in this repository: `vox-forge`'s refine step owns that), the
  contact sheet and review page (`vox-art::render` can draw one from the saved template), any automatic acceptance, library reuse by role
  and size across worlds, and dungeon doorways (a drawn room brings its own `Corridor` anchors; the request has none to keep). A request
  asks for exactly the stock size, so a drawn building is used only on lots the same size.

## Step 8 as built

Home's villages move to the new planner, by a new planet generator version (the owner chose "switch Home via a new version" over
leaving Home on the old planner). Nothing a player already stands on changes.

1. **Generator 5.** `Params.generator` is now `3..=5`. Version 5 is **generator 3's ground with a new settlement planner**: the plate
   tectonics and winds that generator 4 turned on (`planet/tectonics.rs`, `winds.rs`) stay with generator 4 alone (their tests now read
   `generator == 4`, so 4 is byte-identical to what it was and 5 does not inherit them). `golden(7, [64, 32])` under 5 equals the pinned
   generator 3 values, seven hashes including the chunks (`village_tests::generator_5_without_settlements_is_generator_3`); the
   generator 3 and 4 pins and the layered-equals-direct tests are untouched and pass.
2. **Roles are data.** `Params.vocabulary` (`planet/settlements/villages.rs`, in `planet.ron`) holds the chances of a farmstead, of two
   or one cabins, and of two or one ruins (the old constants, as numbers), and a list of **places**: a name, a chance, an area, a road
   layout, a template pool, how far the ground may stray from flat (`spread`), and how near water it must be (`water`). Generator 5 reads
   them; 3 and 4 ignore them and keep the constants. They are hashed into the planet's identity only for generator 5. Defaults: a town
   (30 in a thousand, 352 by 320, organic streets, spread 28, water within 384 blocks) and a village (150, 192 by 192, grid, spread 20,
   water within 256).
3. **Placed by the land.** For each place a tile rolls its chance; a roll that hits tries twelve spots in hash order and keeps the one
   whose ground is dry (no water, no river, above the sea, not beach, ice, tundra, alpine or ash), flat within the role's spread of its
   median, and **nearest to water** (the sea, a lake or a river: 16 directions at growing radius). The spot keeps clear of the older
   sites' pads, of places and of legacy tiles, and stays 56 blocks inside the tile so one tile owns it. The city is the step 4
   generator (`City` plan, `CityGround`, the template placements and the lamps), padded to the median level and blended into the land
   over 24 blocks. Farmsteads, cabins, ruins and wells are the same planner as before, so what changes in a tile is the village or town,
   not the farm beside it.
4. **Lazily, from the host's pools.** `Planet::set_sites` keeps the template pools (`data/templates`, so Claude-drawn templates of step 7
   are used as soon as they are saved) and a village is planned the first time its tile is asked, cached per thread like the older sites.
   `Planet::villages_on(tile)` lists them for tools; plants and ground cover keep out of a village through `in_settlement`.
5. **Home** sets `generator: 5` and writes the vocabulary out in `data/worlds/home/planet.ron`. Orbit's picture of the ground below
   names generator 3 (the same ground), and `home_is_a_planet...` and `orbit_hangs_over...` in `vox-format` say so.

**What a player's edits see.** Chunks a player edited are stored whole and win over generation, so a village must never pad ground
under one. The older `settlement_skip` list is not enough: it was filled once when settlements shipped, so tiles made since then (with
players on them) are not in it. Generator 5 therefore has its own list, `Params.village_skip`, filled once from the tiles already made
the first time the host starts with generator 5 (`vox_host::load_village_skip`, the table `village_skip` in `atlas-<id>.db`, beside
`settlement_skip`, same rule: later starts only read it). A tile in `village_skip`, `settlement_skip` or `legacy` plans no village
(`village_tests::tiles_that_may_hold_edits_get_no_village`, `vox-host` `village_skip_is_filled_once_apart_from_the_settlement_list`). So
the ground under every stored edit is the ground it was built on, and **no stored edit is touched or deleted**. Villages appear only
on tiles nobody had made when the switch happened, and a tile made afterwards keeps the village it generated (it is not in the list,
which is read once). A list that cannot be read turns the villages off for the planet, with a warning, as the settlement list does; one
over 4,096 tiles does the same. Planting and ground cover keep out of a village (`in_settlement`), and the far field draws the pad
because it comes from the same chunk fill. The pictures [home-v5-before-after-75-55.png](home-v5-before-after-75-55.png)
and [home-v5-before-after-75-109.png](home-v5-before-after-75-109.png) show tiles `[75, 55]` and `[75, 109]` under generator 3 (left)
and 5 (right), drawn by `cargo run --release -p vox-core --example village_view -- <i> <j> out.ppm`: the same ground and the same
farmsteads and cabins, and a village on the flat ground by the river on the right. `... -- find` lists the villages the sample tiles
take (two in four hundred sampled tiles, 129 of them land, at the default chances; about 1.5 per cent of land tiles, so some hundreds
across Home).

- **Not built:** the village's rules zone (the city's `market` plaza zone and the `city` preset are produced by `City::zones`, which a
  planet does not ask for yet), villages' markers and NPC spawns, roles with their own recipes for cabins and ruins (their buildings are
  still `settlements::recipes`), and a vocabulary per biome (a place is refused in the same biomes for every role).

## Step 8b as built

Villages get law and people (follow-up to step 8; generator 5 only).

1. **Rules zones.** `Planet::village_zones(tile)` returns, for each village or town on a tile, a zone over its box with the role's
   `rules` preset (`"city"` by default) and a `market` zone over its plaza, in the tile's own blocks. The server adds them to the tile's
   laws on every open (`world/open.rs`), so the town's no-harm and the plaza's trade are in force where the houses are.
2. **People.** `agents/stock.rs` holds the stock files of a village (a guard, a shopkeeper, a mayor: defs, three behaviour trees, a walker
   profile, lines) because a generated place has no world folder. A tile with villages and no hand-made agent files opens with them; each
   village gets a mayor, a shopkeeper and `guards` guards (2 in a town, 1 in a village: a role field), once, marked in the world's meta
   (`village_agents:<x>:<z>`) so a person an editor removes stays removed. Their `params` carry `roles` and `factions`, so the laws' `guard`
   exception and the `hostile` key (step 5b) apply: a guard follows and challenges a wanted player. A tile that also has a hand-made place
   with agent files keeps those and gets no stock people.
3. **Per-biome vocabularies.** A role's `refuse` lists biome ids it is never set in (besides sea, beach, ice, tundra, alpine and ash). The
   ids are hashed into the planet's identity.
4. `Vocabulary` roles gained `refuse`, `rules` and `guards`; Home's `planet.ron` writes them out. The planner is unchanged, so the pin
   and the pictures are too.

- **Not built:** guards that harm and the per-role recipes for cabins and ruins (the dialogue is built: see "Village people as built").

## World rules

A world also says what is **allowed in it**: no magic, no violence, a marketplace here and not
there. Rules are part of the world spec, so they live in `world.ron`, per zone (a zone is a named
region: a box, a template's footprint, a city district, a whole world), and are checked in one
place on the server. The model, as John chose:

1. **Verbs are the primitive.** Everything a character can do that the world might care about is
   a *verb* with a name: `strike`, `cast`, `trade`, `take`, `build`, `break`, `enter`, `emote`.
   The server checks a verb once, at the point it accepts an action (the same place it already
   checks edits and moves: `vox-core::world`, `moves`, `edit`). Clients may grey a verb out, but
   only the server decides.
2. **Laws with consequences**, owned by whoever owns the zone (a world owner, a plot owner, a
   faction that holds a district). A law is `(zone, verb, rule, consequence)`: `deny`, `allow`,
   `allow_if(role/faction/item)`, with a consequence when broken: `refuse` (the action does not
   happen), `warn`, `fine(currency, n)`, `flag(wanted)`, `eject`. A law is data, checked against
   the verb and who is acting, so it needs no code.
3. **Setting presets** for authoring: a few named dials set many laws at once. *Lethality* (none,
   knockout, deadly), *magic* (none, rare, common, and which system), *tech level*, *economy*
   (none, barter, currency, marketplace), *lawfulness* (anarchy to strict). A preset expands to
   laws; the author can edit the laws after. Presets are the way to make a "no violence, no magic,
   market square" city in a few lines.
4. **Luau escape hatch.** For what verbs and laws cannot say, an `on_verb` hook in the
   scripting layer (`docs/design/scripting.md`) sees the verb, the actor and the zone and may
   allow, refuse or change the consequence. It runs under the VM's budgets, like any trigger.
   Most worlds never need it.

Rules are checked server-side only; the wire protocol grows a refusal reason for a verb the world
forbids, as edits already have. Rules live beside the generator spec in `world.ron` so a generated
world and a hand-built one carry them the same way, and a generator can *emit* zones with laws (a
city's market district, a dungeon's boss room) the same way it emits blocks.

Not decided yet: the verbs' full list; how factions are stored (the directory already has groups);
whether consequences like `fine` need the economy to exist first; how a preset is versioned when a
world is edited after expanding it.

## Village people as built

- **Dialogue.** The stock mayor, shopkeeper and guard each have a dialogue graph (`guard_talk`, `shop_talk`, `mayor_talk`, in
  `agents/stock.rs`, read by the same `vox_core::dialogue` grammar as a hand-made world's): a first greeting that sets `met`, a return
  greeting, a night line by the hour, and answers about the rules, the market and building. They say what the preset's laws say (the
  market on the plaza, build only where allowed, a warning first), but the words are authored, not read from the laws, so a world whose
  laws differ should bring its own people (a place with agent files of its own keeps those).
- **Not built, and why.** *Guards that harm:* an agent has no damage action, and the hard part is a decision, not code. The `city` and
  `village` presets forbid `harm` inside the town, so a guard's blow would be refused by the very law it enforces, unless a guard is
  allowed to harm a wanted player in a zone that forbids it. Whether a non-player may hurt a player at all (and how a death in town
  is handled) is for the owner to say; the guard follows, warns and, through the laws, fines and flags. *Per-role cabin and ruin
  recipes:* nobody lives in a cabin or a ruin, so no law, person or script reads a role there; the roles are the vocabulary's places
  (villages and towns), which have their own plans. A cabin and a ruin stay one recipe each until something needs them to differ.
## Editor additions as built

- **The page's Save as template form** (`apps/site/src/features/editor/SaveTemplate.tsx`) shows under the Box tool once something is
  copied: a name, tags (the pools it joins), how the ground meets it (pad, terrace, stilts, ignore) and anchors (name, kind: door,
  road end, corridor end or spawn, facing, and its block in the template's own coordinates, from the low corner). The page checks the
  same names the server does (`name_ok`: lower-case letters, digits and `_`, 1 to 32) and sends the bridge's `save_template`; the
  client answers `template_saved` with the page's ref, or a refusal that goes to the banner. The bridge's samples carry both
  (`editor.samples.json`, checked by the Rust and the page's tests).
- **Anchors by form, not by gizmo.** A 3D handle in the world for an anchor is a client-side tool of its own (picking, a ghost that
  follows the box, undo); the form takes the block coordinates, bounded by the copied box, which is what the command carries either way.
- **Saved templates reach worlds that start later.** A `vox-host` run with `--templates-out <dir>` reads that folder again each time a
  world starts (an idle-stopped world's first connection, a raid party's dungeon instance) and adds what it finds to the pools
  (`TemplatePools::merged`: a saved template replaces one of its name). A world already running keeps the pools it started with,
  since its generator holds them, and a planet's `sites` and villages are resolved once when the host starts, so those need a restart.
- **Not built, and why:** the **generator preview on the page**. `Level::preview_ppm` makes the picture on a machine that has the world
  folder and the pools; the page has no endpoint that returns one (the directory serves files, not generated worlds, and the
  host's worlds are behind the edge), so a preview is the `vox-convert` example's output until a host endpoint is added.
## City additions as built

`CityParams` gained four opt-in fields (all off by default, so a city and every generator-5 village
that does not ask is the same layers and blocks as before):

- `storeys` (1 or 2): a procedural building of two storeys has a floor slab over the first walls,
  a stairwell and four steps of `trim` climbing the north wall, a second row of windows, and the
  roof above. A hall stays one storey. A walk test climbs the stairs.
- `rampart` (0, or 3 to 8): a wall of the `floor` block round the city's edge, toothed on top, with
  a gate (open three blocks, a lintel above) wherever a road meets it and at the middle of each
  side. The walk-to-every-door test holds with a wall.
- `trees_permille` (0 to 300) and `leaf`: trees on the empty ground of lots (a `trim` trunk and a
  crown of `leaf`), on a four-block grid, two blocks clear of every building and off the road.
- Not built, and why: **rivers and bridges**. A river is the planet's (it is water the ground
  layer carves); a city on a plain has none, and a city on a planet pads its whole box flat, so a
  river through it needs the padding to leave the channel and the road plan to route round it,
  which is a planner change that moves every city. Left until a vocabulary asks for it.

## Planet entrances as built

- `planet.ron`'s `entrances` lists `(tile, at, dungeon | world, arrive, yaw)`. A tile that holds one
  puts a doorway on the ground there when it opens, once (the mark `entrance:<name>` is kept, so a
  doorway an editor removes stays removed). `dungeon` leads to the traveller's raid party's own copy
  of that dungeon (`Dest::Dungeon`: the directory makes the instance); `world` leads to a
  standalone world such as a generated town (`Dest::World`). One entrance is invalid if it names
  both or neither, or stands outside its tile; none is put on water. Not hashed into the planet's
  identity, so Home and every other planet is unchanged.
- Not built, and why: **vegetation scatter** under generator 5 (the client already draws plants
  from the biome; block scatter would double them and change every generator-5 tile for little);
  a **site across a tile edge** (a site is stamped by its own tile's layers, and a footprint on two
  tiles needs the neighbour to claim the same ground, which is the neighbour link's work: sites
  stay inside one tile); **corridor pieces from templates** (the dungeon's corridors are carved
  from the plan's graph; a template corridor needs the plan to route to its anchors, a larger
  change than a pool tag).

## Rules gaps as built

- **Flying** is judged by the server from poses (`vox_core::rules::FlyWatch`): 1.5 s airborne
  without a drop of 3 m is flight, and a fall restarts the run. Where the laws refuse `fly` the
  player is put back on the last ground they stood on (`Correct`); warn, flag and fine count once
  per stretch. No client flag is trusted.
- **Fines settle** through the script API: `vox.rules.owed` and `vox.rules.settle` (`Standing::pay`),
  which write the standing row and tell the player. The directory's currencies are not touched:
  no directory call for paying a fine exists yet.
- **Trade, take, cast, summon** have no inventory or magic system to hook, so the verbs are
  asked by scripts through `vox.rules.ask`; actions that do exist (build, break, enter, speak,
  fly) are checked by the server itself.

## Dungeon corridor pieces as built

A pool `<pool>_corridor` (for the Crypt, `crypt_corridor`) holds lengths of corridor: a template 5 wide (x), 5 or more high, 2 to 8 long (z),
its axis the middle column, its floor layer 0, and the core (x 1 to 3, y 1 to 4) all air (`dungeon::pieces::fits`; a template that breaks the
contract is ignored). Every straight, level run of a plan's corridor, less two cells at each end for the turns, is dressed from its start with
pieces (chosen by a hash of the seed, a shorter one ending the run), turned along the run. The plan is untouched, so solvability and markers
are as before, and a piece is laid only where none of its blocks falls in any air the plan carved. With no such pool the dungeon is exactly
what it was. Tests walk the real blocks from spawn to goal with pieces laid, in both layouts and twenty seeds.
## Guard harm as built

John decided: a town guard may harm a player who is **wanted** (any flag raised in the world's record), and nobody else, even where the zone forbids harm.

- The brain has a `strike` node (`{"strike": 2.5}`, a reach in blocks, 0.5 to 6) that fires the intent `Strike`; an agent strikes at most once
  every ten agent ticks. The stock guard strikes while it is hostile (someone is wanted) and follows them.
- The world lands a blow in `land_strikes`: it takes the nearest *wanted* player within reach, asks the laws as that agent (its roles, from its
  params) whether `harm` is allowed where the target stands, and only then takes one half-heart through the same damage path as any hurt
  (`hurt_now`: damage must be on in the world, never in a Limbo; a death goes the way any death goes). Nobody who is not wanted is a target.
- The law side: the harm refusal that `lethality: none` makes (the `sanctuary`, `city` and `market` presets, so the villages' and towns' too)
  now excepts the `guard` role, which is what opens the verb's gate for a guard; every other agent (shopkeeper, mayor, an animal) is refused
  as before, and players are too. A world that wants no guard to strike can write its own harm law (a zone's own laws are tried first).
- Tests: a guard hurts a wanted player in a town whose law refuses harm, does not hurt one who is not wanted beside them, does not reach
  past its reach, and a shopkeeper or mayor with the same blow is refused; the preset's exception is checked in `vox-core`.
## City rivers as built

`CityParams::river` (0 off, or 3 to 9 blocks) and `water` (a block): a river runs north to south across the city at a fifth of its width (a
fifth from the far side, by the seed), swaying with a smooth noise. Its cells (`CityPlan::river`) are water one block under the street's
level, the ground over them cleared; a road cell in the river is a bridge, its deck at street level over the water, so the roads stay one
network. Lots touching the river are dropped before buildings are drawn, so none stands in it. A river that would come within three blocks
of the plaza is not made (the hub is never wet). With `river` 0 the plan has none and the city is what it was. The earlier note that rivers
are not built stands only for rivers that come from the planet's ground: a city on a planet pads its box flat, and its river is this one.
## Sites across tile edges as built

A planet site's low corner must be in its tile, and its footprint may run on east and south into the next tiles (it must stay on the map: a
site does not wrap round the planet, and is at most a tile across). Each tile its footprint or its skirt reaches stamps the site from the
same placement moved by the tiles between (`Planet::sites_on`), and the ground claim is in map blocks with one level (the planet's ground
at the footprint's middle), so the tiles agree at their edges with no talk between them. A test stamps a slab over the east edge and finds
half its blocks in each tile. A site inside its tile whose skirt does not reach an edge is unchanged.

## Open questions

- A far (octree) view of a template-built world: templates must be placed in far tiles the same
  way as in full chunks. The planet does this by running the same layers at `Detail::Far`; the
  new layers must honour it.
- Where a generator's plan data is cached between chunks of a column across calls (the planet
  caches sites per thread); a generic cache may be needed once dungeons and cities plan on a grid.
- Wasm cost: a generator runs in the browser for the edge view; step 3 and 4 need a budget.

## Generator preview as built

`GET /w/<id>/preview.png?step=N` on `vox-host` (`bins/vox-host/src/preview.rs`) answers with a
top-down PNG of a generated world, made by `Level::preview_ppm` as a server would make it. The pools
include the templates editors have saved since the host started (`--templates-out` is read each time),
so a template saved a moment ago shows in the next picture. Only the seed is drawn: no player, no saved
edit, so the route is as public as the world's name and the edge passes it with the other `/w/` paths.

- A world with no generator, an instance, or an unknown name answers 404; a second picture asked for
  while one is being made answers 429 (one at a time, because a picture is the whole generator run).
- The PNG is stored (uncompressed) deflate: a few hundred kilobytes for a town at step 4, and no
  compressor dependency. `step` is clamped to 1..=64 by `preview_ppm`.
- The editor page shows it under World settings (`GeneratorPreview.tsx`): drawn when asked, not on
  every edit.
- Tests: `vox-host` `preview::tests` (CRC and PNG shape) and `tests/preview.rs` (the town answers a PNG,
  a plain world and an unknown one answer 404); the page's `GeneratorPreview.test.ts`.

## Generated Town in the world list as built

`town` (`data/worlds/town`, a City generator) is a listed world: `town@7787` in `deploy/docker/host.args`
(and `host.shard.args`, `vox-host.service`, `play-local.sh`, `shards.sh`) and `town=Generated Town=/w/7787/ws`
in the directory's args, so it shows in the world list the client and the launcher read. It starts on its
first visit and stops when idle like the other worlds. The generated crypt (`dungeon:generated`) is already
an instance template under `data/worlds/dungeons`; no doorway in a shipped world leads to it yet (a planet
`entrances` row in Home would change Home's ground, which is a design call, so none is added). The shrine
is a template placed by `sites`, not a world, so it has no list entry.

## Planet templates without a restart as built

A planet resolved its `sites`, `cities` and village pools once, when `vox-host` started, so a template an
editor saved afterwards (`--templates-out`) reached only worlds that started later (their pools are
merged at start). Now it reaches a planet's tiles too (`bins/vox-host/src/reload.rs`):

- At the start the planet is resolved against `data/templates` with the saved folder laid over it, so a
  restart picks up everything saved.
- Each planet keeps a `Reload`: the base pools, the saved folder and the planet as last resolved. When a
  tile starts (the first time, or after an idle stop) it asks for the planet; if a file in the saved
  folder changed (name, size or time, one level down), the planet is copied, `set_sites` runs again over
  the merged pools, and the new planet is kept for the next tile.
- A tile already running keeps the planet it started with until it next starts: changing the ground under
  players would also change chunks it has sent. A site whose template was unknown at the start (dropped
  with a warning) appears in tiles started after the save; stored edits still win over a stamped site.
- Needs `--templates-out`; without it nothing is saved and nothing reloads. Protocol and Home's
  output are unchanged.
- Test: `reload::tests::a_template_saved_after_the_start_is_in_the_planet_a_tile_reads_next` (the shrine
  saved after the start puts blocks in the site's tile; nothing changed returns the same planet).

## Home's doorway to the Generated Crypt as built

`data/worlds/home/planet.ron` has one `entrances` row: on the landing tile (39, 154) at (200, 40), 10 m
from the hand-built Crypt's gate at (200, 0), a doorway to `dungeon:generated`. It is the #259 mechanism, so
it is an entity put once when a tile opens (the mark `entrance:dungeon-generated-0`); no block is written, a
tile made before it keeps every stored edit, and a doorway an editor removes stays removed. Home's ground is
not changed (the planet's identity ignores entrances; the map seen from orbit has none).

A party's copy of a generated dungeon has a layout of its own, so no fixed `arrive` could be right. A
party's instance of a generated world now starts its travellers at its own spawn, where the generator put
the entrance (`WorldState::arrival`), and `spawn` (what respawns and joins without a ticket use) is that
point too; the row's `arrive` is a placeholder. The client is told with `ToClient::Arrived` before `Ready`
(`send_world`): until then it stands where the ticket said, which was outside the dungeon. A player who
comes back with a resume token stays where they were. Hand-built dungeons and every other world are as before.

With `open_top` the rock stands 6 blocks over the floors beside it (`OPEN_WALL`), not up to the plan's top:
from above, a taller near wall hid whoever stood behind it. It keeps that height as far as a running
jump reaches (`OPEN_RING`), and templates' walls are raised to it, so there is no way up onto the rock
(`level_the_generated_crypt_has_no_way_up_onto_the_rock` searches for one). The world is lit as a late afternoon
(`"sky": "earth", "time": 16.5`; a set time holds): at midnight, as the roofed Crypt is, nothing could be seen.

Tests: `home_has_a_doorway_to_the_generated_crypt_beside_the_crypt_gate` and, in
`a_generated_dungeon_world_is_made_with_its_spawn_and_objective`, the spawn and the arrival.
