---
type: Crate
id: vox-core
title: vox-core
description: "Vox's shared rules with no game engine: blocks, edits, movement, levels, the wire format, tokens, the planet and combat, run by servers, clients and the directory."
tags:
  - crate
  - rules
  - shared
  - wasm
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/lib.rs#L1-L103"
    title: Module list
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/Cargo.toml
    title: Dependencies and description
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/lib.rs#L105-L163"
    title: Block size and the two world scales
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L44-L44"
    title: The crate's row in the repository map
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L89-L96"
    title: Dependency direction
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L76-L81"
    title: Protocol version
  - id: s7
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/core-without-bevy.md
    title: The older note on why it has no engine
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/Cargo.toml#L44-L44"
    title: The launcher uses it
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/entity.rs#L1-L5"
    title: Entity variant order
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/trigger.rs#L7-L8"
    title: Trigger variant order
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/state.rs#L10-L28"
    title: Block state kind numbers
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire/combat.rs#L28-L30"
    title: Combat event order
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire/agents.rs#L69-L71"
    title: Agent act order
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/vox-core.md#L13-L29"
    title: The older crate note
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/Cargo.toml#L11-L11"
    title: The world host uses it
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-pack/Cargo.toml#L8-L8"
    title: A tool that uses it
links:
  - rel: derived-from
    to: engine-free-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: depends-on
    to: vox-art
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: world-wire-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: part-of
    to: vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

`vox-core` holds the rules every part of Vox shares. It has no Bevy, so the app, the server and the clients run the same code.[^s1][^s2] The older note gives the reason: edit checks, prediction, ray casts, movement, weather and token checks must behave the same on the server, the desktop client and the browser.[^s7] See [the decision](../decisions/engine-free-core.md).

## Module groups

| Group | Modules |
| --- | --- |
| Blocks and edits | `world`, `edit`, `entity`, `shape`, `state`, `predict`, `blueprint`, `entitle` |
| Bodies and movement | `body`, `walk_shape`, `movement`, `moves`, `sweep`, `history`, `ray` |
| Worlds and ground | `level`, `terrain`, `planet`, `relief`, `noise`, `biome`, `generator`, `portal`, `travel`, `shard`, `rescale` |
| Simulation | `flow`, `circuit`, `reaction`, `weather`, `light`, `plants`, `icicle`, `rubble`, `wildlife` |
| Play | `combat`, `health`, `item`, `inventory`, `gear`, `loot`, `quest`, `dialogue`, `rules`, `trigger` |
| Agents | `agent`, `brain`, `nav`, `nav_route`, needs, places, professions |
| Network and trust | `wire`, `auth`, `neighbour`, `netguard`, `resume`, `pose`, `pack`, `signed_pack` |
| Far field | `octree`, `tree64`, `probes` |

[^s1][^s4]

## Rules to keep

- Positions are in blocks. A block is `BLOCK_M` = 0.25 m; sizes that are really metres are written in metres and converted with `in_blocks`.[^s1][^s3]
- A world may instead use 0.5 m blocks (`Scale::Half`, set by `block_m` in its `world.ron`). No other size is allowed.[^s3]
- The wire protocol is version 22.[^s6] See [the protocol](../protocols/world-wire-protocol.md).
- Entities are stored in zones and sent on the wire with postcard, so enum variant order is part of the format. Never reorder or remove a variant of `Component`; add new ones at the end. The same goes for trigger `Watch` and `On`, agent acts, combat events and block state kinds.[^s9][^s10][^s11][^s12][^s13]

## Dependencies

It uses [vox-art](vox-art.md) for plant shapes, plus serde, postcard, Ed25519, base64 and BLAKE3.[^s2][^s5] Older notes listed neither vox-art nor BLAKE3 and gave protocol 10.[^s7][^s14]

## Who uses it

The world server and host, the clients, Vox Stream, the directory, the launcher, the tools and the other world crates ([vox-format](vox-format.md), [vox-graph](vox-graph.md), [vox-world](vox-world.md)).[^s4][^s5][^s8][^s15][^s16]

[^s1]: [Module list](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/lib.rs#L1-L103)
[^s2]: [Dependencies and description](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/Cargo.toml)
[^s3]: [Block size and the two world scales](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/lib.rs#L105-L163)
[^s4]: [The crate's row in the repository map](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L44-L44)
[^s5]: [Dependency direction](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L89-L96)
[^s6]: [Protocol version](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L76-L81)
[^s7]: [The older note on why it has no engine](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/core-without-bevy.md)
[^s8]: [The launcher uses it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/Cargo.toml#L44-L44)
[^s9]: [Entity variant order](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/entity.rs#L1-L5)
[^s10]: [Trigger variant order](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/trigger.rs#L7-L8)
[^s11]: [Block state kind numbers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/state.rs#L10-L28)
[^s12]: [Combat event order](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire/combat.rs#L28-L30)
[^s13]: [Agent act order](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire/agents.rs#L69-L71)
[^s14]: [The older crate note](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/vox-core.md#L13-L29)
[^s15]: [The world host uses it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/Cargo.toml#L11-L11)
[^s16]: [A tool that uses it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-pack/Cargo.toml#L8-L8)

## Related

- implements: [vox-core stays free of Bevy](../decisions/engine-free-core.md)
- depends-on: [vox-art](vox-art.md)
- speaks: [World wire protocol (version 22)](../protocols/world-wire-protocol.md)
- part-of: [Vox](../project/vox.md)
