---
type: System
id: shards
title: Shards
description: Planet tiles can be split across several vox-host containers by region; VOX_SHARDS turns it on, it is 1 in production, and Rust and the edge Worker share the placement rule.
tags:
  - server
  - hosting
  - planet
  - cloudflare
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/shard.rs#L1-L60"
    title: The placement function
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/shards.json
    title: Landing tiles and aliases
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/shard.ts#L1-L40"
    title: The Worker's copy
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/shard.rs#L145-L240"
    title: Shared test vectors
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/shard.rs#L1-L45"
    title: Host flags
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L58-L66"
    title: Production settings
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container_env.ts#L30-L69"
    title: What each shard's container gets
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L119-L156"
    title: Design of shards
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L157-L183"
    title: Links across shards
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L34-L40"
    title: Unverified list
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L25-L26"
    title: One container cannot hold the tiles
links:
  - rel: derived-from
    to: crossings-and-shards
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: part-of
    to: vox-host
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: edge-worker
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-crossings
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: neighbour-link-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# What it is

One container cannot hold many planet tiles, so tiles can be split across several `vox-host` processes. It is built and off: `VOX_SHARDS` is `1` in production.[^s6][^s8][^s11]

# Which shard holds a world

`shard_of(id, shards, region)` in `vox_core::shard`:[^s1]

| World | Shard |
| --- | --- |
| Anything with one shard | 0 |
| Not a planet tile or alias (Limbo, the Sea, Orbit, dungeon copies, sessions) | 0 |
| A tile `atlas-<name>-<i>-<j>` in its planet's landing region | 0 |
| Any other tile | FNV-1a of `"<name>:<ri>:<rj>"` modulo the count |
| `region` 0 | FNV-1a of the planet's name, the whole planet |

A region is `VOX_SHARD_REGION` tiles on a side, 16 by default. A planet's port and name (`7781`, `home`) go where its landing tile goes.[^s1][^s2][^s8]

# Parity

The Worker has the same rule in TypeScript. Both are tested against `data/shard_vectors.json`, and the Worker's embedded landing table is checked against `data/shards.json`. Change both together.[^s3][^s4]

# Running it

- A host takes `--shard`, `--shards`, `--shard-region` or the `VOX_SHARD*` variables, and never makes another shard's tile.[^s5]
- Shard 0 runs the directory and a host. Others run the host only, with their own Litestream prefix and no signing or sign-in secrets.[^s7][^s8]
- A warm of another shard's tile is a `POST /w/<id>/warm` with the world secret.[^s8]

# Limits

- [Neighbour links](../protocols/neighbour-link-protocol.md) across shards are not built: a region border is unlinked.[^s9]
- Raising the count moves tiles to a fresh database: their edits are left behind and the ground is generated again.[^s8]
- Shards on Cloudflare have only been tested locally.[^s10]

[^s1]: [The placement function](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/shard.rs#L1-L60)
[^s2]: [Landing tiles and aliases](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/shards.json)
[^s3]: [The Worker's copy](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/shard.ts#L1-L40)
[^s4]: [Shared test vectors](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/shard.rs#L145-L240)
[^s5]: [Host flags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/shard.rs#L1-L45)
[^s6]: [Production settings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L58-L66)
[^s7]: [What each shard's container gets](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container_env.ts#L30-L69)
[^s8]: [Design of shards](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L119-L156)
[^s9]: [Links across shards](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L157-L183)
[^s10]: [Unverified list](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L34-L40)
[^s11]: [One container cannot hold the tiles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L25-L26)

## Related

- implements: [Promote the prepared socket; shards by tile](../decisions/crossings-and-shards.md)
- part-of: [vox-host](../programs/vox-host.md)
- relates-to: [Edge Worker (apps/edge)](../apps/edge-worker.md)
- relates-to: [World crossings](world-crossings.md)
- relates-to: [Neighbour link protocol (version 3)](../protocols/neighbour-link-protocol.md)
