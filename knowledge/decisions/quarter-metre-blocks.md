---
type: Decision
id: quarter-metre-blocks
title: Quarter-metre blocks in every world
description: A block is 0.25 m and sizes are written in metres. Saved worlds were converted once. A planet may now use 0.5 m blocks, so "every world" no longer holds.
tags:
  - blocks
  - world
  - scale
  - migration
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/quarter-metre-blocks-decision.md
    title: "Old note: quarter-metre blocks in every world"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-scale.md#L1-L45"
    title: "Quarter-metre blocks design: the change and the metres rule"
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-scale.md#L69-L92"
    title: "Quarter-metre blocks design: as built"
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/lib.rs#L105-L199"
    title: BLOCK_M, the metre conversions, Scale and the palette check
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-block-size.md#L1-L90"
    title: Block size per world, and the half-metre planet
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/tempest/world.ron#L213-L213"
    title: Tempest says block_m 0.5
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L81-L81"
    title: The wire protocol number
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L50-L75"
    title: Blocks per Authority, plot size and plots each
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/sea-half/world.ron#L240"
    title: sea-half says block_m 0.5
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-scale.md#L94-L102"
    title: "Quarter-metre blocks design: the risk of eight times the blocks"
links:
  - rel: relates-to
    to: term-block
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: zones-and-regions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: references
    to: planet-generator
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

A block is 0.25 m on a side. Before 2026-11-27 it was 0.5 m. Sizes that are really metres (a body, a reach, a plot) are written in metres and turned into blocks from one constant, `vox_core::BLOCK_M`.[^s2][^s4]

The change was decided at the owner's request. The owner chose quarter-metre blocks in every world, not only in the first world, the Void.[^s1][^s2]

# Why

The owner asked for smaller blocks, a Void 100 times wider, less fog there and more places to build.[^s2]

# What it changed

| Thing | Effect |
| --- | --- |
| Level and world sizes | The same in metres, so twice as many blocks along each side. The exception was the Void, widened to 25.6 km[^s2] |
| Saved player builds | Each old block became 2 x 2 x 2 blocks[^s2] |
| Saved data | Server and directory converted it once, in a transaction; older snapshots convert when restored[^s3] |
| Wire protocol | Went from 9 to 10, so older clients were refused (it is 22 now)[^s2][^s7] |
| Plots | 64 x 64 blocks (16 m), six each per world[^s2][^s8] |
| Authority | One per 200 blocks placed (was 50)[^s3][^s8] |
| Not converted | World-graph node sizes and recipes, and structure blobs[^s3] |

The same space holds eight times the blocks. The design named that as the main risk for join size, memory and meshing.[^s10]

# Today

`BLOCK_M` is still 0.25 m and the block palette must agree with it.[^s4] It is no longer the only size. A world's `world.ron` may say `block_m: 0.5`, and no other value is allowed besides 0.25 and 0.5.[^s4] The planet Tempest (the Dark Sea as its own planet) uses 0.5 m blocks, and so does `sea-half`, the converted sea that is its first place.[^s5][^s6][^s9] The design for that still reads "proposed", but the scale type and the planet's files exist.[^s4][^s5][^s6] This partly reverses "every world"; older notes do not say so.[^s1]

[^s1]: [Old note: quarter-metre blocks in every world](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/quarter-metre-blocks-decision.md)
[^s2]: [Quarter-metre blocks design: the change and the metres rule](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-scale.md#L1-L45)
[^s3]: [Quarter-metre blocks design: as built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-scale.md#L69-L92)
[^s4]: [BLOCK_M, the metre conversions, Scale and the palette check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/lib.rs#L105-L199)
[^s5]: [Block size per world, and the half-metre planet](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-block-size.md#L1-L90)
[^s6]: [Tempest says block_m 0.5](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/tempest/world.ron#L213-L213)
[^s7]: [The wire protocol number](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L81-L81)
[^s8]: [Blocks per Authority, plot size and plots each](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L50-L75)
[^s9]: [sea-half says block_m 0.5](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/sea-half/world.ron#L240)
[^s10]: [Quarter-metre blocks design: the risk of eight times the blocks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-scale.md#L94-L102)

## Related

- relates-to: [Block](../terms/term-block.md)
- relates-to: [Zones are 16 x 16 chunk columns, regions are 32 x 32 zones](zones-and-regions.md)
- references: [Planet generator](../systems/planet-generator.md)
