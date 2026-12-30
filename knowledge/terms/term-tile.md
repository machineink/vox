---
type: Term
id: term-tile
title: Tile (atlas and planet)
description: A tile is one world of a planet or atlas, 1,024 blocks (256 m at 0.25 m) across, named atlas-<name>-<i>-<j>. Far tiles are a different, drawing-only thing.
tags:
  - term
  - planet
  - world
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/terrain.rs#L1-L33"
    title: Atlas tiles and their size
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/terrain.rs#L143-L147"
    title: Tile ids
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L34-L54"
    title: Tiles as worlds, atlases and planets
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/octree.rs#L18-L20"
    title: Far-field tiles
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet.md#L36-L45"
    title: Map coordinates and wrapping
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/shards.json
    title: Landing tiles
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L151-L161"
    title: What a tile stores
links:
  - rel: relates-to
    to: term-planet
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-landing-tile
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: far-field
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Definition

A **tile** is one ordinary world that is a square of a bigger map. It is 1,024 blocks across, 256 m at 0.25 m blocks. Tile `(i, j)`'s own block `(x, z)`, each from -512 to 511, is map block `(i * 1024 + x, j * 1024 + z)`, so `(i * 1024, j * 1024)` is the tile's centre.[^s1][^s5]

Its world id is `atlas-<name>-<i>-<j>`, so Home's landing tile is `atlas-home-39-154`.[^s2][^s6]

# Life

The host makes a tile the first time someone goes there and generates its ground from the seed. Walking off an edge goes on to the next tile. With `--idle-stop`, empty tiles stop.[^s3] A planet tile stores only the chunks that changed. A plain atlas tile stores all its generated chunks.[^s7]

# Two meanings

| Name | Meaning |
| --- | --- |
| Atlas or planet tile | a world, run by a server[^s1] |
| Far tile | 1,024 blocks a side of coarse cells for drawing distant ground, not a world[^s4] |

An atlas is a plain grid of tiles from a seed. A [planet](term-planet.md) is an atlas whose ground comes from the planet generator and which wraps.[^s1]

[^s1]: [Atlas tiles and their size](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/terrain.rs#L1-L33)
[^s2]: [Tile ids](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/terrain.rs#L143-L147)
[^s3]: [Tiles as worlds, atlases and planets](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L34-L54)
[^s4]: [Far-field tiles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/octree.rs#L18-L20)
[^s5]: [Map coordinates and wrapping](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet.md#L36-L45)
[^s6]: [Landing tiles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/shards.json)
[^s7]: [What a tile stores](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L151-L161)

## Related

- relates-to: [Planet](term-planet.md)
- relates-to: [Landing tile](term-landing-tile.md)
- relates-to: [World](term-world.md)
- relates-to: [Far field](../systems/far-field.md)
