---
type: Decision
id: lanternford-city
title: "Lanternford: a city wider than a tile replaces the yard"
description: Home's first place is a 1 km walled city; places may span tiles, tiles re-lay changed places, and the townsfolk are agents.
tags:
  - world
  - planet
  - places
  - agents
generated:
  by: pi-agent/claude-opus-5-5
  at: 2027-01-01T21:58:38Z
status: stable
x-vox-state: built
sources:
  - id: s1
    resource: docs/decisions/0008-the-planet-and-limbo.md
  - id: s2
    resource: tools/assets/build_city.py
  - id: s3
    resource: bins/vox-server/src/world/open_helpers.rs
links:
  - rel: relates-to
    to: zones-and-regions
    by: pi-agent/claude-opus-5-5
    at: 2027-01-01T21:58:38Z
---

Lanternford, a walled city a kilometre across laid out the way Smaug's New Darkhaven is (its own names), replaces the yard as the first place on the planet Home (0.10.1).

- **A place may be wider than its tile.** Every tile its footprint reaches lays its part: its own ground, the chunks it borrows from neighbours, and its far tiles. Entities (doorways, waypoints, box triggers, placed agents) go to the tile they stand on; a tile takes the agent files of every place that reaches it. The owner chose this over cutting the city into one place per tile, so later large places need no cutting.
- **A tile whose places change lays them afresh**: a `places` line in its meta; on a change the edits stored under the places' footprints go and the places' entities are replaced. Editors' entities and edits elsewhere stay.
- **The city's people are agents**: shopkeepers (role `shopkeeper`, stock on the blackboard), givers, guild masters, guards and townsfolk, with their files in the city's folder. No wire change.
- **Scale**: a block is 0.25 m and characters stand 1.65 to 1.85 m, so doors are 2.25 m (houses) to 3 m (halls), a storey 3 m, counters 1 m, tables 0.75 m, seats and beds 0.5 m, steps 0.5 m. [^s1][^s2][^s3]

[^s1]: docs/decisions/0008-the-planet-and-limbo.md
[^s2]: tools/assets/build_city.py
[^s3]: bins/vox-server/src/world/open_helpers.rs

## Related

- relates-to: [Zones are 16 x 16 chunk columns, regions are 32 x 32 zones](zones-and-regions.md)
