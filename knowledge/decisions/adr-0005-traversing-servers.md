---
type: Decision
id: adr-0005-traversing-servers
title: "ADR 0005: Traversing servers without seams"
description: "ADR 0005, partly built: make-before-break crossings and neighbour border links exist. Forwarded cross-border edits, the gateway and boundaries that move with load do not."
tags:
  - decision
  - adr
  - networking
  - neighbours
  - shards
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0005-traversing-servers.md#L1-L37"
    title: ADR 0005, status and context
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0005-traversing-servers.md#L39-L113"
    title: ADR 0005, the four steps
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0005-traversing-servers.md#L128-L159"
    title: Options, consequences, open questions
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/gateway.md#L1-L37"
    title: The gateway was not built
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/neighbour.rs#L72-L112"
    title: Link messages
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/neighbour.rs#L29-L29"
    title: Link protocol version
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-edges.md#L270-L275"
    title: Edits across the line are refused
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L57-L62"
    title: Shard count in production config
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L1-L30"
    title: Crossings, warm tiles and shards
links:
  - rel: relates-to
    to: adr-0004-seamless-transitions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: amends
  - rel: relates-to
    to: neighbour-link-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-crossings
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: shards
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Decision

Make movement between servers seamless in four steps, each built only when needed. Proposed 2026-11-28; the record still says proposed.[^s1][^s2]

1. **Make before break everywhere**, preparing by time and waking the destination early. This extends [ADR 0004](adr-0004-seamless-transitions.md).[^s2]
2. **Neighbouring servers share a border margin** of 32 m: chunks, edits, entities, poses, voice and weather. Every cell has one owner, and an edit across the line is forwarded to it.[^s2]
3. **A gateway holds each player's one connection** when worlds span hosts.[^s2]
4. **Boundaries move with load**, splitting and merging server areas.[^s2]

# Why

The owner asked how seamless moving between servers can be: atlas tiles, worlds on other hosts, and later one large world split across machines. Neighbouring worlds did not talk to each other, so edits, players, voice and weather stopped at the edge.[^s1]

# Alternatives

Rejected: hand-offs with a gap, a client connected to every nearby server, and one ever larger server per world.[^s3]

# Today

| Step | State |
| --- | --- |
| 1 | Built (ADR 0004). |
| 2, seeing across | Built. A link (protocol 3)[^s6] carries border chunks, ghost players, voice, edge air and requests for chunks past the margin.[^s5] It joins only worlds on the same host.[^s2] |
| 2, one owner and forwarding | Not built. An edit past the line is refused.[^s7] |
| 3 | Gateway not built. A crossing keeps the prepared socket instead, a resume token handles drops, and tiles can be split across containers (shards).[^s4][^s9] A border between two shards has no link.[^s4] |
| 4 | Not built.[^s2][^s4] |

The production Worker config sets one shard.[^s8]

The link handshake proves both ends know the world secret but has no channel binding. A link that leaves the host needs TLS or a session key first.[^s2] See the [neighbour link protocol](../protocols/neighbour-link-protocol.md).

[^s1]: [ADR 0005, status and context](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0005-traversing-servers.md#L1-L37)
[^s2]: [ADR 0005, the four steps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0005-traversing-servers.md#L39-L113)
[^s3]: [Options, consequences, open questions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0005-traversing-servers.md#L128-L159)
[^s4]: [The gateway was not built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/gateway.md#L1-L37)
[^s5]: [Link messages](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/neighbour.rs#L72-L112)
[^s6]: [Link protocol version](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/neighbour.rs#L29-L29)
[^s7]: [Edits across the line are refused](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-edges.md#L270-L275)
[^s8]: [Shard count in production config](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L57-L62)
[^s9]: [Crossings, warm tiles and shards](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L1-L30)

## Related

- amends: [ADR 0004: Seamless transitions](adr-0004-seamless-transitions.md)
- relates-to: [Neighbour link protocol (version 3)](../protocols/neighbour-link-protocol.md)
- relates-to: [World crossings](../systems/world-crossings.md)
- relates-to: [Shards](../systems/shards.md)
