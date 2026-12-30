---
type: Character
id: warden
title: The Warden
description: "The Warden is the quest giver in Home's yard: a cat in gardener's clothes who offers The Crypt's Heart and pays the reward on return."
tags:
  - character
  - npc
  - quest
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/yard/agents/defs.json#L22-L30"
    title: The Warden's definition
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/yard/world.ron#L215-L220"
    title: Where the Warden is placed
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/yard/agents/dialogue/warden.json
    title: What the Warden says
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/quests.json
    title: The quest the Warden gives
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/places.rs#L1-L7"
    title: A tile takes a place's agents only once
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/yard/agents/professions/villager.json
    title: The villager profession
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet.md#L101-L108"
    title: The yard villager reached the landing tile as a place agent
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md
    title: The release that added the Warden
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/ai-navigation.md#L636-L640"
    title: The landing tile on vox.fail and the once-only mark
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/world.ron#L187-L194"
    title: The yard is the first place on Home
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.0.md#L103-L107"
    title: The villager was in the yard from 0.5.0
links:
  - rel: relates-to
    to: quest-crypt-heart
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: gives
  - rel: part-of
    to: planet-home
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: located-in
  - rel: depends-on
    to: agents
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Who

The Warden (def `warden`) is an [agent](../terms/term-agent.md) that looks like the `cat_gardener` character. It has the `villager` profession and its own dialogue.[^s1] The profession gives it needs (hunger, energy, social) and a day brain.[^s6]

# Where

In the yard, the first place on [Home](../worlds/planet-home.md), at (4.5, 0, 0.5) in the yard's blocks, about 1 m from the yard's centre point. Its leash is 2 m.[^s2][^s10]

# What it does

| Your state | The Warden |
| --- | --- |
| No quest | says the Crypt's lord keeps a Heart that is not his, and offers the work |
| Quest under way | reminds you of the step: go in, defeat the lord, or leave |
| Holding the Heart, last step | takes it and pays 150 coins and the ring |
| Done | says the Crypt is quiet now |

[^s3][^s4]

# Caveat

The Warden arrived with release 0.9.0.[^s8] A planet tile takes a place's agents once, so a tile that already took the yard's agents does not get the Warden by itself.[^s5] The yard's villager had reached the landing tile earlier, so vox.fail's tile is likely affected. This is read from the code and notes; nobody has checked the live site.[^s7][^s9][^s11]

[^s1]: [The Warden's definition](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/yard/agents/defs.json#L22-L30)
[^s2]: [Where the Warden is placed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/yard/world.ron#L215-L220)
[^s3]: [What the Warden says](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/yard/agents/dialogue/warden.json)
[^s4]: [The quest the Warden gives](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/quests.json)
[^s5]: [A tile takes a place's agents only once](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/places.rs#L1-L7)
[^s6]: [The villager profession](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/yard/agents/professions/villager.json)
[^s7]: [The yard villager reached the landing tile as a place agent](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet.md#L101-L108)
[^s8]: [The release that added the Warden](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md)
[^s9]: [The landing tile on vox.fail and the once-only mark](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/ai-navigation.md#L636-L640)
[^s10]: [The yard is the first place on Home](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/world.ron#L187-L194)
[^s11]: [The villager was in the yard from 0.5.0](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.0.md#L103-L107)

## Related

- gives: [The Crypt's Heart](quest-crypt-heart.md)
- located-in: [Home](../worlds/planet-home.md)
- depends-on: [Agents (people, animals and monsters)](../game/agents.md)
