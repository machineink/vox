---
type: Planet
id: planet-moon
title: The Moon
description: The Moon is a small airless planet of 40 x 40 tiles (10 km), seed 31, with low gravity. You reach it through the station's lander and land at the Lander's Base.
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
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/moon/world.ron#L1-L4"
    title: The Moon's name and description
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/moon/world.ron#L180-L213"
    title: Sky, weather, seed and the base's place
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/moon/world.ron#L214-L253"
    title: Four waypoint shrines
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/moon/planet.ron#L1-L35"
    title: The Moon's numbers and biome swaps
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/moon_base/world.ron#L180-L216"
    title: The base's gate and waypoint
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/orbit/world.ron#L294-L306"
    title: The lander's doorway in Orbit
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/biomes.json#L317-L360"
    title: Biomes, including regolith's gravity
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L47-L48"
    title: The Moon runs on port 7786
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/moon_base/world.ron#L1-L3"
    title: The landing pad at the base
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/orbit/world.ron#L3"
    title: The lander is docked to the north of the station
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
    to: biomes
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

A moon of 40 by 40 tiles, each 256 m across (10 km each way), wrapping east to west: grey regolith, craggy highlands and caves, no water, no weather and a black sky.[^s1] Seed 31.[^s2]

| Number | Value |
| --- | --- |
| Land | 100 % |
| Plates | 20 |
| Mountain height setting | 700 m |
| Erosion, lakes, animals, settlements | none |
| Temperature offset | -30 C |
| Biomes | all swapped to `regolith` |

[^s4]

Gravity on regolith is 0.35 of normal.[^s7]

# First place

The Lander's Base (`data/worlds/moon_base`) stands on tile (0, 19) at y 316. You arrive on a ringed landing pad.[^s2][^s9] It has a waypoint and a gate north of the pad back up to [Orbit](orbit-station.md).[^s5] Four more waypoint shrines stand on other tiles.[^s3]

# Getting there

In Orbit, the lander docked to the north has a doorway that leads to the base.[^s6][^s10] vox-host runs `moon@7786`.[^s8]

[^s1]: [The Moon's name and description](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/moon/world.ron#L1-L4)
[^s2]: [Sky, weather, seed and the base's place](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/moon/world.ron#L180-L213)
[^s3]: [Four waypoint shrines](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/moon/world.ron#L214-L253)
[^s4]: [The Moon's numbers and biome swaps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/moon/planet.ron#L1-L35)
[^s5]: [The base's gate and waypoint](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/moon_base/world.ron#L180-L216)
[^s6]: [The lander's doorway in Orbit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/orbit/world.ron#L294-L306)
[^s7]: [Biomes, including regolith's gravity](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/biomes.json#L317-L360)
[^s8]: [The Moon runs on port 7786](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L47-L48)
[^s9]: [The landing pad at the base](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/moon_base/world.ron#L1-L3)
[^s10]: [The lander is docked to the north of the station](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/orbit/world.ron#L3)

## Related

- leads-to: [Orbit](orbit-station.md)
- depends-on: [Planet generator](../systems/planet-generator.md)
- depends-on: [Biomes](../game/biomes.md)
- uses: [World folder (world.ron)](../formats/world-folder.md)
- part-of: [vox.fail production](../services/vox-fail.md)
