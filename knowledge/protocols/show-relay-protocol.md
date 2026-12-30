---
type: Protocol
id: show-relay-protocol
title: Show relay protocol
description: "How a live Vox Stream show crosses vox-relay: HTTP to register, a WebSocket per host, guest and viewer, and postcard messages marked droppable or reliable."
tags:
  - protocol
  - networking
  - vox-stream
  - voice
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/lib.rs#L1-L22"
    title: Endpoints and relay rules
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/lib.rs#L44-L62"
    title: Caps
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/lib.rs#L394-L448"
    title: Connect checks
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/lib.rs#L275-L282"
    title: Expiry of shows
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/main.rs#L1-L50"
    title: Listen address, expiry and test flags
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/proto.rs#L1-L100"
    title: Message format
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/network/net.rs#L1-L21"
    title: Host, guest and watch roles
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L275-L280"
    title: Server package contents
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/lib.rs#L534-L544"
    title: Text from guests and viewers is dropped
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L1-L2"
    title: The world protocol, a different format
links:
  - rel: part-of
    to: vox-relay
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-stream
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: serialization-and-cryptography
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
---

# What it is

The way a live [Vox Stream](../programs/vox-stream.md) show reaches other people. Every app connects out to [vox-relay](../programs/vox-relay.md), so nobody forwards a port, and the host uploads one stream however many watch.[^s1] It is separate from the [world wire protocol](world-wire-protocol.md).[^s6][^s10]

# HTTP and WebSocket

| Request | Effect |
| --- | --- |
| `POST /sessions {title, character, public}` | Returns an id, a join code and a host token |
| `GET /sessions`, `GET /` | Public shows with a live host, as JSON or a page |
| `GET /sessions/{id}/ws?role=…` | `host` with `token`; `guest` with `code` and `name`; `viewer`, with `code` for a private show |
| `DELETE /sessions/{id}` | Ends the show; needs the host token as a bearer |

[^s1][^s3]

The host's messages go to all viewers and the guest. The guest's go to the host. The relay sends the host JSON text such as `guest_joined`, `guest_left` and the viewer count. It drops text from guests and viewers, except `ping:`, so they cannot fake those notices.[^s1][^s9]

# Messages

A binary message is one byte, `0` droppable or `1` reliable, then a postcard `Msg`: `Hello`, `Scene`, `Pose`, `Event`, `Guest` or `Voice`. The relay reads only the first byte. A slow viewer misses droppable messages and is disconnected if it cannot keep up with reliable ones.[^s1][^s6]

Poses go 30 times a second. A pose is the avatar's final shape, so the receiver draws it without re-running the host's animation. Voice is 20 ms packets of 16 kHz IMA ADPCM.[^s6] The host resends the scene on change and every 2 s. Viewers play 100 ms behind.[^s7]

# Limits

At most 1,000 shows. One address may start 10 per 10 minutes. Wrong codes are capped at 20 per address and 50 per show in that window. A message is at most 1 MiB.[^s2][^s3] A show is dropped 30 s after its host disconnects (checked every 5 s).[^s4][^s5]

# Running it

It listens on `127.0.0.1:7779` by default. Use `--behind-proxy` behind a proxy and put TLS in front.[^s5] The server release package includes the binary.[^s8] I found no deploy config in the repository that runs a relay on vox.fail.[^s8]

[^s1]: [Endpoints and relay rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/lib.rs#L1-L22)
[^s2]: [Caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/lib.rs#L44-L62)
[^s3]: [Connect checks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/lib.rs#L394-L448)
[^s4]: [Expiry of shows](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/lib.rs#L275-L282)
[^s5]: [Listen address, expiry and test flags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/main.rs#L1-L50)
[^s6]: [Message format](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/proto.rs#L1-L100)
[^s7]: [Host, guest and watch roles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/network/net.rs#L1-L21)
[^s8]: [Server package contents](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L275-L280)
[^s9]: [Text from guests and viewers is dropped](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/lib.rs#L534-L544)
[^s10]: [The world protocol, a different format](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L1-L2)

## Related

- part-of: [vox-relay](../programs/vox-relay.md)
- relates-to: [Vox Stream (vox-stream)](../programs/vox-stream.md)
- uses: [Serialization and cryptography](../technologies/serialization-and-cryptography.md)
