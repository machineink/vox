---
type: Game System
id: fire-snow-and-block-state
title: Fire, snow and block state
description: "Blocks carry small state beside their id: burning, char, snow, wetness, plant char, charge. A 500 ms deterministic tick spreads fire, gathers and melts snow and regrows burnt ground."
tags:
  - simulation
  - fire
  - snow
  - server
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/state.rs#L1-L28"
    title: State kinds
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/sim.rs#L18-L41"
    title: Tick and fire caps
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L118-L141"
    title: Scheduler
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L141-L190"
    title: Fire and snow rules
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L190-L238"
    title: Wetness, decay, scorch, far tiles, icicles
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/rubble.rs#L1-L9"
    title: Rubble
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L271"
    title: Fire cap default
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/reactions.json
    title: Charge can ignite
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/sim_tick.rs#L775-L780"
    title: Lightning lights blocks
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L88-L89"
    title: Where a plant's state sits
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/snow.rs#L93-L111"
    title: Which plants hold snow
links:
  - rel: derived-from
    to: block-state-fire-and-snow
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: adr-0001-simulation-in-the-voxel-octree
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: weather
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: circuits-and-reactions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: water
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

# State beside blocks

| Kind | Meaning |
| --- | --- |
| Burning | the tick the fire ends |
| Char | how burnt, 1 to 255 |
| Snow | depth on top, sixteenths of a block |
| PlantChar | a plant's char, on the ground block under its root |
| Wet | wetness of a top |
| Charged | circuit charge |

[^s1][^s10]

State is cleared when the block changes.[^s1] The sim tick is 500 ms. Rules use only the tick, the cell and a seeded roll, so servers that see the same weather agree.[^s2][^s3]

# Fire

Fire starts when a player places a `fire` block against something flammable, when lightning strikes, or when a charged block sets a neighbour alight.[^s4][^s8][^s9] The `fire` block itself is an inert hearth. Fire spreads to neighbours by temperature, wind and humidity, never into a plot its igniter cannot build in. Charred blocks do not catch again. Rain of 0.5 mm/h or more on an exposed cell puts it out. Leaves burn away; logs and planks stay, charred.[^s4] At most 16,384 cells burn and 256 spread per tick (`--fire-cap`).[^s2][^s7]

# Snow and wetness

Ground snow is a weather field per column, not block state. The `Snow` state is only on leaves and on the ground block under a tree's or snag's root. A wet cell (4 or more) will not catch, and at 8 a fire goes out.[^s4][^s5][^s10][^s11]

# Recovery

A burnt plant's `PlantChar` counts down, about 68 minutes from full. Burnt grass under a plant turns to dirt outside plots and greens back from the edges. Charred wood does not fade. Far tiles show char but not snow or wetness.[^s5]

# Only for show

Icicles are worked out by the client. Rubble chips from broken blocks are never sent, so two players see different chips.[^s5][^s6]

[^s1]: [State kinds](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/state.rs#L1-L28)
[^s2]: [Tick and fire caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/sim.rs#L18-L41)
[^s3]: [Scheduler](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L118-L141)
[^s4]: [Fire and snow rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L141-L190)
[^s5]: [Wetness, decay, scorch, far tiles, icicles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L190-L238)
[^s6]: [Rubble](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/rubble.rs#L1-L9)
[^s7]: [Fire cap default](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L271)
[^s8]: [Charge can ignite](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/reactions.json)
[^s9]: [Lightning lights blocks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/sim_tick.rs#L775-L780)
[^s10]: [Where a plant's state sits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L88-L89)
[^s11]: [Which plants hold snow](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/snow.rs#L93-L111)

## Related

- implements: [Block state, fire and snow](../decisions/block-state-fire-and-snow.md)
- implements: [ADR 0001: Simulation state in the sparse voxel octree](../decisions/adr-0001-simulation-in-the-voxel-octree.md)
- relates-to: [Weather](weather.md)
- relates-to: [Circuits and reactions](circuits-and-reactions.md)
- relates-to: [Water](water.md)
- relates-to: [Plots and laws of a place](plots-and-land-rights.md)
- part-of: [vox-server](../programs/vox-server.md)
