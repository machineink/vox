---
type: System
id: far-field
title: Far field
description: "Ground past full detail: the server streams 256 m octree tiles, the client meshes them into rings of coarser cells, and an optional ray march over a 64-tree is off by default."
tags:
  - rendering
  - streaming
  - far-field
  - performance
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/rings.rs#L1-L13"
    title: Ring levels and the handover
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/far-field-octree.md#L1-L60"
    title: Tile and depth contract
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/far.rs#L25-L85"
    title: Server limits for far tiles
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L105-L270"
    title: Rings and reach per profile
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L258-L264"
    title: Server view radius and ring defaults
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/rings.rs#L154-L178"
    title: Heights the plan covers
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/far_rings.rs#L1-L4"
    title: Ring meshes
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/far_march.rs#L356-L395"
    title: When the march runs and rings switch off
  - id: s9
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/far-bench-2026-11-28.md
    title: Rings against the march, measured
  - id: s10
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/orbit-fall-capture-2026-12-09.md
    title: Orbit fall frame log
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/far.rs#L1-L8"
    title: Client tile store
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/far_rings.rs#L158-L165"
    title: Sinking coarser rings
  - id: s13
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/technologies/bounding-volume-hierarchy.md
    title: Analysis of bounding volume hierarchies
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.6.0.md#L28-L30"
    title: Still known after 0.6.0
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/far_rings.rs#L759-L775"
    title: How many ring jobs run at once
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/editor/pick.rs#L126-L154"
    title: Editor picking
  - id: s17
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/far.rs#L1-L10"
    title: Tiles built when first wanted
  - id: s18
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/rings.rs#L76-L77"
    title: The distance band of each level
  - id: s19
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/far_march.rs#L1-L10"
    title: The march walks a 64-tree in the fragment shader
  - id: s20
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/far_march.rs#L126-L128"
    title: The march needs HDR
links:
  - rel: part-of
    to: vox-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: chunk-streaming
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: derived-from
    to: far-field-octree-and-raymarch
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: clear-air-and-four-rings
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: world-rendering
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-tile
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# What it is

The far field draws ground past the full-detail radius. It has two halves: the server builds and sends coarse tiles, and the client draws them.[^s2][^s3][^s11]

# Tiles

A far tile is an octree over a cube of 1,024 blocks (256 m). Depth 9 is the finest level, cells of 0.5 m. The server builds tiles when a player first wants them and resends an edited one no sooner than 3 s after the edit.[^s2][^s3][^s17] A planet world holds at most 64 tiles as trees. Tiles past its own bounds are built off the world thread and held as encoded bytes, up to 256 MB.[^s3] The client keeps tiles up to a memory budget and drops the farthest first.[^s11]

# Rings

A ring of level L is made of cells 2^L blocks a side, in ring chunks of 32 cells. With full-detail radius R, level 1 covers R to 2R, level 2 covers 2R to 4R, and so on.[^s1][^s18] Ring chunks are meshed like ordinary chunks.[^s7] Level 1 also fills in chunks inside R that have not been meshed yet, so ground that has not arrived shows coarse rather than as a hole. Each coarser ring is drawn 0.1 m lower than the one before to avoid flicker where they overlap.[^s1][^s12]

| profile | full detail | rings | far reach |
| --- | --- | --- | --- |
| desktop | 128 m | 4 | 2 km |
| browser | 64 m | 3 | 512 m |
| Deck | 64 m | 3 | 512 m |
| phone or tablet | 32 m | 2 | 128 m |

[^s4] A server grants 128 m and 4 rings by default.[^s5] The reach column is full detail times 2 to the number of rings.[^s4]

The plan covers the heights where far tiles hold ground, so rings appear during a fall from high up.[^s6] Before 2026-12-10 they started at about 550 m.[^s10]

# The far march

A second renderer ray-marches a 64-tree in a fragment shader. When it runs, the rings are switched off. It needs HDR and a multisampled camera.[^s8][^s19][^s20] It is built and **off in every profile**.[^s4] On an integrated AMD Radeon 890M it cost 5.6 to 9.1 ms of GPU time a frame, against little for rings (2026-11-28, one run on a shared machine). Discrete GPUs and browsers were not measured.[^s9]

# Known limit

On 2026-12-09 about 11,500 ring entities held a desktop to 30 to 37 fps on the ground.[^s10] Whether merging since then fixed that was not measured here.

After an orbit fall, full detail takes about 20 s to fill in (vox-7xh).[^s14] About 5,000 chunks were still waiting 20 s after landing (measured 2026-12-10, 24-thread desktop). Doubling the ring jobs cut ring build time from 32 to 16 s, but raised the p95 frame in the 30 s after landing from 41.8 to 51.5 ms.[^s10] The doubled jobs are still in the code.[^s15] No later measurement was found.

An analysis of 2026-11-28 advised against a general bounding volume hierarchy, because the 64-tree already does that job for voxels. It keeps instancing repeated structures as an unadopted option.[^s13] Editor picking tests every portal and prop box; a hierarchy would help only at thousands of boxes.[^s16][^s13]

[^s1]: [Ring levels and the handover](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/rings.rs#L1-L13)
[^s2]: [Tile and depth contract](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/far-field-octree.md#L1-L60)
[^s3]: [Server limits for far tiles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/far.rs#L25-L85)
[^s4]: [Rings and reach per profile](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L105-L270)
[^s5]: [Server view radius and ring defaults](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L258-L264)
[^s6]: [Heights the plan covers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/rings.rs#L154-L178)
[^s7]: [Ring meshes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/far_rings.rs#L1-L4)
[^s8]: [When the march runs and rings switch off](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/far_march.rs#L356-L395)
[^s9]: [Rings against the march, measured](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/far-bench-2026-11-28.md)
[^s10]: [Orbit fall frame log](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/orbit-fall-capture-2026-12-09.md)
[^s11]: [Client tile store](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/far.rs#L1-L8)
[^s12]: [Sinking coarser rings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/far_rings.rs#L158-L165)
[^s13]: [Analysis of bounding volume hierarchies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/technologies/bounding-volume-hierarchy.md)
[^s14]: [Still known after 0.6.0](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.6.0.md#L28-L30)
[^s15]: [How many ring jobs run at once](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/far_rings.rs#L759-L775)
[^s16]: [Editor picking](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/editor/pick.rs#L126-L154)
[^s17]: [Tiles built when first wanted](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/far.rs#L1-L10)
[^s18]: [The distance band of each level](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/rings.rs#L76-L77)
[^s19]: [The march walks a 64-tree in the fragment shader](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/far_march.rs#L1-L10)
[^s20]: [The march needs HDR](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/far_march.rs#L126-L128)

## Related

- part-of: [vox-world](../crates/vox-world.md)
- depends-on: [Chunk streaming](chunk-streaming.md)
- implements: [Far field: octree rings, and the ray march](../decisions/far-field-octree-and-raymarch.md)
- implements: [Clear air and four far rings](../decisions/clear-air-and-four-rings.md)
- relates-to: [Drawing a world](world-rendering.md)
- relates-to: [Tile (atlas and planet)](../terms/term-tile.md)
