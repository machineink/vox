---
type: Game System
id: health-and-damage
title: Health and damage
description: Players have 20 half-hearts in worlds that turn damage on. Falls, heat, drowning, agents and scripts take them; death sends the player to Limbo.
tags:
  - combat
  - server
  - health
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/health.rs#L11-L58"
    title: Health numbers, the damage setting, fall damage
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/health.rs#L99-L173"
    title: Damage on, hurt and death
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/health.rs#L186-L233"
    title: Heat, drowning and regeneration step
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/health.rs#L5-L61"
    title: What is kept when a player leaves
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/health.md#L79-L137"
    title: Damage sources
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/health.md#L283-L326"
    title: Decisions for 0.5.0
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/sea/world.ron#L182"
    title: The Dark Sea turns damage on
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/dungeons/generated/world.ron#L191"
    title: The generated crypt turns damage on
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L454-L471"
    title: Agent blows and the laws
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/controls-and-hud.md#L185-L188"
    title: World modes, decided 2026-11-25
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/health.md#L74-L77"
    title: Modes are not built
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/sea-half/world.ron#L182"
    title: The half-scale sea turns damage on
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/health.md#L24-L33"
    title: Where health lives
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/health.md#L55-L57"
    title: Kept in memory only
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/health.md#L229-L233"
    title: The client only displays
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/src/main.rs#L394-L395"
    title: sea-half is the Dark Sea halved
links:
  - rel: relates-to
    to: combat
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: limbo
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: scripting
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: plots-and-land-rights
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Where it applies

Damage is off unless a world's settings say exactly `"damage": true`. A Limbo never hurts, whatever its settings say.[^s1][^s2] Among the world folders in the repository, the [Dark Sea](../worlds/dark-sea.md), its half-scale copy `sea-half` and the [generated crypt](../worlds/generated-crypt.md) turn it on.[^s7][^s8][^s12][^s16]

The server computes all damage from the poses it receives and the blocks it holds. The client only shows the result. A world's laws may refuse harm.[^s1][^s2][^s9][^s5][^s15]

Decided 2026-11-25: new worlds default to creative (unlimited building, no damage), and survival is chosen per world.[^s10] The two modes are not built; today only the `damage` setting exists, and it is off by default.[^s11][^s1]

# Numbers

| Thing | Value |
| --- | --- |
| Health | 20 half-hearts (ten hearts)[^s1] |
| Falls | free up to 4 m, then 1 half-heart per whole metre; low gravity gets no discount[^s1][^s6] |
| Fire and heat | 1 half-heart a second[^s1][^s3] |
| Drowning | 15 s of breath, refilled in 2 s; then 1 half-heart a second[^s1][^s3] |
| Scripts | 1 to 20 half-hearts an action[^s1] |
| Regeneration | starts 10 s after the last hit, 1 half-heart every 4 s[^s1] |

Agents' attacks also take health. Players do not hurt each other. There is no lava block; `magma` hurts.[^s9][^s5][^s6]

# Death

A player dies once at 0. With a [Limbo](../worlds/limbo.md) configured they are sent there. Without one they return to the spawn at full health. There is no other penalty. Death cancels their wind-ups and makes older resume tokens useless.[^s2][^s6]

# Leaving and coming back

Health is held only in the world server's memory.[^s13][^s14] A signed-in player who leaves a damage world alive gets the same health, breath, stamina and cooldowns back if they return within 60 s. At most 4,096 accounts are kept. Later, or after a world restart, they arrive at full health. Guests get nothing kept.[^s4]

[^s1]: [Health numbers, the damage setting, fall damage](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/health.rs#L11-L58)
[^s2]: [Damage on, hurt and death](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/health.rs#L99-L173)
[^s3]: [Heat, drowning and regeneration step](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/health.rs#L186-L233)
[^s4]: [What is kept when a player leaves](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/health.rs#L5-L61)
[^s5]: [Damage sources](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/health.md#L79-L137)
[^s6]: [Decisions for 0.5.0](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/health.md#L283-L326)
[^s7]: [The Dark Sea turns damage on](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/sea/world.ron#L182)
[^s8]: [The generated crypt turns damage on](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/dungeons/generated/world.ron#L191)
[^s9]: [Agent blows and the laws](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L454-L471)
[^s10]: [World modes, decided 2026-11-25](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/controls-and-hud.md#L185-L188)
[^s11]: [Modes are not built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/health.md#L74-L77)
[^s12]: [The half-scale sea turns damage on](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/sea-half/world.ron#L182)
[^s13]: [Where health lives](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/health.md#L24-L33)
[^s14]: [Kept in memory only](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/health.md#L55-L57)
[^s15]: [The client only displays](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/health.md#L229-L233)
[^s16]: [sea-half is the Dark Sea halved](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/src/main.rs#L394-L395)

## Related

- relates-to: [Combat](combat.md)
- relates-to: [Limbo](../worlds/limbo.md)
- relates-to: [Scripting (Luau triggers)](scripting.md)
- relates-to: [Plots and laws of a place](plots-and-land-rights.md)
- part-of: [vox-server](../programs/vox-server.md)
