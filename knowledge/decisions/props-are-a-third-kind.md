---
type: Decision
id: props-are-a-third-kind
title: Props are a third kind of thing
description: A world holds blocks, structures and props. A prop is one object with its own fine voxels and declared behaviours, stored as an entity pinned to a version hash.
tags:
  - props
  - building
  - world-format
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L45-L59"
    title: Blocks, structures and props compared
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/props-third-kind-of-thing.md
    title: "Old note: the decision and its reasons"
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/entity.rs#L180-L205"
    title: The Prop component
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/body.rs#L391-L400"
    title: Which cells a prop blocks
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/lib.rs#L107"
    title: A block is 0.25 m
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/body.rs#L342-L347"
    title: Prop occupancy, beside the blocks
links:
  - rel: relates-to
    to: props
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: prop-file
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: structure-entitlements
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: quarter-metre-blocks
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

Proposed on 2026-11-26 with the props design: a world holds three kinds of thing.[^s2]

| Kind | What it is | Used for |
| --- | --- | --- |
| Block | One cell of the grid | Terrain, walls, floors, bulk |
| Structure | A blueprint of blocks with an owner and grants | A house, a bridge |
| Prop | One object with its own 5 cm or 10 cm voxel grid, up to 64 voxels a side, and behaviours | A lamp, a bench, a door |

A prop is placed, moved and removed. It is never reshaped voxel by voxel.[^s1]

# Why

Making props from blocks would force every mug and lamp to the size of a block, with no behaviours or moving parts. Making them structures would let players reshape a lever or a door with block edits. A separate kind also lets props be meshed on their own and keeps chunk data to blocks only.[^s2]

# Today

A placed prop is its own entity component: the version hash, a position in 5 cm units, a facing in 15 degree steps, a variant, a state, an optional channel, optional text and the account that placed it.[^s3] A colliding prop adds cells to an occupancy layer read beside the blocks.[^s4][^s6] See [Props](../game/props.md).

The design table and older notes give the block as 0.5 m. A block is now 0.25 m; a prop's footprint cell stays 0.5 m.[^s1][^s4][^s5]

[^s1]: [Blocks, structures and props compared](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L45-L59)
[^s2]: [Old note: the decision and its reasons](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/props-third-kind-of-thing.md)
[^s3]: [The Prop component](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/entity.rs#L180-L205)
[^s4]: [Which cells a prop blocks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/body.rs#L391-L400)
[^s5]: [A block is 0.25 m](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/lib.rs#L107)
[^s6]: [Prop occupancy, beside the blocks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/body.rs#L342-L347)

## Related

- relates-to: [Props](../game/props.md)
- relates-to: [Prop file (VOXP) and prop definition](../formats/prop-file.md)
- relates-to: [Structures have an owner and use, copy and edit rights](structure-entitlements.md)
- relates-to: [Quarter-metre blocks in every world](quarter-metre-blocks.md)
