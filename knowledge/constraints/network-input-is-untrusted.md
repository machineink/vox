---
type: Constraint
id: network-input-is-untrusted
title: Everything from the network is untrusted
description: "Treat all network data as hostile: decode with checked arithmetic, reject non-finite floats, cap sizes, and validate on the server everything a client sends."
tags:
  - constraints
  - security
  - networking
  - engineering
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L179-L187"
    title: The engineering rules
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L370"
    title: Largest world message
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L18-L25"
    title: Size cap on the socket and text cleaning
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L256-L283"
    title: Checks on movement input and pose blobs
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/moves.rs#L118-L126"
    title: Non-finite positions refused
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/adpcm.rs#L1-L29"
    title: The voice decoder clamps its state
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/netguard.rs#L1-L24"
    title: Addresses a server must not fetch
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/settings.rs#L30-L40"
    title: Control characters stripped from settings
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L176-L178"
    title: Overflow on wasm32
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L470-L477"
    title: Input rate limit
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/octree.rs#L1502-L1580"
    title: Random and mutated input tests for tiles
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/zone.rs#L658-L681"
    title: Crafted zone blob test
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/project-audit-2026-11-28.md#L32-L40"
    title: The audit's advice to fuzz
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L88"
    title: A name being cleaned
links:
  - rel: relates-to
    to: world-wire-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: neighbour-link-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: directory-world-api
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: signed-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
---

# The rule

Everything from the network is untrusted. Decode with checked arithmetic, reject non-finite floats and cap sizes. The server validates everything it accepts from a client, with the rules in `vox-core`.[^s1]

Two related rules: text from a browser has control characters stripped before it reaches a settings file or a network protocol, and SQL is always parameterised.[^s1]

# Why

A client, a peer world or a web page can send anything. The wasm32 build also has a 32-bit `usize` and wraps on overflow in release, so an unchecked size can turn into a small wrong one.[^s1][^s9]

# Patterns in the code

| Pattern | Example |
| --- | --- |
| Cap the message before reading it | The world socket refuses messages over 64 KiB[^s2][^s3] |
| Cap counts and check values | At most 16 movement commands, with only known flags and possible directions[^s4] |
| Cap the rate | At most 40 movement input messages a second for a connection[^s10] |
| Reject NaN and infinity | Pose positions and movement checks[^s4][^s5] |
| Clamp decoder state | The ADPCM voice decoder[^s6] |
| Guard outbound fetches | Loopback, private and similar addresses are refused after name resolution[^s7] |
| Strip control characters | Names on the server, values in the settings file[^s3][^s8][^s14] |

# Open: no fuzzer

No coverage-guided fuzzer (such as cargo-fuzz) runs on the decoders for untrusted bytes; the 2026-11-28 audit advised one, starting with `octree::Tile::decode`.[^s13] `Tile::decode` has seeded random-byte and mutated-tile tests, and `Zone::decode` a test with crafted blobs, which do not replace it.[^s11][^s12]

# How to follow it

1. Add the limit beside the message type, and check it where the message is received.[^s2][^s4]
2. Decoding does not check ranges for you: test floats with `is_finite` and lengths against a named maximum.[^s4][^s5]
3. Let the server decide. A client check is for the player's comfort and is not enforcement.[^s1]
4. Bind SQL values as parameters. Never put input into the query text.[^s1]

[^s1]: [The engineering rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L179-L187)
[^s2]: [Largest world message](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L370)
[^s3]: [Size cap on the socket and text cleaning](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L18-L25)
[^s4]: [Checks on movement input and pose blobs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L256-L283)
[^s5]: [Non-finite positions refused](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/moves.rs#L118-L126)
[^s6]: [The voice decoder clamps its state](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/adpcm.rs#L1-L29)
[^s7]: [Addresses a server must not fetch](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/netguard.rs#L1-L24)
[^s8]: [Control characters stripped from settings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/settings.rs#L30-L40)
[^s9]: [Overflow on wasm32](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L176-L178)
[^s10]: [Input rate limit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L470-L477)
[^s11]: [Random and mutated input tests for tiles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/octree.rs#L1502-L1580)
[^s12]: [Crafted zone blob test](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/zone.rs#L658-L681)
[^s13]: [The audit's advice to fuzz](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/project-audit-2026-11-28.md#L32-L40)
[^s14]: [A name being cleaned](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L88)

## Related

- governs: [World wire protocol (version 22)](../protocols/world-wire-protocol.md)
- governs: [vox-server](../programs/vox-server.md)
- governs: [Neighbour link protocol (version 3)](../protocols/neighbour-link-protocol.md)
- governs: [Directory world API (/api/world/*)](../protocols/directory-world-api.md)
- governs: [Signed pack](../formats/signed-pack.md)
- governs: [vox-core](../crates/vox-core.md)
