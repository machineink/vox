---
type: Game System
id: encounters
title: Encounters
description: A party's copy of a generated dungeon fills each room with mobs and chests when a player comes near, and puts a boss in the goal room. Numbers are in data/encounters.json.
tags:
  - dungeon
  - combat
  - server
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/encounters.json
    title: Encounter numbers
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/encounters.rs#L1-L40"
    title: When rooms wake, caps
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/encounters.rs#L85-L113"
    title: Which worlds have encounters
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/encounters.rs#L131-L186"
    title: Waking a room
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/encounter.rs#L1-L22"
    title: Scaling rules
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/templates/crypt_vault/template.ron#L25-L33"
    title: The goal room's one Spawn anchor
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/dungeon/plan.rs#L809-L863"
    title: Where mob markers come from
links:
  - rel: part-of
    to: dungeons-and-instances
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: generated-crypt
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: loot
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: agents
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Where they happen

Only a party's copy (an instance) of a generated dungeon world has encounters. The pool must be listed in `data/encounters.json`; today only `crypt` is. Rooms are filled once, by the open that seeds the copy. A restart does not put mobs back.[^s1][^s2][^s3]

# Waking

A room wakes when a living player comes within 24 m of one of its markers. The entrance room stays empty. Nothing wakes for the first 5 seconds after a player appears, so that a party arriving one by one is counted together. Witnesses neither wake rooms nor count. A room never refills.[^s1][^s2][^s4]

A player who joins later finds rooms already planned for the smaller party. This is a known limit.[^s2]

# Scaling by party size n

| Thing | Rule |
| --- | --- |
| Mobs per marker | 1, plus 0.5 for each player past the first, rounded by a hash[^s1][^s5] |
| Room cap | 6 mobs, boss and minions not counted[^s1] |
| Health scale | 1 + 0.5 × (n - 1)[^s1][^s5] |
| Mobs | crypt skeletons and archers, weighted 3 to 1[^s1] |
| Goal room | the [Crypt Lord](../content/crypt-lord.md); with 2 or more players, also one skeleton minion on each other mob marker in the room. The shipped goal template `crypt_vault` names one spot, so a goal room built from it gets none; a goal room with no named spots has up to 3, so up to 2 minions[^s1][^s5][^s6][^s7] |
| Alone | the boss stands alone, so one player can win[^s5] |
| Instance cap | 200 mobs; the boss is never refused[^s2][^s4] |

A mob is leashed 12 m from its post, the boss 24 m. Each loot marker becomes a crate chest (see [Loot](loot.md)). When the goal room wakes, everyone is told "Something stirs...".[^s1][^s2][^s4]

The plan is pure: the same markers, party size and seed give the same mobs on every machine.[^s5]

[^s1]: [Encounter numbers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/encounters.json)
[^s2]: [When rooms wake, caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/encounters.rs#L1-L40)
[^s3]: [Which worlds have encounters](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/encounters.rs#L85-L113)
[^s4]: [Waking a room](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/encounters.rs#L131-L186)
[^s5]: [Scaling rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/encounter.rs#L1-L22)
[^s6]: [The goal room's one Spawn anchor](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/templates/crypt_vault/template.ron#L25-L33)
[^s7]: [Where mob markers come from](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/generator/dungeon/plan.rs#L809-L863)

## Related

- part-of: [Dungeons and instances](dungeons-and-instances.md)
- relates-to: [The Generated Crypt](../worlds/generated-crypt.md)
- relates-to: [Loot](loot.md)
- relates-to: [Agents (people, animals and monsters)](agents.md)
- part-of: [vox-server](../programs/vox-server.md)
