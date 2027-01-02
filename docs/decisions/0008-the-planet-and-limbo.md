# ADR 0008: The planet (the yard, generated), Limbo, and worlds as files

- **Status:** accepted and built (2026-12-02; epics `vox-pln`, `vox-81l`); what differs from the
  decisions below is in [planet.md](../design/planet.md)'s *As built* notes and ADR 0004's
  playtest section
- **Date:** 2026-12-02
- **Decider:** the owner
- **Design:** [planet.md](../design/planet.md)
- **Amends:** [ADR 0004](0004-seamless-transitions.md) (the fall from orbit lands on the planet,
  not in the sea)
- **Builds on:** [world-network.md](../design/world-network.md) (the atlas, tickets),
  [world-scaling.md](../design/world-scaling.md) (generated terrain, stored edits, weather in two
  layers), [world-format.md](../design/world-format.md) (levels as files), [biomes.md](../design/biomes.md),
  [ADR 0005](0005-traversing-servers.md) (the border margin)
- **Beads:** epic `vox-pln` (see the design's *Beads*)

## Context

The owner asked for the yard to become a procedurally generated world at planet scale, the
world you drop onto from orbit, with weather (seasons and severe weather) running on it, the
view across tile edges in the same build, and a move away from JSON for worlds. The owner also
set the Void's role: it is the in-between place where a player waits before (re)spawning, and it
is renamed **Limbo**: an endless white space, like the white loading room in *The Matrix* (the
owner's reference for the look).

What exists (December 2026):

- **The yard** (`data/levels/yard.json`, `yard@7781`) is a hand-built back yard about 25 × 18 m,
  with a doorway to the Void.
- **The atlas** (`vox-core::terrain`, `vox-core::biome`, `vox-host --atlas`): a grid of 256 m
  tiles, each an ordinary world, made on first visit with ground generated from a seed in
  map-wide coordinates; walking off an edge travels to the next tile. Its largest landform is
  256 m, its climate fields 1 km; it does not wrap; up to 100,000 tiles a side.
- **The far field** streams 256 m octree tiles (`vox-server/src/far.rs`, `ToClient::FarTile`),
  but only within the world's own bounds. Nothing shows across an atlas edge.
- **Weather** (`vox-core::weather`) is one small simulation per world, 32 × 10 × 32 cells of 8 m
  by 5 m, periodic in x and z, pulled towards one `Climate`; the sun comes from the world's
  `time` setting.
- **Worlds are seeded from JSON levels** (`vox-core::level`): boxes and single blocks by name,
  written by Python builders; saved worlds are already zone blobs (`vox-format`).
- **The Void** is the first world and the hub: doorways to the yard, the islands, the sea and
  the Crypt; the front page watches it. There is no death or respawn; falling below a floor
  puts you back at that world's spawn.

## Decision

### The planet

1. **The yard becomes a planet world, `home`**: an atlas of generated tiles described by a world
   file (decision 12), wrapping east to west, with ice caps at the poles that end the map north
   and south. Its size is a setting; the first release is **200 × 200 tiles (51.2 km)**, raised
   towards full planet scale once the edge view and seamless crossing have been proven at it.
   Tiles stay 256 m (1,024 blocks), so a tile is still an ordinary world and positions stay small.
2. **Generation is a stack of pure functions of (seed, map x, z)** in `vox-core`, integers and
   exactly rounded arithmetic only, so the server, the native and wasm clients and the shaders
   agree bit for bit:
   - a **planet map** made once from the seed (a coarse grid, cells a few km across, cached):
     continents, mountain ranges along plate borders, coarse erosion and river courses, and the
     climate's base;
   - **regional** relief interpolated from it (hills, valleys, river channels that line up
     across tiles);
   - **local** detail: today's `base_height` octaves, biome shaping and ground relief;
   - **biomes** from temperature, moisture, height and distance to the coast (today's table
     plus mountain, alpine, ice cap, jungle, savanna, deep ocean);
   - blocks generated **per chunk**, equal to what a whole-tile fill makes.

   Generator tuning is data (`planet.ron`); `terrain::VERSION` pins the code, and each world
   records the version it was made with, as biomes and relief already do.
3. **The first release has about 500 m of relief** and a tall sky above it for the fall; deeper
   ground is generated only when someone digs to it.
4. **Only edits are stored** on a planet tile: its ground is generated, not written into the
   database on creation (world-scaling.md phase 3).
5. **The hand-built yard is the planet's first *place*.** A place is an authored piece set into
   generated ground at a map position, with rules for how it meets the ground. The yard sits at
   the landing point under the station.

### Seeing across tile edges

6. **Generated ground across the edge.** A planet tile streams the neighbouring tiles' ground as
   read-only chunks (to the view radius) and far tiles (the far rings), generated from the seed
   by the tile itself. Exact wherever nobody has built.
7. **Edits across the edge.** Neighbouring tiles exchange the edited chunks within a margin of
   32 m of their shared edge over the neighbour link (the chunk part of `vox-7jh.2`), laid over
   the generated ground. Edits farther away show only once you come near; forwarding the
   neighbours' far tiles is later. Players across the edge (seeing and hearing them) are not in
   this build.

### Weather

8. **Weather in two layers** (world-scaling.md's *Weather in two layers*):
   - **Planet weather** is a pure function of (seed, planet time, map position): climate from
     the planet map (latitude, height, the sea, rain shadows), **seasons** from an axial tilt,
     prevailing winds by latitude band, and **weather systems** (highs, lows, fronts, storms,
     blizzards, high winds) generated from the seed and carried by those winds.
   - **Local weather** is today's simulation per tile, pulled towards the planet layer at each
     cell instead of one climate, with open edges fed by the planet layer (and by the
     neighbour's edge cells over the link), and a grid that follows the ground.
   - **A planet clock** shared by every tile: local sun time from longitude, day length and
     year length in the world file.
9. **Severe weather has gameplay**: lightning can start fires through the existing fire rules
   (which already keep fire out of plots its starter couldn't build in); blizzards cut
   visibility through the fog. Players take damage only in worlds whose settings say `"damage": true` (docs/design/health.md).
10. **A tile that wakes catches up** (snow cover, puddles, wet ground) from the planet layer's
    recent history, instead of resuming as it was left.
11. **A real global simulation is the future**, not this build. Everything reads planet weather
    through one interface, so a global simulation (owned by `vox-host`, sent to its worlds) can
    replace the function later, chosen in the world file.

### Worlds as files

12. **Worlds are described in RON with binary blocks**, as world-format.md's *Levels as files*
    planned: `data/worlds/<id>/world.ron` (settings, generator, clock, weather, falling),
    `planet.ron` for a generator's tuning, `places/*.ron` with their blocks as `vox-format`
    zone blobs, and `zones/*.ron` + `*.blocks` for hand-built worlds. A Rust converter turns the
    existing JSON levels into this; the JSON loader stays until every level is converted, then
    goes.

### Limbo and spawning

13. **The Void is renamed Limbo** (world id `limbo`), and it becomes the place you wait before
    you (re)spawn, not the hub. It is an endless white space: floor and sky the same white with
    no horizon line, soft shadows under the players, no moons, pillars, monoliths or doorways.
    Shared (you see others waiting); no building. The old id `void` is accepted as an alias for
    a release; the directory's references move once, and Limbo starts new from its level (a
    world is seeded once, so the Void's database would keep the Void).
14. **What sends you to Limbo:** joining the game, falling out of a world, `/respawn`, and death
    once health exists (health.md).
15. **Leaving Limbo:** a Respawn button that becomes active after a short wait, and an automatic
    respawn after a longer one (both tunable).
16. **Where you respawn is the server's choice**, through a ticket from the directory: with no
    respawn point you go to the station in orbit and fall onto the planet (the first fall lands
    at the yard); with a respawn point set (a bed or beacon, later), you go straight to it on
    the ground.
17. **The hub moves.** The islands' and the sea's doorways go to the station's hub; the Crypt's
    entrance becomes a place on the planet near the yard. The front page watches the planet's
    landing tile instead of the Void.

### The fall (amending ADR 0004)

18. **The fall from orbit lands on the planet.** ADR 0004's decisions 5 to 10 apply with `home`
    in place of the sea: the station is above the yard's place in the shared planet frame, the
    landing tile has the tall sky, and `edge:down` leads to it. The orbit sky shader draws the
    planet map and the planet weather's clouds, so the planet you see from the station is the
    one you land on. The dark sea stays a hand-built world, reached from the station.

## Options considered

| | Option | Verdict |
| --- | --- | --- |
| A | One 60 km world instead of tiles | Rejected for now: one server for all of it, floating origin needed; tiles already work and keep positions small. |
| B | A true sphere (cube-sphere coordinates) | Rejected for now: a new coordinate system everywhere. A wrapped map with polar caps reads as a planet at walking scale. |
| C | Edge view from the neighbour only (no generation) | Rejected: wakes neighbours to look at them; generation is exact for unbuilt ground and costs no traffic. |
| D | A stepped global weather simulation now | Wanted, deferred (decision 11): needs an owner process, saving and traffic. |
| E | Keep JSON levels and add a generator key | Rejected: lists of boxes can't describe a planet, and the islands level is already 2.3 MB. |
| F | Keep the Void as the hub, add a separate limbo | Rejected by the owner: the Void is the in-between place. |

## Consequences

- **Good:** a world large enough to explore, the same ground from the station and on foot,
  weather that arrives from somewhere, and one spawn path for every player.
- **Costs:** a protocol bump (generated chunks outside a world's bounds, the planet clock);
  `weather.rs` gains open edges and a ground-following grid while hand-built worlds keep today's
  behaviour; saving and restoring many tile databases on vox.fail (`deploy/docker/start.sh`
  restores only top-level databases today); the rename touches about seventy files and
  production data.
- **Risks:** generation and far tiles off the world thread must stay inside the frame and tick
  budgets (to be measured); a changed generator reshapes unbuilt ground, so versions must be
  pinned before the first public release of the planet.
- **Open:** the planet's eventual full size; respawn points (beds, beacons) and health; the
  global weather simulation.

## Amendment: Lanternford, a place wider than a tile (0.10.1)

The owner asked for a large walled city, a kilometre across and laid out the way Smaug's New
Darkhaven is, to take the yard's place as the planet's first place. A tile is 256 m, so the city
covers five tiles each way. Cutting it into one place per tile would have needed no engine change,
but every later large place would have had to be cut the same way. This amends decisions 5 and 7:

- **A place may be wider than its tile** (footprints up to 4096 blocks, as `planet::MAX_FOOTPRINT`
  already allowed). Every tile its footprint reaches lays its part: its own ground, the chunks it
  borrows from its neighbours, and its far tiles (`place_origin`, `place_reaches` and `places_here`
  in `bins/vox-server/src/world/open_helpers.rs`). An overlay decodes only the level's chunks that
  land in the box it fills.
- **A place's entities are shared out by position.** Each doorway, objective, prop, waypoint, box
  trigger and placed agent is held by the tile it stands on, so none is held twice. A trigger with no
  place is held by every tile the place reaches. A tile takes the agent files of every place that
  reaches it. The spawn stays on the floor of the first place whose origin is on the tile.
- **A tile whose places change lays them afresh.** A tile keeps a line naming the places that reach
  it (`meta` `places`). When it changes, the tile deletes the edits stored under the places'
  footprints, drops the entities its old places made and takes the new places' entities. Editors'
  and builders' entities stay, and so do edits outside the footprints. This is how vox.fail's yard
  tiles become the city on their first start.
- **The city's people are agents** (ai-navigation.md): shopkeepers with the `shopkeeper` role and a
  stock on their blackboard, givers, guild masters, guards and townsfolk, with their files in the
  city's folder. No wire change.
