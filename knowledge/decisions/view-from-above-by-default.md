---
type: Decision
id: view-from-above-by-default
title: The view from above is the default
description: Since 0.9.0 the game starts in a view from above, with click to walk. F5 cycles to first person and behind the shoulder. Scripted and measurement runs start in first person.
tags:
  - camera
  - controls
  - release-0-9
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md#L1-L23"
    title: "0.9.0 release notes"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/camera_modes.rs#L81-L98"
    title: Which camera a start uses
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L12-L14"
    title: M1 fights from this camera
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/camera_modes.rs#L5-L32"
    title: The modes and their order
links:
  - rel: relates-to
    to: controls-and-camera
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: combat
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: topdown-frame-times
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: m1-first-playable-slice
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

`vox-client` starts in the view from above. Left click walks, the wheel zooms, Q and R turn the view, and F5 changes to first person or behind the shoulder.[^s1][^s4]

# Why

The release notes give no separate reason. The first playable slice (M1) is played from this camera: its real-time fighting is designed around it, with Z for combat mode, click to attack and number keys for other abilities.[^s3][^s1]

# Today

| Start | Camera |
| --- | --- |
| `--camera first`, `behind` or `diablo` | As asked[^s2] |
| `--witness`, `--script`, or a screenshot or frame-time run | First person[^s2] |
| Any other | From above[^s2] |

The code calls the view `Diablo`.[^s4] Only `vox-client` applies this rule. Vox Stream's world view starts in first person.[^s2]

[^s1]: [0.9.0 release notes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md#L1-L23)
[^s2]: [Which camera a start uses](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/camera_modes.rs#L81-L98)
[^s3]: [M1 fights from this camera](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L12-L14)
[^s4]: [The modes and their order](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/camera_modes.rs#L5-L32)

## Related

- relates-to: [Controls and camera](../systems/controls-and-camera.md)
- relates-to: [Combat](../game/combat.md)
- relates-to: [Frame times in the view from above](../measurements/topdown-frame-times.md)
- relates-to: [M1: the first playable slice](../status/m1-first-playable-slice.md)
