---
type: Term
id: term-kit
title: Kit
description: "A kit is a named set of combat abilities: warrior (cleave, shield bash, slam) or ranger (shoot, power shot, snare). The player picks it; warrior is the default."
tags:
  - term
  - combat
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/abilities.json#L76-L87"
    title: The two kits
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/combat.rs#L20-L30"
    title: The default kit
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L286-L293"
    title: What the server checks
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/gear.json
    title: Weapons by class
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/abilities.json#L1-L75"
    title: Ability numbers
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/dungeons/generated/agents/defs.json
    title: Monster abilities
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/combat/ability.rs#L96-L97"
    title: A kit is a named bundle of abilities, a bar
links:
  - rel: relates-to
    to: kits-and-abilities
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: combat
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Definition

A **kit** is the set of abilities on a player's combat bar.[^s1][^s7]

| Kit | Abilities | Style |
| --- | --- | --- |
| `warrior` | cleave, shield bash, slam | melee |
| `ranger` | shoot, power shot, snare | ranged |

[^s1][^s5]

# How it is chosen

The desktop client takes `--kit <id>`. Without it, and always in the browser, the kit is warrior.[^s2]

The server does not tie a player to a kit: it checks only that the ability exists, so a client may use any ability from either.[^s3]

# Not the same as

A kit is not a class with levels, and it is not equipment. Weapons carry a class (the iron sword `warrior`, the hunting bow `ranger`) in the gear file.[^s4] Monsters use abilities from the same file without a kit.[^s5][^s6]

[^s1]: [The two kits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/abilities.json#L76-L87)
[^s2]: [The default kit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/combat.rs#L20-L30)
[^s3]: [What the server checks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L286-L293)
[^s4]: [Weapons by class](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/gear.json)
[^s5]: [Ability numbers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/abilities.json#L1-L75)
[^s6]: [Monster abilities](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/dungeons/generated/agents/defs.json)
[^s7]: [A kit is a named bundle of abilities, a bar](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/combat/ability.rs#L96-L97)

## Related

- relates-to: [Kits and abilities](../game/kits-and-abilities.md)
- relates-to: [Combat](../game/combat.md)
