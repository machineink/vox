---
type: Decision
id: planet-settlements-g5
title: Generated settlements in 0.5.7
description: Release 0.5.7 put generated farmsteads, cabins and ruins on the planet, planned from the seed and switched by a planet setting. Tiles already visited get none. Generator 5 later added villages and towns.
tags:
  - planet
  - settlements
  - procgen
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.7.md
    title: "0.5.7 release notes"
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/planet-settlements-g5.md
    title: "Old note: decisions and owner defaults"
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/settlements/mod.rs#L1-L40"
    title: The settlement planner
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron
    title: Home's planet settings
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L325-L390"
    title: Generator 5, villages and towns, as built
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-settlements.md#L1-L32"
    title: Settlement design summary and gate
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/mod.rs#L601-L634"
    title: The two skip lists and their caps
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L234-L262"
    title: How the host loads the lists
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/skip.rs#L5-L20"
    title: When each list is filled
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/settlements/villages.rs#L192-L197"
    title: No villages at settlement_permille 0
links:
  - rel: relates-to
    to: planet-generator
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: settlements
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: planet-home
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: planet-graph-and-vocabularies
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: playtest-plan-in-six-goals
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

The first cut of planet buildings, 0.5.7, has farmsteads (a house and a well), cabins and ruins, each on a levelled pad. They are a pure function of the seed and the tile, and are never stored. Only player edits are stored.[^s1][^s3][^s6]

- The switch is `settlement_permille` in `planet.ron`. 0 is the default; Home sets 1000.[^s1][^s3][^s4]
- The planet's generator version was not raised, so 0.5.x clients kept working.[^s1]
- The host listed every tile made before the release, and those tiles get no buildings.[^s1]
- The skip list is all or nothing: if it holds more than 256 tiles or can't be read, the planet makes no settlements at all, villages included, and the host only logs a warning.[^s7][^s8][^s10] The village list has the same rule with a cap of 4,096 tiles, and turns off only villages and towns.[^s7][^s8] Each list is filled once, at the first host start that has the feature (for villages, on generator 5), not when a switch is turned on, so check the planet's tile count before that start.[^s8][^s9]
- Every site lies inside one tile.[^s3][^s6]

# Why

The owner asked for a lot more buildings.[^s6] The version was not raised because the server rewrites tile settings to the current version and 0.5.x clients refused any other, which would have silently lost biomes, plants, the clock and the sky.[^s2]

An old note records defaults the owner may veto: lightning and fire may burn generated buildings, and players break them like ground.[^s2]

# Today

Home now sets `generator: 5`. Its ground is generator 3's, byte for byte, but the planner reads its chances from data in `planet.ron` and may place a village or a town on flat ground near water. Tiles that existed at the switch get no village.[^s4][^s5] Villages also got laws and people.[^s5]

The 0.5.7 sources speak of villages as later work, and the settlement design still says "nothing built". Both are out of date.[^s1][^s5][^s6] This note does not record a check of villages on the live site.[^s5] See [Settlements](../game/settlements.md).[^s5]

[^s1]: [0.5.7 release notes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.7.md)
[^s2]: [Old note: decisions and owner defaults](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/planet-settlements-g5.md)
[^s3]: [The settlement planner](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/settlements/mod.rs#L1-L40)
[^s4]: [Home's planet settings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron)
[^s5]: [Generator 5, villages and towns, as built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L325-L390)
[^s6]: [Settlement design summary and gate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-settlements.md#L1-L32)
[^s7]: [The two skip lists and their caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/mod.rs#L601-L634)
[^s8]: [How the host loads the lists](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L234-L262)
[^s9]: [When each list is filled](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/skip.rs#L5-L20)
[^s10]: [No villages at settlement_permille 0](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/settlements/villages.rs#L192-L197)

## Related

- relates-to: [Planet generator](../systems/planet-generator.md)
- relates-to: [Settlements](../game/settlements.md)
- relates-to: [Home](../worlds/planet-home.md)
- relates-to: [A planet graph from vocabularies (proposed)](planet-graph-and-vocabularies.md)
- relates-to: [The 2026-12-06 playtest in six goals](playtest-plan-in-six-goals.md)
