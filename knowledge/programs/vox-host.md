---
type: Program
id: vox-host
title: vox-host
description: "Runs many worlds in one process on one port: starts them on demand, stops idle ones, keeps neighbours warm, makes dungeon instances and planet tiles."
tags:
  - server
  - hosting
  - instances
  - planet
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L1-L23"
    title: Routing, on-demand worlds and instances
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L1-L86"
    title: Flags and behaviour
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/warm.rs#L1-L30"
    title: Warm leases and budget
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L376-L444"
    title: Starting and stopping a world
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L596-L607"
    title: Routes
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/release.rs#L1-L18"
    title: Releases and sessions
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/reload.rs#L1-L9"
    title: Templates saved after start
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/Cargo.toml
    title: Dependencies
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L188-L192"
    title: The templates folder flag
links:
  - rel: depends-on
    to: vox-support
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-server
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
    to: world-wire-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: depends-on
    to: directory-world-api
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: relates-to
    to: dungeons-and-instances
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: shards
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is for

`vox-host` runs many worlds in one process on one port. Each world is a [vox-server](vox-server.md) as it would be alone: its own thread, SQLite file and snapshots. `/w/<id>/ws` is a player's connection, and a world may also answer to an alias such as its old port.[^s1] It depends on `vox-server`, `vox-core`, `vox-format` and `vox-support`.[^s8]

# Worlds

- `--world <id>[=<seed>][@<alias>]` names a world, kept in `<data>/<id>.db`. A new one is seeded from `data/worlds/<id>/`, else `data/levels/<id>.json`.[^s2]
- A world whose folder has a planet generator is a map of tiles. Its id leads to the landing tile; other tiles are made on first visit. `--atlas name=WxH` does the same for a flat map.[^s2]
- The flags `vox-server` takes for a world apply to every world.[^s2]

# On demand

With `--idle-stop <minutes>` (at least 1), a world starts on its first connection and is saved and stopped after that long with nobody in it. `--keep` worlds never stop.[^s2][^s4] A player near a tile edge keeps the next tile running for 120 seconds, renewed while they stay. `--warm-max` (3) limits how many empty worlds run; those whose lease ends first stop.[^s3]

# Instances, releases, shards

| Feature | Rule |
| --- | --- |
| Instances | `--instances`: a private dungeon copy in memory when the directory asks; at most 50, 8 players each, gone after 5 empty minutes or when time is up[^s2] |
| Releases | `--releases`: a world's snapshot is pinned and private sessions start from it, joined by ticket only[^s6] |
| Shards | `--shard`, `--shards`, `--shard-region`: one host per shard of a planet; `--shard-warm` wakes a world on another shard[^s2] |

With `--templates-out <dir>` (off by default), templates saved by an editor reach a planet tile the next time that tile starts.[^s7][^s9]

# Operator routes

`GET /healthz` needs no secret. `/api/host/*` (instances, releases, stats, support bundle, bags) is for the directory and operators and must stay off the public address.[^s2][^s5]

[^s1]: [Routing, on-demand worlds and instances](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L1-L23)
[^s2]: [Flags and behaviour](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L1-L86)
[^s3]: [Warm leases and budget](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/warm.rs#L1-L30)
[^s4]: [Starting and stopping a world](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L376-L444)
[^s5]: [Routes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L596-L607)
[^s6]: [Releases and sessions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/release.rs#L1-L18)
[^s7]: [Templates saved after start](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/reload.rs#L1-L9)
[^s8]: [Dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/Cargo.toml)
[^s9]: [The templates folder flag](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L188-L192)

## Related

- depends-on: [vox-support](../crates/vox-support.md)
- depends-on: [vox-server](vox-server.md)
- depends-on: [vox-core](../crates/vox-core.md)
- depends-on: [vox-format](../crates/vox-format.md)
- speaks: [World wire protocol (version 22)](../protocols/world-wire-protocol.md)
- speaks: [Directory world API (/api/world/*)](../protocols/directory-world-api.md)
- relates-to: [Dungeons and instances](../game/dungeons-and-instances.md)
- relates-to: [Shards](../systems/shards.md)
