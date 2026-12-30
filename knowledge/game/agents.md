---
type: Game System
id: agents
title: Agents (people, animals and monsters)
description: "NPCs, animals and monsters run on the world server: behaviour trees as data, grid pathfinding, needs, dialogue, shops, taming and combat. Ambient wildlife is separate and client-drawn."
tags:
  - agents
  - server
  - ai
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/mod.rs#L1-L83"
    title: Agent step and its budgets
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/agent.rs#L1-L10"
    title: Agent definition and placement
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/brain.rs#L170-L218"
    title: Behaviour tree nodes
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/nav.rs#L1-L5"
    title: Nav grid and search
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/nav_route.rs#L1-L8"
    title: Long routes
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/agent_needs.rs#L1-L4"
    title: Needs and moods
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/agent_professions.rs#L1-L10"
    title: Professions
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/dialogue.rs#L1-L10"
    title: Dialogue graphs
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/shop.rs#L1-L10"
    title: Shops
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/taming.rs#L1-L7"
    title: Taming
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/persist.rs#L1-L8"
    title: Saved minds
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/combat.rs#L1-L12"
    title: Agents in a fight
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wildlife.rs#L1-L6"
    title: Ambient wildlife
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/animals.md#L1-L10"
    title: Animals design status
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/stock.rs#L1-L7"
    title: Stock villagers
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L288-L333"
    title: Village people and farmers on a tile
  - id: s17
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/agent.rs#L81-L95"
    title: Fields of an agent definition
links:
  - rel: derived-from
    to: adr-0018-agent-brains-as-data
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: term-agent
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: combat
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: scripting
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: character-catalogue
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# What they are

An agent definition (look, speed, brain, dialogue) comes from a pack's or level's `agents/defs.json`. A placed agent is an entity with a home point, a leash and parameters.[^s2][^s17] Generated villages and towns get built-in mayors, shopkeepers, farmers and guards, except on a tile whose hand-made place has its own agents.[^s15][^s16]

# How one moves

Each tick of 0.1 s, the server runs the behaviour tree of each awake agent, turns intents into a goal, plans a path and walks it with the players' body rules. An agent wakes only when a player is near, within 64 m.[^s1] A* runs on a grid of standable cells; a coarse search over chunks handles long routes.[^s4][^s5]

| Limit | Value |
| --- | --- |
| Awake agents a world | 128[^s1] |
| Placed agents a world / a zone | 256 / 64[^s1] |
| Brain nodes an agent / a world, a tick | 64 / 4,096[^s1] |

# Brains

Trees are data with a closed node list: sequence, selector, parallel, random, utility, guards and timers, senses, movement, speech, `ability`, placing a block, blackboard writes, selling and using a prop.[^s3] There is no Luau node in that list.[^s3] See [ADR 0018](../decisions/adr-0018-agent-brains-as-data.md).

# Life and talk

- Needs (hunger, tiredness, loneliness) rise with game hours and set moods. Professions bundle a kind of villager as data.[^s6][^s7]
- Dialogue is a node graph with conditions and effects, including quests and items.[^s8]
- Shopkeepers trade for copper coins.[^s9]
- A signed-in player tames some animals by standing still within 3 m.[^s10]
- Positions and memory are saved with the world.[^s11]
- An agent with a `combat` block has health and attacks; it can respawn after a set time.[^s12]

# Not the same: wildlife

The ambient animals seen on planets are drawn by each client from the seed and the time. They have no server entity and cannot be hit or tamed.[^s13]

# Old design notes

`animals.md` still says only the rigs are being built. Taming is built.[^s14][^s10]

[^s1]: [Agent step and its budgets](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/mod.rs#L1-L83)
[^s2]: [Agent definition and placement](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/agent.rs#L1-L10)
[^s3]: [Behaviour tree nodes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/brain.rs#L170-L218)
[^s4]: [Nav grid and search](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/nav.rs#L1-L5)
[^s5]: [Long routes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/nav_route.rs#L1-L8)
[^s6]: [Needs and moods](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/agent_needs.rs#L1-L4)
[^s7]: [Professions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/agent_professions.rs#L1-L10)
[^s8]: [Dialogue graphs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/dialogue.rs#L1-L10)
[^s9]: [Shops](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/shop.rs#L1-L10)
[^s10]: [Taming](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/taming.rs#L1-L7)
[^s11]: [Saved minds](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/persist.rs#L1-L8)
[^s12]: [Agents in a fight](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/combat.rs#L1-L12)
[^s13]: [Ambient wildlife](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wildlife.rs#L1-L6)
[^s14]: [Animals design status](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/animals.md#L1-L10)
[^s15]: [Stock villagers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/stock.rs#L1-L7)
[^s16]: [Village people and farmers on a tile](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L288-L333)
[^s17]: [Fields of an agent definition](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/agent.rs#L81-L95)

## Related

- implements: [ADR 0018: Agent brains as data](../decisions/adr-0018-agent-brains-as-data.md)
- relates-to: [Agent](../terms/term-agent.md)
- relates-to: [Combat](combat.md)
- relates-to: [Scripting (Luau triggers)](scripting.md)
- relates-to: [Characters](../content/character-catalogue.md)
- part-of: [vox-server](../programs/vox-server.md)
