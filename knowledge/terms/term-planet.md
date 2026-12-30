---
type: Term
id: term-planet
title: Planet
description: A planet is a large map of 256 m tile worlds whose ground is generated from a seed and numbers in planet.ron, wrapping east to west with closed north and south ends.
tags:
  - term
  - planet
  - terrain
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet.md#L21-L54"
    title: Decisions and coordinates
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/terrain.rs#L22-L33"
    title: A tile may belong to a planet
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L50-L54"
    title: A world folder with a generator is a planet
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/shards.json
    title: The planets production has
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron#L1-L20"
    title: Numbers in planet.ron
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/m1-plan-2026-12-20.md#L18-L18"
    title: The planet generator today is the cylinder; the cube-sphere is M2
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L151-L157"
    title: A planet tile stores only changed chunks
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L40-L48"
    title: The planets production runs
links:
  - rel: relates-to
    to: term-tile
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-landing-tile
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: planet-generator
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: derived-from
    to: adr-0008-the-planet-and-limbo
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
---

# Definition

A **planet** is a world folder whose generator is the planet generator. vox-host runs it as a map of [tiles](term-tile.md), not as one world.[^s3]

- The ground is made from a seed and the numbers in the folder's `planet.ron`.[^s5]
- It wraps east to west. The north and south edges of the map are closed; Home has ice caps there.[^s1]
- Only edits are stored.[^s7]
- Hand-made scenes are set into it as **places**; the first place's tile is the [landing tile](term-landing-tile.md).[^s1][^s3]

# Production's planets

[Home](../worlds/planet-home.md), [Ember](../worlds/planet-ember.md), [Lumen](../worlds/planet-lumen.md) and [the Moon](../worlds/planet-moon.md).[^s4][^s8]

# Not the same as

An **atlas** (`--atlas`) is also a grid of generated tiles, without the planet generator, wrapping or places.[^s2] "Planet" here does not mean a globe: the map is flat and wraps one way.[^s1] A cube-sphere globe is the separate, later M2 work ([M2](../status/m2-globe.md)).[^s6]

[^s1]: [Decisions and coordinates](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet.md#L21-L54)
[^s2]: [A tile may belong to a planet](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/terrain.rs#L22-L33)
[^s3]: [A world folder with a generator is a planet](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L50-L54)
[^s4]: [The planets production has](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/shards.json)
[^s5]: [Numbers in planet.ron](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron#L1-L20)
[^s6]: [The planet generator today is the cylinder; the cube-sphere is M2](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/m1-plan-2026-12-20.md#L18-L18)
[^s7]: [A planet tile stores only changed chunks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L151-L157)
[^s8]: [The planets production runs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L40-L48)

## Related

- relates-to: [Tile (atlas and planet)](term-tile.md)
- relates-to: [Landing tile](term-landing-tile.md)
- relates-to: [Planet generator](../systems/planet-generator.md)
- implements: [ADR 0008: The planet, Limbo, and worlds as files](../decisions/adr-0008-the-planet-and-limbo.md)
