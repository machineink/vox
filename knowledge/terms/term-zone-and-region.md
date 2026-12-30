---
type: Term
id: term-zone-and-region
title: Zone and region
description: A zone is 16 x 16 chunk columns (512 blocks, 128 m at 0.25 m); a region is 32 x 32 zones (4,096 m). They are units of storage and hashing in vox-format.
tags:
  - term
  - storage
  - format
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/zone.rs#L1-L40"
    title: The zone blob
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/zone.rs#L62-L66"
    title: Zone size and limit
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/region.rs#L1-L35"
    title: The region blob
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-scaling.md#L81-L90"
    title: The older sizes
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/terrain.rs#L17-L18"
    title: Tile size
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-scaling.md#L3-L6"
    title: The design was written at 0.5 m blocks
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/world-format-design.md#L16-L16"
    title: The older note with 256 m and 8,192 m
links:
  - rel: relates-to
    to: term-chunk
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-snapshot
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: zones-and-regions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-tile
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Definition

| Unit | Size in chunks | Blocks across | At 0.25 m |
| --- | --- | --- | --- |
| Zone | 16 x 16 columns, full height | 512 | 128 m |
| Region | 32 x 32 zones | 16,384 | 4,096 m |

[^s1][^s2][^s3]

A **zone** is one blob: its chunks, its entities and their light, compressed and named by its BLAKE3 hash. A blob holds at most 4,096 chunks (16 tall).[^s1][^s2]

A **region** is a small blob listing the hash of each of its zones that has blocks. A snapshot lists region hashes, so snapshots share what did not change.[^s3]

# Watch out

- Older notes and the design text give 256 m zones and 8,192 m regions. Those were worked out for 0.5 m blocks. The code says 128 m and 4,096 m.[^s1][^s3][^s4][^s6][^s7]
- The design text also says a region is exactly one atlas tile. A [tile](term-tile.md) is 1,024 blocks, which is 2 x 2 zones.[^s1][^s4][^s5]
- Zones were once called regions: the zone file's magic is still `VOXR`.[^s1]

[^s1]: [The zone blob](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/zone.rs#L1-L40)
[^s2]: [Zone size and limit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/zone.rs#L62-L66)
[^s3]: [The region blob](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/region.rs#L1-L35)
[^s4]: [The older sizes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-scaling.md#L81-L90)
[^s5]: [Tile size](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/terrain.rs#L17-L18)
[^s6]: [The design was written at 0.5 m blocks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-scaling.md#L3-L6)
[^s7]: [The older note with 256 m and 8,192 m](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/world-format-design.md#L16-L16)

## Related

- relates-to: [Chunk](term-chunk.md)
- relates-to: [World snapshot (regions and zones)](../formats/world-snapshot.md)
- relates-to: [Zones are 16 x 16 chunk columns, regions are 32 x 32 zones](../decisions/zones-and-regions.md)
- relates-to: [Tile (atlas and planet)](term-tile.md)
