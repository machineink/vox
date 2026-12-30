---
type: System
id: planet-generator
title: Planet generator
description: "The integer-only planet generator: a coarse map then block columns and chunks, a wrapping map of 256 m tiles, generator numbers 3, 4 (tectonics) and 5 (settlement planner), and stored edits only."
tags:
  - worldgen
  - planet
  - determinism
  - vox-core
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/mod.rs#L1-L32"
    title: Planet module, layers and coordinates
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/mod.rs#L191-L196"
    title: The generator field
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/mod.rs#L514-L530"
    title: Where generator 4 differs
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/tests.rs#L60-L95"
    title: Golden hashes
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet.md#L124-L200"
    title: As built, versions and storage
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-tectonics.md
    title: Generator 4
  - id: s7
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron
    title: Home's numbers
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/tempest/planet.ron#L1-L12"
    title: Tempest uses generator 4
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/world.ron#L1-L5"
    title: Home's size
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet.md#L198-L245"
    title: Seeing across tile edges
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/wasm_golden.sh#L1-L10"
    title: The native against wasm check
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/mod.rs#L757-L765"
    title: The check hashes the default numbers
links:
  - rel: part-of
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: derived-from
    to: adr-0008-the-planet-and-limbo
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: planet-home
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-tile
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: settlements
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-generation-must-match-everywhere
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# What it does

It turns a seed and the numbers in `planet.ron` into ground. It lives in `vox-core`, so server and client run the same code.[^s1][^s7]

# Layers

1. A coarse map of cells: continents from warped periodic noise, then plates, mountains, erosion and rivers, then climate.[^s1]
2. Block columns: height, water, biome, river and ice.[^s5]
3. Chunks, then places, settlements and other set pieces on the ground.[^s5][^s7]

A tile is 1,024 blocks (256 m). The map wraps east to west and ends in ice caps north and south.[^s1][^s9] Home is 200 by 200 tiles.[^s9]

# Generator numbers

| `generator` | what it makes | used by |
| --- | --- | --- |
| 3 | the default ground | planets that name no generator |
| 4 | plates with continental or oceanic crust, trenches, arcs, rifts, hotspot chains, moisture carried on winds | Tempest |
| 5 | 3's ground byte for byte, with a new settlement planner | Home |

[^s2][^s3][^s6][^s7][^s8] Going to 4 changes the ground a seed makes, so a planet already played on does not take it. Home moved from 3 to 5 because 5 keeps 3's ground, and tiles already made get no new village, so no house is cut through stored edits.[^s2][^s5][^s7]

# Determinism

Integers only, no floats. The same seed and numbers give the same planet on every machine and in wasm.[^s1] Golden hashes pin generators 3 and 4 in tests.[^s4] `tools/dev/wasm_golden.sh` compares native with wasm32 on the default numbers only (generator 3).[^s11][^s12]

# Storage and edges

A tile's database stores only chunks that differ from generation; the rest is made again on load.[^s5] A tile also generates its neighbours' ground so you can see across edges, and neighbours send each other their edits within 32 m of the shared edge.[^s10]

# Cost

On the developer's machine (release) a surface chunk took about 0.28 ms and the Home map about 40 ms to build. No date or machine model is recorded.[^s5] Generator 4's 256 by 128 grid built in about 0.12 s.[^s6]

[^s1]: [Planet module, layers and coordinates](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/mod.rs#L1-L32)
[^s2]: [The generator field](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/mod.rs#L191-L196)
[^s3]: [Where generator 4 differs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/mod.rs#L514-L530)
[^s4]: [Golden hashes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/tests.rs#L60-L95)
[^s5]: [As built, versions and storage](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet.md#L124-L200)
[^s6]: [Generator 4](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-tectonics.md)
[^s7]: [Home's numbers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/planet.ron)
[^s8]: [Tempest uses generator 4](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/tempest/planet.ron#L1-L12)
[^s9]: [Home's size](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/worlds/home/world.ron#L1-L5)
[^s10]: [Seeing across tile edges](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet.md#L198-L245)
[^s11]: [The native against wasm check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/wasm_golden.sh#L1-L10)
[^s12]: [The check hashes the default numbers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/mod.rs#L757-L765)

## Related

- part-of: [vox-core](../crates/vox-core.md)
- implements: [ADR 0008: The planet, Limbo, and worlds as files](../decisions/adr-0008-the-planet-and-limbo.md)
- relates-to: [Home](../worlds/planet-home.md)
- relates-to: [Tile (atlas and planet)](../terms/term-tile.md)
- relates-to: [Settlements](../game/settlements.md)
- relates-to: [Generated ground must be identical on every machine](../risks/risk-generation-must-match-everywhere.md)
