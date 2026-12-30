---
type: Decision
id: adpcm-network-voice
title: ADPCM for network voice
description: Network voice is 16 kHz mono IMA ADPCM in 20 ms packets, about 8 KB/s a speaker, because it is pure Rust. Opus may replace it later.
tags:
  - audio
  - voice
  - networking
  - codec
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/adpcm.rs#L1-L5"
    title: The codec
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/packet.rs#L1-L50"
    title: Packets, silence gate and checks
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/adpcm-network-voice.md
    title: "Old note: the reasons"
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L521"
    title: "Known issue: size against Opus"
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/proto.rs#L38-L52"
    title: The show's voice message has a codec field
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L372-L387"
    title: The world's voice packet has none
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/lib.rs#L1-L7"
    title: The shared voice crate
links:
  - rel: relates-to
    to: voice-and-lipsync
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-voice
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: show-relay-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-voice
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: no-synthetic-voices
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

Voice sent over the network is mono 16 kHz IMA ADPCM, 4 bits a sample, in 20 ms packets. Each packet carries the coder's state, so it decodes on its own and a lost one costs only 20 ms. Quiet audio is not sent.[^s1][^s2]

The receiver checks a packet's sizes and state before decoding, and drops a bad one.[^s2]

# Why

It is pure Rust and easy to build for Windows and wasm. Opus needs a C library and, on Windows, CMake.[^s3][^s4]

# Alternatives

Opus. It would need about half the bandwidth.[^s3][^s4]

# Today

Both Vox Stream's shows and world voice chat use it, through `vox-voice`.[^s7] It costs about 8 KB/s for each speaker.[^s1]

The show protocol has a `codec` field, with ADPCM as the only value, so another codec can be added there.[^s5] The world server's voice packet has no codec field, so changing codec in worlds needs a protocol change. Older notes spoke of one codec field.[^s6][^s3]

[^s1]: [The codec](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/adpcm.rs#L1-L5)
[^s2]: [Packets, silence gate and checks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/packet.rs#L1-L50)
[^s3]: [Old note: the reasons](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/adpcm-network-voice.md)
[^s4]: [Known issue: size against Opus](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L521)
[^s5]: [The show's voice message has a codec field](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/proto.rs#L38-L52)
[^s6]: [The world's voice packet has none](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L372-L387)
[^s7]: [The shared voice crate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/lib.rs#L1-L7)

## Related

- relates-to: [Voice analysis and lip sync](../systems/voice-and-lipsync.md)
- relates-to: [Voice chat in worlds](../game/world-voice.md)
- relates-to: [Show relay protocol](../protocols/show-relay-protocol.md)
- relates-to: [vox-voice](../crates/vox-voice.md)
- relates-to: [No synthetic voices](../constraints/no-synthetic-voices.md)
