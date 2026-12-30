---
type: Protocol
id: neighbour-link-protocol
title: Neighbour link protocol (version 3)
description: "The WebSocket link between two neighbouring worlds: a handshake that proves both know the world secret, then edited edge chunks, ghosts, voice, wants and air."
tags:
  - protocol
  - networking
  - server
  - planet
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/neighbour.rs#L1-L69"
    title: Link design, version and caps
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/neighbour.rs#L71-L191"
    title: Hail, Answer and payloads
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/neighbour.rs#L200-L224"
    title: World ids and proofs
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/neighbours.rs#L1-L16"
    title: Who is a neighbour and who dials
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/neighbours.rs#L33-L76"
    title: Timers, queues and byte budgets
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/neighbours.rs#L638-L705"
    title: Listener, unproved cap and version check
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/ghosts.rs#L1-L22"
    title: How ghosts are treated
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/neighbours_io.rs#L343-L366"
    title: Reading an offline neighbour
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/neighbours.rs#L242-L254"
    title: Another shard's tiles are not targets
links:
  - rel: part-of
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: serialization-and-cryptography
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: relates-to
    to: shards
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

A link between two world servers that meet: planet tiles side by side, or the two ends of a doorway. It is a WebSocket at `/link`, encoded with postcard like the [world wire protocol](world-wire-protocol.md). The version is `LINK_PROTOCOL = 3`; a hello with another version is refused.[^s1][^s4][^s6] Version 2 added borders. Version 3 added ghosts, voice and wants.[^s1]

Only worlds on the same host are dialled. The world whose id sorts lower dials.[^s4] A tile on another [shard](../systems/shards.md) is not a target.[^s9]

# Handshake

1. Dialler: `Hello {protocol, from, nonce}`.
2. Listener: `Challenge {world, nonce, proof}`.
3. Dialler: `Proof {proof}`.
4. Listener: `Linked`. Then `Ping` and `Pong`.

Each proof is a keyed BLAKE3 hash of the side, the other end's nonce and both world ids, under a key derived from the world secret. The secret never crosses the link.[^s1][^s3] A process holds at most 32 unproved handshakes. Before proof, a message over 1 KiB is refused.[^s6] The dialler pings every 5 s. A link silent for 15 s is down.[^s5]

# What crosses

| Message | Content | Cap |
| --- | --- | --- |
| `Border` | Edited chunks near the shared edge, in map chunk coordinates | 64 chunks, 4 MiB |
| `Ghosts` | Players near the edge: pose, and name and look once | 64 ghosts, 72 KiB |
| `Voice` | One voice packet and where the speaker stands | 1 KiB |
| `Want` | A rectangle of chunks the sender wants | 32 chunks across |
| `Air` | The weather column at the shared edge | 16 KiB |

[^s1][^s2]

Borders are planet tiles sending the edits in their 32 m edge margin.[^s4] A neighbour's borders are held to 16 MiB per 10 s, and the other payloads to 128 MiB per 10 s. Past that they are dropped.[^s5]

A ghost is never a player: it does not count toward the player cap, presence or idle checks, and scripts cannot touch it.[^s7]

When a neighbouring tile has no link up, its margin edits are read from its database file instead, if the file is there.[^s8]

[^s1]: [Link design, version and caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/neighbour.rs#L1-L69)
[^s2]: [Hail, Answer and payloads](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/neighbour.rs#L71-L191)
[^s3]: [World ids and proofs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/neighbour.rs#L200-L224)
[^s4]: [Who is a neighbour and who dials](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/neighbours.rs#L1-L16)
[^s5]: [Timers, queues and byte budgets](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/neighbours.rs#L33-L76)
[^s6]: [Listener, unproved cap and version check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/neighbours.rs#L638-L705)
[^s7]: [How ghosts are treated](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/ghosts.rs#L1-L22)
[^s8]: [Reading an offline neighbour](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/neighbours_io.rs#L343-L366)
[^s9]: [Another shard's tiles are not targets](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/neighbours.rs#L242-L254)

## Related

- part-of: [vox-core](../crates/vox-core.md)
- uses: [Serialization and cryptography](../technologies/serialization-and-cryptography.md)
- relates-to: [Shards](../systems/shards.md)
