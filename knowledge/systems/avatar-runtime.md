---
type: System
id: avatar-runtime
title: Vox Stream runtime
description: "How Vox Stream runs: one Bevy process with ordered system chains grouped by pipeline, worker threads for blocking work, and a 120 Hz fixed step with blended drawing."
tags:
  - vox-stream
  - bevy
  - runtime
  - threads
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/plugins.rs#L1-L60"
    title: Plugins and startup chain
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/plugins.rs#L60-L133"
    title: Per-frame chains
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/plugins.rs#L134-L213"
    title: Motion, network and world glue
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/sim.rs#L1-L40"
    title: The fixed step
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/configure.rs#L1-L22"
    title: Building resources
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/sound/audio.rs#L75-L173"
    title: Microphone and WAV threads
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/main.rs#L338-L385"
    title: Entry point and modules
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/character/jiggle.rs#L1-L12"
    title: Spring substeps
  - id: s9
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml
    title: Dependencies and features
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/output/webcam.rs#L140-L150"
    title: Webcam thread
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L370-L380"
    title: Hotkey thread
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/questions/audio.rs#L60-L68"
    title: Transcription thread
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L129-L133"
    title: Main loop and worker threads
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/main.rs#L23"
    title: Header comment naming Bevy 0.19.1
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L35"
    title: Workspace Bevy version
links:
  - rel: part-of
    to: vox-stream
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: derived-from
    to: fixed-120-hz-step
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: local-first-avatar-app
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: depends-on
    to: bevy
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: vox-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-voice
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: avatar-control
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Start

`main` sets the asset folder and log, parses flags, then `configure` reads the settings file, starts the threads and inserts every resource. Bevy's default plugins and the app's plugin group follow.[^s7][^s5]

# Schedule

Plugins follow pipelines, not folders, because chains run systems from several folders in a set order.[^s1]

| plugin | when | does |
| --- | --- | --- |
| Setup | startup | scene, model, webcam, clips, stage, chat, sound, lighting, particles |
| Frame | each frame | input, commands, lip sync, body and camera, then everything on stage |
| Motion | after animation | face, puppets, bevels, blur, springs |
| Network | each frame | shows over the network: receive, send, apply |
| WorldGlue | each frame | a Vox world inside the app (`--world`), with the game's client systems |

[^s1][^s2][^s3]

# Threads

The ECS main loop owns the state. Blocking work runs on separate threads: the microphone, the WAV feeder, the control page, the ask page, chat feeds, transcription, webcam, clips and hotkeys.[^s5][^s6][^s10][^s11][^s12][^s13] The mic thread analyses audio as blocks arrive and publishes frames that the main loop reads.[^s6] The app shares code with the game through `vox-world`, `vox-core`, `vox-voice`, `vox-link`, `vox-art` and `vox-settings`. Whisper is an optional feature.[^s9]

# The 120 Hz step

Particles, the crowd, hit puffs and chat splats move in `FixedUpdate` at 120 Hz. Each frame draws a blend of the last two ticks. A slow frame catches up at most 100 ms (12 ticks).[^s4][^s2] Jiggle springs do their own 1/120 s substeps.[^s8]

# Note

The header comment in `main.rs` still says Bevy 0.19.1. The workspace is on 0.20.1; older notes are right about that.[^s14][^s15]

[^s1]: [Plugins and startup chain](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/plugins.rs#L1-L60)
[^s2]: [Per-frame chains](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/plugins.rs#L60-L133)
[^s3]: [Motion, network and world glue](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/plugins.rs#L134-L213)
[^s4]: [The fixed step](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/sim.rs#L1-L40)
[^s5]: [Building resources](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/configure.rs#L1-L22)
[^s6]: [Microphone and WAV threads](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/sound/audio.rs#L75-L173)
[^s7]: [Entry point and modules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/main.rs#L338-L385)
[^s8]: [Spring substeps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/character/jiggle.rs#L1-L12)
[^s9]: [Dependencies and features](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml)
[^s10]: [Webcam thread](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/output/webcam.rs#L140-L150)
[^s11]: [Hotkey thread](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/hotkeys.rs#L370-L380)
[^s12]: [Transcription thread](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/questions/audio.rs#L60-L68)
[^s13]: [Main loop and worker threads](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L129-L133)
[^s14]: [Header comment naming Bevy 0.19.1](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/main.rs#L23)
[^s15]: [Workspace Bevy version](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L35)

## Related

- part-of: [Vox Stream (vox-stream)](../programs/vox-stream.md)
- implements: [A fixed 120 Hz step in Vox Stream](../decisions/fixed-120-hz-step.md)
- implements: [Vox Stream is local-first and voice-first](../decisions/local-first-avatar-app.md)
- uses: [Bevy 0.20.1](../technologies/bevy.md)
- depends-on: [vox-world](../crates/vox-world.md)
- depends-on: [vox-voice](../crates/vox-voice.md)
- relates-to: [Vox Stream control](avatar-control.md)
