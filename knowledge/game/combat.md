---
type: Game System
id: combat
title: Combat
description: Real-time melee and ranged fighting. The world server decides every hit; stamina, cooldowns, a swing lock, wind-ups and projectiles limit it.
tags:
  - combat
  - server
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/combat/mod.rs#L1-L45"
    title: Combat rules module and stamina numbers
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L271-L355"
    title: How an ability use is accepted or refused
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L180-L234"
    title: Bodies tested, and who may hurt whom
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L428-L538"
    title: Landing a hit, death hook, knock-back
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/combat/shot.rs#L15-L29"
    title: Projectile limits
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/combat/resolve.rs#L18-L23"
    title: Hit and sight caps
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/combat.md#L159-L239"
    title: Combat design, "As built"
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/combat.md#L1-L6"
    title: Combat design status
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/health.rs#L99-L103"
    title: Where damage is on
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/combat.rs#L210-L230"
    title: Client combat mode switch
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/realms-and-identity.md#L112-L117"
    title: The owner's answer on PvP
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/combat.md#L57-L59"
    title: PvP by zone
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/combat/shot.rs#L14"
    title: Shots per world
links:
  - rel: depends-on
    to: health-and-damage
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: agents
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: kits-and-abilities
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: loot
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: authoritative-movement
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# What it does

Players fight agents (monsters and other creatures) in real time. The pure rules are in `vox_core::combat`. They read no clock: the server passes the time into every call.[^s1][^s7] The world server is the only place that decides a hit. A client says which ability it uses and where it aims, never what it hit.[^s2][^s7]

Combat runs only in a world whose settings say `"damage": true`, and never in Limbo.[^s9]

# Rules

| Rule | Value |
| --- | --- |
| Stamina | 100 points; 18 a second come back after 0.8 s without spending[^s1] |
| Swing lock | the cast time plus the recovery time; no other ability starts during it[^s2] |
| Cooldown | per ability, from `data/abilities.json`[^s1][^s2] |
| Arc or target hit | at most 8 bodies, with line of sight[^s6] |
| Shots in flight | 4 per owner, 128 per world, at most 6 s old[^s5][^s13] |
| Statuses | slow and knock-back[^s7] |

A use is refused when damage is off, the ability is unknown, the player is dead or a witness, the rate limit is spent, the aim or target is out of range, a swing is running, the cooldown runs or stamina is short.[^s2] An ability with a cast time winds up first, and nearby players see a telegraph on the ground. The numbers are in [Kits and abilities](kits-and-abilities.md).[^s7]

# Hits

A player may hurt an agent and an agent may hurt a player. Agents do not hurt agents. PvP is off: `pvp_allowed` always returns false.[^s3] A world's laws may refuse harm to a player. An agent that dies drops from its loot table, if it has one, and counts as a quest kill for the killer and the killer's party in that world.[^s4]

Knock-back moves a player only when the server owns their movement ([server-authoritative movement](../systems/authoritative-movement.md)). A slow is not applied to players.[^s4] A wind-up cannot be interrupted.[^s7]

No hit is rewound to what the attacker saw: the position history exists, but every caller asks for the present.[^s3]

# On screen

`Z` turns combat mode on, only in a damage world and in the view from above. It has no controller binding.[^s10][^s7]

# Not built

Magic, turn-based play, stealth and PvP are proposed only.[^s8][^s7]

The owner answered on 2026-12-19 how PvP is to work: by zone, with both opt-in and opt-out zones, and off by default.[^s11][^s12]

[^s1]: [Combat rules module and stamina numbers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/combat/mod.rs#L1-L45)
[^s2]: [How an ability use is accepted or refused](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L271-L355)
[^s3]: [Bodies tested, and who may hurt whom](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L180-L234)
[^s4]: [Landing a hit, death hook, knock-back](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L428-L538)
[^s5]: [Projectile limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/combat/shot.rs#L15-L29)
[^s6]: [Hit and sight caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/combat/resolve.rs#L18-L23)
[^s7]: [Combat design, "As built"](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/combat.md#L159-L239)
[^s8]: [Combat design status](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/combat.md#L1-L6)
[^s9]: [Where damage is on](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/health.rs#L99-L103)
[^s10]: [Client combat mode switch](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/combat.rs#L210-L230)
[^s11]: [The owner's answer on PvP](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/realms-and-identity.md#L112-L117)
[^s12]: [PvP by zone](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/combat.md#L57-L59)
[^s13]: [Shots per world](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/combat/shot.rs#L14)

## Related

- depends-on: [Health and damage](health-and-damage.md)
- depends-on: [Agents (people, animals and monsters)](agents.md)
- relates-to: [Kits and abilities](kits-and-abilities.md)
- relates-to: [Loot](loot.md)
- part-of: [vox-server](../programs/vox-server.md)
- depends-on: [Server-authoritative movement](../systems/authoritative-movement.md)
