---
type: System
id: avatar-rendering
title: Vox Stream rendering and outputs
description: "Vox Stream's picture: the window, a virtual webcam (OBS on Windows, v4l2loopback on Linux), portrait shorts and comic strips from the last 45 s, studio lighting, sets and retro mode."
tags:
  - vox-stream
  - rendering
  - webcam
  - clips
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/output/webcam.rs#L1-L18"
    title: Virtual webcam output
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L255-L295"
    title: Using it as a webcam
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/configure.rs#L144-L162"
    title: Webcam defaults
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/output/clips.rs#L1-L14"
    title: Shorts and comic strips
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/output/clips.rs#L32-L38"
    title: Portrait size and history
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/output/clips.rs#L785-L815"
    title: The ffmpeg export
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/scene/lighting.rs#L1-L22"
    title: Studio lighting
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/scene/stage.rs#L1-L9"
    title: Stages and retro mode
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/scene/show.rs#L1-L14"
    title: Sets, director and press conference
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/output/snapshot.rs#L1-L22"
    title: Snapshot mode
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/main.rs#L13-L26"
    title: Flags
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/bevel/mod.rs#L1-L18"
    title: Hand-painted block bevels
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L521-L527"
    title: Bevels are opt-in in the game
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L292-L295"
    title: The webcam has not run on Windows
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L794-L799"
    title: OBS window capture
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/rendering-and-output.md#L18"
    title: Older note on shorts
links:
  - rel: part-of
    to: vox-stream
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: media-tools
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: windows-integration
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: avatar-model
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: relates-to
    to: avatar-runtime
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Outputs

| output | what it is |
| --- | --- |
| Window | for OBS capture; `--transparent` gives a transparent window[^s11][^s15] |
| Virtual webcam | 1280x720 at 60 fps by default[^s1][^s3] |
| Shorts | 9:16 MP4[^s4][^s6] |
| Comic strips | four-panel PNG of a moment[^s4] |

# Webcam

A second camera draws off screen. A worker thread converts the frames and repeats the last one if rendering stalls. On Windows it writes OBS Virtual Camera's shared-memory queue, so OBS need not run, but OBS's own virtual camera must be off. On Linux it writes a v4l2loopback device.[^s1][^s2] The manual says the Windows code was tested on Linux against a port of OBS's reader and had not yet run on Windows.[^s14]

# Shorts

A third camera draws the show in portrait at 540 by 960. The last 45 s of video and programme sound are kept in memory.[^s4][^s5] "Clip that" saves the last 20 s, and notable moments save themselves. ffmpeg builds a 1080 by 1920 H.264 and AAC file.[^s4][^s6] Without ffmpeg the frames and sound are saved with the command to join them. Files go to `clips/` beside the settings file.[^s4]

# Look

- Three-point studio light (key, fill, rim), a look per set, bloom on glowing parts, event lights, and Low, Medium, High or Auto quality.[^s7]
- Characters get painted block bevels. The game shares the pass but only with `--bevel on`.[^s12][^s13]
- Retro mode renders small, snaps each pixel to the character's palette and adds a dark outline; speech bubbles stay sharp.[^s8]
- Voxel sets replace the green screen. An auto-director cuts between close and wide shots.[^s9]

`--snapshot` saves one frozen picture for the visual regression tests.[^s10]

# Older notes

An older note gives 1080 by 1920 for shorts. That is the export size: the camera renders at 540 by 960 and the export scales it up.[^s5][^s6][^s16]

[^s1]: [Virtual webcam output](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/output/webcam.rs#L1-L18)
[^s2]: [Using it as a webcam](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L255-L295)
[^s3]: [Webcam defaults](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/configure.rs#L144-L162)
[^s4]: [Shorts and comic strips](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/output/clips.rs#L1-L14)
[^s5]: [Portrait size and history](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/output/clips.rs#L32-L38)
[^s6]: [The ffmpeg export](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/output/clips.rs#L785-L815)
[^s7]: [Studio lighting](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/scene/lighting.rs#L1-L22)
[^s8]: [Stages and retro mode](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/scene/stage.rs#L1-L9)
[^s9]: [Sets, director and press conference](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/scene/show.rs#L1-L14)
[^s10]: [Snapshot mode](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/output/snapshot.rs#L1-L22)
[^s11]: [Flags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/main.rs#L13-L26)
[^s12]: [Hand-painted block bevels](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/bevel/mod.rs#L1-L18)
[^s13]: [Bevels are opt-in in the game](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L521-L527)
[^s14]: [The webcam has not run on Windows](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L292-L295)
[^s15]: [OBS window capture](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L794-L799)
[^s16]: [Older note on shorts](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/rendering-and-output.md#L18)

## Related

- part-of: [Vox Stream (vox-stream)](../programs/vox-stream.md)
- uses: [Media and asset tools](../technologies/media-tools.md)
- uses: [Windows integration](../technologies/windows-integration.md)
- uses: [Avatar model (glTF rig)](../formats/avatar-model.md)
- relates-to: [Vox Stream runtime](avatar-runtime.md)
