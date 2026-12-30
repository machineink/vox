---
type: System
id: world-generators
title: World generators
description: A world's spec can name a generator (planet, flat, void, place, dungeon or city) made of base, structure and dress layers that claim ground, with templates for buildings and rooms.
tags:
  - worldgen
  - templates
  - dungeons
  - vox-core
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/mod.rs#L1-L20"
    title: The layer stack
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/mod.rs#L230-L265"
    title: The Generator trait
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/registry.rs#L9-L40"
    title: Generators by name
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L1-L135"
    title: Design, templates and claims
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L134-L200"
    title: Dungeon and city as built
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/town/world.ron#L195-L210"
    title: Generated Town's spec
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/dungeons/generated/world.ron#L190-L205"
    title: Generated Crypt's spec
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L296-L330"
    title: Drawn templates
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L552-L600"
    title: Preview, town listing and template reload
  - id: s10
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args
    title: Production host flags
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/world.ron#L182-L183"
    title: Home uses the planet generator
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/ember/world.ron#L196-L197"
    title: Ember uses the planet generator
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/lumen/world.ron#L197-L198"
    title: Lumen uses the planet generator
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/moon/world.ron#L197-L198"
    title: The Moon uses the planet generator
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/tempest/world.ron#L192-L193"
    title: Tempest uses the planet generator
links:
  - rel: part-of
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: planet-generator
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: generated-town
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: generated-crypt
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: dungeons-and-instances
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: settlements
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: world-folder
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
x-vox-state: built
---

# What it is

A generator makes ground that is not stored. It gives any chunk on demand and is pure: the same spec and key give the same blocks on every machine, with integer arithmetic only.[^s1] A world's `world.ron` names it; with no name the world is hand-built.[^s4]

The `Generator` trait has a name, a version that pins its output, layers for a tile, markers (spawn, goal, loot, mobs, lights) and an optional rules zone.[^s2]

# Layers

| kind | job |
| --- | --- |
| base | makes the ground |
| structure | sets works on it |
| dress | carving, scatter, wear |

Every layer first claims its footprint and how the ground meets it (pad, terrace, stilts or ignore), so the ground shapes itself to the buildings.[^s1][^s4]

# Generators

| name | makes | used by |
| --- | --- | --- |
| `planet` | [planet ground](planet-generator.md) | Home, Ember, Lumen, Moon, Tempest |
| `city` | a flat plain with a planned town | Generated Town |
| `dungeon` | rooms and corridors in solid rock, checked walkable from spawn to goal | Generated Crypt |
| `flat`, `void` | a plain, or nothing | tests and builders |
| `place` | one template on a plain | the shrine sample |

[^s3][^s5][^s6][^s7][^s4][^s11][^s12][^s13][^s14][^s15] A party's copy of a generated dungeon gets its own seed, so each party gets its own layout.[^s5]

# Templates

A template is a folder of blocks by name, with material slots, anchors, a ground policy and a surround.[^s4] Cities and dungeons draw from template pools and build a plain version when none fits. A generator can list the missing ones as requests, which a person or Claude answers with a recipe. The model call that would draw a template is not in this repository.[^s8]

# Tools

`vox-host` serves a top-down preview of a generated world. With `--templates-out <dir>` (off by default, and not set in production), a template saved by an editor reaches planet tiles that start afterwards, without a restart.[^s9][^s10]

# Note on the design doc

Its top status line says only steps 1 and 2 are built. The dungeon and city generators that later steps describe are in the code and in world specs.[^s4][^s3][^s6][^s7]

[^s1]: [The layer stack](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/mod.rs#L1-L20)
[^s2]: [The Generator trait](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/mod.rs#L230-L265)
[^s3]: [Generators by name](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/registry.rs#L9-L40)
[^s4]: [Design, templates and claims](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L1-L135)
[^s5]: [Dungeon and city as built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L134-L200)
[^s6]: [Generated Town's spec](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/town/world.ron#L195-L210)
[^s7]: [Generated Crypt's spec](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/dungeons/generated/world.ron#L190-L205)
[^s8]: [Drawn templates](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L296-L330)
[^s9]: [Preview, town listing and template reload](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L552-L600)
[^s10]: [Production host flags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args)
[^s11]: [Home uses the planet generator](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/world.ron#L182-L183)
[^s12]: [Ember uses the planet generator](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/ember/world.ron#L196-L197)
[^s13]: [Lumen uses the planet generator](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/lumen/world.ron#L197-L198)
[^s14]: [The Moon uses the planet generator](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/moon/world.ron#L197-L198)
[^s15]: [Tempest uses the planet generator](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/tempest/world.ron#L192-L193)

## Related

- part-of: [vox-core](../crates/vox-core.md)
- relates-to: [Planet generator](planet-generator.md)
- relates-to: [Generated Town](../worlds/generated-town.md)
- relates-to: [The Generated Crypt](../worlds/generated-crypt.md)
- relates-to: [Dungeons and instances](../game/dungeons-and-instances.md)
- relates-to: [Settlements](../game/settlements.md)
- uses: [World folder (world.ron)](../formats/world-folder.md)
