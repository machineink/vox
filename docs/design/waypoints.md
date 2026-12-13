# Waypoints: fast travel within a world

- **Status:** built (first slice), 2026-12-12.
- **Owner's choice (2026-12-12):** of discovered waypoints, map-click drop, paired in-world
  portals and home recall, waypoints you discover come first.

## What a player sees

A waypoint is a named place in a world. Walking within 4 m of one finds it: the HUD says
"Found Ember Wastes: open the menu at a waypoint to travel". Standing at a waypoint you found,
the pause menu has **Travel**: the other waypoints you found here, nearest first (at most nine),
each with how far it is and a Go button. Going there veils the screen, holds you still where you
arrive until the ground there has streamed in (at most 10 s), and fades back in.

Found waypoints are kept per account in the world's database, so they last between visits. A
guest's last only while they are in the world.

## How it works

| Part | Where |
| --- | --- |
| `Component::Waypoint { name, at, yaw }`, appended last; `WAYPOINT_REACH` (4 m); `Waypoint::reaches` | `vox-core::entity` |
| Level files: `world.waypoints: [{"name", "at", "yaw"}]`, read last, checked by index | `vox-core::level` |
| `ToServer::GoTo { to }`, `ToClient::Waypoints(ids)`, `ToClient::Arrived { at, yaw }`, appended to protocol 18; `MAX_WAYPOINTS` (256) | `vox-core::wire` |
| Finding (an accepted pose near one, checked at most every 0.25 s), the `waypoints_found(account, entity)` table, the checked trip | `vox-server/src/world/waypoints.rs` |
| A level's waypoints reach a saved world by name (as its portals do); a moved one keeps its entity, so who found it keeps it | `vox-server/src/world/open.rs` |
| Found list, the trip, the hold until ground and the veil | `vox-world/src/client/waypoints.rs` |
| The Travel screen | `vox-world/src/menu.rs`, `menu/rows.rs` |

The server decides every trip: the sender must stand at a waypoint (its last accepted position)
that it found, and have found the one it asks for. A refused trip has no answer; the client only
offers trips it may take. A trip resets the move check and the fall at the arrival point, like
a script's `vox.players.move`, and poses still on their way from the old place get no
correction for half a second.

Editors place and remove waypoints as any entity (`ToServer::Put`); builders cannot. The web
editor's page has no waypoint tool yet: a level file or `Put` places them.

The Islands have six, one per island (`tools/assets/build_islands.py`).

## Steam Deck

A trip is a jump of many chunks, so the far field replans every ring at once
(`far_rings::next_queue`, "moved far") and the chunks round the arrival stream in from nothing. The
veil keeps that out of view and the body still until the ground is there. It does not make the
replan cheaper: if a trip still hitches on the Deck, the next step is the one the Deck profile
work already names (`rings::plan_with` off the main thread, or replans rate-limited).

## Not built yet

- Travel between planet tiles or worlds (a waypoint on another tile needs a ticket, as a
  doorway does; one-world.md's orbital drop is the map-wide version).
- A map to pick from, costs or cooldowns, party travel, a waypoint prop or marker drawn in the
  world, and the web editor's waypoint tool.
