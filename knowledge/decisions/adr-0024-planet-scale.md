---
type: Decision
id: adr-0024-planet-scale
title: "ADR 0024: Planet scale"
description: "Proposed: cube-sphere planets of Earth size or larger, regions as the server unit, ground generated or baked, placed cities and campaigns, orbit and probe work archived. Little of it is built."
tags:
  - decision
  - planet
  - generation
  - scale
  - proposed
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0024-planet-scale.md
    title: ADR 0024
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-scale.md#L1-L33"
    title: Design status and the planet today
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-scale.md#L158-L178"
    title: Archive and build order
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/mod.rs#L458-L465"
    title: The size cap
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L405-L424"
    title: No far rings in the view from above
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L14-L19"
    title: The first milestone keeps the cylinder
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L56-L59"
    title: Shard regions
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/probes.rs#L1-L15"
    title: Probe code still in vox-core
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L1-L7"
    title: Workspace members
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/mod.rs#L197-L203"
    title: Sites and cities in planet.ron
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/sites.rs#L1-L86"
    title: Each site and city lies inside one tile
links:
  - rel: relates-to
    to: adr-0008-the-planet-and-limbo
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: amends
  - rel: relates-to
    to: planet-generator
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: m2-globe
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0021-indirect-light-probes
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0023-engine-realms-and-identity
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: far-field
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: proposed
---

# Decision

Proposed.[^s1]

1. Planets of Earth size or larger, with `i64` map coordinates. Positions stay local `f32`.
2. Generation in layers: a global map, regional maps on demand, then tiles.
3. A **cube-sphere** globe (the owner's choice), tiles addressed `(face, i, j)`. The cylinder stays only for planets already made on it.
4. A world thread owns a region, by default 8 x 8 tiles; hot regions get parallel channels.
5. Ground per zone comes from the client, the server or a bake; stored zones win.
6. Baking is an optional tool.
7. Every generator version stays in the client, or the world is baked.
8. A manifest places cities, city-states and campaign entrances.
9. The orbit fall, station, ray-marched far field and [probes](adr-0021-indirect-light-probes.md) move to a research area.
10. The first-person horizon comes from the client's generator; the view from above draws no far field.[^s1]

# Why

The owner wants open worlds that are very large and generated, with authored places dropped in. Dungeon instances and open worlds are the product; the orbit fall is a demo.[^s1]

# Alternatives

One 2,048-cell map at any size (about 20 km a cell at Earth size), baking everything (thousands of CPU-years by the record's estimate), one planet shared between operators, and keeping the cylinder for new planets were rejected or deferred.[^s1]

# Today

- The design says nothing is built.[^s2] Two parts exist. In the view from above, far rings are off (point 10).[^s5] A `planet.ron` can place templates and cities, each inside one tile; Home has none (part of point 8).[^s10][^s11]
- Planets are still the wrapping cylinder, capped at 100,000 tiles a side. The first milestone stayed on it; the globe is [M2](../status/m2-globe.md).[^s4][^s6]
- Shards already split a planet by tile region (default 16), but each tile is still its own world on its own thread. That is not point 4.[^s7][^s2]
- The archive move has not happened: the probe code is still in `vox-core`, and the workspace members are `bins/*` and `crates/*`.[^s8][^s9]

The build order starts with the client-side generation spike, a measured bake of Home and the cube-sphere spike.[^s3]

[^s1]: [ADR 0024](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0024-planet-scale.md)
[^s2]: [Design status and the planet today](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-scale.md#L1-L33)
[^s3]: [Archive and build order](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-scale.md#L158-L178)
[^s4]: [The size cap](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/mod.rs#L458-L465)
[^s5]: [No far rings in the view from above](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L405-L424)
[^s6]: [The first milestone keeps the cylinder](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L14-L19)
[^s7]: [Shard regions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L56-L59)
[^s8]: [Probe code still in vox-core](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/probes.rs#L1-L15)
[^s9]: [Workspace members](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L1-L7)
[^s10]: [Sites and cities in planet.ron](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/mod.rs#L197-L203)
[^s11]: [Each site and city lies inside one tile](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/sites.rs#L1-L86)

## Related

- amends: [ADR 0008: The planet, Limbo, and worlds as files](adr-0008-the-planet-and-limbo.md)
- relates-to: [Planet generator](../systems/planet-generator.md)
- relates-to: [M2: the cube-sphere globe](../status/m2-globe.md)
- relates-to: [ADR 0021: Indirect light probes (archived)](adr-0021-indirect-light-probes.md)
- relates-to: [ADR 0023: The engine is the product, realms own play](adr-0023-engine-realms-and-identity.md)
- relates-to: [Far field](../systems/far-field.md)
