---
type: System
id: world-rendering
title: Drawing a world
description: "How the client turns chunks into pictures: mesh jobs within a frame budget, four mesh parts per chunk, a 24-byte packed block vertex, material arrays, a sky dome and detail profiles."
tags:
  - rendering
  - meshing
  - performance
  - client
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/chunks.rs#L1-L6"
    title: Chunk meshing module
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/jobs.rs#L1-L104"
    title: Mesh jobs and the shared frame budget
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/chunks.rs#L194-L206"
    title: Meshing order
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/chunks.rs#L329-L455"
    title: The remesh system
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/chunks.rs#L580-L703"
    title: Chunk jobs and the four parts
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/blocks.rs#L783-L810"
    title: Packed vertex attributes
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/blocks.rs#L1070-L1094"
    title: How each part is uploaded
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/blocks.rs#L903-L913"
    title: Water vertex
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/shaders/block.wesl#L1-L26"
    title: Block face shader
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L163-L179"
    title: Sky material
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/shaders/sky.wesl#L1-L20"
    title: Sky shader styles
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/far_march.rs#L430-L445"
    title: Where the far march pass runs
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/shadows.rs#L1-L22"
    title: Shadow cascades fitted to the camera
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L105-L300"
    title: Detail profiles
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-performance.md#L1-L78"
    title: Loading measurements, 2026-12-07
  - id: s16
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/render-hot-path.md
    title: Meshing costs, 2026-11-27
  - id: s17
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/blocks.rs#L891-L894"
    title: GPU-only upload for glass and flames
links:
  - rel: part-of
    to: vox-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: bevy
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: block-catalogue
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: chunk-streaming
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: far-field
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: lighting-and-post
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# What it does

The client draws the voxel world from chunk meshes. Each chunk's mesh is made by a job from a copy of what it reads: its blocks, the blocks round it, block states, light and its neighbours' light.[^s1][^s5] Far ground is a separate path: see [Far field](far-field.md). Lights and screen effects are in [Lighting and post-processing](lighting-and-post.md).

# Mesh jobs and budget

- On desktop, jobs run on Bevy's async compute threads, at most two per thread. The browser has one thread and runs each job in place.[^s2]
- Chunk meshes and far rings share one main-thread budget per frame. At least one mesh goes on screen and one job starts each frame.[^s2][^s4]
- Nearest chunks go first. A chunk behind the camera's heading counts as twice as far, except chunks within two of yours.[^s3]
- A chunk whose own and bordering blocks all seal their faces is not meshed.[^s5]

# Mesh parts and materials

| part | vertex | notes |
| --- | --- | --- |
| Solid | packed, 24 bytes with light | neighbouring faces merge |
| Glass | standard | GPU copy only |
| Water | 48 bytes, no tangents | casts no shadow |
| Flame | standard | GPU copy only |

The table follows the upload code.[^s5][^s6][^s7][^s8][^s9][^s17] A packed vertex holds the position, a material slot, the face with its shading and "mood" bits (char, snow, wet, charged), and a light byte.[^s6]

Block faces are drawn from material texture arrays, one texture per metre, with parallax occlusion mapping. The same shader adds wetness, rain puddles and ground relief. Lighting, shadows and fog are Bevy's standard ones.[^s9]

# Sky and passes

The sky is a dome that follows the camera, with styles for earth, fog, Limbo, Orbit and the Moon. It is written at depth 0 (infinity), so it hides nothing.[^s10][^s11] The optional far march pass runs after opaque meshes and before transparent ones.[^s12] Shadow cascades are refitted to the camera mode, quality level and zoom.[^s13]

# Profiles

| profile | full detail | main-thread mesh budget |
| --- | --- | --- |
| high | 192 m | 6 ms |
| desktop | 128 m | 8 ms |
| browser, Deck | 64 m | 5 ms, 4 ms |
| phone or tablet | 32 m | 3 ms |

[^s14]

# Measurements and limits

On a Ryzen 7 9800X3D with an RTX 5080 (2026-12-07), moving meshing to jobs took full detail at the landing spot from 43 s to 5 s. A surface chunk still cost about 1.2 ms to mesh.[^s15] Browser meshing time was not measured.[^s16]

Older notes said the sky dome hid everything past 450 m and that meshing ran on the main thread with a full sort each frame. Both have changed.[^s10][^s4][^s16]

[^s1]: [Chunk meshing module](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/chunks.rs#L1-L6)
[^s2]: [Mesh jobs and the shared frame budget](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/jobs.rs#L1-L104)
[^s3]: [Meshing order](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/chunks.rs#L194-L206)
[^s4]: [The remesh system](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/chunks.rs#L329-L455)
[^s5]: [Chunk jobs and the four parts](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/chunks.rs#L580-L703)
[^s6]: [Packed vertex attributes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/blocks.rs#L783-L810)
[^s7]: [How each part is uploaded](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/blocks.rs#L1070-L1094)
[^s8]: [Water vertex](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/blocks.rs#L903-L913)
[^s9]: [Block face shader](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/shaders/block.wesl#L1-L26)
[^s10]: [Sky material](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/outdoors.rs#L163-L179)
[^s11]: [Sky shader styles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/shaders/sky.wesl#L1-L20)
[^s12]: [Where the far march pass runs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/far_march.rs#L430-L445)
[^s13]: [Shadow cascades fitted to the camera](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/shadows.rs#L1-L22)
[^s14]: [Detail profiles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L105-L300)
[^s15]: [Loading measurements, 2026-12-07](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-performance.md#L1-L78)
[^s16]: [Meshing costs, 2026-11-27](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/render-hot-path.md)
[^s17]: [GPU-only upload for glass and flames](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/blocks.rs#L891-L894)

## Related

- part-of: [vox-world](../crates/vox-world.md)
- uses: [Bevy 0.20.1](../technologies/bevy.md)
- uses: [Blocks](../content/block-catalogue.md)
- depends-on: [Chunk streaming](chunk-streaming.md)
- relates-to: [Far field](far-field.md)
- relates-to: [Lighting and post-processing](lighting-and-post.md)
