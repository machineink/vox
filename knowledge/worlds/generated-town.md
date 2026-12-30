---
type: World
id: generated-town
title: Generated Town
description: "A listed world whose town is made from a seed: a 256-block grid of streets and buildings on a flat plain, run as town on port 7787."
tags:
  - world
  - generator
  - settlement
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/town/world.ron#L1-L4"
    title: The town's name and description
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/town/world.ron#L192-L220"
    title: The City generator's parameters
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L185-L217"
    title: How the city generator works
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L569-L577"
    title: The town in the world list
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L457-L473"
    title: City additions, off by default
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L49-L52"
    title: Town runs on port 7787
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args#L35-L36"
    title: Town is listed as Generated Town
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L527-L534"
    title: City rivers and bridges
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L475-L483"
    title: Planet entrances
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron#L44-L46"
    title: Home's entrance leads to the generated dungeon
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L290-L294"
    title: The town's guard markers are positions
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L290-L301"
    title: Village people are put on planet tiles
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L513-L526"
    title: Guard harm as built
links:
  - rel: depends-on
    to: world-generators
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
  - rel: part-of
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

A town made from a seed: streets, a plaza, lots and buildings on a flat plain. Changing the seed or layout gives another town.[^s1]

| Parameter | Value |
| --- | --- |
| Seed | 1 |
| Layout | `Grid` (also possible: `Radial`, `Organic`)[^s1] |
| Size | 256 x 256 blocks (64 x 64 m) |
| Street spacing, road width | 32 blocks, 5 blocks |
| Template pool, rules zone | `town`, `city` |

[^s2]

Houses come from the town templates where one fits; otherwise the generator builds one to size. The planner puts a spawn on the plaza and markers for guards, shopkeepers and a mayor.[^s3]

# How it runs

vox-host runs `town@7787`; the world starts on the first visit and stops when idle.[^s6][^s4] The directory lists it as Generated Town.[^s7]

You reach it from the world list.[^s4]

# Not used here

The city generator can also make second storeys, a wall with gates, trees on empty lots, and a river with bridges. All are off by default and this town turns none on.[^s2][^s5][^s8] A planet entrance can lead to a standalone world, but none leads here.[^s9][^s10]

# People

The guard, shopkeeper and mayor markers are only positions here: no people stand on them.[^s11][^s12] In villages and towns on a planet, a guard may strike a player who is wanted, where damage is on.[^s12][^s13]

[^s1]: [The town's name and description](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/town/world.ron#L1-L4)
[^s2]: [The City generator's parameters](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/town/world.ron#L192-L220)
[^s3]: [How the city generator works](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L185-L217)
[^s4]: [The town in the world list](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L569-L577)
[^s5]: [City additions, off by default](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L457-L473)
[^s6]: [Town runs on port 7787](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L49-L52)
[^s7]: [Town is listed as Generated Town](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args#L35-L36)
[^s8]: [City rivers and bridges](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L527-L534)
[^s9]: [Planet entrances](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L475-L483)
[^s10]: [Home's entrance leads to the generated dungeon](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron#L44-L46)
[^s11]: [The town's guard markers are positions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L290-L294)
[^s12]: [Village people are put on planet tiles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L290-L301)
[^s13]: [Guard harm as built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L513-L526)

## Related

- depends-on: [World generators](../systems/world-generators.md)
- relates-to: [Settlements](../game/settlements.md)
- uses: [World folder (world.ron)](../formats/world-folder.md)
- part-of: [vox.fail production](../services/vox-fail.md)
