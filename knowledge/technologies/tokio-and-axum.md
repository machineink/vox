---
type: Technology
id: tokio-and-axum
title: tokio and axum
description: The server programs use tokio with axum 0.8 for HTTP and WebSockets; Vox Stream and the desktop game use threads and blocking clients instead.
tags:
  - technology
  - server
  - http
  - websocket
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L47-L56"
    title: Shared versions of the HTTP stack
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/Cargo.toml#L24-L34"
    title: World server dependencies
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/Cargo.toml#L16-L24"
    title: Host dependencies
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/Cargo.toml#L16-L37"
    title: Directory dependencies
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/main.rs#L209-L247"
    title: Listening, Nagle off, graceful shutdown
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L378-L391"
    title: The host's listener
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/main.rs#L1-L16"
    title: The relay's listen address
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/Cargo.toml#L6-L19"
    title: vox-mcp dependencies
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-link/src/lib.rs#L1-L12"
    title: WebSocket on its own thread
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml#L20-L30"
    title: Vox Stream's HTTP and WebSocket libraries
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L370"
    title: World message size cap
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/lib.rs#L52"
    title: Relay message size cap
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/neighbours.rs#L1-L9"
    title: Neighbour links dial with vox-link
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/Cargo.toml#L6-L12"
    title: Relay dependencies
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/Cargo.toml#L35-L35"
    title: The desktop client's world crate uses vox-link
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml#L12-L12"
    title: Vox Stream uses vox-link
links:
  - rel: relates-to
    to: rust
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
  - rel: relates-to
    to: vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-relay
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

tokio is the async runtime and axum the web framework of the server programs. Both versions are set once in the root `Cargo.toml`: axum 0.8, tokio 1.[^s1]

| Program | Uses |
| --- | --- |
| `vox-server` | axum with `ws`, tokio, blocking reqwest for the pack fetcher[^s2] |
| `vox-host` | axum with `ws`, tokio, reqwest[^s3] |
| `vox-directory` | axum, tower-http (`fs`), tokio, reqwest[^s4] |
| `vox-relay` | axum with `ws`, tokio[^s14] |
| `vox-mcp` | axum, tokio, reqwest[^s8] |

# Without a runtime

Vox Stream uses `tiny_http` for its pages, `ureq` for HTTP calls and blocking `tungstenite` for WebSockets.[^s10] `vox-link` keeps a WebSocket open on its own thread and reconnects with backoff from 0.5 s doubling to 10 s; the desktop client, Vox Stream and the world server's links to neighbouring worlds use it.[^s9][^s13][^s15][^s16]

# Behaviour to keep

- The world server and host turn Nagle's algorithm off, so a pose is not held back waiting for an acknowledgement.[^s5][^s6]
- The world server saves and stops on Ctrl-C or SIGTERM.[^s5] The host also shuts down gracefully.[^s6]
- WebSocket message caps: 64 KiB for world clients, 1 MiB for the relay.[^s11][^s12]
- The relay listens on `127.0.0.1:7779` unless told otherwise; its own header comment shows `0.0.0.0` as the example.[^s7]

Reqwest and tungstenite are built with rustls, so the builds need no system OpenSSL.[^s1]

[^s1]: [Shared versions of the HTTP stack](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L47-L56)
[^s2]: [World server dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/Cargo.toml#L24-L34)
[^s3]: [Host dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/Cargo.toml#L16-L24)
[^s4]: [Directory dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/Cargo.toml#L16-L37)
[^s5]: [Listening, Nagle off, graceful shutdown](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/main.rs#L209-L247)
[^s6]: [The host's listener](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L378-L391)
[^s7]: [The relay's listen address](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/main.rs#L1-L16)
[^s8]: [vox-mcp dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/Cargo.toml#L6-L19)
[^s9]: [WebSocket on its own thread](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-link/src/lib.rs#L1-L12)
[^s10]: [Vox Stream's HTTP and WebSocket libraries](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml#L20-L30)
[^s11]: [World message size cap](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L370)
[^s12]: [Relay message size cap](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/lib.rs#L52)
[^s13]: [Neighbour links dial with vox-link](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/neighbours.rs#L1-L9)
[^s14]: [Relay dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/Cargo.toml#L6-L12)
[^s15]: [The desktop client's world crate uses vox-link](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/Cargo.toml#L35-L35)
[^s16]: [Vox Stream uses vox-link](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml#L12-L12)

## Related

- relates-to: [Rust and the Cargo workspace](rust.md)
- relates-to: [vox-server](../programs/vox-server.md)
- relates-to: [vox-host](../programs/vox-host.md)
- relates-to: [vox-directory](../programs/vox-directory.md)
- relates-to: [vox-relay](../programs/vox-relay.md)
