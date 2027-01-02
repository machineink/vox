# Waypoints: fast travel within a world

- **Status:** built (first slice), 2026-12-12; on the planet, 2026-12-13.
- **Owner's choice (2026-12-12):** of discovered waypoints, map-click drop, paired in-world
  portals and home recall, waypoints you discover come first.
- **Owner's ask (2026-12-13):** waypoints on the planet, in its major biomes.
- **Owner's ask (2026-12-16):** waypoints on every planet, and choosing where to spawn by them.
  Owner's rule: after any arrival, one free trip to a found waypoint within 15 s.

## What a player sees

A waypoint is a named place in a world. Walking within 4 m of one finds it: the HUD says
"Found Ember Wastes: open the menu at a waypoint to travel". Standing at a waypoint you found,
the pause menu has **Travel**: the other waypoints you found here, nearest first (at most nine),
each with how far it is and a Go button. Going there veils the screen, holds you still where you
arrive until the ground there has streamed in (at most 10 s), and fades back in.

Found waypoints are kept per account in the world's database, so they last between visits. A
guest's last only while they are in the world.

## Finding them

The HUD hints at the nearest waypoint of this world you have not found, within 200 m
(`way_hint::HINT_RANGE_M`): a gold "?" at the top of the screen at its bearing from where the camera
faces (90 degrees either side spans the middle third of the screen, clear of the status text; behind or beyond that it
sits at the end of the strip), with "~120 m" under it, rounded to 10 m. It is full strength within
40 m and fades to a third at 200 m, and shows only the nearest one, so it points the way without
giving every place away. It is not drawn for found waypoints (the Travel screen has them), while a
menu is open or under the arrival veil. A tile knows only its own waypoints, so on the planet the
hint stops at the tile's edge. The maths is in `crates/vox-world/src/way_hint.rs`. A taller light
column on the shrines' lumen cap was not done (it would touch the far-field renderer).

## How it works

| Part | Where |
| --- | --- |
| `Component::Waypoint { name, at, yaw }`, appended last; `WAYPOINT_REACH` (4 m); `Waypoint::reaches` | `vox-core::entity` |
| Level files: `world.waypoints: [{"name", "at", "yaw"}]`, read last, checked by index | `vox-core::level` |
| `ToServer::GoTo { to }`, `ToClient::Waypoints(ids)`, `ToClient::Arrived { at, yaw }`, appended to protocol 18; `MAX_WAYPOINTS` (256) | `vox-core::wire` |
| Finding (an accepted pose near one, checked at most every 0.25 s), the `waypoints_found(account, entity)` table, the checked trip | `vox-server/src/world/waypoints.rs` |
| A level's waypoints reach a saved world by name (as its portals do); a moved one keeps its entity, so who found it keeps it | `vox-server/src/world/open.rs` |
| Found list, the trip, the hold until ground and the veil | `vox-world/src/client/waypoints.rs` |
| The Travel screen, its rows and its map | `vox-world/src/menu.rs`, `menu/rows.rs`, `menu/travel_map.rs` |

The server decides every trip: the sender must stand at a waypoint (its last accepted position)
that it found, and have found the one it asks for. A refused trip has no answer; the client only
offers trips it may take. A trip resets the move check and the fall at the arrival point, like
a script's `vox.players.move`, and poses still on their way from the old place get no
correction for half a second.

Editors place and remove waypoints as any entity (`ToServer::Put`); builders cannot. The web
editor's page has no waypoint tool yet: a level file or `Put` places them.

The Islands have six, one per island (`tools/assets/build_islands.py`). Tempest's sea, Orbit, the
Circle (Lumen's landing, the `void` level) and the Moon's base each have one where a trip from the
Worlds menu arrives (Tempest Landing, Orbit Deck, The Circle, Moon Base; `tools/assets/build_sea.py`,
`build_orbit.py`, `build_void.py`, `build_moon_base.py`), so you find it on arrival.

## Choosing where to spawn

The owner's rule (2026-12-16): **after any arrival, one free trip** to a waypoint you found, within
`vox_core::travel::SPAWN_JUMP_S` (15 s) of joining, from wherever you stand. The server keeps the
flag per connection (`Found::spawn_jump`, set on join, spent by the trip) and checks it in `GoTo`
and `GoToFar` when you are not at a waypoint; a trip from a waypoint does not spend it. No ticket
or sign-in change: it is a trip within the world you just joined, or to another tile of its planet.

What the player sees:

- **In Limbo**, once the respawn wait is over, the Worlds screen's planet cards say "Pick where to
  spawn" and send you there (`ToServer::GoWorld`, which the server allows from Limbo only after the
  wait).
- **Arriving from Limbo** with waypoints found on that planet, the Travel screen opens by itself:
  "Pick where to start. You get one free trip, right after you arrive." Back closes it and you
  stay where you are.
- **Any arrival:** for the same 15 s the pause menu shows Travel away from a waypoint.

The client offers the trip a second early (`WorldClient::spawn_jump`) so one sent at the end is not
refused; it marks the jump spent on any trip it sends.

## Map

Beside the rows, the Travel screen draws a map of the same waypoints: a top-down schematic with
you at the centre and north up (-z is north, as in the editor's plan view). Each waypoint is a dot
with its name (blue on this tile, amber on another planet tile); names that would overlap are left
off, and the caption under the map names the one in focus with its distance. The row in focus
(mouse or controller) lights its dot, and a click on a dot goes there, as the row's Go does. The
scale fits the farthest waypoint shown, at least 100 m, and grows with the **square root** of the
distance: waypoints run from a few metres to tens of kilometres, and a linear scale would pile the
near ones onto you. Bearings are true; two rings say what distance they stand for (the range and a
quarter of it). The layout is plain arithmetic in `menu/travel_map.rs` (`layout`, with tests); it
shows the same nine nearest the rows do (`travel_shown`).

## On the planet

Each planet tile is its own world, so a planet's waypoints are its places': a place's level may
hold waypoints, and the tile it stands on puts them by name at every open (`waypoints::take`), so a
place given one later reaches a tile made before. What an account found is kept twice: by entity in
the tile's database, as anywhere, and by name in the planet's own database (`<data>/atlas-<id>.db`,
the host's tile list, table `waypoints_found_planet`), which every tile opens when a player joins or
finds one. A tile tells a joining player the waypoints they found on its other tiles
(`ToClient::FarWaypoints`: name, and place from this tile the short way round east to west), and
the Travel screen lists them with this tile's. Going to one (`ToServer::GoToFar { name }`) is
checked as `GoTo` is and answered as a doorway is: `Travel` to `/w/atlas-<id>-<i>-<j>/ws`, by ticket
when there is a directory (it gives tickets to any tile of a planet it knows), arriving on the
waypoint facing its way.

Home has a shrine in each land biome the generator makes: a 4 m pad of the biome's stone or wood
with a pillar and a lumen cap (`tools/assets/build_waypoint_shrines.py`, levels `way_<biome>`),
and Lanternford has one in its square's south-west lawn on the landing tile (Lanternford, `way_lanternford`). Each shrine is on the tile
`cargo run --release -p vox-core --example waypoint_find` picks: the nearest to the landing tile,
at least a kilometre off, whose middle is all that biome, on land, flat enough for the pad, and
clear of every settlement (so a shrine moves none).

| Waypoint | Tile | About |
| --- | --- | --- |
| Lanternford | (39, 154) | the landing, in the city's square |
| Desert | (35, 154) | 1 km west |
| Savanna | (35, 157) | 1.3 km |
| Forest | (39, 162) | 2 km south |
| Swamp | (38, 163) | 2.3 km |
| Jungle | (39, 145) | 2.3 km north |
| Tundra | (39, 187) | 8.4 km south |
| Ice Cap | (40, 197) | 11 km south |
| Mountain | (76, 119) | 13 km north-east |
| Alpine | (7, 33) | 32 km north-west |

No tile on seed 7 passes those rules for the ash wastes or the beach, so those have none.

Ember, Lumen and the Moon have one or two biomes each, so their shrines are spread round the
landing instead: `waypoint_find --params <planet.ron as JSON> --sectors N --min-away M` picks, for
each biome, the nearest passing tile in each of N wedges round the landing, at least M tiles off.

| Planet | Waypoint | Tile | Command |
| --- | --- | --- | --- |
| Ember | South Cinders, West Ash, North Ash, Black Peak | (51, 37), (39, 24), (50, 13), (33, 6) | `--seed 11 --size 100x100 --from 51,25 --sectors 3 --min-away 12` |
| Lumen | East Flats, South Flats, West Flats, North Flats | (33, 22), (39, 32), (15, 23), (29, 8) | `--seed 23 --size 100x100 --from 29,22 --sectors 4 --min-away 14`; East Flats from `--sectors 6` |
| Moon | East Rocks, South Rocks, West Rocks, North Rocks | (9, 21), (0, 28), (38, 10), (1, 10) | `--seed 31 --size 40x40 --from 0,19 --sectors 4 --min-away 9` |

Ember's islands keep their own six.

A shrine's waypoint faces south (yaw 180), away from its pillar. A trip to another tile turns you
that way too: the client takes the `Travel` motion's heading only for the crossing that answers its
own `GoToFar` (asked within 30 s); every other crossing keeps the way you faced.

A trip to another tile is held behind the veil too: the crossing that answers a `GoToFar` remembers
its arrival point, and the next world's welcome arms the hold there (a crossing that fails and goes
back forgets it). The hold lets go when the chunk at the feet has blocks; with blocks only in the
two chunks below, it waits until the chunks held have not changed for 0.75 s, because the server
never sends an all-air chunk and "not come yet" looks like "air". Ten seconds end any wait.

The witness script `tools/witness/waypoints.witness` plays the round trip Lanternford -> Desert ->
Lanternford on a local host (the script's `travel <name>` asks `GoTo` or `GoToFar`; a witness may go to any
waypoint).

## Steam Deck

A trip is a jump of many chunks, so the far field replans every ring at once
(`far_rings::next_queue`, "moved far") and the chunks round the arrival stream in from nothing. The
veil keeps that out of view and the body still until the ground is there. It does not make the
replan cheaper, but it need not be: `rings::plan_with` at the Deck profile (24 chunks, 3 rings)
took 0.38 ms in a dev build for 4,903 rings, and the ring meshes it queues are jobs already held to
the frame's mesh budget (4 ms on the Deck), nearest first. If a trip still hitches on a real Deck,
cap the ring jobs started per frame just after a far move, or hold the backlog until the veil
clears (`far_rings.rs`).

## Not built yet

- Travel between worlds that are not tiles of one planet (one-world.md's orbital drop is the
  map-wide version).
- A map of all found waypoints beyond the nine nearest, costs or cooldowns (still open: nothing limits how often you travel), party travel, a marker drawn in the world itself (the
  HUD hint under "Finding them" is not one), and the web editor's waypoint tool.
