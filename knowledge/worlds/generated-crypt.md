---
type: Dungeon
id: generated-crypt
title: The Generated Crypt
description: "The dungeon:generated instance: rooms and corridors made from a seed, one layout per party copy, monsters, chests and the Crypt Lord. The M1 quest happens here."
tags:
  - dungeon
  - instance
  - combat
  - generator
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/dungeons/generated/world.ron#L176-L217"
    title: Settings, generator parameters and exit
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron#L39-L46"
    title: The doorway on Home
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L599-L622"
    title: Home's doorway, as built
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/dungeon/mod.rs#L126-L131"
    title: A copy's seed comes from its instance id
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/encounters.json
    title: Monster and boss numbers
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/encounter.rs#L13-L21"
    title: How rooms are filled
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/encounters.rs#L1-L40"
    title: When rooms wake and the caps
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1643-L1720"
    title: Instance lifetime, reuse and hourly limit
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L325-L336"
    title: Empty-instance time, instance cap and party size
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args#L49-L52"
    title: Solo dungeons on in production
  - id: s11
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/loot.json
    title: Loot tables
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/templates/crypt_vault/template.ron#L11-L30"
    title: The goal room's one Spawn anchor
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/dungeon/plan.rs#L809-L863"
    title: Where mob markers come from
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L40"
    title: Unverified on vox.fail
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/dungeon/plan.rs#L303-L358"
    title: Rooms are placed at random; the last one is the goal
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L62"
    title: A raid, and so a copy, lasts 3600 s
links:
  - rel: depends-on
    to: dungeons-and-instances
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: world-generators
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: encounters
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: planet-home
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: located-in
  - rel: relates-to
    to: quest-crypt-heart
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: crypt
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

A dungeon made from a seed: rooms and corridors cut from solid rock, an entrance room and a goal room with an altar. The goal is the last room placed, not always the farthest one.[^s15] The template asks for 9 rooms in a box 160 blocks (40 m) square. The roof is open so the top-down camera sees in. Damage is on.[^s1]

Each party gets its own copy. The layout's seed is mixed from the instance id, so a copy keeps its layout while it lives.[^s4]

# Getting in and out

On [Home](planet-home.md)'s landing tile, a doorway 10 m south of the [hand-built Crypt](crypt.md)'s gate leads here. A party starts at the generated entrance, whatever arrival point the doorway names.[^s2][^s3] The way out goes back to the gate on Home.[^s1]

Production's flags give a player with no party a party of one (`--solo-dungeons`).[^s10] There is no record of a signed-in test on the live site.[^s14]

| Limit | Value |
| --- | --- |
| Copy lasts | at most 1 hour[^s8][^s16] |
| Empty copy thrown away | after 5 minutes[^s9] |
| Copies a party may open | 3 an hour[^s8] |
| Players | 8[^s9] |

# Monsters and loot

- A room wakes when a player comes within 24 m, not before 5 s after the first arrival. It wakes once.[^s5][^s7]
- Rooms get skeletons and archers (3 to 1), more for larger parties, at most 6 a room. The entrance stays empty; one instance gets at most 200.[^s5][^s6][^s7][^s13]
- The goal room has the [Crypt Lord](../content/crypt-lord.md). A party of two or more also gets one skeleton per spare monster spot there. The shipped goal template `crypt_vault` has no spare spot, so a room built from it has none.[^s5][^s6][^s12][^s13]
- Loot markers are chests that open once. Monsters drop coins, arrows or potions.[^s7][^s11]

A player who joins after a room woke finds it planned for the smaller party.[^s7]

[^s1]: [Settings, generator parameters and exit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/dungeons/generated/world.ron#L176-L217)
[^s2]: [The doorway on Home](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron#L39-L46)
[^s3]: [Home's doorway, as built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L599-L622)
[^s4]: [A copy's seed comes from its instance id](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/dungeon/mod.rs#L126-L131)
[^s5]: [Monster and boss numbers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/encounters.json)
[^s6]: [How rooms are filled](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/encounter.rs#L13-L21)
[^s7]: [When rooms wake and the caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/encounters.rs#L1-L40)
[^s8]: [Instance lifetime, reuse and hourly limit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1643-L1720)
[^s9]: [Empty-instance time, instance cap and party size](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L325-L336)
[^s10]: [Solo dungeons on in production](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args#L49-L52)
[^s11]: [Loot tables](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/loot.json)
[^s12]: [The goal room's one Spawn anchor](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/templates/crypt_vault/template.ron#L11-L30)
[^s13]: [Where mob markers come from](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/dungeon/plan.rs#L809-L863)
[^s14]: [Unverified on vox.fail](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L40)
[^s15]: [Rooms are placed at random; the last one is the goal](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/dungeon/plan.rs#L303-L358)
[^s16]: [A raid, and so a copy, lasts 3600 s](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L62)

## Related

- depends-on: [Dungeons and instances](../game/dungeons-and-instances.md)
- depends-on: [World generators](../systems/world-generators.md)
- depends-on: [Encounters](../game/encounters.md)
- located-in: [Home](planet-home.md)
- relates-to: [The Crypt's Heart](../content/quest-crypt-heart.md)
- relates-to: [The Crypt (hand-built)](crypt.md)
