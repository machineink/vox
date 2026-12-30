---
type: Game System
id: biomes
title: Biomes
description: Eighteen biomes in data/biomes.json set ground, height shape, climate, air, plants, animals, sound, walking speed and gravity. Owners and editors can paint them over a world.
tags:
  - biomes
  - terrain
  - data
  - weather
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/biomes.json
    title: The biome table
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/biome.rs#L1-L27"
    title: How a column gets its biome
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/biome.rs#L109-L133"
    title: Speed and gravity rules
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/biomes.md#L250-L342"
    title: "As built: map, look, sound, painting, regrow"
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/biomes.md#L344-L372"
    title: Plant collision as once recommended
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flora.rs#L1-L6"
    title: The server grows the same plants
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/plants.rs#L25-L26"
    title: Cover and crown slowdowns
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/movement.rs#L70-L74"
    title: Floor on biome slowdown
links:
  - rel: relates-to
    to: planet-generator
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: weather
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: foliage
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: movement-feel
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-editor
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# The eighteen

Meadow, forest, desert, tundra, swamp, ash wastes, island beach, sea, space, mountain, alpine, ice cap, jungle, savanna, deep ocean, cinder fields, salt flats and regolith.[^s1] The table is compiled into `vox-core`, so server and clients read the same data.[^s2]

# What each sets

| Field | Effect |
| --- | --- |
| `ground` | top and under blocks[^s1] |
| `shape` | how the shared height field is scaled, raised and duned[^s1] |
| `climate` | offsets on the world's weather where you stand[^s1] |
| `look` | tints for fog and sky, light and haze distance[^s1] |
| `plants`, `cover`, `fauna` | what grows and roams[^s1] |
| `speed`, `gravity`, `sound` | rules and a real recorded loop, or silence[^s1] |

Space and regolith have gravity 0.35. Speed applies only on the biome's own natural ground, so a road is full speed.[^s1][^s3] The walk never drops below 90% from a biome, although some rows say 0.75 or 0.8.[^s8]

# Where a column's biome comes from

On a planet the map decides. Older atlas ground picks from temperature and moisture fields, with sea below the water and beach at the water line. A hand-built world names one biome in its settings. The same seed gives the same biomes on every machine, and `biome::VERSION` pins the map.[^s2]

# Painting

The world's owner and editors paint rectangles of 4 m cells; the newest wins. Painting changes air, weather, sound, rules and plants, never blocks. **Regrow ground** then rewrites natural top blocks, at most 64 m a side, and can be undone.[^s4]

# Old design text

The design note says nine biomes, unused ground cover and no plant collision.[^s4][^s5] The table has eighteen, and the server now grows the same plants, so it knows which blocks they fill.[^s1][^s6] Cover slows you to 90% and tree crowns to 60%.[^s7]

[^s1]: [The biome table](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/biomes.json)
[^s2]: [How a column gets its biome](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/biome.rs#L1-L27)
[^s3]: [Speed and gravity rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/biome.rs#L109-L133)
[^s4]: [As built: map, look, sound, painting, regrow](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/biomes.md#L250-L342)
[^s5]: [Plant collision as once recommended](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/biomes.md#L344-L372)
[^s6]: [The server grows the same plants](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flora.rs#L1-L6)
[^s7]: [Cover and crown slowdowns](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/plants.rs#L25-L26)
[^s8]: [Floor on biome slowdown](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/movement.rs#L70-L74)

## Related

- relates-to: [Planet generator](../systems/planet-generator.md)
- relates-to: [Weather](weather.md)
- relates-to: [Foliage](../systems/foliage.md)
- relates-to: [Movement feel](movement-feel.md)
- relates-to: [World editor](world-editor.md)
- part-of: [vox-core](../crates/vox-core.md)
