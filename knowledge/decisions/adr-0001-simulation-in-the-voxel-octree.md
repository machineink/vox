---
type: Decision
id: adr-0001-simulation-in-the-voxel-octree
title: "ADR 0001: Simulation state in the sparse voxel octree"
description: "ADR 0001: the octree as simulation's index, with sparse per-block state. State and a sim tick are built as a world-level table and an awake list; octree bricks and summaries are not."
tags:
  - decision
  - adr
  - simulation
  - octree
  - block-state
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0001-simulation-in-the-voxel-octree.md#L1-L41"
    title: ADR 0001, status and context
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0001-simulation-in-the-voxel-octree.md#L43-L106"
    title: ADR 0001, decision
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0001-simulation-in-the-voxel-octree.md#L108-L144"
    title: ADR 0001, options and consequences
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L9-L44"
    title: What release 0.2 took on and deferred
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/state.rs#L1-L55"
    title: Per-block state kinds and caps
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/sim_tick.rs#L81-L140"
    title: The sim tick's steps
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/sim.rs#L14-L27"
    title: Sim tick length and fire limits
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L10-L19"
    title: World database tables
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/zone.rs#L1-L35"
    title: Zone blob layout
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L228-L232"
    title: Far tiles carry char only
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/moves.rs#L27-L38"
    title: Per-world falling settings
links:
  - rel: relates-to
    to: fire-snow-and-block-state
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-tick
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: far-field
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: water
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0002-bsn-scenes-rooms-and-openings
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Decision

The sparse voxel octree planned for far terrain was to be simulation's index, not the place where the arithmetic happens. Dated 2026-11-28, the record is accepted only in part.[^s1][^s2]

- Fields such as air temperature live in small 8 × 8 × 8 bricks that the tree indexes.[^s2]
- The tree also picks where simulation touches blocks: coupling points, weighted random ticks and ray queries.[^s2]
- Effects on blocks are sparse per-block state, kept only where it exists.[^s2]
- Octree nodes carry awake and exposed bits and summaries, so far terrain can show snow or scorching.[^s2]
- Gravity is a world setting. Spin means separate voxel objects. Structural collapse is left to a later decision.[^s2]
- The server is the authority, with a fixed tick, integer state and seeded sampling.[^s2]

# Why

Blocks are 0.25 m, so worlds are large and mostly still. Cost must follow what is happening, not world size. The server must stay deterministic, editing must stay cheap in a browser, and distant land should show the effects without sending per-block data that far.[^s1]

# Alternatives

Rejected: one simulation cell per octree node (every neighbour read walks the tree), dense per-block state in every chunk, and GPU simulation. Uniform grids were kept as the starting point, and random ticks were kept but weighted.[^s3]

# Today

| Part | State |
| --- | --- |
| Per-block state | Built: burning, char, snow, plant char, wet and charged, at most 4,096 per chunk.[^s5] |
| Scheduler | Built as a server sim tick every 500 ms.[^s7] It steps lightning, fire, snow, wetness, decay, water, circuits and reactions; the governor can skip the optional ones.[^s6] |
| Storage | State sits at world level, outside chunks,[^s4] in a `chunk_state` table of the world database.[^s8] The zone format has no state section, which differs from the record.[^s9] |
| Octree summaries, sampling index, bricks | Deferred. A plain awake list is used.[^s4][^s2] |
| Far field | Far tiles carry char only. Snow and wetness stay near the player.[^s10] |
| Gravity | Built as the per-world `falling` setting.[^s11] |
| Voxel objects, structural collapse | Deferred to their own records.[^s4] |

See [fire, snow and block state](../game/fire-snow-and-block-state.md) for the rules.

[^s1]: [ADR 0001, status and context](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0001-simulation-in-the-voxel-octree.md#L1-L41)
[^s2]: [ADR 0001, decision](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0001-simulation-in-the-voxel-octree.md#L43-L106)
[^s3]: [ADR 0001, options and consequences](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0001-simulation-in-the-voxel-octree.md#L108-L144)
[^s4]: [What release 0.2 took on and deferred](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L9-L44)
[^s5]: [Per-block state kinds and caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/state.rs#L1-L55)
[^s6]: [The sim tick's steps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/sim_tick.rs#L81-L140)
[^s7]: [Sim tick length and fire limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/sim.rs#L14-L27)
[^s8]: [World database tables](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L10-L19)
[^s9]: [Zone blob layout](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/zone.rs#L1-L35)
[^s10]: [Far tiles carry char only](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L228-L232)
[^s11]: [Per-world falling settings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/moves.rs#L27-L38)

## Related

- relates-to: [Fire, snow and block state](../game/fire-snow-and-block-state.md)
- relates-to: [World tick and governor](../systems/world-tick.md)
- relates-to: [Far field](../systems/far-field.md)
- relates-to: [Water](../game/water.md)
- relates-to: [ADR 0002: BSN scenes, rooms and openings](adr-0002-bsn-scenes-rooms-and-openings.md)
