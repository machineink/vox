---
type: Technology
id: audio-stack
title: Audio and speech
description: cpal captures and plays audio, vox-voice holds the pure Rust DSP and ADPCM codec, and Whisper speech to text is an optional Vox Stream feature.
tags:
  - technology
  - audio
  - voice
  - speech
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml#L15-L19"
    title: cpal and whisper-rs
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/Cargo.toml#L34-L39"
    title: cpal in the world crate
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/lib.rs#L1-L36"
    title: Modules and sample rate
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/Cargo.toml#L1-L10"
    title: No dependencies
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/adpcm.rs#L1-L6"
    title: IMA ADPCM
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/packet.rs#L1-L34"
    title: Packets and the silence gate
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/voice/capture.rs#L1-L30"
    title: World microphone capture
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/sound/audio.rs#L1-L14"
    title: Vox Stream microphone
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/model.rs#L171-L185"
    title: Where the Whisper model is found
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/stream.yml#L49-L52"
    title: Vox Stream release build
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L553"
    title: Audio constraints
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/stream.yml#L95-L97"
    title: Linux release build
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/voice/playback.rs#L1-L3"
    title: Voice playback to the sound card
links:
  - rel: relates-to
    to: voice-and-lipsync
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-voice
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: derived-from
    to: adpcm-network-voice
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: no-synthetic-voices
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-voice
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

`cpal` 0.17 opens microphones and outputs. `vox-world` uses it for voice chat and `vox_stream` for the avatar; the version is chosen to match Bevy's audio backend. The desktop build of the world crate has it, not the browser build.[^s1][^s2][^s13]

`vox-voice` is pure Rust with no dependencies and no Bevy. It has IMA ADPCM, a resampler, a jitter buffer, packet cutting, lip sync, pitch and formant analysis, laugh and sing detection, and WAV reading and writing.[^s3][^s4]

# Voice on the wire

- 16 kHz mono, IMA ADPCM at 4 bits a sample, about 8 KB a second. Each packet carries its coder state, so it decodes alone.[^s3][^s5]
- A packet is 320 samples (20 ms). Silence is dropped after a 300 ms hangover, with a DC blocker and a noise floor follower so a noisy laptop mic does not hold the gate open.[^s3][^s6]
- Decoding checks sizes and state values first: the bytes come from the network.[^s5][^s6]

# Capture

In both programs a dedicated thread owns the cpal stream and the app reads shared state.[^s7][^s8] Vox Stream can also play a WAV file as the microphone.[^s8]

# Speech to text

`whisper-rs` 0.16 is behind the `whisper` feature and needs CMake and a C++ compiler (plus LLVM on Windows).[^s1] The model is a saved setting, else `ggml-base.en.bin` in the user's or the bundled `whisper` folder.[^s9] The release workflow builds `vox_stream` without the feature, so released builds have no Whisper.[^s10][^s12]

# Rule

No synthetic voices: test and demo audio are real recordings.[^s11]

[^s1]: [cpal and whisper-rs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml#L15-L19)
[^s2]: [cpal in the world crate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/Cargo.toml#L34-L39)
[^s3]: [Modules and sample rate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/lib.rs#L1-L36)
[^s4]: [No dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/Cargo.toml#L1-L10)
[^s5]: [IMA ADPCM](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/adpcm.rs#L1-L6)
[^s6]: [Packets and the silence gate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/packet.rs#L1-L34)
[^s7]: [World microphone capture](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/voice/capture.rs#L1-L30)
[^s8]: [Vox Stream microphone](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/sound/audio.rs#L1-L14)
[^s9]: [Where the Whisper model is found](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/model.rs#L171-L185)
[^s10]: [Vox Stream release build](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/stream.yml#L49-L52)
[^s11]: [Audio constraints](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L553)
[^s12]: [Linux release build](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/stream.yml#L95-L97)
[^s13]: [Voice playback to the sound card](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/voice/playback.rs#L1-L3)

## Related

- relates-to: [Voice analysis and lip sync](../systems/voice-and-lipsync.md)
- relates-to: [Voice chat in worlds](../game/world-voice.md)
- implements: [ADPCM for network voice](../decisions/adpcm-network-voice.md)
- relates-to: [No synthetic voices](../constraints/no-synthetic-voices.md)
- relates-to: [vox-voice](../crates/vox-voice.md)
