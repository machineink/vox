---
type: System
id: upscaling-and-frame-generation
title: Upscaling and frame generation
description: FSR 1, Vox's own temporal FSR 2-style pass, optional DLSS, vsync-only frame generation and anti-aliasing. DLSS has drawn no frame on RTX and nothing was measured on a Steam Deck.
tags:
  - rendering
  - upscaling
  - performance
  - settings
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/upscale/mod.rs#L1-L18"
    title: Upscaling module
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/upscale/mod.rs#L160-L224"
    title: Fallback and defaults
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/upscaling.md
    title: Design and measurements
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/upscale/dlss.rs#L1-L10"
    title: DLSS integration
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L80-L84"
    title: Windows release build with the dlss feature
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/framegen/mod.rs#L1-L31"
    title: Frame generation
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/framegen/governor.rs#L1-L31"
    title: When frame generation switches off
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/aa.rs#L1-L86"
    title: Anti-aliasing rules
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L142-L150"
    title: Linux release build with the dlss feature
links:
  - rel: part-of
    to: vox-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: bevy
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: relates-to
    to: world-rendering
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: verification-gaps
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Upscalers

The 3D view can be drawn smaller and brought back to window size. The HUD is drawn afterwards at full size.[^s1]

| mode | what it is |
| --- | --- |
| `off` | default |
| `fsr1` | AMD FSR 1 (EASU and RCAS), ported to WESL |
| `fsr2` | Vox's own temporal pass in the style of FSR 2 and 3, not AMD's code |
| `dlss` | NVIDIA DLSS through Bevy, only in builds with the `dlss` feature |
| `bilinear` | plain filter, for comparison |

[^s1][^s3][^s4] The Steam Deck preset starts with FSR 1; other presets start with it off.[^s2] When DLSS is not available, the game runs FSR 2 and logs why.[^s2] Release builds for Windows and Linux are built with the feature.[^s5][^s9]

# Frame generation

The world is drawn on every second update, and the update between shows an interpolated frame. It is off by default. It needs FSR 2 or DLSS, a vsync present mode and no other camera on the window. The HUD is never interpolated, and the picture runs about one real frame behind.[^s6][^s3] A governor switches it off when the frame cap is missed, then retries after a growing wait.[^s7] Uncapped and variable-refresh displays are not supported.[^s6]

# Anti-aliasing

`auto` uses the device profile's choice: MSAA on desktop, FXAA in a browser or on a phone, none on the Deck. SMAA can be chosen. FXAA and SMAA are not used with any upscaler. FSR 1 can keep MSAA; FSR 2 and DLSS turn it off. The far ray march only runs with MSAA.[^s8]

# What is untested

- **DLSS** compiles and links, but has drawn no frame on RTX hardware.[^s3]
- **Steam Deck:** none of FSR 1, FSR 2 or frame generation was measured on one. Deck costs in the design are estimates.[^s3]
- Frame generation was measured only on a shared Radeon 890M laptop. In the game it did not hold the cap there. 120 Hz, 4K and DLSS were not tried.[^s3]
- Water, rain and flames have no motion vectors, so the temporal path may smear them.[^s3]
- NVIDIA's logo artwork and its approval are still to be obtained by the owner; attribution is text only.[^s3]

[^s1]: [Upscaling module](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/upscale/mod.rs#L1-L18)
[^s2]: [Fallback and defaults](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/upscale/mod.rs#L160-L224)
[^s3]: [Design and measurements](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/upscaling.md)
[^s4]: [DLSS integration](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/upscale/dlss.rs#L1-L10)
[^s5]: [Windows release build with the dlss feature](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L80-L84)
[^s6]: [Frame generation](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/framegen/mod.rs#L1-L31)
[^s7]: [When frame generation switches off](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/framegen/governor.rs#L1-L31)
[^s8]: [Anti-aliasing rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/aa.rs#L1-L86)
[^s9]: [Linux release build with the dlss feature](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L142-L150)

## Related

- part-of: [vox-world](../crates/vox-world.md)
- uses: [Bevy 0.20.1](../technologies/bevy.md)
- relates-to: [Drawing a world](world-rendering.md)
- relates-to: [What has never been run](../status/verification-gaps.md)
