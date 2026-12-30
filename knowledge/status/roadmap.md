---
type: Status Report
id: roadmap
title: Roadmap
description: "As of 2026-12-30: next work is small fixes, then a large step: M2 (the cube-sphere globe, listed as next) or the realm split; plus the backlog."
tags:
  - status
  - roadmap
  - planning
  - backlog
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
stale_after: 2027-01-30
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L42-L46"
    title: Next items
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.3.md#L26-L30"
    title: Open movement issues
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-scale.md#L165-L178"
    title: Globe build order
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/realms-and-identity.md#L99-L111"
    title: Realm split build order
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L388-L400"
    title: Deferred from M1
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-scaling.md#L1-L12"
    title: World scaling status
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-graph-and-art.md#L1-L12"
    title: World graph status
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/project/game-mode-ideas.md
    title: Game mode ideas
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/roadmap.md#L31-L32"
    title: The Capitol world backlog
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vehicles.md#L1-L10"
    title: Vehicles, proposed
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-graph.md#L1-L8"
    title: Planet graph, proposed
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-editor-workshops.md#L1-L8"
    title: Editor workshops, proposed
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.7.0.md#L1-L12"
    title: Drag building and block size per world, built
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L49-L136"
    title: Open directory tasks
links:
  - rel: part-of
    to: vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: current-state
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: m2-globe
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0023-engine-realms-and-identity
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0024-planet-scale
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: owner-decisions-waiting
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: no-real-likenesses
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: real-violent-events-need-platform-rules
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Next

1. Movement leftovers: nudges from players on the next planet tile (`vox-6p9`) and a changed client's character of no size (`vox-06l`).[^s1][^s2]
2. The belt and held tool in the game (`vox-ybi.23`).[^s1]
3. A large step. The last status note lists the globe (M2) as next and does not mention the realm split. No owner decision on the order is recorded.[^s1]

| Path | First steps | State |
| --- | --- | --- |
| [M2, the globe](m2-globe.md) | Client generation, bake and cube-sphere spikes, then `(face, i, j)` addressing and regions[^s3] | Proposed, not built[^s3] |
| Realm split (ADR 0023) | OpenID Connect provider, realm accounts, tickets naming the realm, then moving characters and currencies[^s4] | Proposed; each step needs the owner's review[^s4] |

M1 put both off.[^s5]

# Also open

- vox.directory: the move to its own domain, Google and Apple sign-in, name-change waits, an external security review.[^s14]
- After M1: turn-based combat, block and interrupt, PvP zones, campaigns, the bake tool, federation.[^s5]

# Backlog

- World scaling and the world graph are partly built; older notes said nothing was built.[^s6][^s7]
- Vehicles, a generated planet graph and editor workshops are designs only.[^s10][^s11][^s12]
- Ten game-mode ideas, none decided; some have their own design beads. They are server-judged build puzzles, the keeper (one player editing against a party), time loops, voice loudness as a key, forecast weather to prepare for, a scored orbit drop, courier routes through player portals, a blueprint relay by voice, stream raids, and naming a tile after its first visitor. The idea note suggested the first two first, because both rest on finished systems and need no new art.[^s8]
- A world about January 6 at the Capitol: not started. No real likenesses, and Twitch's and YouTube's rules must be settled before any modelling.[^s9]

# Do not re-plan

Drag building, blueprints and half-metre blocks per world shipped in 0.7.0, though design headers may still say proposed.[^s13]

[^s1]: [Next items](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L42-L46)
[^s2]: [Open movement issues](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.3.md#L26-L30)
[^s3]: [Globe build order](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-scale.md#L165-L178)
[^s4]: [Realm split build order](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/realms-and-identity.md#L99-L111)
[^s5]: [Deferred from M1](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L388-L400)
[^s6]: [World scaling status](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-scaling.md#L1-L12)
[^s7]: [World graph status](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-graph-and-art.md#L1-L12)
[^s8]: [Game mode ideas](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/project/game-mode-ideas.md)
[^s9]: [The Capitol world backlog](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/roadmap.md#L31-L32)
[^s10]: [Vehicles, proposed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vehicles.md#L1-L10)
[^s11]: [Planet graph, proposed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-graph.md#L1-L8)
[^s12]: [Editor workshops, proposed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-editor-workshops.md#L1-L8)
[^s13]: [Drag building and block size per world, built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.7.0.md#L1-L12)
[^s14]: [Open directory tasks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L49-L136)

## Related

- part-of: [Vox](../project/vox.md)
- relates-to: [Current state](current-state.md)
- relates-to: [M2: the cube-sphere globe](m2-globe.md)
- relates-to: [ADR 0023: The engine is the product, realms own play](../decisions/adr-0023-engine-realms-and-identity.md)
- relates-to: [ADR 0024: Planet scale](../decisions/adr-0024-planet-scale.md)
- relates-to: [Decisions waiting for the owner](owner-decisions-waiting.md)
- relates-to: [No likenesses of real people, no trademarked characters](../constraints/no-real-likenesses.md)
- relates-to: [Settle platform rules before modelling real violent events](../constraints/real-violent-events-need-platform-rules.md)
