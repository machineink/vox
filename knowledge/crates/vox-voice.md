---
type: Crate
id: vox-voice
title: vox-voice
description: "Pure Rust voice code with no dependencies: the 16 kHz ADPCM codec and jitter buffer for voice chat, and Vox Stream's lip sync, pitch, laugh and sing analysis."
tags:
  - crate
  - voice
  - audio
  - lipsync
  - wasm
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/lib.rs#L1-L44"
    title: Modules and wire constants
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/Cargo.toml
    title: No dependencies
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/adpcm.rs#L1-L5"
    title: The codec
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/packet.rs#L1-L13"
    title: Packets and the silence gate
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/jitter.rs#L1-L6"
    title: The playout buffer
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/lipsync.rs#L1-L14"
    title: Lip-sync analysis
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/voice.rs#L1-L13"
    title: Pitch and formants
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/detect.rs#L1-L11"
    title: Laugh and sing detection
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/tests_real.rs#L1-L3"
    title: Tests on real recordings
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L50-L50"
    title: Users
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/voice-crate.md#L1-L12"
    title: The merge of avatar-voice into this crate
links:
  - rel: derived-from
    to: adpcm-network-voice
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: supports
    to: voice-and-lipsync
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: world-voice-chat
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

`vox-voice` holds two things with no engine and no dependencies: the voice chat's codec, and Vox Stream's analysis of a voice.[^s1][^s2] The analysis used to be a separate crate, `avatar-voice`, merged in for release 0.5.0.[^s11]

| Group | Modules |
| --- | --- |
| Chat | `adpcm`, `resample`, `jitter`, `packet`, `uplink` |
| Analysis | `lipsync`, `voice`, `detect`, `wav` |
| Shared | `pcm` (sample maths), `synth` (test signals) |

[^s1]

## Wire numbers

16,000 samples a second, 320 samples (20 ms) a packet, 120 ms held before playing, 400 ms at most.[^s1] IMA ADPCM uses 4 bits a sample, about 8 KB a second. Each packet carries the coder state, so it decodes on its own, and the decoder never trusts the data.[^s3] Quiet audio is dropped by a gate that follows the room's noise floor; push-to-talk bypasses it.[^s4] The jitter buffer fills lost packets with silence and drops late ones.[^s5]

## Analysis

- Lip sync works on 10 ms windows and offers five styles of mouth shape.[^s6]
- Pitch uses YIN (70 to 400 Hz); the first two formants use Burg linear prediction.[^s7]
- Laughing is four quick bursts in 1.6 s; singing is notes held for a quarter second or more, again and again.[^s8]
- Accuracy is pinned by tests on real human recordings in `testdata/real`.[^s9]

## Who uses it

[vox-world](vox-world.md) and Vox Stream. The world server uses it only in tests.[^s10]

[^s1]: [Modules and wire constants](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/lib.rs#L1-L44)
[^s2]: [No dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/Cargo.toml)
[^s3]: [The codec](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/adpcm.rs#L1-L5)
[^s4]: [Packets and the silence gate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/packet.rs#L1-L13)
[^s5]: [The playout buffer](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/jitter.rs#L1-L6)
[^s6]: [Lip-sync analysis](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/lipsync.rs#L1-L14)
[^s7]: [Pitch and formants](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/voice.rs#L1-L13)
[^s8]: [Laugh and sing detection](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/detect.rs#L1-L11)
[^s9]: [Tests on real recordings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/tests_real.rs#L1-L3)
[^s10]: [Users](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L50-L50)
[^s11]: [The merge of avatar-voice into this crate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/voice-crate.md#L1-L12)

## Related

- implements: [ADPCM for network voice](../decisions/adpcm-network-voice.md)
- supports: [Voice analysis and lip sync](../systems/voice-and-lipsync.md)
- supports: [World voice is relayed by the world server](../decisions/world-voice-chat.md)
- part-of: [Vox](../project/vox.md)
