---
type: Quest
id: quest-crypt-heart
title: The Crypt's Heart
description: "The Crypt's Heart, Vox's first quest: the Warden sends you to kill the Crypt Lord in the Generated Crypt. Four steps; pays 150 coins and a ring, once."
tags:
  - quest
  - combat
  - reward
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/quests.json
    title: The quest's steps and rewards
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/yard/agents/dialogue/warden.json
    title: The Warden's lines
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/quests.rs#L1-L38"
    title: Where progress is kept and how rewards are paid once
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L493-L508"
    title: Who gets credit for a kill
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.1.md
    title: The quest can be done alone
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.3.md
    title: Quest fixes and the known issue
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/places.rs#L1-L7"
    title: A tile takes a place's agents only once
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L261-L273"
    title: The place mark check on a tile
  - id: s9
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md
    title: The release that added the quest
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet.md#L101-L108"
    title: The yard villager reached the landing tile as a place agent
  - id: s11
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/m1-outcome-2026-12-24.md
    title: "How the quest was accepted: a scripted run that teleports"
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/ai-navigation.md#L636-L640"
    title: The landing tile on vox.fail and the once-only mark
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L36"
    title: What is unverified
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.0.md#L103-L107"
    title: The villager was in the yard from 0.5.0
links:
  - rel: depends-on
    to: quests
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: warden
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: crypt-lord
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: generated-crypt
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: located-in
  - rel: relates-to
    to: accept-the-m1-quest
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Steps

The giver is the [Warden](warden.md) in Home's yard.[^s1][^s2]

| Step | Task | Done when |
| --- | --- | --- |
| `enter` | Go through the [Generated Crypt](../worlds/generated-crypt.md)'s doorway | you reach a `generated` world |
| `boss` | Defeat the [Crypt Lord](crypt-lord.md) | one kill; you gain the Heart of the Crypt |
| `exit` | Leave by the door you came in | you reach a Home tile |
| `return` | Give the Heart to the Warden | the hand-in choice in talk |

[^s1][^s2]

# Reward

150 coins, one `ring` and the flag `crypt_cleared`. The Heart is a quest item held in the quest's state.[^s1] A reward is marked paid and saved in the directory before it is given, so a crash can lose it but never pays twice.[^s3]

The killer and the party members in the same crypt all get the kill.[^s4] One player can do it alone.[^s5] Guests have no quest book, so the quest needs a sign-in.[^s3]

# State and risks

The quest shipped in 0.9.0.[^s9] 0.9.3 fixed steps that could be missed after crossing worlds; a step or two is still rarely lost on arrival.[^s6] The acceptance run is scripted and teleports between places, so walking the crypt is a hand check.[^s11] No source records anyone playing it signed in on vox.fail; the crypt there is listed as unverified.[^s13]

**Check before relying on it on vox.fail.** A planet tile takes a hand-made place's agents only once. A tile that already took the yard's agents does not get agents added later.[^s7][^s8] The yard's villager reached the landing tile this way before the quest existed.[^s10][^s9][^s14] So vox.fail's tile has probably already taken the yard's agents and would not get the Warden, added in 0.9.0, by itself.[^s7][^s8][^s9] Without a Warden the quest cannot be started, and this was not checked on the live site.[^s2][^s12]

[^s1]: [The quest's steps and rewards](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/quests.json)
[^s2]: [The Warden's lines](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/yard/agents/dialogue/warden.json)
[^s3]: [Where progress is kept and how rewards are paid once](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/quests.rs#L1-L38)
[^s4]: [Who gets credit for a kill](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L493-L508)
[^s5]: [The quest can be done alone](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.1.md)
[^s6]: [Quest fixes and the known issue](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.3.md)
[^s7]: [A tile takes a place's agents only once](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/places.rs#L1-L7)
[^s8]: [The place mark check on a tile](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L261-L273)
[^s9]: [The release that added the quest](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md)
[^s10]: [The yard villager reached the landing tile as a place agent](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet.md#L101-L108)
[^s11]: [How the quest was accepted: a scripted run that teleports](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/m1-outcome-2026-12-24.md)
[^s12]: [The landing tile on vox.fail and the once-only mark](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/ai-navigation.md#L636-L640)
[^s13]: [What is unverified](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L36)
[^s14]: [The villager was in the yard from 0.5.0](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.0.md#L103-L107)

## Related

- depends-on: [Quests](../game/quests.md)
- relates-to: [The Warden](warden.md)
- relates-to: [The Crypt Lord](crypt-lord.md)
- located-in: [The Generated Crypt](../worlds/generated-crypt.md)
- relates-to: [Run the quest acceptance and the walk gate](../playbooks/accept-the-m1-quest.md)
