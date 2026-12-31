---
type: Character
id: crypt-lord
title: The Crypt Lord
description: "The boss of the Generated Crypt: 20 half-hearts for a lone player, up to 80 for a large party, with a sword swing and an area slam. Its kill advances the quest."
tags:
  - character
  - boss
  - combat
generated:
  by: pi-agent/claude-opus-5-6
  at: 2026-12-31T18:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/dungeons/generated/agents/defs.json#L26-L36"
    title: The Crypt Lord's definition
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/dungeons/generated/agents/brains/crypt_boss.json
    title: Its behaviour tree
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/abilities.json#L4-L41"
    title: Cleave and slam numbers
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/encounters.json
    title: Boss, minions, leash and party scaling
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/encounter.rs#L220-L245"
    title: Scale, boss placement and minions
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/combat.rs#L89-L94"
    title: The scale's limits
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/loot.json#L24-L44"
    title: The boss's loot table
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/loot.rs#L61-L88"
    title: Each nearby party member gets a copy
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/health.rs#L5-L12"
    title: Health is counted in half-hearts
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/templates/crypt_vault/template.ron#L11-L30"
    title: The goal room's one Spawn anchor
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/dungeon/plan.rs#L809-L863"
    title: Where mob markers come from
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/encounters.rs#L12-L14"
    title: The party is counted when a room wakes
  - id: s92
    resource: "https://github.com/machineink/vox/blob/33823069a7c5b338842ee1956c90a1480d4cb944/data/worlds/dungeons/generated/agents/defs.json"
    title: The crypt's agents
links:
  - rel: part-of
    to: generated-crypt
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: located-in
  - rel: depends-on
    to: encounters
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: combat
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: quest-crypt-heart
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Numbers

| Thing | Value |
| --- | --- |
| Def | `crypt_lord`, shown as "Crypt Lord", looks like `crypt_lord`, a crowned skeleton[^s92] |
| Health, one player | 20 half-hearts, the same as a player's maximum |
| Speed | 1.0 m/s |
| Notices players at | 14 m |
| Leash | 24 m |

[^s1][^s4][^s5][^s9]

Health grows by half for each player past the first, up to 4 times (80 half-hearts). The party is counted when the room wakes.[^s4][^s5][^s6][^s12]

# Attacks

| Ability | Shape | Damage (half-hearts) | Knock-back | Brain waits |
| --- | --- | --- | --- | --- |
| `cleave` | 100 degree arc, 2.5 m | 3 to 4 | 1 m | 5 s |
| `slam` | full circle, 3 m, 0.4 s wind-up | 2 to 3 | 1.5 m | 10 s |

[^s2][^s3]

With a player within 14 m it follows the nearest, and attacks within 2.5 m, trying slam before cleave. Otherwise it wanders.[^s2]

# Company and loot

With two or more players it gets one skeleton minion for each other monster spot in its room. The shipped goal template, `crypt_vault`, has only one spot, which the boss takes, so a goal room built from it has no minions. Alone, nothing else stands there.[^s4][^s5][^s10][^s11] It drops 40 to 60 copper coins plus an iron sword or a hunting bow.[^s7] One roll is made and each party member near the kill gets a copy.[^s8]

[^s1]: [The Crypt Lord's definition](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/dungeons/generated/agents/defs.json#L26-L36)
[^s2]: [Its behaviour tree](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/dungeons/generated/agents/brains/crypt_boss.json)
[^s3]: [Cleave and slam numbers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/abilities.json#L4-L41)
[^s4]: [Boss, minions, leash and party scaling](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/encounters.json)
[^s5]: [Scale, boss placement and minions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/encounter.rs#L220-L245)
[^s6]: [The scale's limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/combat.rs#L89-L94)
[^s7]: [The boss's loot table](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/loot.json#L24-L44)
[^s8]: [Each nearby party member gets a copy](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/loot.rs#L61-L88)
[^s9]: [Health is counted in half-hearts](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/health.rs#L5-L12)
[^s10]: [The goal room's one Spawn anchor](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/templates/crypt_vault/template.ron#L11-L30)
[^s11]: [Where mob markers come from](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/dungeon/plan.rs#L809-L863)
[^s12]: [The party is counted when a room wakes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/encounters.rs#L12-L14)
[^s92]: [The crypt's agents](https://github.com/machineink/vox/blob/33823069a7c5b338842ee1956c90a1480d4cb944/data/worlds/dungeons/generated/agents/defs.json)

## Related

- located-in: [The Generated Crypt](../worlds/generated-crypt.md)
- depends-on: [Encounters](../game/encounters.md)
- depends-on: [Combat](../game/combat.md)
- relates-to: [The Crypt's Heart](quest-crypt-heart.md)
