---
type: Term
id: term-chunk
title: Chunk
description: A chunk is a cube of 32 x 32 x 32 blocks (8 m at 0.25 m blocks). It is the unit for block storage in memory, sending to clients and meshing.
tags:
  - term
  - world
  - storage
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/world.rs#L7-L27"
    title: Chunk size and keys
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/world.rs#L50-L73"
    title: How a chunk is stored
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/zone.rs#L1-L5"
    title: Zones are chunk columns
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet.md#L171-L178"
    title: Planet tiles store only edited chunks
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/terrain.rs#L17-L18"
    title: Tile size
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-scaling.md#L81-L84"
    title: The older figure
links:
  - rel: relates-to
    to: term-block
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: term-zone-and-region
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: chunk-streaming
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Definition

A **chunk** is 32 x 32 x 32 blocks. Its key is the block position divided by 32. At 0.25 m blocks it is 8 m on a side.[^s1]

# How it is held

A chunk holds block ids and a version that goes up with every change. In memory, a chunk of one block throughout is just that id; otherwise it is a small palette and packed indexes (1 to 16 bits a block). On the wire and on disk it is run-length encoded.[^s2]

A planet tile's database stores only the chunks that were edited; the rest are generated again.[^s4]

# Not the same as

A [zone](term-zone-and-region.md) is 16 x 16 chunk columns over the full height. A [tile](term-tile.md) is a whole world 1,024 blocks across.[^s3][^s5]

Older design text says a chunk is 16 m. That was for 0.5 m blocks.[^s1][^s6]

[^s1]: [Chunk size and keys](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/world.rs#L7-L27)
[^s2]: [How a chunk is stored](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/world.rs#L50-L73)
[^s3]: [Zones are chunk columns](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/zone.rs#L1-L5)
[^s4]: [Planet tiles store only edited chunks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet.md#L171-L178)
[^s5]: [Tile size](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/terrain.rs#L17-L18)
[^s6]: [The older figure](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-scaling.md#L81-L84)

## Related

- relates-to: [Block](term-block.md)
- part-of: [Zone and region](term-zone-and-region.md)
- relates-to: [Chunk streaming](../systems/chunk-streaming.md)
