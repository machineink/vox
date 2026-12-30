---
type: Decision
id: fixed-120-hz-step
title: A fixed 120 Hz step in Vox Stream
description: Vox Stream steps particles, crowd and effects at a fixed 120 Hz and draws a blend of the last two ticks, so motion is the same at any frame rate.
tags:
  - simulation
  - timing
  - vox-stream
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/sim.rs#L1-L20"
    title: The simulation clock
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L143"
    title: What runs at 120 Hz and what stays per frame
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/fixed-120hz-simulation.md
    title: "Old note: why"
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/plugins.rs#L100-L108"
    title: The systems in FixedUpdate
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/character/jiggle.rs#L34-L37"
    title: Spring substeps
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L474"
    title: What was checked
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/sim.rs#L150-L165"
    title: The same-motion test
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/pose.rs#L16-L17"
    title: The tick rate that stamps poses
links:
  - rel: relates-to
    to: avatar-runtime
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: avatar-rendering
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-stream
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

Things that move step by step (particles, the crowd, hit effects, chat fade) run in `FixedUpdate` at 120 Hz. Each frame draws a blend of the last two ticks.[^s1][^s4] A frame catches up at most 100 ms of ticks; after a longer stall the world slows for that moment.[^s1]

# Why

Motion had used per-frame time, which is clamped and stalls on a slow machine. Effects played in slow motion at low frame rates and differed between 60 and 144 Hz.[^s3]

# Today

- Cues that arrive per frame wait in a queue until a tick takes them.[^s2]
- Springs for hats and tails stay after animation, stepping themselves in 1/120 s substeps.[^s2][^s5]
- Closed-form motion (throw arcs, camera easing, blinks) stays per frame.[^s2]

The drawn picture is at most one tick, 8.3 ms, behind.[^s2]

Tests compare 30, 60 and 144 fps.[^s7] It had not been checked by eye on a real display at those rates.[^s6]

The rate is the same constant that stamps network poses.[^s1][^s8]

[^s1]: [The simulation clock](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/sim.rs#L1-L20)
[^s2]: [What runs at 120 Hz and what stays per frame](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L143)
[^s3]: [Old note: why](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/fixed-120hz-simulation.md)
[^s4]: [The systems in FixedUpdate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/plugins.rs#L100-L108)
[^s5]: [Spring substeps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/character/jiggle.rs#L34-L37)
[^s6]: [What was checked](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L474)
[^s7]: [The same-motion test](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/sim.rs#L150-L165)
[^s8]: [The tick rate that stamps poses](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/pose.rs#L16-L17)

## Related

- relates-to: [Vox Stream runtime](../systems/avatar-runtime.md)
- relates-to: [Vox Stream rendering and outputs](../systems/avatar-rendering.md)
- relates-to: [Vox Stream (vox-stream)](../programs/vox-stream.md)
