---
type: Decision
id: far-field-octree-and-raymarch
title: "Far field: octree rings, and the ray march"
description: Distant ground is an octree per 256 m tile, drawn as coarse mesh rings. A ray march over a 64-tree was also built but is off everywhere, and ADR 0024 marks it for archiving.
tags:
  - far-field
  - octree
  - rendering
  - performance
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/far-field-octree.md#L1-L60"
    title: The far-field octree
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/far-bench-2026-11-28.md#L1-L84"
    title: Rings against the ray march, measured
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L108-L132"
    title: "Desktop profile: far field on, march off"
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0024-planet-scale.md#L71-L81"
    title: "ADR 0024: archive the march, new horizon"
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L444-L444"
    title: The client still adds the march plugin
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L406-L423"
    title: No far rings in the view from above
  - id: s7
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/far-field-svo-and-raymarch.md
    title: "Old note: build order and review"
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0024-planet-scale.md#L1-L6"
    title: ADR 0024 status
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/camera_modes.rs#L81-L98"
    title: The view from above is the default camera
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0024-planet-scale.md#L82-L84"
    title: "ADR 0024: a coarse height mesh replaces the far rings"
links:
  - rel: relates-to
    to: far-field
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0024-planet-scale
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: streaming-by-view
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: clear-air-and-four-rings
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

Far ground is kept as an octree for each cube of 1,024 blocks (256 m), down to cells of 0.5 m. The server builds and sends these far tiles; the client meshes them into rings, coarser with distance.[^s1][^s7]

A second renderer was built too: a pass that ray-marches a 64-tree on the GPU. The rings are the default and the march is off in every profile.[^s2][^s3][^s7]

# Why

Rings were planned as the baseline and the fallback.[^s7] On an integrated Radeon 890M the march cost 5.6 to 9.1 ms of GPU time a frame, because it writes depth and so every pixel marches. Rings drew the same 1 km for almost no extra GPU time. Chrome, phones and discrete GPUs were not measured.[^s2]

# Alternatives

The march itself. The benchmark says it could pay off beyond the reach rings can afford, on a discrete GPU, after an early-out under near meshes.[^s2]

# Today

- The march code is still in the tree and the client still adds its plugin.[^s5]
- [ADR 0024](adr-0024-planet-scale.md) (2026-12-19) records the owner's decision to move the ray march and the 64-tree's GPU use out of the engine into a research area. That has not been done: the code is still there.[^s4][^s5] The ADR's status line says "proposed".[^s8]
- The same ADR plans to replace the far-ring entities with a coarse height mesh made by the client's own generator. It is a plan.[^s10]
- The view from above, the default view, draws no far rings.[^s6][^s9]

The old note's review changes had the client building far tiles itself. As built, the server builds them.[^s7]

[^s1]: [The far-field octree](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/far-field-octree.md#L1-L60)
[^s2]: [Rings against the ray march, measured](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/far-bench-2026-11-28.md#L1-L84)
[^s3]: [Desktop profile: far field on, march off](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L108-L132)
[^s4]: [ADR 0024: archive the march, new horizon](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0024-planet-scale.md#L71-L81)
[^s5]: [The client still adds the march plugin](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L444-L444)
[^s6]: [No far rings in the view from above](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L406-L423)
[^s7]: [Old note: build order and review](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/far-field-svo-and-raymarch.md)
[^s8]: [ADR 0024 status](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0024-planet-scale.md#L1-L6)
[^s9]: [The view from above is the default camera](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/camera_modes.rs#L81-L98)
[^s10]: [ADR 0024: a coarse height mesh replaces the far rings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0024-planet-scale.md#L82-L84)

## Related

- relates-to: [Far field](../systems/far-field.md)
- relates-to: [ADR 0024: Planet scale](adr-0024-planet-scale.md)
- relates-to: [Streaming by view radius](streaming-by-view.md)
- relates-to: [Clear air and four far rings](clear-air-and-four-rings.md)
