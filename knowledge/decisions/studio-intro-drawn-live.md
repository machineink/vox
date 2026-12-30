---
type: Decision
id: studio-intro-drawn-live
title: The studio intro is drawn live
description: The Machine Ink intro is rendered live by the game over the loading world, not played from a video. The owner chose the Ink drop candidate; the browser never plays it.
tags:
  - intro
  - branding
  - vox-client
  - shaders
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/studio-intro.md#L1-L14"
    title: Why it is drawn live
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/studio-intro.md#L153-L178"
    title: As built in the game
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/studio-intro-drawn-live.md
    title: "Old note: the settled rules"
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/intro/mod.rs#L1-L30"
    title: The intro harness
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/main.rs#L307-L320"
    title: When it plays
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L544-L549"
    title: Where the game starts it
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/main.rs#L183"
    title: Witness and script-login runs
links:
  - rel: relates-to
    to: vox-client
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: machine-ink
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: real-sound-recordings
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-loading
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

The studio intro, about four seconds showing **Machine Ink**, is drawn by the engine and runs on desktop only. Six candidates were built as `vox-client` examples on one shared harness.[^s1][^s4]

# Why

Bevy has no video player, so a video would add ffmpeg or GStreamer. A live intro is made of the game's own blocks, is sharp at any window size, adds no video file and can differ each launch. A trailer video can still be recorded from it.[^s1]

# Alternatives

A video file.[^s1] Among the live candidates the owner picked Ink drop on 2026-11-30.[^s2][^s3]

# Today

- It draws over the world while the world connects. The first key, click or gamepad button skips it, and that press reaches nothing else.[^s2]
- Off with `--no-intro`, `VOX_NO_INTRO`, or the `intro` setting. Witness and script-login runs also leave it out.[^s5][^s7]
- Also off in watch mode and in screenshot or frame-time runs; the browser never plays it.[^s2][^s6]
- A recording steps a fixed 1/30 s a frame with a seeded random number generator, so it repeats exactly. Sounds are real recordings only.[^s4]

Not done: a shorter cut after the first launch, following the game's sound setting, and recordings made for the intro (it uses `splat.wav` and `pop.wav`).[^s2]

[^s1]: [Why it is drawn live](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/studio-intro.md#L1-L14)
[^s2]: [As built in the game](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/studio-intro.md#L153-L178)
[^s3]: [Old note: the settled rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/studio-intro-drawn-live.md)
[^s4]: [The intro harness](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/intro/mod.rs#L1-L30)
[^s5]: [When it plays](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/main.rs#L307-L320)
[^s6]: [Where the game starts it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L544-L549)
[^s7]: [Witness and script-login runs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/main.rs#L183)

## Related

- relates-to: [vox-client](../programs/vox-client.md)
- relates-to: [Machine Ink](../project/machine-ink.md)
- relates-to: [Sound effects are real CC0 recordings](../constraints/real-sound-recordings.md)
- relates-to: [World loading and reconnecting](../systems/world-loading.md)
