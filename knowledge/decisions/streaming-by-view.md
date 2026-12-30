---
type: Decision
id: streaming-by-view
title: Streaming by view radius
description: A client asks for the chunks within a view radius; the server sends the nearest first within a byte budget and sends edits only to players who hold the chunk. Chunks are stored paletted.
tags:
  - streaming
  - chunks
  - performance
  - protocol
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/streaming-by-view-as-built.md
    title: "Old note: what was built on 2026-11-28"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/chunk-streaming.md#L1-L37"
    title: Chunk streaming design summary
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/interest.rs#L15-L27"
    title: Keep margin, byte budget and chunk share
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L348-L352"
    title: Caps on a view
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L28-L29"
    title: Server view radius and rings
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L260-L265"
    title: Default view radius and rings
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.5.md#L10-L19"
    title: "0.5.5: the view leads a flight"
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-performance.md#L18-L53"
    title: Pacing and meshing changes
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/stream.rs#L15-L41"
    title: The encode cache is filled here
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/stream.rs#L328-L364"
    title: Borrowed chunks' encodings are dropped
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/neighbours_io.rs#L319-L332"
    title: Neighbour chunks' encodings are dropped
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/predict.rs#L89-L99"
    title: A server edit is applied without a held-chunk check
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/world.rs#L393-L403"
    title: Setting a block creates a missing chunk
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/receive/states.rs#L13-L19"
    title: State changes are guarded
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/chunk-streaming.md#L38-L61"
    title: Measured before streaming by view
links:
  - rel: relates-to
    to: chunk-streaming
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: far-field-octree-and-raymarch
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: loading-changes-g3
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: world-wire-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
x-vox-state: built
---

# Decision

The client chooses a view radius and says where it is. The server sends the chunks in that view, nearest first, within a byte budget, and sends edits only to players who can see the chunk. A join then costs what is near you, not the whole world.[^s1][^s2]

# Why

At quarter-metre blocks a world holds about eight times as many blocks, and a join sent every chunk, which the server and each client then held.[^s15] The owner asked for better chunking and streaming.[^s2] A chunk is now either one block throughout or a small palette with packed indexes. An old note records the idle sea world falling from 139.8 MB to 38.1 MB of memory.[^s1]

# Today

| Rule | Value |
| --- | --- |
| World's view radius | 128 m by default, `--view-radius` 16 to 512[^s5][^s6] |
| Far rings granted | 4 by default[^s6] |
| Wire caps on a view | 64 chunks radius, 8 rings[^s4] |
| Byte budget per player | 8,000 kbps by default, 64,000 kbps at most[^s3] |
| Share of the budget for chunks | 0.75[^s3] |
| Kept past the radius | 2 chunks[^s3] |

A client that sends no view still gets the whole world.[^s1]

Two later changes matter. Faster than a run, the view is centred where the player will be a second ahead, up to 64 blocks.[^s7] And the server now charges its budget for what it really sends, because guessing 2 KB for every chunk made a local join take 23 s.[^s8]

# Older notes

The 2026-11-28 note says far tiles were not sent yet, the protocol was 12 and the world granted 3 rings. Far tiles are built now and the default is 4 rings.[^s1][^s2][^s6] It also lists fast editor flight outrunning the budget as open; this note did not re-check that.[^s1]

# Still open

Two gaps listed on 2026-11-28 are still in the code. The server keeps the encoded bytes of every chunk of its own world that it has sent and never evicts them; only the encodings of borrowed ground and neighbour chunks are dropped.[^s1][^s9][^s10][^s11] On the client, an edit that places a block just after its chunk was dropped creates the chunk again with only that block in it (a "ghost chunk"); state changes are guarded against this, but block edits are not.[^s1][^s12][^s13][^s14]

[^s1]: [Old note: what was built on 2026-11-28](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/streaming-by-view-as-built.md)
[^s2]: [Chunk streaming design summary](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/chunk-streaming.md#L1-L37)
[^s3]: [Keep margin, byte budget and chunk share](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/interest.rs#L15-L27)
[^s4]: [Caps on a view](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L348-L352)
[^s5]: [Server view radius and rings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L28-L29)
[^s6]: [Default view radius and rings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L260-L265)
[^s7]: [0.5.5: the view leads a flight](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.5.md#L10-L19)
[^s8]: [Pacing and meshing changes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-performance.md#L18-L53)
[^s9]: [The encode cache is filled here](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/stream.rs#L15-L41)
[^s10]: [Borrowed chunks' encodings are dropped](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/stream.rs#L328-L364)
[^s11]: [Neighbour chunks' encodings are dropped](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/neighbours_io.rs#L319-L332)
[^s12]: [A server edit is applied without a held-chunk check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/predict.rs#L89-L99)
[^s13]: [Setting a block creates a missing chunk](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/world.rs#L393-L403)
[^s14]: [State changes are guarded](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/receive/states.rs#L13-L19)
[^s15]: [Measured before streaming by view](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/chunk-streaming.md#L38-L61)

## Related

- relates-to: [Chunk streaming](../systems/chunk-streaming.md)
- relates-to: [Far field: octree rings, and the ray march](far-field-octree-and-raymarch.md)
- relates-to: [Loading work in 0.5.5](loading-changes-g3.md)
- speaks: [World wire protocol (version 22)](../protocols/world-wire-protocol.md)
