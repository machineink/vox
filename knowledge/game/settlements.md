---
type: Game System
id: settlements
title: Settlements
description: Home's ground carries generated farmsteads, wells, cabins, ruins, and on newer tiles villages and towns, all computed from the seed and tile. Other planets have none.
tags:
  - generation
  - planet
  - buildings
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/settlements/mod.rs#L1-L13"
    title: Farmsteads, cabins, ruins
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/settlements/villages.rs#L1-L11"
    title: Villages and towns
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron#L13-L40"
    title: Home's settlement numbers
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/settlements/write.rs#L1-L20"
    title: Levelling and stamping
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-settlements.md#L182-L200"
    title: Old tiles and no version bump
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-settlements.md#L303-L323"
    title: Seen in the client
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/settlements/villages.rs#L55-L66"
    title: Roles and rules
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/stock.rs#L110-L155"
    title: Village people
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-settlements.md#L1-L5"
    title: Stale status line
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/ember/planet.ron#L14"
    title: Ember has none
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L288-L333"
    title: When a tile gets village people
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/settlements/mod.rs#L327-L330"
    title: A site with no suitable ground is dropped
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-settlements.md#L19-L21"
    title: Never stored, only player edits
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/lumen/planet.ron#L16"
    title: Lumen has none
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/moon/planet.ron#L17"
    title: The Moon has none
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/tempest/planet.ron#L23-L24"
    title: Tempest has none
links:
  - rel: part-of
    to: planet-generator
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: planet-home
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: agents
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: plots-and-land-rights
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: derived-from
    to: planet-settlements-g5
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
x-vox-state: built
---

# What is generated

| Site | Chance per land tile |
| --- | --- |
| Farmstead (house and well) | 700 in 1000 |
| Cabins | up to two |
| Ruins | up to two |
| Village | 150 in 1000 |
| Town | 30 in 1000 |

[^s1][^s3]

The plan is a pure function of the seed, the tile and the planet's numbers, integers only, so every machine agrees. Sites on unsuitable ground are dropped.[^s1][^s2][^s12] Each site levels a pad and stamps its building; nothing is stored, only player edits.[^s4][^s13] A village or town is a city from the city generator, set on flat dry ground near water.[^s2]

# Where

Only Home turns settlements on (`settlement_permille: 1000`, generator 5); Ember has 0.[^s3][^s10][^s14][^s15][^s16] Tiles made before are listed when the host starts and keep their old ground.[^s3][^s5] The server writes the buildings into chunks, so the planet's version did not change.[^s5]

# Life in them

A village or town is a `city` rules zone with a market plaza and guards.[^s7] The server adds a mayor, a shopkeeper, a farmer and guards (one in a village, two in a town), except on a tile whose hand-made place has its own agents.[^s3][^s8][^s11]

# Checked

A farmstead, a well and a ruin were seen in the real client. A cabin was not, and no source records a village seen on the live site.[^s6]

The design note's first line still says nothing is built. It is.[^s9][^s6]

[^s1]: [Farmsteads, cabins, ruins](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/settlements/mod.rs#L1-L13)
[^s2]: [Villages and towns](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/settlements/villages.rs#L1-L11)
[^s3]: [Home's settlement numbers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron#L13-L40)
[^s4]: [Levelling and stamping](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/settlements/write.rs#L1-L20)
[^s5]: [Old tiles and no version bump](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-settlements.md#L182-L200)
[^s6]: [Seen in the client](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-settlements.md#L303-L323)
[^s7]: [Roles and rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/settlements/villages.rs#L55-L66)
[^s8]: [Village people](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/stock.rs#L110-L155)
[^s9]: [Stale status line](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-settlements.md#L1-L5)
[^s10]: [Ember has none](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/ember/planet.ron#L14)
[^s11]: [When a tile gets village people](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L288-L333)
[^s12]: [A site with no suitable ground is dropped](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/settlements/mod.rs#L327-L330)
[^s13]: [Never stored, only player edits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-settlements.md#L19-L21)
[^s14]: [Lumen has none](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/lumen/planet.ron#L16)
[^s15]: [The Moon has none](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/moon/planet.ron#L17)
[^s16]: [Tempest has none](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/tempest/planet.ron#L23-L24)

## Related

- part-of: [Planet generator](../systems/planet-generator.md)
- relates-to: [Home](../worlds/planet-home.md)
- relates-to: [Agents (people, animals and monsters)](agents.md)
- relates-to: [Plots and laws of a place](plots-and-land-rights.md)
- implements: [Generated settlements in 0.5.7](../decisions/planet-settlements-g5.md)
