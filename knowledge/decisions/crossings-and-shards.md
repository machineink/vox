---
type: Decision
id: crossings-and-shards
title: Promote the prepared socket; shards by tile
description: A crossing promotes the client's watcher socket to a player, tiles near a player are warmed, worlds give resume tokens, and worlds can be split into shards by tile region (off by default).
tags:
  - networking
  - crossings
  - sharding
  - cloudflare
  - protocol
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L1-L75"
    title: Why, prerequisites and the warm ring
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L75-L165"
    title: Promote, resume tokens and shards
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L184-L200"
    title: Local measurements
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L510-L516"
    title: The Promote message
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L56-L64"
    title: Shard settings in production
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args
    title: World host flags, warm-max 3
  - id: s7
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/seamless-crossings-and-shards.md
    title: "Old note: decision and what was rejected"
links:
  - rel: relates-to
    to: world-crossings
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: shards
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0004-seamless-transitions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: world-wire-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: relates-to
    to: adr-0005-traversing-servers
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

- **Promote.** At a crossing the client sends `Promote` with its ticket on the socket it already prepared as a watcher. The world makes the watcher a player and keeps what it was sent, so no chunk is sent twice.[^s2][^s4]
- **Warm ring.** Tiles across an edge start when a player is within 64 m. Leases and `--warm-max` (default 3) limit empty tiles.[^s1]
- **One connection per account** in a world.[^s1]
- **Resume token.** A signed token lets a redial of the same world start the player where they were. It lasts five minutes and is never sent to another world.[^s2]
- **Shards.** `VOX_SHARDS` splits planet tiles by region across containers. Borders between shards are not linked.[^s2]

# Why

Crossing hitched for three reasons: a neighbour tile woke too late, every crossing opened a new socket and joined again, and one 4 GiB container could not hold a tile ring and every world.[^s1][^s7]

# Alternatives

A per-player gateway was rejected because promoting gives the same crossing with no new component. A flat-price server elsewhere was rejected because the owner prefers Cloudflare.[^s7]

# Today

Production runs one shard (`VOX_SHARDS` 1) with `--warm-max 3`.[^s5][^s6] Linking borders across shards through Cloudflare is a follow-up and is not built.[^s2]

Measured locally only: a walk to a tile edge was held 4,808 ms before and not held after, and an orbit fall's crossing opened in 0 ms instead of 37 ms.[^s3] No measurement on the live site is recorded in these sources.[^s3][^s7]

[^s1]: [Why, prerequisites and the warm ring](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L1-L75)
[^s2]: [Promote, resume tokens and shards](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L75-L165)
[^s3]: [Local measurements](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L184-L200)
[^s4]: [The Promote message](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L510-L516)
[^s5]: [Shard settings in production](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L56-L64)
[^s6]: [World host flags, warm-max 3](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args)
[^s7]: [Old note: decision and what was rejected](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/seamless-crossings-and-shards.md)

## Related

- relates-to: [World crossings](../systems/world-crossings.md)
- relates-to: [Shards](../systems/shards.md)
- relates-to: [ADR 0004: Seamless transitions](adr-0004-seamless-transitions.md)
- speaks: [World wire protocol (version 22)](../protocols/world-wire-protocol.md)
- relates-to: [ADR 0005: Traversing servers without seams](adr-0005-traversing-servers.md)
