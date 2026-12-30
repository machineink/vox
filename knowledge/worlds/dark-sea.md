---
type: World
id: dark-sea
title: The Dark Sea
description: The Dark Sea is a hand-built world of black water under a gale, with a pier, a lighthouse and a wreck. Damage is on. It runs as sea on port 7783.
tags:
  - world
  - water
  - hand-built
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/sea/world.ron#L1-L4"
    title: The sea's name and description
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/sea/world.ron#L180-L238"
    title: Settings, doorway and waypoint
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_sea.py#L1-L19"
    title: The builder and what it draws
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/world.rs#L323-L328"
    title: Default world bounds
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/level.rs#L400-L404"
    title: A level with no bounds takes the default
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L52-L53"
    title: The sea runs on port 7783
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/tempest/world.ron#L192-L213"
    title: A half-metre copy is Tempest's first place
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/levels/sea.json
    title: The level the world folder is converted from
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L38-L55"
    title: Every world production runs; Tempest is not one
links:
  - rel: relates-to
    to: orbit-station
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: leads-to
  - rel: relates-to
    to: water
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: world-folder
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: level-file
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: part-of
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

Black water under a gale, rolling in big swells to the edge of the fog. You arrive on the Landing, a basalt island. A lantern-lit pier runs north to the Lighthouse; basalt stacks and an arch stand in the water; a wreck lies on its side in the shallows to the east.[^s1][^s3]

# Rules and settings

- Damage is on. The wind speed setting is 17, the swell setting 1.5 and the time of day is set to 0.0 (midnight).[^s2]
- It is an ordinary world, not a planet. With no bounds of its own it takes the default: 1,024 x 256 x 1,024 blocks (256 x 64 x 256 m).[^s1][^s4][^s5]
- One doorway, the Sky Door, leads up to [Orbit](orbit-station.md), and one waypoint is named "Tempest Landing".[^s2][^s3]

# Source and hosting

`tools/assets/build_sea.py` writes `data/levels/sea.json`, and `data/worlds/sea` is the world folder form of it.[^s3][^s8] vox-host runs `sea@7783`.[^s6]

A copy converted to 0.5 m blocks, `sea-half`, is the first place on the Tempest planet, which production does not run. See [Side and test worlds](test-and-side-worlds.md).[^s7][^s6][^s9]

[^s1]: [The sea's name and description](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/sea/world.ron#L1-L4)
[^s2]: [Settings, doorway and waypoint](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/sea/world.ron#L180-L238)
[^s3]: [The builder and what it draws](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_sea.py#L1-L19)
[^s4]: [Default world bounds](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/world.rs#L323-L328)
[^s5]: [A level with no bounds takes the default](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/level.rs#L400-L404)
[^s6]: [The sea runs on port 7783](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L52-L53)
[^s7]: [A half-metre copy is Tempest's first place](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/tempest/world.ron#L192-L213)
[^s8]: [The level the world folder is converted from](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/levels/sea.json)
[^s9]: [Every world production runs; Tempest is not one](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L38-L55)

## Related

- leads-to: [Orbit](orbit-station.md)
- relates-to: [Water](../game/water.md)
- uses: [World folder (world.ron)](../formats/world-folder.md)
- uses: [Level file (JSON)](../formats/level-file.md)
- part-of: [vox.fail production](../services/vox-fail.md)
