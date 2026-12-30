---
type: Decision
id: adr-0002-bsn-scenes-rooms-and-openings
title: "ADR 0002: BSN scenes, rooms and openings"
description: "ADR 0002, proposed: draw world components as BSN scenes on the client, and cull indoor scenes through authored Room and Opening components. Neither part is in the code."
tags:
  - decision
  - adr
  - rendering
  - culling
  - bsn
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0002-bsn-scenes-rooms-and-openings.md#L1-L40"
    title: ADR 0002, status and context
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0002-bsn-scenes-rooms-and-openings.md#L42-L66"
    title: "ADR 0002, part A: BSN"
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0002-bsn-scenes-rooms-and-openings.md#L68-L109"
    title: "ADR 0002, part B: rooms and openings"
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0002-bsn-scenes-rooms-and-openings.md#L111-L141"
    title: ADR 0002, options and consequences
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/entity.rs#L291-L305"
    title: The entity components that exist
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0003-lua-triggers.md#L140-L140"
    title: Room is not in code
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L136-L140"
    title: How rain exposure is decided
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/chunk-streaming.md#L387-L390"
    title: Cave culling plan
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L19-L19"
    title: Cave culling deferred
links:
  - rel: relates-to
    to: adr-0001-simulation-in-the-voxel-octree
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0003-lua-triggers
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-rendering
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: bevy
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
x-vox-state: proposed
---

# Decision

Proposed 2026-11-28, in two parts.[^s1]

- **BSN.** What a world is stays engine-free: `vox-core` components, stored as postcard and authored as level JSON. Only the look of each component on the client would be a `bsn!` scene. Authored `.bsn` files would wait for Bevy to ship the format, and a native tool would convert them.[^s2]
- **Rooms and openings.** Two new components, `Room` (boxes, sheltered, its own light) and `Opening` (a rectangle joining two rooms or a room and outside). Each frame the client would walk from the camera's room through openings, clipping a screen rectangle at each. It fails open: when unsure, it draws.[^s3]

The culling openings are not called portals, because a portal in Vox is a doorway to another place.[^s1]

# Why

The server, directory and `vox-core` have no Bevy by design, and Bevy 0.20.1 has the `bsn!` macro but no `.bsn` file format. For culling, nothing knew what was inside a building, so everything in front of the camera was drawn, even behind walls.[^s1]

# Alternatives

Rejected: BSN or `DynamicWorld` as the stored format, a parser of our own for `.bsn`, and precomputed visible sets (worlds are edited live). GPU occlusion was put off until measured. Cave culling was kept for terrain and caves nobody authored.[^s4]

# Today

Not built. The entity components are portals, spawns, objectives, settings, props, nodes, biome paint, triggers, agents and waypoints. There is no `Room` or `Opening`.[^s5] Triggers watch a box instead of a room.[^s6]

Rain shelter does not use rooms: a cell is exposed to rain when nothing solid is above it in its column.[^s7] Cave culling is also only a plan,[^s8] deferred in release 0.2 until more was measured.[^s9]

[^s1]: [ADR 0002, status and context](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0002-bsn-scenes-rooms-and-openings.md#L1-L40)
[^s2]: [ADR 0002, part A: BSN](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0002-bsn-scenes-rooms-and-openings.md#L42-L66)
[^s3]: [ADR 0002, part B: rooms and openings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0002-bsn-scenes-rooms-and-openings.md#L68-L109)
[^s4]: [ADR 0002, options and consequences](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0002-bsn-scenes-rooms-and-openings.md#L111-L141)
[^s5]: [The entity components that exist](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/entity.rs#L291-L305)
[^s6]: [Room is not in code](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0003-lua-triggers.md#L140-L140)
[^s7]: [How rain exposure is decided](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L136-L140)
[^s8]: [Cave culling plan](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/chunk-streaming.md#L387-L390)
[^s9]: [Cave culling deferred](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-state.md#L19-L19)

## Related

- relates-to: [ADR 0001: Simulation state in the sparse voxel octree](adr-0001-simulation-in-the-voxel-octree.md)
- relates-to: [ADR 0003: Luau triggers run by the world server](adr-0003-lua-triggers.md)
- relates-to: [Drawing a world](../systems/world-rendering.md)
- uses: [Bevy 0.20.1](../technologies/bevy.md)
