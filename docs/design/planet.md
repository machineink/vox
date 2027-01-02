# Design: the planet, Limbo, and worlds as files (built)

Status: **built**, 2026-12-02 (proposed and built the same day; the *As built* notes in each
section say what settled). Decision: [ADR 0008](../decisions/0008-the-planet-and-limbo.md).
Epic: `vox-pln` (see *Beads*).

Related: [world-network.md](world-network.md) (the atlas), [world-scaling.md](world-scaling.md)
(generated terrain, stored edits, weather in two layers), [world-format.md](world-format.md)
(levels as files), [biomes.md](biomes.md), [far-field-octree.md](far-field-octree.md),
[ADR 0004](../decisions/0004-seamless-transitions.md) (the fall), [ADR 0005](../decisions/0005-traversing-servers.md)
(the border margin), [procgen.md](procgen.md) (landforms, caves, rivers, lakes, plants and wildlife on
this generator), [planet-graph.md](planet-graph.md) (proposed: sites and roles on the planet).

## Summary

The yard becomes `home`, a planet made of generated 256 m tiles that wraps east to west. You see
across tile edges, weather with seasons and storms runs over it, and you fall onto it from the
station. The Void becomes Limbo, the white place where you wait before you spawn. Worlds are
described in RON with binary blocks instead of JSON.

## Decisions

| Question | Decision |
| --- | --- |
| Which world | The yard becomes the planet `home`; the hand-built yard is its first place. |
| Size | A setting. First release 200 × 200 tiles (51.2 km); raised later. |
| Shape | Wraps east to west; ice caps end it north and south. |
| Height | About 500 m of relief in the first release, a tall sky over the landing tile. |
| Edge view | Generated ground across edges, plus edits within 32 m of an edge. |
| Weather | Planet weather as a function (seasons, storms); local simulation per tile; a global simulation later. |
| Format | RON world files, binary blocks; JSON loader kept until converted. |
| The Void | Renamed Limbo: endless white, the place before (re)spawning. |
| Sea | Stays a hand-built world, reached from the station. |
| Station | Fixed above the yard. |

## Coordinates

- A tile is 1,024 blocks (256 m), as now (`terrain::TILE`, `octree::TILE_BLOCKS`). Tile `(i, j)`'s
  block `(x, z)` is map block `(i * TILE + x, j * TILE + z)`, with `x, z` in `-512..512`.
- **Wrap:** map x is taken modulo the circumference `C = width * TILE`. Every noise layer is made
  periodic by taking its lattice index modulo `C / step`, so `C` must be a multiple of the
  largest lattice step (the planet map's cell). The east edge of the last column of tiles leads
  to the first.
- **Poles:** the first and last rows of tiles are ice caps; their outer edges stay closed, as an
  atlas edge off the map is today.
- **Latitude** for climate and sun: `lat = (z_map / (height * TILE) - 0.5) * 180°` on a 2:1 map,
  scaled for a square one (a setting: the map covers a band of latitudes, not necessarily the
  whole globe).
- Map coordinates fit `i32` blocks up to a circumference of 2.1 billion blocks (536,000 km);
  noise works in `i64` as now.
- **The two grids:** an atlas tile spans `-512..512`, far tiles are aligned on multiples of
  1,024, so a tile covers parts of four far tiles. Generation doesn't care. If neighbours' far
  tiles are ever forwarded byte for byte, align the far grid for planet worlds first (decide
  before the planet's first release; recorded as an open question).

## The generator

All in `vox-core` (wasm-safe, no engine), integers only, with golden tests natively and on
wasm. The plan below was written first; where it differs from the code, *As built (vox-pln.3)*
is what was made (grid size, local octaves, the generator's place in `planet`, not `terrain`).

### Layers

1. **Planet map** (`vox-core::planet`), built once per (seed, version, size) and cached
   (`OnceLock` per key on the server; the client builds it lazily for the orbit view):
   - a grid of cells a few km across (for 51.2 km, 128 × 128 cells of 400 m; for larger
     planets, cells grow so the grid stays about 4,096 × 2,048 or smaller);
   - **continents:** very low-frequency warped noise, thresholded to a land fraction from
     `planet.ron`;
   - **mountains:** ridges along the borders of cellular (Voronoi) cells standing for plates,
     height from the plates' assigned motion;
   - **erosion:** a fixed number of integer hydraulic-erosion passes on the grid only;
   - **rivers:** flow directions and accumulation on the eroded grid; cells past a threshold
     are river courses;
   - **climate base:** temperature from latitude and height; moisture from distance to the sea
     along the prevailing wind, reduced behind ridges.
2. **Regional:** the planet map interpolated smoothly to blocks, plus hills and valleys tens of
   km across; river channels cut along the courses, so they line up across tiles.
3. **Local:** today's `base_height` octaves (256 m, 64 m, 16 m) added on top, then the biome
   shaping (`biome::shape`, blended on the 16 m grid as now), then ground relief (shader).
4. **Biomes:** chosen from temperature, moisture, height and distance to the coast. New in
   `data/biomes.json`: mountain (stone, gravel), alpine (snow over stone, low pines), ice cap,
   jungle, savanna, deep ocean. Plants as now (`biome::plant`, `vox-art::grow`).
5. **Blocks:** `terrain::chunk(gen, key) -> Chunk` makes one chunk; `terrain::fill` becomes a
   loop over chunks, and a test holds them equal. Chunks wholly below `surface - depth` are
   stone and made only when asked for (someone digging).

### Places

A place is a hand-made piece set into the ground. *As built (vox-pln.4):* `world.ron` lists its
places as `(name, world, tile, at, y, floor, blend, biome)`: `world` names another world folder
(`data/worlds/yard`) whose blocks and doorways are laid over tile `tile` with their own origin
at `at` (x, z in the tile's blocks) and `y`; `floor` is the top of the place's own ground in its
coordinates (the yard's grass, -1), and the generated ground inside the footprint (the place's
chunk extent) is flattened to `y + floor`, easing back to the hills over `blend` blocks (a
square margin). Without `y` the floor is set on the natural ground at the origin; home names
`y` for both its places so doorways elsewhere can give arrival points in the tile's blocks. The
tile that holds a place lays its blocks (`Level::overlay`) and its doorways and objective
(moved by `at`) when it is first made, and spawns players on the first place's floor. A place's air is not carved: a place lays its blocks over the ground and cannot dig
into it (a cellar would need a carve box later).

*As built for Lanternford (0.10.1, ADR 0008 amendment):* home's first place is `lanternford`
(`data/worlds/lanternford`, made by `tools/assets/build_city.py`), a walled city 4080 blocks across
centred on the landing tile's origin. A place may be wider than its tile: every tile its footprint
reaches lays its part, over its own ground, its borrowed chunks and its far tiles, and takes the
place's agent files. Each entity (doorway, waypoint, box trigger, placed agent) is held by the tile it
stands on. A tile keeps a line naming the places that reach it (`meta` `places`); when it changes,
the tile drops the edits stored under them and its old places' entities, and lays the new ones.

*Agents (vox-agt.26):* a place's agent files (its folder's `agents/`) are its tile's, merged when
several places share a tile (the same file twice counts once; two different files at one path are
logged and the tile runs no agents). Its placed agents move onto the tile with it, once: a tile
made after the place had agents takes them in its seed, and an older tile has them put at its next
open. The meta row `place_agents:<place>` records that, so an agent an editor removes is not put
back. A place with no agents gets no mark. The mark does not count: an agent added to a place
already marked does not reach that tile. The yard's villager came to the landing tile this way.

### Versions and tuning

- `planet.ron` holds the numbers (land fraction, mountain height, erosion passes, river
  threshold, climate bands, tilt, storm frequency and strength).
- `planet::VERSION` (2: raised when the look was tuned), `biome::VERSION` (1: the v2 rules live in `planet`, and the appended
  biomes change nothing for atlases) and `relief::VERSION` pin the code.
  A tile's settings record the versions it was made with; a tile made by an older version keeps
  its stored edits but its unbuilt ground follows the version it records.
- Tooling: `cargo run --release -p vox-core --example planet_map -- --seed 7 --out /tmp/planet`
  writes `height.png`, `biomes.png`, `climate.png` and `moisture.png` for review. Tests hold the
  land fraction (within 3 %), a lower bound on the highest peak, and that every v2 biome appears
  (`every_biome_v2_can_choose_appears`, ignored by default: 30 million columns, run in release);
  biome shares are reviewed on the images, not tested.

### As built (vox-pln.3)

`crates/vox-core/src/planet/`: `mod.rs` (`Params`, `Planet::new`, the grid, periodic noise,
continents), `map.rs` (plates, ridges, priority-flood erosion, rivers), `climate.rs`
(temperature, moisture, coast distance), `ground.rs` (`Planet::column`: height, water, biome,
river, ice), `chunk.rs` (`Planet::chunk`, `Planet::fill`). What settled:

- **Grid:** a cell is `k` tiles, `k = ceil(max side / 2048)`, which must divide both sides; a
  200 × 200 planet is 200 × 200 cells of 256 m. Built in about 40 ms natively (release, on the
  developer's machine; `planet_map` prints it).
- **Continents:** four octaves at W/4 to W/32 over a domain warp of W/16, thresholded at the
  land share. The ice caps are not lowered: they are laid over the end rows (land or sea) by
  the ground layer, with snow on the water's top block where it is sea.
- **Ranges:** ridges along plate borders whose plates close in (relative motion divided by the
  centres' distance), the border wiggled and the strength varied by noise (peaks and passes),
  plus low plateaus on land. At default `mountain_m` the highest map cell was 236-381 m on seeds 7
  and 11 at 200 × 200 (printed by the tuning run, not tested; the test asserts at least about
  225 m, and `column` clamps at 510 m).
- **Rivers:** routing heights get a 0-2 block jitter so flats don't drain in straight parallel
  lines; a river is a cell with flow of 60 cells or more (`river_cells`). At block scale a river
  is a channel from cell centre to downstream centre whose surface is the map's smooth height
  at the nearest point (never below sea level); hills fade near it and the banks blend into the
  ground over 4 widths, so there are no walls or floating water (`river_banks_sit_in_the_ground`
  asserts neighbour steps of at most 12 blocks in a window round a river; it measured 8).
- **Climate:** 28 C at the equator, -28 C at 90 degrees, 6.5 C per km; moisture swept along the
  prevailing wind of each latitude band from the sea, wrung out where land rises, with a third
  given back over land. Biome choice adds a little noise to both.
- **Biomes v2** (`ground.rs` `biome_at`, in order): ice cap rows; under the sea, deep ocean
  (deeper than 10 m) or sea; beach; below 0 C, tundra under 150 m above the sea, else ice cap;
  above 200 m and below 15 C, alpine; above 175 m, mountain; then jungle, desert, savanna, swamp,
  forest, meadow by temperature and moisture (rivers never beach or desert);
  six biomes appended to `data/biomes.json` (existing ids unchanged, version 1).
- **Cost** (release, the developer's machine; the ignored tests `column_cost` and
  `timing_surface_chunks` print them): `column` about 70 ns; `chunk` about 0.28 ms.
- **Determinism:** integers only; `planet::golden` gives five hashes (the sky too) that the tests pin, and
  `tools/dev/wasm_golden.sh` checks wasm32 gives the same. `cargo run --release -p vox-core
  --example planet_map -- --seed 7 --out /tmp/planet` draws height, biomes, climate and
  moisture for review.
- **Not yet:** the planet doesn't read `planet.ron` (the numbers are `Params`' defaults until
  vox-pln.4 reads the world file); a 2,048-cell grid would take about 10-20 s to build
  (priority flood and erosion passes, estimated, not measured), so large planets build once per
  process, natively.

Generator versions: 3 is Home's original ground; 4 adds plate tectonics and winds ([planet-tectonics.md](planet-tectonics.md)); **5 is
3's ground byte for byte with the settlement planner of [world-generators.md](world-generators.md) (step 8)**: the roles as data, and
villages and towns placed on flat ground near water. Home runs 5. Tiles already made keep no village, so no edit's ground changes.

## Storage: edits only

- A planet tile's database stores the blocks that differ from generation (chunk by chunk: a
  chunk is stored only once edited; on load, stored chunks replace generated ones).
- Snapshots (`vox-format`) store the same: edited chunks only. A snapshot of a planet's tile holds
  its edited chunks and its entities, and a restore makes the tile's ground and places again, then
  puts the snapshot's chunks over them.
- Per-block state (snow, char, wet) is stored as now; snow and wet on unedited chunks come from
  the catch-up (below).

## Seeing across edges

### Layer A: generated ground

- **Server:** for a planet world, `interest.rs` and `far.rs` stop cutting the view at the
  world's bounds and cut it at the map instead. Chunks outside the bounds are generated
  (`terrain::chunk`) and sent as **borrowed** chunks (a flag in the chunk message, or a new
  message: a protocol bump). Far tiles outside the bounds are built from generated chunks or
  straight from the height field.
- **Cost:** generation runs off the world thread (a task per request, results back over a
  channel), and a cache per planet in `vox-host` holds generated far tiles by map key, so the
  tiles round one edge share them. Bandwidth stays within the view's budget (`FAR_SHARE`).
- **Client:** keeps borrowed chunks in the view but not in the world's edit rules: drawn, no
  collision (you cross before reaching them), no picking. Biomes and plants already work from
  map coordinates (`"biomes": {"origin"}`), so they carry on across the edge; check it.

*As built (vox-pln.5):*

- **No protocol change:** borrowed chunks are ordinary `ToClient::Chunk`s with keys past the
  bounds. The server makes the ones a view wants (`Interest::wanted_outside`) with
  `Planet::chunk` from its own tile (keys past the tile are the neighbours' ground, the wrap
  included), laying the places of the tile a chunk falls in (only where the chunk meets a
  place's footprint and blend), within 4 ms a tick; a wanted borrowed chunk is never dropped, and
  all are forgotten when nobody is viewing. Edits past the bounds are refused (`Why::Outside`).
- **Far tiles:** a planet tile's far interest reaches over the map's rows. Every far tile of a
  planet tile is built on a thread and held as its encodings only: the tiles are aligned to 0
  and the bounds are -512..512, so none lies wholly inside them (`far_tile_is_remote`). They are
  built a column at a time from one `Planet::fill`, at most two builds at once in the whole
  process, with a minute's back-off after a failure, and at most 256 MB of encodings a world.
  An edit inside the bounds does not change those encodings in place: the tiles over it are
  rebuilt from the chunks, at most every 30 s per tile, and the old encodings are served until
  the new ones land. Tiles empty for sure (above the ground, or outside the world's height or
  the map's rows) are held empty, never built. The figures are from the ignored
  `measure_planet_column` test in `vox-server/src/world.rs` (release, on the developer's
  machine): about 3.5 s for a column's first tile, 0.3 s for the next, and about 1-2.4 MB of
  encodings for a busy tile. `vox-host` holds one far-tile cache for its planets (`far::FarCache`, 256 MB for the host, LRU). Its key is the planet's seed, generator version, map size, an identity of the world's configuration (`far::identity`: the planet's params, the height, the places with their levels, the palette and the classes), and the tile's key in the planet's frame (its own key plus its tile `at`, x wrapped round the map). A world asks it before generating a far tile and fills it after. Only tiles wholly outside the world's own bounds, with no neighbour's edit under them, are cached: a tile that overlaps the bounds may hold the world's own chunks, so its world builds it and never caches it. A tile's generated ground is then built once per host.
- **Client:** keeps and draws chunks and far tiles past the bounds and collides with them (you
  walk to the edge on the neighbour's ground); no break, place or hover target is offered past
  the bounds. Biomes come from the planet (vox-pln.4.6), so they continue across.
- **Not yet:** the editor's own pick is not cut at the bounds. Edits on the neighbour are Layer B
  below; players across the edge and edits past 32 m on view are built (planet-edges.md).

### Layer B: edits within 32 m

- Over the neighbour link (`vox-server/src/neighbours.rs`), each tile sends
  its neighbour the edited chunks within 32 m of their shared edge on connect, and each edit
  there as it happens. The receiving tile lays them over its generated borrowed chunks and
  sends them to its players. This is the chunk part of `vox-7jh.2`.
- A neighbour that isn't running has no link; its stored edits are read from its database
  (read-only) when the link can't be made, so a stopped tile's builds still show.

*As built (vox-pln.6):* the link (protocol 2) carries `Border { from, chunks }` both ways once
proved, chunks keyed by map chunk coordinates, at most 64 and under 4 MiB a message (a long
message is refused by its tag before decoding, and anything over 1 KiB before the link is
proved); each neighbour's outbox holds at most 256 messages and 16 MiB. A planet tile sends the
edited chunks in its 4-chunk (32 m) margin facing a neighbour when their link comes up, and those
edited each tick after that (a corner chunk to both edge neighbours, not the diagonal). The
receiver checks the sender is the tile across one of its edges, each chunk lies in the sender's
facing margin within the sender's own tile and in this tile's rows, keeps it (capped at 8192), lays it over the borrowed ground and sends it again to
views that had the chunk. Without a link, the neighbour's database (`tile_dir`, set by vox-host)
is read read-only for its margin, then at most once a minute. Borders coming in from one
neighbour are taken up to 16 MiB in 10 s; past that they are dropped (logged), and what was
dropped comes again when the link next comes up or the chunk is next edited. Players across the
edge, and edits farther than 32 m on view, are built (planet-edges.md, *As built*; the far tiles
stay generated). Not yet: a restore's margin chunks before the next link-up.

## Weather

### Planet weather (a function)

`vox-core::planet` (`sky.rs`), behind a trait:

```rust
pub trait PlanetWeather: Send + Sync {
    /// The large-scale air at map column (x, z), time t (planet seconds).
    fn sky(&self, x: i32, z: i32, t: f64) -> Sky;
}
pub struct Sky { climate: Climate, cloud, rain, snow: bool, storm, blizzard, lightning, sun }
```

`Formula { planet: Arc<Planet> }` answers it from the rules below. A non-finite `t` is read as 0
(the epoch), so a bad clock cannot put NaN into every field.

- **Climate:** the planet map's base, shifted by **season** (axial tilt; the year length from
  `world.ron`) and time of day (sun height from latitude and local time).
- **Winds:** the prevailing wind by latitude band: easterlies from the equator to 30 degrees
  (-8 m/s), westerlies from 30 to 60 degrees (12 m/s), polar easterlies beyond (-6 m/s), each
  edge eased over 4 degrees. The systems add a geostrophic wind from the slope of their pressure
  (at most 25 m/s), and the sum is capped at 30 m/s. There is no separate high-wind field.
- **Systems:** highs and lows placed by a seeded hash on a moving lattice. Each system has a
  strength and a life of `system_days` days (`planet.ron`), is carried along its row by that row's
  band wind, and is a low 60% of the time, a high 40%. Cloud is thick under lows, over wet ground,
  and where the ground rises into the wind. Rain falls where the cloud is thick (lows, moist air,
  windward rises). Rain shadows come from the planet map's moisture: dry columns get little rain.
- **Severe:** storms are lows over air warmer than 12 °C, and a `storm_permille` share of the lows
  (`planet.ron`) are storms. Blizzards are lows below 0 °C with wind over 10 m/s. Both follow the
  seasons through the temperature.
- Deterministic and cheap: a tile's forcing evaluates its 32 × 32 columns every 10 s of weather
  time (below). The player's cloud cover, haze and rain read the sky over the player's column,
  sampled at most twice a second (`vox-world`'s `outdoors.rs`). The far field's clouds and the
  orbit shader do not read the sky yet.

### Local weather (the simulation)

`vox-core::weather` keeps its physics. A planet tile's air takes a `Forcing` (`sky`, `corner`,
`t0`, `every`), set with `Weather::set_forcing`:

- **Forcing (built):** each column's target is the planet's `sky` at the column's centre: map
  block `corner + (i + 0.5) × cell` (`corner` is the tile's origin plus the grid's origin, so
  -512 blocks on the 256 m grid). The target goes through `Climate::sane`, with its ground kept as
  the planet gives it (a planet's ground runs past `sane`'s ±100 m). Targets are worked out again
  every `every` (10 s) of weather time, at planet time `t0 + time`. The server attaches it in
  `weather_from` (`bins/vox-server/src/world.rs`) and again when the weather restarts from its
  settings. It sets `t0` after the prestep (`VOX_WEATHER_PRESTEP`, 120 s by default), so
  `t0 + time` is the planet's time now and the sky is not read a prestep ahead of the clock.
- **Open edges (built):** with forcing the grid does not wrap. Air that would come in from beyond
  an edge column is the planet's air at that column, and the pressure solve treats the edges as
  walls, so the planet's warm east edge and cold west edge are not joined. Air going out leaves
  freely.
- **Ground-following grid (built):** each column's bottom is the ground there (the planet's,
  in m), and the air's pressure and height are measured from it, so the 50 m of air follows hills.
- **Built (planet-edges.md, Option B):** the tiles swap their edge columns over the link every 2 s;
  a neighbour's column is used as the inflow while it is no older than 10 s. The global simulation
  is not built.
- **Client (built):** on a planet tile the client attaches the forcing to each weather keyframe it
  receives (`ToClient::Weather`, `vox-world`'s `client/receive.rs`), with `t0` set from the
  keyframe's weather time. It sets the field directly, so the keyframe's air is kept. Keyframes do
  not carry the forcing (`Weather::keyframe`). A grid over 64 × 64 columns is not forced
  (`weather::MAX_FORCED_SIDE`): the client logs it and keeps the keyframe's air unforced, so a bad
  keyframe cannot make it work out a million columns. The sky is the one the tile's `Source` carries
  (below, "Later").
- **Hand-built worlds** keep the periodic grid and one climate. There is no setting for this yet.
- **Measured:** a release test (`timing_plain_and_forced_weather`, ignored by default) takes
  about 820 ms for 100 steps of 2 s on a plain 32 × 10 × 32 grid and about 530 ms on the same grid
  forced by a 200 × 200 planet.

### Severe weather in the game

- **Lightning (built, with fire on):** once a second of sim time, read at the tile's centre, a
  planet tile's strikes are the sky's `lightning` (strikes per km² a minute) times the tile's area
  (256 m across), at most two a second (`MAX_STRIKES`). The sky gives storm² × 2 strikes per km² a
  minute, so a full storm strikes a 256 m tile (0.0655 km²) about every 8 minutes. Each strike is a seeded roll (32 bits, so a weak storm can strike) on a
  column in the tile's bounds, on its top block. A strike that lands on something that burns lights
  it through the fire rules (`sim.rs`), but never in a plot: a strike has no starter, so `may_burn`
  keeps it out of every plot. Players within 64 m are told "Lightning struck nearby", at most once
  every 10 s each.
- **Blizzards** lower visibility through the existing fog (`weather::visibility`).
- **Wind:** gusts (a storm raises them), flames and water already follow the local wind, which is
  pulled towards the planet's wind.
- Players take damage only in worlds whose settings say `"damage": true` (docs/design/health.md).

### The clock

- One planet clock: `t = now - epoch` in planet seconds, scaled by the day length in
  `world.ron`. Local time of day from longitude; the sun from local time, latitude and season.
- Every tile, the orbit world and the client agree because it comes from wall time and the
  world file; the server sends the epoch and scales in the world's settings.

### Catching up

A tile that wakes works out its snow cover and puddles from the planet layer over the time it was
stopped (integrated on a coarse time step), instead of resuming as left. Not caught up: the `Wet`
state (wet ground, `state.rs`), which resumes from the last save as it was.

As built: a tile's save records `saved_at` (unix seconds, in its `meta` table, at each save), and
on open `Weather::catch_up` walks from the planet time then to the planet time now. The walk is at
most a week of planet time (a longer closed time keeps only its last week), in steps of 600 planet
seconds. The planet's sky is read on a coarse 4 × 4 grid of the columns each step (16 reads, whatever
the grid's size), and each column takes the reading of its block. A world saved before `saved_at`
was kept catches up nothing. Measured once, in release: a week's catch-up on a 32 × 32 grid under
the planet's `Formula` (200 × 200 planet) takes about 27 ms (`week_catch_up_timing`, ignored by
default).

Proposed next ([planet-graph.md](planet-graph.md#weather)): step the local simulation only while
players are in the tile (a coarse catch-up once a minute otherwise), and let a world's vocabulary
choose a weather regime per area.

### Later: the global simulation

A coarse simulation (2D, cells of the planet map) owned by `vox-host`, stepped continuously,
saved, sent to its worlds, implementing `PlanetWeather`; chosen with `weather: Simulation` in
`world.ron`. Not in this build.

Where it plugs in (ADR 0008 decision 11, built on the client): `biome::Source::Planet` carries
`sky: Arc<dyn PlanetWeather>`, made once with the planet in `planet_for`'s cache (a `Formula`).
The client's forcing and its sample of the player's sky read that field. A global simulation
replaces it in that one place.

## Worlds as files

As built (vox-pln.2, vox-pln.4; the clock, falling and weather fields come with their phases):

```
data/worlds/
  home/
    world.ron          name, about, palette, generator: Planet(seed, size, version),
                       places: [(name, world, tile, at, y, floor, blend, biome), ...]
    planet.ron         the generator's numbers (Params)
  lanternford/  crypt_gate/  way_*/   places' contents: ordinary world folders (yard/ is the old first place)
  limbo/  islands/  sea/  orbit/  dungeons/crypt/
    world.ron          name, about, bounds, palette, settings, entities (portals, objective)
    zones/<x>_<z>.blocks
```

- **Reader:** `vox-format::level` (world-format.md's crate plan), used by `vox-server` and
  `vox-host` instead of `vox-core::level` for converted worlds; `--seed` takes a world folder.
- **Converter:** `cargo run -p vox-convert -- data/levels/islands.json data/worlds/islands/`
  (or `--all`) reads the JSON level through `vox-core::level::apply` and writes the
  folder; round-trip test: the same blocks and entities.
- The Python builders stay until each world has a Rust or hand-edited source; their output is
  converted.

## Limbo

- **Look:** floor, fog and sky the same white, so there is no horizon; soft shadows under
  players; no moons, pillars, monoliths, stair or doorways. A `limbo` sky style replaces `void`
  (`outdoors.rs` `Style::Void`); `"sky": "void"` is read as `limbo`.
- **World:** a flat floor, no building (no hotbar, edits refused), shared.
- **Flow:** join, fall out, `/respawn` (and later death) send you to Limbo with a ticket; a
  Respawn button is enabled after a short wait (5 s to start), and you are respawned
  automatically after a longer one (60 s to start). Where you go: the station, then the fall, when you have no respawn point; your respawn point
  otherwise. *As built (vox-pln.1.5):* respawn points are a stub, so Limbo's settings name the
  destination (`"respawn": {"url", "arrive", "yaw", "wait_s", "auto_s"}`); asking the
  directory (`POST /api/world/respawn`) comes with respawn points. A Void database is not moved:
  a world is seeded once, so Limbo starts new from its level.
- **Rename:** world id `void` → `limbo` everywhere (about seventy files: servers, host, directory,
  site, tests, deploy, docs). `/w/void/ws` and port 7780 stay as aliases for a release. On
  vox.fail Limbo starts new (the Void's `void.db` stays in R2 as a backup), and the directory's
  stored references to `void` are rewritten in a migration.
- **The hub moves:** the islands' and sea's doorways to the station's hub; the Crypt's Low Door
  becomes a place on the planet near the yard. The front page watches the landing tile.

## The fall

ADR 0004 decisions 5 to 10 with `home` for the sea: `orbit` and `home` share the planet frame;
the station hangs over the yard's place; the landing tile's bounds reach 2 km up; `edge:down`
leads there; the orbit sky shader draws the planet map's colours and the planet weather's
clouds for the true altitude. Its beads stay in `vox-81l`, retargeted.

## Deployment

*As built (vox-pln.4):*

- `host.args` names the planet like any world, `--world home@7781`: its folder has a generator,
  so vox-host makes it a map of tiles `atlas-home-<i>-<j>`, each made on its first visit and
  kept in `<data>/atlas-home/<i>-<j>.db`; `home` and port 7781 lead to the landing tile (the
  yard's, `atlas-home-39-154`), and the tiles made are listed in `<data>/atlas-home.db`
  (`vox-host --list-tiles`). The yard no longer has its own `yard.db` (its copy stays in R2).
- `directory.args` lists the planet by its landing tile's id (`atlas-home-39-154=Home=/w/7781/ws`,
  so the ticket it signs names the world that checks it) and `--atlas home=200x200`.
- `deploy/docker/start.sh` restores each world's database, then for each world `atlas-<id>.db`
  and every tile it lists. Litestream replicates every database, tiles included; measure the
  cost of many small databases in R2 before raising the planet's size.
- `tools/dev/play-local.sh` runs one vox-host on port 7790 (worlds in `local-worlds/`) and the
  client at `/w/7780/ws`. The front page's live view watches the first world that isn't Limbo.
- Not yet: the directory keys a planet's owner, editors and plots by tile (vox-pln.4.9).

## Budgets (to measure)

| What | First target |
| --- | --- |
| Planet map build (51.2 km) | under 1 s, once per process |
| One generated chunk | under 0.2 ms native |
| One generated far tile at depth 9 | under 20 ms, off the world thread |
| Planet weather for 32 × 32 columns | under 0.5 ms a step |
| Waking a tile (catch-up) | under 50 ms. Measured: a week's catch-up takes 27 ms (release, 32 × 32 grid, `week_catch_up_timing`). The wake also runs the 120 s prestep (`VOX_WEATHER_PRESTEP`); that is not in the 27 ms, and it is not measured. |

## Phases

1. **Limbo:** rename, look, respawn flow, hub moved. (Independent of the rest.)
2. **Format:** world files, reader, converter, every level converted, JSON loader kept.
3. **Generator:** planet map, layers, chunks, wrap, poles, versions, map tool.
4. **Planet:** `home` from its world file, the yard as a place, edits-only storage, directory,
   deploy, front page.
5. **Edge view A**, then **B**.
6. **Weather:** clock, planet weather, local forcing, open edges, ground-following grid,
   severe weather, catch-up, client drawing.
7. **The fall** (`vox-81l`, retargeted to `home`).

## Beads

Epic `vox-pln`, one child per phase; each phase is split into writer-sized beads (files,
steps, acceptance command) when it starts. The fall's beads stay in `vox-81l`.

## Open questions

- Align the far-tile grid to atlas tiles on planet worlds (only needed to forward far tiles)?
- The planet's full size, and storage cost of many tile databases in R2.
- Respawn points (beds, beacons) and health.
- The global weather simulation's grid and owner.
- Procedural generation's starting numbers (cave density, arch frequency, mountain cap, `LAKE_DEPTH`)
  are tuned from the witness pictures; see [procgen.md](procgen.md).
