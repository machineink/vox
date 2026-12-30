---
type: Milestone
id: m2-globe
title: "M2: the cube-sphere globe"
description: M2, the cube-sphere globe, is not started. Planets are still wrapping cylinders. Two spikes and a measured bake of Home come before any build.
tags:
  - milestone
  - m2
  - planet
  - globe
  - proposed
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
stale_after: 2027-02-28
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L14-L19"
    title: The cube-sphere is M2
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-scale.md#L1-L26"
    title: Status and the planet today
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-scale.md#L35-L59"
    title: The cube-sphere design
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-scale.md#L82-L97"
    title: The spike
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-scale.md#L165-L178"
    title: Build order
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0024-planet-scale.md
    title: ADR 0024, proposed
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/mod.rs#L456-L465"
    title: The planet's size cap
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/wasm_golden.sh#L1-L12"
    title: The existing native against wasm check
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L42-L46"
    title: Next beads
links:
  - rel: derived-from
    to: adr-0024-planet-scale
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: planet-generator
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-tile
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-generation-must-match-everywhere
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: roadmap
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: m1-first-playable-slice
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: proposed
---

# Status

Not started. M1 stayed on the cylinder and named the cube-sphere as M2.[^s1] The design and [ADR 0024](../decisions/adr-0024-planet-scale.md) are proposed, and the design says nothing in it is built.[^s2][^s6]

# Today

A planet is a rectangle of 256 m tiles that wraps east to west, capped at 100,000 tiles a side. Home is 200 x 200 tiles.[^s2][^s7]

# The globe

The owner chose a true globe. Six faces, each a grid of 256 m flat tiles addressed `(face, i, j)`; generation samples noise and plates in 3D so faces join; crossing a face edge rotates directions; three tiles meet at each of the eight corners. Planets already made as cylinders stay supported.[^s3][^s5]

# Measure first

The design puts two spikes and a measured bake before any build:[^s4][^s5]

1. Time client-side generation natively and in wasm, and check identical bytes on x86-64, ARM64 and wasm32.
2. A measured bake of Home.
3. A cube-sphere spike: the warp from face to sphere, a walk round a corner, a crossing over a face edge.

A check that native and wasm builds give the same planet hashes exists (`tools/dev/wasm_golden.sh`). It covers neither ARM64 nor a globe.[^s8] An older note orders the beads as measure first (`vox-1eg.1`), then the spike (`vox-1eg.14`).[^s9]

# After the spikes

`i64` map coordinates and new tile ids, rotated crossings and links, regions as the world thread's unit, then regional generation, ground sources, baking, placed sites and city-states.[^s5]

The last status note lists M2 as next and does not mention the realm split. No owner decision on the order is recorded.[^s9] See [Roadmap](roadmap.md).

[^s1]: [The cube-sphere is M2](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L14-L19)
[^s2]: [Status and the planet today](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-scale.md#L1-L26)
[^s3]: [The cube-sphere design](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-scale.md#L35-L59)
[^s4]: [The spike](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-scale.md#L82-L97)
[^s5]: [Build order](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-scale.md#L165-L178)
[^s6]: [ADR 0024, proposed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0024-planet-scale.md)
[^s7]: [The planet's size cap](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/planet/mod.rs#L456-L465)
[^s8]: [The existing native against wasm check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/wasm_golden.sh#L1-L12)
[^s9]: [Next beads](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L42-L46)

## Related

- implements: [ADR 0024: Planet scale](../decisions/adr-0024-planet-scale.md)
- relates-to: [Planet generator](../systems/planet-generator.md)
- relates-to: [Tile (atlas and planet)](../terms/term-tile.md)
- relates-to: [Generated ground must be identical on every machine](../risks/risk-generation-must-match-everywhere.md)
- relates-to: [Roadmap](roadmap.md)
- relates-to: [M1: the first playable slice](m1-first-playable-slice.md)
