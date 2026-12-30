---
type: Decision
id: zones-and-regions
title: Zones are 16 x 16 chunk columns, regions are 32 x 32 zones
description: A zone is 512 blocks (128 m at quarter-metre blocks, not 256 m) and is the unit of storage and hashing. A region is 32 x 32 zones (4,096 m), stored as a list of zone hashes.
tags:
  - world
  - world-format
  - snapshots
  - storage
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/zone.rs#L1-L69"
    title: The zone blob and its size
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/region.rs#L1-L68"
    title: The region blob and its size
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/world.rs#L7-L8"
    title: A chunk is 32 blocks a side
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/store.rs#L170-L186"
    title: Manifest format 2
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/zones-and-regions.md
    title: "Old note: the owner's choices of 2026-11-27"
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-scaling.md#L81-L93"
    title: "World scaling design: zones and regions"
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/lib.rs#L105-L130"
    title: Block sizes a world may have
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/snapshot.rs#L87-L124"
    title: What a snapshot writes for each zone
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/store.rs#L302-L344"
    title: A snapshot writes the changed zones and their regions
links:
  - rel: part-of
    to: world-snapshot
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-zone-and-region
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-persistence
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: quarter-metre-blocks
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

Storage has two levels above the chunk. A chunk is 32 blocks a side.[^s3]

| Unit | Size | In metres at 0.25 m blocks | Stored as |
| --- | --- | --- | --- |
| Zone | 16 x 16 chunk columns, full height (512 blocks across) | 128 m | A compressed blob, addressed by its hash (chunks, entities, light)[^s1] |
| Region | 32 x 32 zones (16,384 blocks across) | 4,096 m | A small blob that lists the hash of each zone with blocks, at most 1,024[^s2] |

The design and an old note's title say a zone is 256 m and a region 8,192 m. Those were the sizes with half-metre blocks. The units are counted in chunks, so they halved in metres with [quarter-metre blocks](quarter-metre-blocks.md).[^s1][^s5][^s6] On a planet with 0.5 m blocks the older figures hold again.[^s7]

# Why

The owner asked that a zone be what was then called a region, and that a region be made of many zones. The owner chose 32 x 32 over 16 x 16 or 8 x 8, and chose a region to be a level of the snapshot manifest, not only a key. That gives the hash tree the scaling design wanted and keeps manifests small for large worlds.[^s5]

# Today

A snapshot manifest (format 2) names region blobs, which name zone blobs. Format 1 manifests, which list zones directly, are still read.[^s4][^s5] The zone's magic bytes stay `VOXR` from when zones were called regions, so stored hashes did not change.[^s1] A snapshot writes the zones changed since the last one and their regions.[^s8][^s9]

The scaling design also says a region is exactly one atlas tile. That is out of date: an old note records that a tile is 1,024 blocks, which is 2 x 2 zones.[^s5][^s6] See [Zone and region](../terms/term-zone-and-region.md).[^s1]

[^s1]: [The zone blob and its size](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/zone.rs#L1-L69)
[^s2]: [The region blob and its size](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/region.rs#L1-L68)
[^s3]: [A chunk is 32 blocks a side](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/world.rs#L7-L8)
[^s4]: [Manifest format 2](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/store.rs#L170-L186)
[^s5]: [Old note: the owner's choices of 2026-11-27](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/zones-and-regions.md)
[^s6]: [World scaling design: zones and regions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-scaling.md#L81-L93)
[^s7]: [Block sizes a world may have](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/lib.rs#L105-L130)
[^s8]: [What a snapshot writes for each zone](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/snapshot.rs#L87-L124)
[^s9]: [A snapshot writes the changed zones and their regions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/store.rs#L302-L344)

## Related

- part-of: [World snapshot (regions and zones)](../formats/world-snapshot.md)
- relates-to: [Zone and region](../terms/term-zone-and-region.md)
- relates-to: [World persistence](../systems/world-persistence.md)
- relates-to: [Quarter-metre blocks in every world](quarter-metre-blocks.md)
