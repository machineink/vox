---
type: Term
id: term-block
title: Block
description: A block is one cube of the world grid, 0.25 m on a side in every production world. Tempest and its first place, sea-half, use 0.5 m blocks.
tags:
  - term
  - blocks
  - scale
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/lib.rs#L105-L139"
    title: The block size and the two scales
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/blocks.json
    title: The blocks and their size
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-block-size.md#L1-L9"
    title: Why a half-metre planet was proposed
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/tempest/world.ron#L213"
    title: Tempest sets 0.5 m
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L38-L55"
    title: The worlds production runs
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L45-L59"
    title: Props have their own voxels
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L14-L17"
    title: Character voxels
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/sea-half/world.ron#L240"
    title: sea-half sets 0.5 m
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L93-L93"
    title: Finer parts
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-block-size.md#L74-L88"
    title: Tempest, the ocean planet, and the converted sea
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/lib.rs#L165-L166"
    title: Id 0 is air
links:
  - rel: relates-to
    to: term-chunk
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: block-catalogue
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: derived-from
    to: quarter-metre-blocks
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
---

# Definition

A **block** is one cube in a world's grid. It holds one block id; 0 is air.[^s11] Its side is `BLOCK_M`, 0.25 m, and `data/blocks.json` must say the same.[^s1][^s2]

# Scales

A world has one of two scales, and no other:[^s1]

| Scale | Side | Used by |
| --- | --- | --- |
| `Quarter` | 0.25 m | the default; every world production runs[^s5] |
| `Half` | 0.5 m | a world whose `world.ron` says `block_m: 0.5` |

Tempest, an ocean planet, and `sea-half`, the converted sea that is its first place, are half scale. Production runs neither.[^s4][^s8][^s3][^s5][^s10]

# Not the same as

- A **chunk** is a cube of blocks ([Chunk](term-chunk.md)).
- A **prop** has its own finer voxels and is not made of blocks. Neither is a character, whose voxels are 5 cm, or finer in a few parts.[^s6][^s7][^s9]
- A distance written "in blocks" in data depends on the world's scale; code keeps metres and converts.[^s1]

[^s1]: [The block size and the two scales](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/lib.rs#L105-L139)
[^s2]: [The blocks and their size](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/blocks.json)
[^s3]: [Why a half-metre planet was proposed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-block-size.md#L1-L9)
[^s4]: [Tempest sets 0.5 m](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/tempest/world.ron#L213)
[^s5]: [The worlds production runs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L38-L55)
[^s6]: [Props have their own voxels](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L45-L59)
[^s7]: [Character voxels](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L14-L17)
[^s8]: [sea-half sets 0.5 m](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/sea-half/world.ron#L240)
[^s9]: [Finer parts](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L93-L93)
[^s10]: [Tempest, the ocean planet, and the converted sea](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-block-size.md#L74-L88)
[^s11]: [Id 0 is air](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/lib.rs#L165-L166)

## Related

- relates-to: [Chunk](term-chunk.md)
- relates-to: [Blocks](../content/block-catalogue.md)
- implements: [Quarter-metre blocks in every world](../decisions/quarter-metre-blocks.md)
