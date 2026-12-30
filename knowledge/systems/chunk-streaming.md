---
type: System
id: chunk-streaming
title: Chunk streaming
description: Chunks are stored with palettes, sent run-length encoded, nearest first within a view radius and a byte budget; each device profile picks its draw distance.
tags:
  - server
  - client
  - networking
  - performance
  - rendering
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/interest.rs#L1-L43"
    title: View interest, budgets and limits
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/interest.rs#L81-L195"
    title: Setting a view and pacing
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/join.rs#L54-L73"
    title: What a join sends
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/consts.rs#L156-L160"
    title: Per-tick queue caps
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L262-L264"
    title: Default view limits
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L77-L123"
    title: View flags
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/world.rs#L52-L75"
    title: Paletted storage
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/world.rs#L210-L232"
    title: Run-length encoding
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L96-L266"
    title: Profile draw distances
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L408-L423"
    title: The view from above
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L347-L355"
    title: Wire limits for views and the far tile size
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/chunk-streaming.md#L1-L14"
    title: Design status
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/mod.rs#L1150-L1165"
    title: The view a client sends
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/world.rs#L8-L8"
    title: Chunk size
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/chunk-streaming.md#L178-L185"
    title: Why palettes near and an octree far
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/receive.rs#L487-L492"
    title: The budget a client asks for
  - id: s17
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/consts.rs#L172-L175"
    title: Chunks sent on joining
  - id: s18
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L237-L249"
    title: A view may come before the hello
links:
  - rel: derived-from
    to: streaming-by-view
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: part-of
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: world-wire-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: relates-to
    to: far-field
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: interest-and-replication
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Storage and encoding

A chunk is 32 x 32 x 32 blocks (8 m at 0.25 m blocks). In memory it is one block id when uniform, else a palette plus packed indices.[^s7][^s14] On the wire it is run-length encoded.[^s8]

Near chunks stay as palettes, not an octree, because edits, move checks and meshing read single blocks all the time and a tree would make each read a walk. Voxel DAGs compress more but are hard to edit, so they wait until parts of a world stop changing.[^s16][^s7]

# Streaming

The client sends `View {centre, radius, rings, budget_kbps}` and can send it before `Hello`.[^s13][^s18] The server clamps it to the wire limits (64 chunks, 8 rings) and the world's limits.[^s11][^s2]

- World defaults: 128 m of full detail and 4 rings. `--view-radius` takes 16 to 512 m.[^s5][^s6]
- A join sends the 400 nearest chunks before `Ready`; the rest follow paced.[^s3][^s17]
- Budget: 8,000 kbit/s when the client names none, at most 64,000. Chunks get three quarters, far tiles a quarter.[^s1] Clients name their own, four times the profile's far share: 16,000 on desktop, 3,072 in a browser, 1,536 on mobile (32,000 on High, 8,000 on Deck).[^s9][^s15]
- At most 512 chunks per tick per connection, keeping 256 queue places free.[^s4]
- A held chunk is forgotten only 2 chunks past the radius.[^s1][^s2]
- A client that never sends a view gets everything.[^s1]

# Draw distance by profile

| Profile | Full detail | Far rings | From above |
| --- | --- | --- | --- |
| High (`--detail high`) | 192 m | 4 | 96 m |
| Desktop | 128 m | 4 | 64 m |
| Deck | 64 m | 3 | 48 m |
| Browser | 64 m | 3 | 48 m |
| Mobile | 32 m | 2 | 32 m |

The view from above uses no far rings.[^s9][^s10] A world may grant less than a client asks.[^s13]

# Beyond full detail

The [far field](far-field.md) sends octree tiles of 256 m.[^s11][^s1][^s12] The design also lists work still open in its sections on meshing and server memory.[^s12]

Older notes gave the desktop 3 rings; the code has 4.[^s9]

[^s1]: [View interest, budgets and limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/interest.rs#L1-L43)
[^s2]: [Setting a view and pacing](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/interest.rs#L81-L195)
[^s3]: [What a join sends](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/join.rs#L54-L73)
[^s4]: [Per-tick queue caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/consts.rs#L156-L160)
[^s5]: [Default view limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L262-L264)
[^s6]: [View flags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L77-L123)
[^s7]: [Paletted storage](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/world.rs#L52-L75)
[^s8]: [Run-length encoding](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/world.rs#L210-L232)
[^s9]: [Profile draw distances](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L96-L266)
[^s10]: [The view from above](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L408-L423)
[^s11]: [Wire limits for views and the far tile size](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L347-L355)
[^s12]: [Design status](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/chunk-streaming.md#L1-L14)
[^s13]: [The view a client sends](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/mod.rs#L1150-L1165)
[^s14]: [Chunk size](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/world.rs#L8-L8)
[^s16]: [Why palettes near and an octree far](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/chunk-streaming.md#L178-L185)
[^s15]: [The budget a client asks for](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/receive.rs#L487-L492)
[^s17]: [Chunks sent on joining](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/consts.rs#L172-L175)
[^s18]: [A view may come before the hello](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L237-L249)

## Related

- implements: [Streaming by view radius](../decisions/streaming-by-view.md)
- part-of: [vox-server](../programs/vox-server.md)
- speaks: [World wire protocol (version 22)](../protocols/world-wire-protocol.md)
- relates-to: [Far field](far-field.md)
- relates-to: [Interest and replication](interest-and-replication.md)
