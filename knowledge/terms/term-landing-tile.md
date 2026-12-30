---
type: Term
id: term-landing-tile
title: Landing tile
description: The landing tile is the planet tile that holds its first place, where the planet's id and port lead. Home's is (39, 154), id atlas-home-39-154.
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
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L51-L60"
    title: A planet's id leads to its landing tile; the default region size
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/shards.json
    title: The landing tiles
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/world.ron#L187-L209"
    title: Home's first places
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args#L22-L34"
    title: The directory lists planets by landing tile
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/shard.rs#L1-L14"
    title: Landing tiles and shards
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron#L5-L22"
    title: The legacy tile
links:
  - rel: relates-to
    to: term-tile
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-planet
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: planet-home
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: shards
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Definition

The **landing tile** is the tile of a planet's first place. The planet's world id and port alias lead to it, and `--keep` keeps it running.[^s1]

| Planet | Landing tile | World id |
| --- | --- | --- |
| [Home](../worlds/planet-home.md) | (39, 154) | `atlas-home-39-154` |
| [Ember](../worlds/planet-ember.md) | (51, 25) | `atlas-ember-51-25` |
| [Lumen](../worlds/planet-lumen.md) | (29, 22) | `atlas-lumen-29-22` |
| [The Moon](../worlds/planet-moon.md) | (0, 19) | `atlas-moon-0-19` |

[^s2][^s4]

# Why it matters

- The directory lists a planet by this id, so the ticket it signs names the world that will check it.[^s4]
- With shards and a region size above 0 (the default is 16), the region holding the landing tile is on shard 0. With region 0 the whole planet goes to a shard picked by its name.[^s5][^s1]
- The same list is in `data/shards.json` for the edge Worker.[^s2][^s5]
- Home's landing tile also holds the yard and the Crypt's gate, and keeps older ground so stored edits still fit.[^s3][^s6]

[^s1]: [A planet's id leads to its landing tile; the default region size](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L51-L60)
[^s2]: [The landing tiles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/shards.json)
[^s3]: [Home's first places](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/world.ron#L187-L209)
[^s4]: [The directory lists planets by landing tile](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args#L22-L34)
[^s5]: [Landing tiles and shards](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/shard.rs#L1-L14)
[^s6]: [The legacy tile](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron#L5-L22)

## Related

- relates-to: [Tile (atlas and planet)](term-tile.md)
- relates-to: [Planet](term-planet.md)
- relates-to: [Home](../worlds/planet-home.md)
- relates-to: [Shards](../systems/shards.md)
