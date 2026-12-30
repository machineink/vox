---
type: Planet
id: planet-home
title: Home
description: "Home is the main planet: 200 x 200 tiles (51.2 km), wraps east to west, seed 7. Its landing tile holds the yard, the Crypt's gate and the door to the Generated Crypt."
tags:
  - planet
  - world
  - terrain
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/world.ron#L1-L4"
    title: Home's name and description
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/world.ron#L182-L213"
    title: Generator, seed, size and the first places
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/world.ron#L214-L304"
    title: Waypoint shrines, one per land biome
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron#L8-L38"
    title: The planet's numbers, generator version and settlements
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron#L39-L58"
    title: The dungeon entrance and the station
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/yard/world.ron#L189-L202"
    title: The yard's doorway up to Orbit
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L38-L41"
    title: Home is run as home@7781
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args#L22-L25"
    title: Home is listed by its landing tile's id
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L51-L54"
    title: A planet's id leads to its landing tile; tiles are listed
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L41-L46"
    title: A planet tile's height bounds
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron#L5-L7"
    title: Tiles made before version 3 keep older ground
links:
  - rel: relates-to
    to: orbit-station
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: leads-to
  - rel: relates-to
    to: generated-crypt
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: leads-to
  - rel: relates-to
    to: crypt
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: leads-to
  - rel: depends-on
    to: world-folder
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: planet-generator
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

Home is a planet of 200 by 200 tiles, each 256 m across (51.2 km each way). It wraps east to west and has ice at the north and south ends. Blocks are 0.25 m.[^s1] The generator is the planet generator with seed 7.[^s2]

| Number | Value |
| --- | --- |
| Land | 35 % (`land_permille: 350`) |
| Plates | 10 |
| Mountain height setting | 450 m |
| Generator version | 5: version 3's ground with the newer village and town planner |

[^s4]

Tile (39, 154), the landing tile, was made before version 3 and keeps the older ground so stored edits still fit.[^s11] A tile reaches from 128 m below sea level to 2 km above.[^s10]

# The landing tile

| Thing | Where (blocks on tile 39, 154) |
| --- | --- |
| The yard, the first place | centre, laid at y 21 |
| The Crypt's gate ([hand-built Crypt](crypt.md)) | (200, 0), 50 m east |
| Door to the [Generated Crypt](generated-crypt.md) | (200, 40), 10 m south of the gate |
| The yard's waypoint shrine | (-208, 0), 52 m west |

[^s2][^s3][^s5]

The yard has a doorway up to [Orbit](orbit-station.md).[^s6] Orbit also hangs in Home's sky as a station 250 km up, over the landing tile, once round every 12 minutes. That picture is display only.[^s5] Nine more waypoint shrines stand on other tiles, one in each of nine land biomes.[^s3]

# How it runs

vox-host runs it as `home@7781`. The id and the port lead to the landing tile; other tiles are made on their first visit and listed in `atlas-home.db`.[^s7][^s9] The directory lists it as `atlas-home-39-154`, named Home.[^s8]

[^s1]: [Home's name and description](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/world.ron#L1-L4)
[^s2]: [Generator, seed, size and the first places](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/world.ron#L182-L213)
[^s3]: [Waypoint shrines, one per land biome](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/world.ron#L214-L304)
[^s4]: [The planet's numbers, generator version and settlements](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron#L8-L38)
[^s5]: [The dungeon entrance and the station](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron#L39-L58)
[^s6]: [The yard's doorway up to Orbit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/yard/world.ron#L189-L202)
[^s7]: [Home is run as home@7781](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L38-L41)
[^s8]: [Home is listed by its landing tile's id](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args#L22-L25)
[^s9]: [A planet's id leads to its landing tile; tiles are listed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L51-L54)
[^s10]: [A planet tile's height bounds](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L41-L46)
[^s11]: [Tiles made before version 3 keep older ground](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron#L5-L7)

## Related

- leads-to: [Orbit](orbit-station.md)
- leads-to: [The Generated Crypt](generated-crypt.md)
- leads-to: [The Crypt (hand-built)](crypt.md)
- uses: [World folder (world.ron)](../formats/world-folder.md)
- depends-on: [Planet generator](../systems/planet-generator.md)
- part-of: [vox.fail production](../services/vox-fail.md)
