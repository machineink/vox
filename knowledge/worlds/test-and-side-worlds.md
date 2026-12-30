---
type: World
id: test-and-side-worlds
title: Side and test worlds
description: "The world folders that production does not run as worlds of their own: places laid on planets (yard, Islands, Void, shrines), Tempest, the block showcase and dungeons."
tags:
  - world
  - testing
  - content
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L38-L55"
    title: The worlds production runs
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/world.ron#L187-L304"
    title: Places on Home
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/ember/world.ron#L201-L252"
    title: Places on Ember
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/lumen/world.ron#L202-L253"
    title: Places on Lumen
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/moon/world.ron#L202-L253"
    title: Places on the Moon
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/tempest/world.ron#L192-L213"
    title: Tempest and its sea place
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-block-size.md#L67-L96"
    title: Half-metre blocks and Tempest
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/blocks/world.ron#L1-L4"
    title: The block showcase
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/scene-planets.md#L69-L70"
    title: The Void is kept for benchmarks only
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_waypoint_shrines.py#L1-L10"
    title: The shrine builder
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L396-L404"
    title: Limbo answers to void
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/limbo/world.ron#L207"
    title: Limbo has no entities
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L21"
    title: The --instances flag
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L315-L322"
    title: The default dungeon folder
links:
  - rel: depends-on
    to: world-folder
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: relates-to
    to: planet-home
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: planet-ember
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: planet-lumen
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: planet-moon
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: dark-sea
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: witness-script
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What production runs

Production's host names eight worlds: `limbo`, `home`, `ember`, `lumen`, `moon`, `town`, `sea` and `orbit`. Dungeons are run as instances.[^s1][^s13][^s14]

# The other folders in `data/worlds`

| Folder | What it is | In production |
| --- | --- | --- |
| `yard`, `crypt_gate`, `way_yard` | places on [Home](planet-home.md)[^s2] | as part of Home |
| `way_<biome>` (9 more on Home) | waypoint shrines, one per biome[^s2][^s10] | as part of Home |
| `islands`, `way_ember_*` | places on [Ember](planet-ember.md)[^s3] | as part of Ember |
| `void`, `way_lumen_*` | places on [Lumen](planet-lumen.md)[^s4] | as part of Lumen |
| `moon_base`, `way_moon_*` | places on [the Moon](planet-moon.md)[^s5] | as part of the Moon |
| `tempest` | ocean planet, 256 x 128 tiles of 512 m, 0.5 m blocks[^s6][^s7] | no[^s1] |
| `sea-half` | the Dark Sea halved to 0.5 m blocks, Tempest's first place[^s6][^s7] | no |
| `blocks` | a wall of block panels, to look at blocks[^s8] | no |
| `dungeons/crypt`, `dungeons/generated` | the [Crypt](crypt.md) and [Generated Crypt](generated-crypt.md) | as instances[^s13][^s14] |

The `way_*` folders are small outdoor shrine pads, not rooms.[^s10]

# Notes

- `tempest` and `sea-half` are the only world data here with 0.5 m blocks. Its design note planned a doorway from Limbo; Limbo has none.[^s6][^s7][^s12]
- `void` as a standalone world is kept for benchmarks only; the id `void` in production now means [Limbo](limbo.md).[^s9][^s11]
- `tempest` can be served by hand with `vox-host --world tempest`.[^s7]

[^s1]: [The worlds production runs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L38-L55)
[^s2]: [Places on Home](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/world.ron#L187-L304)
[^s3]: [Places on Ember](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/ember/world.ron#L201-L252)
[^s4]: [Places on Lumen](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/lumen/world.ron#L202-L253)
[^s5]: [Places on the Moon](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/moon/world.ron#L202-L253)
[^s6]: [Tempest and its sea place](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/tempest/world.ron#L192-L213)
[^s7]: [Half-metre blocks and Tempest](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-block-size.md#L67-L96)
[^s8]: [The block showcase](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/blocks/world.ron#L1-L4)
[^s9]: [The Void is kept for benchmarks only](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/scene-planets.md#L69-L70)
[^s10]: [The shrine builder](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_waypoint_shrines.py#L1-L10)
[^s11]: [Limbo answers to void](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L396-L404)
[^s12]: [Limbo has no entities](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/limbo/world.ron#L207)
[^s13]: [The --instances flag](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L21)
[^s14]: [The default dungeon folder](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L315-L322)

## Related

- uses: [World folder (world.ron)](../formats/world-folder.md)
- relates-to: [Home](planet-home.md)
- relates-to: [Ember](planet-ember.md)
- relates-to: [Lumen](planet-lumen.md)
- relates-to: [The Moon](planet-moon.md)
- relates-to: [The Dark Sea](dark-sea.md)
- relates-to: [Witness script](../formats/witness-script.md)
