---
type: Decision
id: block-state-fire-and-snow
title: Block state, fire and snow
description: Blocks carry sparse state (burning, char, snow, wet, charged) beside the chunk. A server tick spreads fire by deterministic rules; ground snow is a weather field and icicles are client-only.
tags:
  - simulation
  - fire
  - snow
  - collision
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L26-L45"
    title: Design decisions settled by review
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L46-L86"
    title: Collision and per-block state
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/state.rs#L9-L28"
    title: The state kinds
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L118-L142"
    title: The sim tick and its caps
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L143-L190"
    title: Fire and snow rules
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/sim.rs#L20-L26"
    title: Tick length and burning cap
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L17-L21"
    title: Server flags for the simulation
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/char-decay-and-far-state.md#L1-L27"
    title: Char decay and regrowth, built in 0.5.0
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.2.1.md#L1-L16"
    title: "0.2.1 adds wetness"
  - id: s10
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/block-state-fire-snow-collision.md
    title: "Old note: what shipped in 0.2.0"
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/walk.rs#L1-L22"
    title: The server now walks each body itself
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/walk.rs#L260-L270"
    title: The server reads plant trunks
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L88-L89"
    title: Where a plant's state sits
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/snow.rs#L93-L111"
    title: Which plants hold snow
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/world.rs#L390-L403"
    title: A change of block clears the cell's states
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L3-L7"
    title: Who made the design decision
  - id: s17
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L130-L137"
    title: The server walk is on unless turned off
links:
  - rel: derived-from
    to: adr-0001-simulation-in-the-voxel-octree
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: fire-snow-and-block-state
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-tick
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: block-catalogue-and-resource-packs
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

Per-block state is sparse and held at world level, beside the chunks, so chunk storage did not change. A block change clears the cell's states.[^s1][^s2][^s3][^s15] The kinds are `Burning`, `Char`, `Snow`, `PlantChar`, `Wet` and `Charged`.[^s3] A chunk holds at most 4096 states.[^s2]

The main choices:

- Fire runs on a 500 ms server tick with integer inputs and hashed rolls. No clock or random generator is used in a rule.[^s4][^s6]
- A `fire` block is a hearth that never spreads. Only the `Burning` state spreads. A player lights it by placing a `fire` block against something flammable, which needs build rights. Fire does not spread into a plot its igniter cannot build in.[^s1][^s5]
- Ground snow is a per-column weather field. A `Snow` state exists only on leaf blocks and on the ground block under a tree's or snag's root.[^s1][^s5][^s13][^s14]
- Icicles are worked out on the client, with no server state.[^s1]
- Grown trees get solid trunks, and their crowns only slow you.[^s1][^s2]

# Why

Per-block snow would not scale: every exposed top in a snowfall would be a state. The design says this choice was made by the lead and a review model, not the owner, and the owner may reverse it.[^s1][^s16]

# Today

The design said the server needed no collision change, because it only checked how far a player moved. That is out of date: the server now steps each walk itself and reads the same trunk cells.[^s2][^s11][^s12][^s17]

The work shipped in 0.2.0.[^s10] Wetness came in 0.2.1: rain wets soil and wet ground resists fire.[^s9] In 0.5.0 plant char began to fade and plants regrow, fire began to scorch grass to dirt, and far tiles began to show char. Charred logs and planks do not fade.[^s8] At most 16,384 cells burn at once in a world.[^s6] Fire, snow, wetness, decay, circuits and reactions can each be turned off with a server flag.[^s7]

[^s1]: [Design decisions settled by review](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L26-L45)
[^s2]: [Collision and per-block state](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L46-L86)
[^s3]: [The state kinds](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/state.rs#L9-L28)
[^s4]: [The sim tick and its caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L118-L142)
[^s5]: [Fire and snow rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L143-L190)
[^s6]: [Tick length and burning cap](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/sim.rs#L20-L26)
[^s7]: [Server flags for the simulation](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L17-L21)
[^s8]: [Char decay and regrowth, built in 0.5.0](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/char-decay-and-far-state.md#L1-L27)
[^s9]: [0.2.1 adds wetness](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.2.1.md#L1-L16)
[^s10]: [Old note: what shipped in 0.2.0](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/block-state-fire-snow-collision.md)
[^s11]: [The server now walks each body itself](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/walk.rs#L1-L22)
[^s12]: [The server reads plant trunks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/walk.rs#L260-L270)
[^s13]: [Where a plant's state sits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L88-L89)
[^s14]: [Which plants hold snow](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/snow.rs#L93-L111)
[^s15]: [A change of block clears the cell's states](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/world.rs#L390-L403)
[^s16]: [Who made the design decision](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L3-L7)
[^s17]: [The server walk is on unless turned off](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L130-L137)

## Related

- implements: [ADR 0001: Simulation state in the sparse voxel octree](adr-0001-simulation-in-the-voxel-octree.md)
- relates-to: [Fire, snow and block state](../game/fire-snow-and-block-state.md)
- relates-to: [World tick and governor](../systems/world-tick.md)
- relates-to: [Photo-textured blocks and signed resource packs](block-catalogue-and-resource-packs.md)
