# Biomes (built: map, ground, look, vegetation, painting, sound, rules)

Areas of a world that differ from each other: a meadow, a pine forest, dunes, a snowfield, a
swamp, ash wastes. A biome sets the ground, the plants on it, the air over it (sky, fog,
weather), what you hear, and a few rules for moving through it. Biomes come from two places: a
**biome map** generated from the world's seed, and **painted areas** a world's owner draws in the
editor over it (hand-built worlds such as the yard and the islands included).

Asked for on 2026-11-28: biomes in smaller regions of a world, from both sources, changing
ground and blocks, plants and props, sky, fog and weather, and sound and rules.

## Where we are

- Generated ground exists only for atlas tiles (`crates/vox-core/src/terrain.rs`): one recipe
  everywhere (stone, 1.5 m of dirt, grass; sand within half a metre of the sea), heights from
  three octaves of integer value noise on map-wide coordinates, so tiles agree along their
  edges. `vox-server` fills a tile with it on its first visit (`bins/vox-server/src/world.rs`).
- A world has one climate (`vox-core::weather::Climate`, from its settings' `"weather"`), one
  sky (`"sky"`) and one water look (`"water"`). The weather is simulated over a 256 m grid that
  repeats across the world (32 x 10 x 32 cells of 8 x 5 x 8 m), so it has no edges and no sense
  of place. The client already draws snow instead of rain where the air it samples is below
  0.5 °C (`vox-world::outdoors`).
- Hand-built worlds are level files (`data/levels/*.json`) plus edits; their settings are a
  world entity (`vox-core::entity::Settings`), edited live through the editor.
- Props: three are accepted (barrel, crate, stool; `data/props`). Trees are in the planned
  catalogue (`docs/design/props.md`: oak, pine with a snow variant) as fixed props, not built.
  `vox-art`'s recipes have no tree or scatter operation yet; `vox-graph` has a `Tree` node kind
  with nothing to build it. The islands' trees are written by hand in
  `tools/assets/build_islands.py`.
- Sound effects are a handful of real recordings (`assets/sounds`); no ambience.
- Players have no health yet (`docs/design/controls-and-hud.md` proposes it).
- [world-scaling.md](world-scaling.md) says each world has a generator with "biomes" among its
  parameters, without saying what they are. This document is that part.

## Design

### 1. A biome is data

`data/biomes.json`, shipped to clients like `data/blocks.json`, lists the biomes. Each has:

| Field | What it sets |
| --- | --- |
| `id`, `name` | `"tundra"`, "Tundra" |
| `ground` | top, under (and its depth in metres) and deep blocks, the shore block, by name from `blocks.json`: tundra is snow over gravel over stone; ash wastes are ash over basalt, with magma pockets |
| `shape` | how the height field is used: a base offset and a scale (in metres) on the shared noise, and roughness: dunes are low and rolling, the tundra flat, hills steep |
| `plants` | which species grow there (from `data/plants.json`, section 5) and how densely, per 100 m²: oaks, birches and ferns in the forest, cacti and dry shrubs in the desert, pines and nothing else in the tundra, reeds and drowned trees in the swamp |
| `climate` | offsets on the world's climate: temperature (°C), humidity, wind (a factor), ground wetness and how fast puddles dry |
| `look` | a tint for the fog and the sky, the ambient light's factor, the haze distance's factor |
| `sound` | an ambience loop (a real CC0 recording, by the hard constraints) and its loudness |
| `rules` | a walking speed factor on its ground (sand, deep snow, swamp water), later heat or cold |

The table is versioned by its BLAKE3 hash. A world's settings name the table version it was
made with, so changing a biome never changes a world that already exists without saying so (the
same rule as `relief::VERSION`).

First set: **meadow** (today's ground), **forest**, **desert**, **tundra**, **swamp**, **ash
wastes**, **island beach**, **sea** and **space**. Every ground block they need exists already
(`grass`, `dirt`, `stone`, `sand`, `gravel`, `snow`, `leaves`, `log`, `ash`, `basalt`,
`magma`, `water`, `crystal`, `lumen`).

- **Island beach**: pale sand rising out of shallow, clear water; palms, beach grass and
  driftwood; warm, bright and windy. The generator makes islands where the height field just
  breaks the sea, and a beach band along every shore.
- **Sea**: the seabed under deep water (the dark sea's world, and the atlas below `SEA`): sand and
  gravel with basalt stacks; kelp forests, coral and seagrass that grow up from the bottom. Its
  look applies when the camera is under water: short blue-green haze, light from above.
  Swimming rules come with it.
- **Space**: airless ground in orbit (`data/levels/orbit.json`) and on whatever floats there:
  grey cratered regolith, crystal spires and glowing bulbs (`crystal`, `lumen`); a black sky with
  stars and a hard, low sun; no weather at all, no sound but your own, and lighter gravity.

### 2. The generated biome map (vox-core)

A new module, `vox-core::biome`, next to `terrain`, with the same rules: integers and a fixed
hash only, map-wide coordinates, golden tests on native and wasm.

- **Two fields, one choice.** Temperature and moisture are slow integer value noise (lattice
  steps of 1 km and 256 m, domain-warped so borders wind instead of following the lattice). A
  small table picks the biome from the pair: cold and dry is tundra, hot and dry desert, hot and
  wet swamp, mild and wet forest, mild meadow; ash wastes are a rare third field's peaks. The
  sea and the beach come from the height, as today.
- **Cells.** The choice is made per **4 m cell** (16 blocks). Biomes come out about 150 to 800 m
  across: several to an atlas tile (256 m) and many to a 4 km region. "Smaller regions", in the
  request, is this scale. A parameter in the world's generator settings (`"biome_scale"`)
  stretches it.
- **Borders blend.** Height is worked out for each biome within 16 m of a column and mixed by
  distance (integer weights), so a dune field runs down into a meadow instead of stepping. Surface
  blocks change over a ragged 4 to 8 m band: a column's top is the near biome's or the far one's
  by a hash weighted with the distance.
- **API.** `biome::at(seed, table, x, z) -> BiomeId` and `biome::weights(seed, table, x, z) ->
  [(BiomeId, u16); 4]` (the near biomes and how much of each, for blending); `terrain::fill`
  takes the table and uses `ground` and `shape`.

### 3. Painted biomes (a world entity)

A new world entity component, `BiomePaint`: per zone (128 m), a 32 x 32 grid of 4 m cells, each
"as generated" or a biome id, stored run-length encoded. Painted cells override the map; a world
with no generator (the yard, the islands, the Void) has a default biome in its settings
(`"biome": "meadow"`) and paint over that.

- **Editing** goes through the editor's server-checked entity messages, as portals and props do
  (`docs/design/world-editor.md`): a brush (circle or rectangle, a biome) in Advanced mode for a
  world's owner and editors; in Basic mode a plot builder may paint inside their own plot only.
  The server checks the area, the id, and the size (at most one zone's grid per message), and
  undo works as for other entities.
- **Painting does not rewrite blocks.** It changes the air, plants, sound and rules at once. The
  ground changes only where it hasn't been generated yet; for ground that exists, an explicit
  "regrow ground" operation rewrites natural surface blocks (grass to sand, say, never placed
  blocks) inside the painted area, with undo. That operation belongs to the workshops' whole
  operations ([world-editor-workshops.md](world-editor-workshops.md)) and waits for them.
- **Streaming.** `BiomePaint` travels like other entities. A client works out a column's biome
  from the seed, the table and the paint it holds, the same way the server does.

### 4. Air, sky and weather

The simulation stays one air mass per world on its repeating grid for now. Biomes change what
it means where you stand:

- The client samples the air at the camera as it does today, then adds the blended biome
  offsets (temperature, humidity) before deciding rain or snow, fog density and haze distance.
  Snow therefore falls in the tundra while it rains in the meadow beside it. The server's
  keyframes don't change.
- Ground water dries at the biome's rate (deserts fast, swamps never quite).
- Fog colour, sky tint, ambient light and haze distance blend by the biome weights around the
  camera (nine samples 16 m apart), so walking across a border fades the look over 20 to 30 m.
- Regional weather proper (a storm over the swamp while the desert stays clear) needs an air
  grid that doesn't repeat and follows the players. That belongs with simulation in the octree
  (ADR 0001) and the 60 km worlds ([world-scaling.md](world-scaling.md)), not here.

### 5. Vegetation: grown, not placed

Trees and plants are **procedural**: every one is grown from its own seed by a species' rules,
so no two oaks are alike and nothing is stored but the world's seed.

**Species** are data, `data/plants.json`, which biomes refer to by id. A species has a form, its
size ranges, its blocks and where it will grow:

| Form | How it grows | Examples |
| --- | --- | --- |
| `broadleaf` | space colonisation (Runions et al. 2007): attraction points fill a crown envelope (sphere, ellipsoid, umbrella), branches grow towards them and thin out; the trunk tapers | oak, birch, acacia, drowned swamp trees |
| `conifer` | a straight trunk with whorls of branches every half metre or so, shorter towards the top, needles in a cone | pine, spruce, snow pine |
| `column` | a trunk with arms that bend upward | cactus |
| `snag` | a dead trunk with a few broken limbs, no leaves | the ash wastes' burnt trees |
| `shrub` | a low blob of leaves on short stems | bushes, dry scrub, berry bushes |
| `palm` | a ringed trunk curving up and over, a crown of drooping fronds, coconuts | palm |
| `kelp` | a stipe wandering up from the seabed with blades and floats | kelp |
| `coral` | short branching in one colour, knobbed tips | coral |
| `crystal` | spires leaning out from one root, lit along their edges | crystal spires (space) |
| `glow` | a curling stalk with a glowing bulb and beads | glow bulbs (space) |
| `cover` | small plants on the ground's surface, not blocks (below) | grass tufts, beach grass, seagrass, flowers, ferns, reeds |

Ranges (height, trunk width, crown size and shape, branch angle, lean) are picked per plant from
its seed, so a stand of one species varies. Plants take the biome's look too: snow on conifers in
the tundra, sparser crowns at the edges of a forest.

**Plants are drawn at 6.25 cm, a quarter of a block**, not in world blocks. At 0.25 m a branch
is as thick as a trunk and a crown is a lump (the prototype's comparison picture below shows the
same oak both ways). Crowns are also **sparse**: leaves grow in separate clumps round the twig
tips, about 40% filled, with sky between them, not a solid mass. A tree is 3 to 13 m tall and
20,000 to 70,000 voxels.

A plant is therefore not blocks in the chunk but an object: its species, seed and root, from
which the server and every client grow the same voxels. For walking and building it has a coarse
shape in blocks (the trunk and thick limbs are solid, the crown is not), and cutting it down
removes it (recorded as removed scatter, below). Placed blocks that overlap a crown hide the
leaves inside them. The renderer meshes each plant once (and could share meshes between plants
of one species and seed range later); far away a plant can fall back to its block-size version.

**Ground cover is not blocks.** Grass tufts, flowers and ferns are small (5 cm detail), so
they're drawn by the client: instanced little meshes on the tops of natural ground, by the
same seeded rules, fading out with distance, swaying with the weather's wind. They aren't
solid and aren't stored; building on a spot removes them by its own cover, and the server never
deals with them.

**The growing code** lives in `vox-art`, which is already deterministic, wasm-safe and has the
seeded generator (`rng`). The prototype is `vox_art::grow` (species built in, a list of voxels
out; only `+ - * /` and `sqrt`, so a seed grows the same plant on every target); the product
version reads `data/plants.json` and becomes recipe operations `grow` and `scatter`, appended to
the closed operation list as its rules require. The same code serves world generation, the editor (place a tree, regrow it with a new
seed) and the prop pipeline.

**Forests are not even.** A forest's density follows slow noise, so trees stand in groves with
clearings between them; young trees (30 to 60% grown, the same species' rules) come up at the
edges of groves where light reaches, ferns grow in the shade near the old trees, and grass and
flowers fill the open ground. Leaves grow as flattish pads in layers, in two tones per tree, with
the gaps between leaves in small lumps rather than single holes, so a crown reads as foliage
rather than as noise or a cauliflower.

**Placement** is a jittered grid, sparse by default: each 4 m cell may root one tree (16 to 30
in 100 m of forest edge, far fewer in the open), chosen by a hash of the seed
and the cell, with the species picked by the biome weights at that spot (so forests thin out
and mix at their borders) and the density from the biome. A cell roots nothing on water, steep
ground (a step of more than 2 blocks across the trunk) or placed blocks, and keeps a species'
minimum spacing from its neighbours. Because a crown can reach into neighbouring chunks and
atlas tiles, filling a chunk grows every tree rooted within the largest crown radius (10 m) of
it and keeps the part inside: the same trees on both sides of every edge.

**Storage.** Generated chunks are stored as they are today (an atlas tile is filled on its first
visit). When worlds store only edited chunks ([world-scaling.md](world-scaling.md)), trees cost
nothing until someone cuts one down. Painting a biome over existing ground doesn't grow or fell
trees there until "regrow ground".

### 6. Sound

One ambience loop per biome (wind over snow, insects and frogs, birds in the forest, dry wind),
crossfaded by the same blend weights as the look. Recordings must be real CC0 (hard
constraint); finding and checking them is its own task.

### 7. Rules

A walking speed factor per biome's ground (sand 0.9, deep snow 0.8, swamp water 0.75), and for
space a gravity factor (about a third: higher jumps, slower falls). They go in `vox-core`
(`body` and `moves`), so the client's prediction and the server's move checks agree (the
server's fall allowance has to know the gravity). Heat and cold that hurt, and running out of
air under the sea or in space, wait for health.

## Plan

Each phase ends playable and with pictures from the real client.

1. **Biome map and ground**: `data/biomes.json` (first set), `vox-core::biome` with golden
   tests, `terrain::fill` per biome with blended borders. A tool renders a biome map of an atlas
   as a PNG; screenshots of each biome and of borders from the client.
2. **Air and look**: the client blends fog, sky tint, ambient light and haze by biome and
   applies the climate offsets (rain or snow, fog) and drying rates.
3. **Painted biomes**: the `BiomePaint` entity, the server's checks, the editor's brush, a
   default biome for hand-built worlds.
4. **Vegetation**: `data/plants.json`; `grow` and `scatter` in `vox-art`
   with golden tests (the same tree on native and wasm); placement across chunk and tile
   edges; ground cover in the client. Contact sheets of each species (vox-art's render) and
   forests from the client.
5. **Sound**: sourcing the recordings, ambience crossfades.
6. **Rules**: speed factors in `vox-core`; heat and cold after health.

Later, not here: "regrow ground" (with workshops), regional weather (with ADR 0001 and the
world-scaling work).

## Prototype (2026-11-28)

`vox_art::grow` grows twenty species (oak, birch, autumn maple, acacia, swamp tree, pine, snow
pine, cactus, snag, shrub, grass tuft, flower, fern, palm, beach grass, kelp, coral, seagrass,
crystal spire, glow bulb) at 6.25 cm, young trees at part size, and places them on a jittered
grid with spacing. `cargo run --release -p vox-world --example vegetation_proof -- <dir>` draws
them with Bevy (sun, shadows, haze, each biome's own sky and air) into thirteen pictures: the
species, small plants, a forest (groves, young trees, ferns) from above and from the floor, one
oak at block size and at plant size, tundra, desert, ash wastes, swamp, an island beach, the sea
from above and under the water, and space. Not yet: collision, the editor, ground cover as instanced meshes (the prototype draws
grass as voxels), meshing that's fit for a whole world.

## As built (2026-11-28)

Phases 1, 2 and 4 are in, and the default biome for hand-built worlds:

- **The table** is `data/biomes.json`, compiled into `vox-core` (`biome::table`): nine biomes,
  meadow, forest, desert, tundra, swamp, ash wastes, island beach, sea and space. A biome's
  `plants` are trees per 100 m²; `cover` is read but not used yet.
- **The map** (`vox_core::biome`, `VERSION` 1): `land` picks from temperature and moisture
  fields (1 km and 256 m lattices, warped up to 48 m), with ash wastes where a third field
  peaks; swamps only where the land is within 6 m of the sea (flattening a hilltop to the
  water line would dig a pit). Over 40,000 columns of seed 7 it comes out about 38% forest,
  34% meadow, 11% tundra, 8% desert, 3% sea, 2% swamp, 2% ash wastes and 1% beach, in runs of
  tens to hundreds of metres.
  `at` adds the sea below the water and the beach within 0.75 m of it (but a swamp's shore
  stays swamp), and a ragged edge (each column looks up to 4 m
  off by a hash). `weights` blends over a 16 m grid, which `terrain::height` uses to shape
  the shared height field (`terrain::base_height`) by biome; land is never sunk below the sea,
  so coasts don't move. `terrain::fill` takes each column's ground from its biome.
- **Sources**: an atlas tile's settings carry `"biomes": {"seed", "origin", "version"}`; a
  hand-built world names one (`"biome"`): islands are the beach, orbit is space, the sea is
  the sea, the yard is a meadow; the Void has none. The client keeps it as
  `WorldClient::biome_source`.
- **The client's look** (`vox_world::biomes`): nine samples round the camera, 16 m apart, eased
  in at 1.2 a second; it multiplies the sky's colours, the haze's colour and distance, and the
  sunlight, and shifts the air you stand in (`WorldClient::air`: colder, wetter or drier,
  with less rain where it's dry), so snow falls in the tundra while it rains next door. Under
  water (any world) the haze turns a short blue-green. Sea plants need water over them (kelp
  5 m, coral and seagrass 1 m).
- **Vegetation** (`vox_world::plants`): on generated ground only (a hand-built world's grass
  is someone's lawn), `biome::plant` roots at most one tree or shrub in a 4 m cell by a hash of
  the world's seed, the species by the biome's densities. The client grows four variants of each species
  (`vox_art::grow`) and turns each plant by its seed; plants within 18 m are drawn at 6.25 cm,
  out to 64 m (40 m in the browser) at block size, none beyond, two meshes built a frame. A
  plant roots on its biome's natural top block only, so a placed block, water or air stops
  it.

Pictures from the real client on a seed-7 atlas (`vox-host --atlas earth=100x100@7`), in
[biomes/](biomes/): [forest from above](biomes/forest-above.jpg), [the forest floor](biomes/forest-floor.jpg),
[meadow](biomes/meadow.jpg), [desert](biomes/desert.jpg), [tundra](biomes/tundra.jpg),
[swamp](biomes/swamp.jpg), [ash wastes](biomes/ash-wastes.jpg), [island beach](biomes/beach.jpg),
[the sea from above](biomes/sea-above.jpg) and [under the sea](biomes/under-the-sea.jpg).

**Rules** (phase 6): `biome::rules` gives a walking speed factor on a biome's natural ground
(desert sand and the beach 0.9, tundra snow 0.8, swamp mud 0.75; a road through the desert is
walked at full speed) and a gravity factor (space 0.35, so a jump, which leaves the ground as
fast anywhere, goes about three times as high and comes down slowly). The client applies them
(`WorldClient::biome_rules`); the server's move checks need nothing new, since both only ever
make you slower than the speeds they budget for, and the factors are clamped so data can't
make anyone faster.

**Sound** (phase 5, `vox_world::ambience`): each biome names a loop (`sound` in
`data/biomes.json`): crickets in the meadow, birds in the forest, wind over the desert and
tundra, frogs in the swamp, a fire's crackle in the ash wastes, waves at the beach and sea,
silence in space. They are real CC0 recordings from ESC-50, made into seamless loops and
levelled (credits in `assets/sounds/README.md`). The nine samples that blend the look weigh
the sounds, and each loop fades towards its weight; under water everything but the waves is
muffled. They're WAV, read by `vox_voice::wav` into an asset Bevy's audio plays (it decodes
only Ogg as built), on the desktop and in the browser.

**Painted biomes** (phase 3): a painted biome is an entity, `entity::BiomePaint`: a rectangle
of 4 m cells (corner and size, each side 1 to 64 cells) and a biome id, rather than the
per-zone grid sketched above, so placing, changing, moving, removing and undoing come from the
entity machinery as they are. Where paintings overlap the newest wins
(`biome::Lookup::painted`). The server's rules are the entities': owners and editors paint
(Advanced), builders don't; the middle must be in reach, measured on the ground plane at the
editor's height. Painting changes the look, the weather where you stand, the sounds, the rules
and the plants there, never blocks; plants grow in a painted area of a hand-built world too
(painting a forest is saying where trees go). The editor draws each one as an outline in its
biome's colour, and its page has a Paint biome form and an inspector
(`apps/site/src/features/editor/BiomePaint.tsx`). A level may list them too
(`world.painted_biomes`). [Before and after](biomes/yard-painted-forest.jpg): the yard, and
the yard with a 12 m forest painted in its corner.

**Regrow ground** (`vox_core::terrain::regrow`): painting never rewrites blocks by itself, so
a desert painted over a lawn kept its grass, and its cacti, which root only on the biome's own
ground, never came. The painting's inspector now has a **Regrow ground** button. It sends the
editor's ordinary `build` of the painting (no new message: `ToServer::Build` of a `BiomePaint`
entity regrows instead of expanding a recipe). The server checks it as it checks a node's Build:
editors only, the painting's middle in reach, one build per ten seconds. In every column the
painting covers, the top block, if it is natural ground (any biome's `ground.top` or
`ground.under`), becomes one of the painted biome's top blocks. Each column picks by the hash
`terrain::fill` uses, with an atlas tile's seed and place, so a regrown tile matches what
generation would have made. Placed blocks, water, empty columns and other people's plots are
left as they are; only the surface changes. It is applied as a build (a batch a tick, every
block an ordinary edit everyone sees) and undone like one. At most 16 × 16 cells (64 m a side,
`MAX_REGROW_COLUMNS`) go at once; bigger paintings are refused as too big. The client now looks
at the ground under shown plants again, a few each frame in turn, so a plant whose ground is
dug out, built over or regrown goes, and the cell is tried again: after a regrow the new
biome's plants come in within seconds.

### Plant collision (recommended, not built)

Today you walk through every plant: only the client grows them. What should stop you, and how:

- **Solid:** trunks and thick limbs (wood, cactus), up to head height. That is what you'd walk
  into, and it makes a forest something to find a way through.
- **Not solid:** leaves, grass, flowers, ferns, seagrass, kelp and coral. Blocking on these
  snags the player on things they can't see the edge of, and ground cover is everywhere. They
  may bend away from you in the shader instead. Dense cover can slow you slightly, client
  only, as a biome's walking speed is (it only slows, so the server's move checks need nothing).
- **At block size, not voxel size:** the solid part of a plant is reduced to 0.25 m block cells
  (a cell is solid when about a quarter of its 4 × 4 × 4 voxels are wood). Collision at
  6.25 cm would be 64 times the cells and would catch on single voxels, and the body already
  moves on the block grid.
- **The same cells on both sides:** the server checks moves (`vox_core::moves`) and the client
  predicts them (`vox_core::body`), so both must stop you at the same trunk. Both can derive the
  cells without sending them. Placement is `biome::plant`, a hash. The root is the top block of
  the column, which both have. The shape is `vox_art::grow`, which uses only exactly rounded
  float operations so a seed grows the same plant natively and in wasm. The cells join the
  blocked test next to the props', `body::with_props(blocks, &occupancy)`, as a per-zone
  `Occupancy` of plant cells. They are recomputed for a zone when an edit there changes a
  root, as props are by the cells a build changes.
- **Cost:** at most one plant per 4 m cell, a handful of trunk cells each; the server grows only
  the zones players are in, once, and keeps the cells. Growing is the expensive part, so the
  solid cells could come from the plant's trunk alone (its first rods, before the crown) rather
  than the whole grown shape.
- **Hand-built worlds:** a painted area's plants are seeded from the world's name, which the
  server knows, so painted forests collide too.
- **Later, removal records:** felling a tree or clearing grass needs a per-zone list of removed
  plant cells, kept with the zone and sent with its chunks, so both sides skip them.

Order: trunk cells in `vox-core` used by prediction and the server's move checks (with a test
that both sides get the same cells for a tile), then bending cover, then removal records.

Not yet: plant collision (above), ground cover as its own pass (grass, flowers, ferns), and the
server knowing about plants at all.

## Open questions

- Biome size: 150 to 800 m is a guess; it should be tuned against the screenshots of phase 1.
- Whether ground cover should also exist in the browser, or desktop only at first.
- Whether the first set is right, and whether any biome should be rare and special (crystal
  fields, using `crystal` and `lumen`).
- Whether plot builders may paint biomes at all, or only owners and editors.
- Whether painting should also regrow automatically (today it's the editor's explicit Regrow
  ground, so painting stays undoable without touching blocks), and whether regrow should also
  rewrite the `under` layer (a dug hole in a regrown desert still shows dirt).
