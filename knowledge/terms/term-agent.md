---
type: Term
id: term-agent
title: Agent
description: In Vox an agent is a person, animal or monster that the world server moves and decides for. It does not mean an AI coding agent.
tags:
  - term
  - agents
  - npc
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/agent.rs#L1-L60"
    title: Agent definitions and looks
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/mod.rs#L1-L9"
    title: How the server moves agents
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wildlife.rs#L1-L18"
    title: Client-drawn wildlife is separate
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/mod.rs#L64-L69"
    title: Caps per world
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/yard/world.ron#L215-L244"
    title: Agents placed in the yard
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/dungeons/generated/agents/defs.json
    title: The dungeon's agents
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/agent.rs#L67-L109"
    title: What a def holds, combat numbers included
links:
  - rel: relates-to
    to: agents
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: derived-from
    to: adr-0018-agent-brains-as-data
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: term-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Definition

An **agent** is a creature or character run by the world server. An *agent def* says what it is (look, speed, brain, dialogue, combat numbers), read from `agents/defs.json` in a level or pack. A placed *agent* is an entity in a world that names a def, a home point and a leash.[^s1][^s7]

Its brain is a behaviour tree written as data. An agent wakes only when a player is near; the server runs the tree, plans a path and walks it with the players' body rules.[^s2] A world holds at most 256 placed agents.[^s4]

Examples: the [Warden](../content/warden.md), the yard's cows, the [Crypt Lord](../content/crypt-lord.md).[^s5][^s6]

# Not the same as

| Word | Meaning |
| --- | --- |
| Wildlife | ambient animals each client draws from the seed and time; no server entity, cannot be hit[^s3] |
| Witness | a test character, driven by a script |
| AI agent (in `AGENTS.md`) | a coding assistant working on the repository |

[^s1]: [Agent definitions and looks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/agent.rs#L1-L60)
[^s2]: [How the server moves agents](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/mod.rs#L1-L9)
[^s3]: [Client-drawn wildlife is separate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wildlife.rs#L1-L18)
[^s4]: [Caps per world](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/mod.rs#L64-L69)
[^s5]: [Agents placed in the yard](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/yard/world.ron#L215-L244)
[^s6]: [The dungeon's agents](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/dungeons/generated/agents/defs.json)
[^s7]: [What a def holds, combat numbers included](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/agent.rs#L67-L109)

## Related

- relates-to: [Agents (people, animals and monsters)](../game/agents.md)
- implements: [ADR 0018: Agent brains as data](../decisions/adr-0018-agent-brains-as-data.md)
- relates-to: [World](term-world.md)
