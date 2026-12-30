---
type: Term
id: term-world
title: World
description: A world is one server's shared space with its own blocks, players and edit order. It has an id, a path /w/<id>/ws and often a port alias.
tags:
  - term
  - world
  - server
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L40-L56"
    title: Ids, paths, seeds, aliases and planets
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L176-L179"
    title: Which ids are valid
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-network.md#L60-L67"
    title: World, kind, host
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L56-L56"
    title: The programs and what each owns
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/main.rs#L35-L38"
    title: After seeding, the world is what players built
links:
  - rel: relates-to
    to: term-planet
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-tile
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-instance
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-host
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Definition

A **world** is one simulation: a single thread in `vox-server` owns its blocks, players and the order of edits.[^s4] Players connect to it by WebSocket.[^s4]

# Names

| Thing | Rule |
| --- | --- |
| Id | lower-case letters, digits, `-` and `_`, up to 64[^s2] |
| Path | `/w/<id>/ws` on vox-host |
| Alias | usually the old port, so `/w/7781/ws` still works |
| Storage | `<data>/<id>.db`, snapshots beside it |

[^s1]

A new world is filled from the folder `data/worlds/<id>/`, or else the JSON level `data/levels/<id>.json`. After that its database is the world.[^s1][^s5]

# Kinds

- A **persistent** world is kept and saved.
- An [instance](term-instance.md) is a party's temporary copy.
- A [planet](term-planet.md) is not one world but a map of [tile](term-tile.md) worlds. Its id leads to the landing tile.

[^s1][^s3]

One `vox-host` process runs many worlds on one port.[^s1][^s3]

[^s1]: [Ids, paths, seeds, aliases and planets](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L40-L56)
[^s2]: [Which ids are valid](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L176-L179)
[^s3]: [World, kind, host](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-network.md#L60-L67)
[^s4]: [The programs and what each owns](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L56-L56)
[^s5]: [After seeding, the world is what players built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/main.rs#L35-L38)

## Related

- relates-to: [Planet](term-planet.md)
- relates-to: [Tile (atlas and planet)](term-tile.md)
- relates-to: [Instance](term-instance.md)
- relates-to: [vox-server](../programs/vox-server.md)
- relates-to: [vox-host](../programs/vox-host.md)
