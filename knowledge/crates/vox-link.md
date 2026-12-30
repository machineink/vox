---
type: Crate
id: vox-link
title: vox-link
description: A small desktop-only crate that keeps a WebSocket open on its own thread and reconnects with backoff, for world clients, Vox Stream and neighbouring world servers.
tags:
  - crate
  - network
  - websocket
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-link/src/lib.rs#L1-L12"
    title: Purpose
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-link/src/lib.rs#L23-L111"
    title: The Dial trait and the Link handle
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-link/src/lib.rs#L113-L207"
    title: The connect and reconnect loop
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-link/Cargo.toml
    title: Dependencies
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/link.rs#L90-L120"
    title: The world client's dial
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/network/net.rs#L270-L300"
    title: The relay dial
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/neighbours.rs#L815-L870"
    title: The neighbour dial
links:
  - rel: supports
    to: world-wire-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: show-relay-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: neighbour-link-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

`vox-link` runs one WebSocket on its own thread. `spawn` connects, sends what the app queues, hands back what arrives and reconnects when the connection drops.[^s1] It depends only on `tungstenite` and is not built for wasm; in the browser the page's WebSocket does this job.[^s1][^s4]

## Main parts

- `Dial`: a trait saying where to connect, what to show when refused, which message means goodbye, whether queued messages are stale after a reconnect, and what may be sent on a new socket before it is opened.[^s2]
- `Link`: the app's end. `send` queues, `drain` returns events (status, data, text, app messages). Dropping it stops the thread.[^s2]

## Behaviour

- Backoff starts at 500 ms and doubles to at most 10 s. A successful connection resets it.[^s3]
- After a goodbye the thread ends and the last status is `Closed`. It does not reconnect.[^s3]
- A dial can hold back messages until the hello has gone, so a queued pose cannot reach a new socket first.[^s2]

## Who uses it

| User | Connects to |
| --- | --- |
| [vox-world](vox-world.md) | A world server[^s5] |
| Vox Stream | The show relay[^s6] |
| The world server | A neighbouring world server[^s7] |

The crate's own description names only the first two; the neighbour link is a third user.[^s4][^s7]

[^s1]: [Purpose](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-link/src/lib.rs#L1-L12)
[^s2]: [The Dial trait and the Link handle](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-link/src/lib.rs#L23-L111)
[^s3]: [The connect and reconnect loop](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-link/src/lib.rs#L113-L207)
[^s4]: [Dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-link/Cargo.toml)
[^s5]: [The world client's dial](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/link.rs#L90-L120)
[^s6]: [The relay dial](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/network/net.rs#L270-L300)
[^s7]: [The neighbour dial](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/neighbours.rs#L815-L870)

## Related

- supports: [World wire protocol (version 22)](../protocols/world-wire-protocol.md)
- supports: [Show relay protocol](../protocols/show-relay-protocol.md)
- supports: [Neighbour link protocol (version 3)](../protocols/neighbour-link-protocol.md)
- part-of: [Vox](../project/vox.md)
