---
type: Decision
id: animals-first
title: The first agents are animals
description: "The owner chose animals as the first agents players meet. Only part is built: the yard has cows, sheep and chickens that keep together and can be tamed. The 21-animal roster is not in."
tags:
  - agents
  - animals
  - planning
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/animals.md#L1-L66"
    title: Animals design and owner decisions
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/animals-first-agent-release.md
    title: "Old note: the owner's words"
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/yard/agents/defs.json
    title: The yard's agents
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.7.0.md#L25-L27"
    title: "0.7.0: first animals in the yard"
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.7.1.md#L23-L26"
    title: "0.7.1: taming"
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.8.5.md#L12-L17"
    title: "0.8.5: orders to tame animals"
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/items.json#L180-L230"
    title: Milk and shears exist as items
  - id: s8
    resource: https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/models/fauna
    title: The three animal rig files
links:
  - rel: relates-to
    to: agents
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: planet-home
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0018-agent-brains-as-data
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Decision

On 2026-12-05 the owner chose animals as the first release of agents.[^s2]

- The animals of the reference block game, matched by what they do, with our own looks, names and sounds. Its invented creatures are left out.
- 21 walking or wading animals first. Fliers and swimmers wait.
- Feeding, breeding, taming, leads, shearing, milking and eggs come with them. Riding is the next release.
- Predators chase but hurt nobody until damage exists.
- Three new rigs: four legs, two legs and wings.[^s1]

# Why

The owner asked for a first release that is a bunch of animals.[^s2]

# Today

| Part | State |
| --- | --- |
| Rigs for the three body types | Model files are in the repository; the design is still marked proposed[^s1][^s8] |
| Animals in worlds | Cows, sheep and chickens in the yard[^s3][^s4] |
| Taming and orders | Built: stand still near one, then it follows or stays; later stay, follow and scout[^s5][^s6] |
| The rest of the 21 animals, predators | Not seen in the yard's agent list[^s3] |
| Breeding, shearing, milking, eggs | Not found. `milk` and `shears` exist as items only[^s7] |

The design says only the rigs are being built. That is out of date.[^s1][^s4] See [Agents](../game/agents.md).[^s3]

[^s1]: [Animals design and owner decisions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/animals.md#L1-L66)
[^s2]: [Old note: the owner's words](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/animals-first-agent-release.md)
[^s3]: [The yard's agents](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/yard/agents/defs.json)
[^s4]: [0.7.0: first animals in the yard](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.7.0.md#L25-L27)
[^s5]: [0.7.1: taming](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.7.1.md#L23-L26)
[^s6]: [0.8.5: orders to tame animals](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.8.5.md#L12-L17)
[^s7]: [Milk and shears exist as items](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/items.json#L180-L230)
[^s8]: [The three animal rig files](https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/models/fauna)

## Related

- relates-to: [Agents (people, animals and monsters)](../game/agents.md)
- relates-to: [Home](../worlds/planet-home.md)
- relates-to: [ADR 0018: Agent brains as data](adr-0018-agent-brains-as-data.md)
