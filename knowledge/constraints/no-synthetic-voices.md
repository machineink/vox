---
type: Constraint
id: no-synthetic-voices
title: No synthetic voices
description: "No synthetic voices: test and demo audio are real human recordings, and viewers are heard in their own recorded voice. Unit tests do generate some test tones."
tags:
  - constraints
  - audio
  - voice
  - testing
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L553"
    title: Hard constraints
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L53-L54"
    title: The owner's wording
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/testdata/real/README.md
    title: Real-voice test recordings
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/testdata/speech/README.md
    title: Demo recordings
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/tests/voice_e2e.rs#L1-L3"
    title: Voice end to end test
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/synth.rs#L1-L20"
    title: Shared test signals
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/voice.rs#L599-L610"
    title: Formant synthesis in tests
links:
  - rel: relates-to
    to: voice-and-lipsync
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: world-voice
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: audience-interaction
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: viewer-questions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: vox-voice
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
---

# The rule

No synthetic voices. Test and demo audio is real, unmodified human recordings. Viewers are heard in their own recorded voice, not a changed or synthesised one.[^s1][^s2]

# Where the recordings are

| Folder | Content |
| --- | --- |
| `testdata/real/` | Spoken digits, LJ Speech sentences, laughs and solo singing, with sources and licences[^s3] |
| `testdata/speech/` | LibriSpeech readings for demos; only converted to 16-bit WAV[^s4] |

The server's voice end to end test sends a real recording through the world server.[^s5]

# Generated test signals

`vox-voice` does generate some signals. `synth.rs` makes a "voice-ish" mix of two tones and a repeatable noise, for tests of codecs and packets.[^s6] The test module of `voice.rs` also builds vowels with formant synthesis, to check that the analysis reads the formants back.[^s7] These are inputs to unit tests, not demo audio and not something a viewer hears. No source says whether the owner counts the synthesised vowels as an exception.[^s1][^s7]

# How to follow it

- For a test about how speech is heard, and for any demo, use a file from `testdata/` or add a real recording with its source and licence to the folder's README.[^s3][^s4]
- Do not add text to speech, a voice changer or a cloned voice.[^s1][^s2]
- Do not use a generated tone as a stand-in for a person's voice in anything a user sees or hears.[^s1]

[^s1]: [Hard constraints](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L553)
[^s2]: [The owner's wording](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L53-L54)
[^s3]: [Real-voice test recordings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/testdata/real/README.md)
[^s4]: [Demo recordings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/testdata/speech/README.md)
[^s5]: [Voice end to end test](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/tests/voice_e2e.rs#L1-L3)
[^s6]: [Shared test signals](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/synth.rs#L1-L20)
[^s7]: [Formant synthesis in tests](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-voice/src/voice.rs#L599-L610)

## Related

- governs: [Voice analysis and lip sync](../systems/voice-and-lipsync.md)
- governs: [Voice chat in worlds](../game/world-voice.md)
- governs: [Audience interaction](../systems/audience-interaction.md)
- governs: [Viewer questions](../systems/viewer-questions.md)
- governs: [vox-voice](../crates/vox-voice.md)
