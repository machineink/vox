---
type: System
id: foliage
title: Foliage
description: Grown trees and plants drawn at three sizes (fine voxels, block size, leaf cards), with ground cover, GPU culling by Bevy and wind computed in the vertex shader.
tags:
  - rendering
  - foliage
  - performance
  - plants
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/plants.rs#L1-L22"
    title: Grown vegetation in the client
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/plants.rs#L1-L26"
    title: Placement and block cells shared with the server
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/foliage/mod.rs#L1-L18"
    title: Foliage module
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/foliage/lod.rs#L77-L101"
    title: Distances per level, and the browser cap
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/foliage/cards.rs#L1-L12"
    title: Leaf cards
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/foliage/wind.rs#L1-L15"
    title: Wind in the shader
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/foliage/mod.rs#L68-L86"
    title: Cards cast no shadow
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/foliage.md
    title: Foliage design and measurements
links:
  - rel: part-of
    to: vox-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: biomes
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: bevy
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: relates-to
    to: weather
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-rendering
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# What it is

Trees, shrubs, cacti, kelp and crystals grow from the biome map, one plant at most per 4 m cell. The world's seed and the biome decide which, so every client grows the same forest and nothing is sent.[^s1][^s2] Plants are built from 6.25 cm voxels. A plant roots only on its biome's natural ground, so building over the spot clears it.[^s1]

Plants also matter to movement. Trunks below head height are solid, and crowns and ground cover slow a walk. The server and client share this rule.[^s1][^s2]

# Three sizes

| size | what is drawn |
| --- | --- |
| Near | the voxels as grown |
| Mid | the same plant at block size (25 cm) |
| Card | block-size trunk, crown as cut-out leaf cards |

Plants with no crown (a cactus, a snag, kelp, a crystal) have no Card size; Mid reaches to the far distance.[^s8][^s5]

| level | used by | Near | Mid | far limit |
| --- | --- | --- | --- | --- |
| 0 | phone | 6 m | 16 m | 40 m |
| 1 | Deck, browser | 10 m | 26 m | 72 m |
| 2 | desktop | 18 m | 44 m | 96 m |
| 3 | high | 24 m | 56 m | 128 m |

A browser build is further capped at 40 m.[^s4][^s8] Bevy picks the size and culls on the GPU through visibility ranges, with a CPU fallback. Vox has no cull pass of its own.[^s3][^s8] Cards cast no shadow.[^s7]

# Wind

The CPU animates nothing. Each vertex carries a bend weight, and the shader adds the clock, the weather's wind, a travelling gust and a phase per plant.[^s6] Level 0 does not sway.[^s4]

# Measured, and its limit

On an AMD Radeon 890M with the Deck profile, the change to three sizes cut the flight's median frame from 18.5 to 16.7 ms. The worst frame rose from 132 to 656 ms, because plants arrived faster than their meshes were built.[^s8] No later measurement of that stall was found. No Steam Deck was measured.[^s8]

[^s1]: [Grown vegetation in the client](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/plants.rs#L1-L22)
[^s2]: [Placement and block cells shared with the server](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/plants.rs#L1-L26)
[^s3]: [Foliage module](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/foliage/mod.rs#L1-L18)
[^s4]: [Distances per level, and the browser cap](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/foliage/lod.rs#L77-L101)
[^s5]: [Leaf cards](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/foliage/cards.rs#L1-L12)
[^s6]: [Wind in the shader](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/foliage/wind.rs#L1-L15)
[^s7]: [Cards cast no shadow](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/foliage/mod.rs#L68-L86)
[^s8]: [Foliage design and measurements](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/foliage.md)

## Related

- part-of: [vox-world](../crates/vox-world.md)
- depends-on: [Biomes](../game/biomes.md)
- uses: [Bevy 0.20.1](../technologies/bevy.md)
- relates-to: [Weather](../game/weather.md)
- relates-to: [Drawing a world](world-rendering.md)
