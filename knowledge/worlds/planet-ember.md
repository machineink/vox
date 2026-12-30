---
type: Planet
id: planet-ember
title: Ember
description: Ember is a hot volcanic planet, 100 x 100 tiles (25.6 km), seed 11. The Islands are its first place, floating over a caldera. It keeps the Islands' old port 7782.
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
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/ember/world.ron#L1-L4"
    title: Ember's name and description
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/ember/world.ron#L180-L212"
    title: Sky, generator, seed and the Islands' place
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/ember/world.ron#L213-L252"
    title: Four waypoint shrines
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/ember/planet.ron#L1-L28"
    title: Ember's numbers and biome swaps
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/islands/world.ron#L1-L4"
    title: The Islands scene
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L42-L45"
    title: Ember runs on the Islands' old port
  - id: s7
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/scene-planets.md
    title: Scenes as planets
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/orbit/world.ron#L268-L280"
    title: Orbit's gate to the islands
links:
  - rel: relates-to
    to: orbit-station
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: leads-to
  - rel: depends-on
    to: planet-generator
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: world-folder
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: part-of
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

Ember is a hot planet of 100 by 100 tiles, each 256 m across (25.6 km each way), wrapping east to west: cinder fields, ash wastes, black rock mountains and a dark sea, under dark fog and three moons.[^s1] Seed 11.[^s2]

It uses [Home](planet-home.md)'s generator with different numbers:[^s4]

| Number | Value |
| --- | --- |
| Land | 45 % |
| Mountain height setting | 900 m |
| Temperature offset | +22 C |
| Ice rows, settlements | none |
| Biomes | swapped to `cinder`, `ash_wastes` and `mountain` |

# First place

The Islands, a hand-built scene of floating islands (the Threshold, Ember Wastes, Crystal Hollow, the Shattered Keep, The Dark, Magma Falls), stand on tile (51, 25) at y 286. The ground under them is flattened to a caldera floor 50 m below the plaza.[^s2][^s5][^s7] Four waypoint shrines stand on other tiles.[^s3]

# Getting there

[Orbit](orbit-station.md)'s east gate leads to the Islands at port 7782.[^s8] vox-host runs `ember@7782`, so doorways that named the Islands' port still arrive.[^s6]

# Not done

Edits saved in production's old `islands.db` were not carried onto Ember's landing tile, per the design note of 2026-12-13. Ember's seas are water; there are no magma seas.[^s7]

[^s1]: [Ember's name and description](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/ember/world.ron#L1-L4)
[^s2]: [Sky, generator, seed and the Islands' place](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/ember/world.ron#L180-L212)
[^s3]: [Four waypoint shrines](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/ember/world.ron#L213-L252)
[^s4]: [Ember's numbers and biome swaps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/ember/planet.ron#L1-L28)
[^s5]: [The Islands scene](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/islands/world.ron#L1-L4)
[^s6]: [Ember runs on the Islands' old port](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L42-L45)
[^s7]: [Scenes as planets](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/scene-planets.md)
[^s8]: [Orbit's gate to the islands](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/orbit/world.ron#L268-L280)

## Related

- leads-to: [Orbit](orbit-station.md)
- depends-on: [Planet generator](../systems/planet-generator.md)
- uses: [World folder (world.ron)](../formats/world-folder.md)
- part-of: [vox.fail production](../services/vox-fail.md)
