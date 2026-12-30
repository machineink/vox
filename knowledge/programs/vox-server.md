---
type: Program
id: vox-server
title: vox-server
description: "The world server: one thread owns a world's blocks, players and edit order; players connect by WebSocket; SQLite and snapshots keep the world."
tags:
  - server
  - world
  - persistence
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L1-L22"
    title: Crate doc
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L430-L563"
    title: Start, threads, beats and routes
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world.rs#L139-L300"
    title: The world thread's loop
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/governor.rs#L1-L32"
    title: The tick governor
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/fast.rs#L1-L74"
    title: The fast tick
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L11-L51"
    title: Database tables
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L184-L293"
    title: Default settings
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L1-L54"
    title: Shared flags
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/main.rs#L1-L50"
    title: Command line, seeding, snapshots, packs
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/interest.rs#L1-L10"
    title: Streaming by view
  - id: s11
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/Cargo.toml
    title: Dependencies
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/persist.rs#L30-L60"
    title: Saving
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/light.rs#L680-L690"
    title: The light thread
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/far_send.rs#L39-L65"
    title: Which far tiles are built on a thread
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/lighting.rs#L18-L120"
    title: Light work on the world thread
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L35-L37"
    title: trust_moves is for test worlds
links:
  - rel: depends-on
    to: vox-art
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-dist
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-support
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-link
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-graph
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: world-wire-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: depends-on
    to: sqlite
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: relates-to
    to: vox-host
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-tick
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is for

`vox-server` runs one persistent world. It is also a library: [vox-host](vox-host.md) runs many of the same worlds in one process. Players connect a WebSocket to `/ws` and speak the [wire protocol](../protocols/world-wire-protocol.md). `GET /` gives a short JSON status and `GET /link` takes a neighbouring world's link.[^s1][^s2]

It depends on `vox-core`, `vox-format`, `vox-graph`, `vox-art`, `vox-link`, `vox-dist` and `vox-support`, with axum, tokio, rusqlite and Luau.[^s11]

# Threads and ticks

One thread owns the world. Everything reaches it through one queue, so every player sees the same edits in the same order.[^s1][^s2] A light thread lights columns as they come into view, and far tiles past a planet tile's own bounds are built on separate threads.[^s13][^s14][^s15] Relighting after an edit, fill or build, and all other far tiles, run on the world thread.[^s15][^s14]

| Beat | Rate | Does |
| --- | --- | --- |
| Tick | every 100 ms | saves when due, builds, light, fire and water and other block rules, scripts, agents, chunk streaming, health, doorways |
| Fast | 25 Hz (`--fast-hz` 10 to 60) | walks, combat, poses |

[^s2][^s3][^s5]

If ticks keep running over budget (60 ms by default, 5 in a row), the governor skips weather keyframes, light, fire, snow, wetness, decay and water until it has been quiet for 20 ticks. Joins, edits, scripts, agents, streaming and saves are never skipped. A stalled thread has at most one tick of each kind waiting.[^s4][^s2]

A client that sends a view gets chunks within its radius. One that never does gets the whole world.[^s10]

# Persistence

SQLite in WAL mode: chunks, block state, an edit log, meta and entity tables.[^s6] Changes are written every 3 s and on shutdown. Snapshots go to `<db>.snapshots/` every 5 minutes and are kept a week.[^s7][^s12][^s9] `--oxen` makes them commits in an Oxen repository. With the world closed you can list, `--restore` or `--restore-at`, and `--drop-pack`.[^s9]

# Settings

| Setting | Default |
| --- | --- |
| `--listen` | `127.0.0.1:7780` |
| Players, watchers, witnesses | 100, 200, 4 |
| Edits per player | 20 a second |
| View radius, far rings | 128 m, 4 |
| Server-decided movement | on (`--authoritative-moves off` turns it off) |

[^s7][^s8][^s9] The `--view-rings` default is 4 in the code; the comment in `main.rs` still says 3.[^s7][^s9]

`--directory-key` requires a signed token (`--guests` also lets guests in). With `--directory-url` and `VOX_WORLD_SECRET` the world reports who is in it and takes plots and portals from the directory.[^s9] `--trust-moves` and `--editors-all` are for tests and local play.[^s8][^s16]

[^s1]: [Crate doc](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L1-L22)
[^s2]: [Start, threads, beats and routes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L430-L563)
[^s3]: [The world thread's loop](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world.rs#L139-L300)
[^s4]: [The tick governor](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/governor.rs#L1-L32)
[^s5]: [The fast tick](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/fast.rs#L1-L74)
[^s6]: [Database tables](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L11-L51)
[^s7]: [Default settings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L184-L293)
[^s8]: [Shared flags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L1-L54)
[^s9]: [Command line, seeding, snapshots, packs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/main.rs#L1-L50)
[^s10]: [Streaming by view](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/interest.rs#L1-L10)
[^s11]: [Dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/Cargo.toml)
[^s12]: [Saving](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/persist.rs#L30-L60)
[^s13]: [The light thread](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/light.rs#L680-L690)
[^s14]: [Which far tiles are built on a thread](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/far_send.rs#L39-L65)
[^s15]: [Light work on the world thread](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/lighting.rs#L18-L120)
[^s16]: [trust_moves is for test worlds](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L35-L37)

## Related

- depends-on: [vox-art](../crates/vox-art.md)
- depends-on: [vox-dist](../crates/vox-dist.md)
- depends-on: [vox-support](../crates/vox-support.md)
- depends-on: [vox-core](../crates/vox-core.md)
- depends-on: [vox-format](../crates/vox-format.md)
- depends-on: [vox-link](../crates/vox-link.md)
- depends-on: [vox-graph](../crates/vox-graph.md)
- speaks: [World wire protocol (version 22)](../protocols/world-wire-protocol.md)
- uses: [SQLite (rusqlite)](../technologies/sqlite.md)
- relates-to: [vox-host](vox-host.md)
- relates-to: [World tick and governor](../systems/world-tick.md)
