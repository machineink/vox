---
type: Game System
id: loot
title: Loot
description: Weighted loot tables in data/loot.json decide what dead crypt agents and crypt chests drop. The server rolls them; loot lands as drops, never straight into a bag.
tags:
  - items
  - combat
  - data
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/loot.json
    title: Tables and which agents and chests use them
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/loot.rs#L1-L26"
    title: Format and caps
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/loot.rs#L1-L65"
    title: Rolling on death
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/loot.rs#L68-L102"
    title: Who the loot is for
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/encounters.rs#L203-L232"
    title: Opening a chest
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/drops.rs#L29-L31"
    title: Loot hold time
links:
  - rel: relates-to
    to: encounters
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: combat
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: bag-and-items
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# How it works

A table has weighted entries with a count range, a number of rolls, and items that always drop. Two maps in the same file say which table an agent uses and which a dungeon chest uses. The same seed gives the same drops.[^s1][^s2]

| Table | Used by | Rolls | Content |
| --- | --- | --- | --- |
| `crypt_mob` | crypt skeleton, crypt archer | 1 to 2 | copper coins, arrows, rarely a healing potion |
| `crypt_chest` | crypt room chests | 2 to 3 | coins, potions, rarely an iron sword or hunting bow |
| `crypt_boss` | Crypt Lord | 1 | a sword or bow, plus 40 to 60 coins always |

[^s1]

An agent with no table drops nothing.[^s3]

# Who gets it

Loot lies on the floor as a drop and reaches a bag only by pickup.[^s3] For an ordinary agent, one set of drops is held for the killer and the killer's party members within 40 blocks. For the [Crypt Lord](../content/crypt-lord.md), each of them gets their own copy. A witness's kill gives nothing.[^s3][^s4] The hold lasts 30 seconds.[^s6]

If the floor is full, a dead agent's drop that cannot be laid is lost.[^s3]

# Chests

A chest is a prop placed by a dungeon [encounter](encounters.md). A signed-in, living player uses it once; it then opens and stays open. If the floor has no room, it stays shut. Guests and witnesses cannot open it.[^s5]

[^s1]: [Tables and which agents and chests use them](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/loot.json)
[^s2]: [Format and caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/loot.rs#L1-L26)
[^s3]: [Rolling on death](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/loot.rs#L1-L65)
[^s4]: [Who the loot is for](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/loot.rs#L68-L102)
[^s5]: [Opening a chest](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/encounters.rs#L203-L232)
[^s6]: [Loot hold time](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/drops.rs#L29-L31)

## Related

- relates-to: [Encounters](encounters.md)
- relates-to: [Combat](combat.md)
- depends-on: [Bag and items](bag-and-items.md)
- part-of: [vox-server](../programs/vox-server.md)
