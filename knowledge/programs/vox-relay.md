---
type: Program
id: vox-relay
title: vox-relay
description: A small relay that lists live Vox Stream shows and passes their traffic between a host, viewers and one guest. vox.fail's image does not run it.
tags:
  - stream
  - relay
  - network
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/lib.rs#L1-L22"
    title: API and relay rules
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/lib.rs#L44-L62"
    title: Limits
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/main.rs
    title: Flags and listener
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/lib.rs#L395-L448"
    title: Join checks
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L732-L757"
    title: How to run a show over the network
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/Dockerfile#L29-L32"
    title: Programs built into the server image
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/release/stage.sh#L55-L59"
    title: Programs in the server release archive
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L484-L498"
    title: "Never verified: a relay on the internet"
  - id: s9
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/Cargo.toml
    title: Dependencies
links:
  - rel: depends-on
    to: show-relay-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: supports
    to: vox-stream
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is for

Every copy of [Vox Stream](vox-stream.md) connects out to the relay, so nobody forwards a port, and a host uploads one stream however many people watch.[^s1] It uses no vox crate.[^s9]

| Request | Use |
| --- | --- |
| `POST /sessions` | register a show; returns an id, a join code and a host token |
| `GET /sessions`, `GET /` | public shows with a live host, as JSON or as a page |
| `GET /sessions/{id}/ws` | connect as `host`, `viewer` or `guest` |
| `DELETE /sessions/{id}` | end a show, with the host token |

[^s1]

# Rules

The relay does not read the stream. It looks only at the first byte of a binary message: snapshots and voice may be skipped for a slow viewer, and a viewer who cannot keep up with reliable messages is disconnected. The host's messages go to all viewers and the guest; the guest's go to the host.[^s1] A guest needs the show's code. A viewer needs it only for a private show.[^s4]

| Limit | Value |
| --- | --- |
| Shows at once | 1000 |
| Shows one address may start | 10 in 10 minutes |
| Wrong codes per address, per show | 20 and 50 in 10 minutes |
| Largest message | 1 MiB |
| Queue per connection | 256 messages |

[^s2] A show is dropped 30 seconds after its host disconnects.[^s3]

# Running it

It listens on `127.0.0.1:7779` unless `--listen` says otherwise. `--behind-proxy` counts visitors by the forwarded address. `--simulate-delay` and `--simulate-loss` fake a bad network.[^s3] It has no TLS of its own, so put it behind a proxy for `https`.[^s5]

# Where it runs

The server release archive includes it.[^s7] The image vox.fail runs does not build it.[^s6] The avatar project notes list a relay on the internet behind TLS as never verified.[^s8]

[^s1]: [API and relay rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/lib.rs#L1-L22)
[^s2]: [Limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/lib.rs#L44-L62)
[^s3]: [Flags and listener](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/main.rs)
[^s4]: [Join checks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/lib.rs#L395-L448)
[^s5]: [How to run a show over the network](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L732-L757)
[^s6]: [Programs built into the server image](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/Dockerfile#L29-L32)
[^s7]: [Programs in the server release archive](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/release/stage.sh#L55-L59)
[^s8]: [Never verified: a relay on the internet](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L484-L498)
[^s9]: [Dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/Cargo.toml)

## Related

- speaks: [Show relay protocol](../protocols/show-relay-protocol.md)
- supports: [Vox Stream (vox-stream)](vox-stream.md)
