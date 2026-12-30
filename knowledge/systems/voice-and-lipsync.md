---
type: System
id: voice-and-lipsync
title: Voice analysis and lip sync
description: "The vox-voice analysis: 10 ms windows, pitch and formants, five lip-sync styles, laugh and sing detection, how Vox Stream uses them and what was measured."
tags:
  - voice
  - audio
  - lipsync
  - vox-stream
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/lib.rs
    title: The crate's modules
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/lipsync.rs#L1-L18"
    title: Analysis per window
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/lipsync.rs#L225-L247"
    title: Lip-sync styles
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/voice.rs#L1-L16"
    title: Pitch, formants and prosody
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/detect.rs#L1-L14"
    title: Laugh and sing
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L835-L866"
    title: Measured accuracy
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/tests_real.rs#L1-L4"
    title: Tests on real recordings
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/test/eval_voice.py#L1-L10"
    title: Evaluation against Praat
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/scene/bubbles.rs#L1-L11"
    title: Speech bubbles and captions
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/sound/voicefx.rs#L1-L15"
    title: Reactions and gags
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/sound/netvoice.rs#L1-L14"
    title: Voice over the network
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L604-L608"
    title: Mouth latency
links:
  - rel: part-of
    to: vox-stream
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-voice
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: no-synthetic-voices
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adpcm-network-voice
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-voice
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: avatar-runtime
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# From microphone to mouth

The analysis is pure Rust in [vox-voice](../crates/vox-voice.md), so it runs offline and in tests.[^s1][^s2] For each 10 ms window it takes the level, the energy share in low, bright and high bands, zero crossings and syllable starts.[^s2]

Pitch uses YIN on a 40 ms window (70 to 400 Hz). The first two formants use Burg LPC on 25 ms: F1 tracks jaw opening, F2 lip spread. A speaker can calibrate "ah", "ee" and "oo".[^s4] Pitch and stress also drive nods, a head tilt on a rising ending and raised brows.[^s4][^s6]

| style | mouth |
| --- | --- |
| Visemes (default) | five shapes |
| Detailed | seven, with teeth and pressed lips |
| Flap | open or closed |
| Volume | three steps by loudness |
| Chatter | a random shape each syllable |

[^s3]

# Events and words

Four quick, evenly spaced bursts in 1.6 s count as a laugh; a note held a quarter second or more, repeatedly, counts as singing.[^s5] Words for bubbles and catchphrase gags come from Whisper (optional feature), a caption file another program writes, or the Say command.[^s9][^s10]

Voice sent to a show is your own, unchanged: mono 16 kHz IMA ADPCM, about 8 KB/s. Nothing is sent while you are quiet.[^s11]

# Measured

`tools/test/eval_voice.py` compares against Praat on real recordings.[^s8] No date or machine is recorded.

| check | result |
| --- | --- |
| voicing decision, 3 readers | same on about 93% of frames |
| F1 and F2 median error | 5 to 8% and 3 to 5% |
| vowel at its centre, 6 speakers | 89% (91% calibrated) |
| mouth shown across the whole vowel, uncalibrated | 62% (24% with tone only) |

[^s6] The sets are English and mostly male. The tilt on real questions is untested.[^s6] Tests on real recordings fail if accuracy drops.[^s7] The mouth lags the mic by about 50 ms at 60 fps, and the control page shows the figure.[^s12]

[^s1]: [The crate's modules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/lib.rs)
[^s2]: [Analysis per window](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/lipsync.rs#L1-L18)
[^s3]: [Lip-sync styles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/lipsync.rs#L225-L247)
[^s4]: [Pitch, formants and prosody](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/voice.rs#L1-L16)
[^s5]: [Laugh and sing](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/detect.rs#L1-L14)
[^s6]: [Measured accuracy](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L835-L866)
[^s7]: [Tests on real recordings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/tests_real.rs#L1-L4)
[^s8]: [Evaluation against Praat](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/test/eval_voice.py#L1-L10)
[^s9]: [Speech bubbles and captions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/scene/bubbles.rs#L1-L11)
[^s10]: [Reactions and gags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/sound/voicefx.rs#L1-L15)
[^s11]: [Voice over the network](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/sound/netvoice.rs#L1-L14)
[^s12]: [Mouth latency](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L604-L608)

## Related

- part-of: [Vox Stream (vox-stream)](../programs/vox-stream.md)
- depends-on: [vox-voice](../crates/vox-voice.md)
- relates-to: [No synthetic voices](../constraints/no-synthetic-voices.md)
- relates-to: [ADPCM for network voice](../decisions/adpcm-network-voice.md)
- relates-to: [Voice chat in worlds](../game/world-voice.md)
- relates-to: [Vox Stream runtime](avatar-runtime.md)
