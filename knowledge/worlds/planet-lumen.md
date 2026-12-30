---
type: Planet
id: planet-lumen
title: Lumen
description: Lumen is a pale planet of white salt flats, 100 x 100 tiles (25.6 km), seed 23. The old Void scene is its first place, with doors to other worlds.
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
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/lumen/world.ron#L1-L4"
    title: Lumen's name and description
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/lumen/world.ron#L180-L213"
    title: Sky, generator, seed and the Circle's place
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/lumen/world.ron#L214-L253"
    title: Four waypoint shrines
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/lumen/planet.ron#L1-L31"
    title: Lumen's numbers and biome swaps
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/void/world.ron#L231-L301"
    title: The Circle's doorways
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/orbit/world.ron#L281-L293"
    title: Orbit's gate to the Circle
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L45-L46"
    title: Lumen runs on port 7785
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L40-L44"
    title: Ports of Home and Ember
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L52-L55"
    title: Ports of the sea and Orbit
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/ember/world.ron#L201-L204"
    title: The Islands are a place on Ember
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/sea/world.ron#L1-L2"
    title: The Dark Sea
links:
  - rel: relates-to
    to: orbit-station
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: leads-to
  - rel: relates-to
    to: planet-home
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: leads-to
  - rel: relates-to
    to: planet-ember
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: leads-to
  - rel: relates-to
    to: crypt
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: leads-to
  - rel: relates-to
    to: dark-sea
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

Lumen is a planet of 100 by 100 tiles, each 256 m across (25.6 km each way), wrapping east to west. It is white salt flats, low and smooth, with still lakes and shallow seas, in bright fog under three faint moons.[^s1] Seed 23.[^s2]

| Number | Value |
| --- | --- |
| Land | 70 % |
| Plates | 6 |
| Mountain height setting | 160 m |
| Animals, settlements, ice rows | none |
| Land biomes | all swapped to `salt_flats` |

[^s4]

# First place

The Circle, the hand-built scene that used to be the Void world (`data/worlds/void`), stands on tile (29, 22) at y 60.[^s2] Four waypoint shrines stand on other tiles.[^s3]

The Circle's doorways lead to:[^s5]

| Doorway | Leads to |
| --- | --- |
| North | [Home](planet-home.md)'s yard (`:7781`)[^s8] |
| West | the Islands on [Ember](planet-ember.md) (`:7782`)[^s8][^s10] |
| East | [the Dark Sea](dark-sea.md) (`:7783`)[^s9][^s11] |
| South | a party's copy of the [hand-built Crypt](crypt.md) |
| Up the stair | [Orbit](orbit-station.md) (`:7784`)[^s9] |

# Getting there

[Orbit](orbit-station.md)'s south gate leads to the Circle.[^s6] vox-host runs it as `lumen@7785`.[^s7]

[^s1]: [Lumen's name and description](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/lumen/world.ron#L1-L4)
[^s2]: [Sky, generator, seed and the Circle's place](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/lumen/world.ron#L180-L213)
[^s3]: [Four waypoint shrines](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/lumen/world.ron#L214-L253)
[^s4]: [Lumen's numbers and biome swaps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/lumen/planet.ron#L1-L31)
[^s5]: [The Circle's doorways](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/void/world.ron#L231-L301)
[^s6]: [Orbit's gate to the Circle](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/orbit/world.ron#L281-L293)
[^s7]: [Lumen runs on port 7785](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L45-L46)
[^s8]: [Ports of Home and Ember](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L40-L44)
[^s9]: [Ports of the sea and Orbit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L52-L55)
[^s10]: [The Islands are a place on Ember](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/ember/world.ron#L201-L204)
[^s11]: [The Dark Sea](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/sea/world.ron#L1-L2)

## Related

- leads-to: [Orbit](orbit-station.md)
- leads-to: [Home](planet-home.md)
- leads-to: [Ember](planet-ember.md)
- leads-to: [The Crypt (hand-built)](crypt.md)
- leads-to: [The Dark Sea](dark-sea.md)
- depends-on: [Planet generator](../systems/planet-generator.md)
- uses: [World folder (world.ron)](../formats/world-folder.md)
- part-of: [vox.fail production](../services/vox-fail.md)
