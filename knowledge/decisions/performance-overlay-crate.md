---
type: Decision
id: performance-overlay-crate
title: The performance overlay is vox_hud
description: The F3 performance overlay is the vox_hud crate, kept in its own repository and pinned by commit; vox-client only adds the game's own rows to it.
tags:
  - performance
  - overlay
  - dependency
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/perf-overlay-vox-hud.md
    title: "Old note: context and decision"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L33-L33"
    title: The pinned git dependency
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/overlay.rs#L1-L32"
    title: The game's rows
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L576-L589"
    title: Adding the plugin
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L384-L388"
    title: When it is left out
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/controls.md#L31-L35"
    title: What F3 shows
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.6.0.md#L31-L36"
    title: It replaced the 0.5.5 overlay
links:
  - rel: relates-to
    to: vox-client
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: measure-performance
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: hud-and-menus
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: bevy
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

`vox-client` takes `vox_hud` as a workspace git dependency pinned to a commit of `machineink/vox-hud`.[^s2][^s1] It is the only F3 panel.[^s1] `overlay.rs` fills the game's rows: mesh work, what came in, the link and the far backlog.[^s3]

# Why

Release 0.5.5 had added a plain F3 text overlay. The owner asked for a fuller one with frame rate, a frame-time graph, CPU, GPU and memory, built as its own crate.[^s1][^s7]

# Today

- The overlay starts compact at the top right, or as one line on a Steam Deck.[^s4][^s6]
- F3 steps it through one line, hidden, the full panel and back to compact.[^s6]
- It is left out for watchers, and in measurement and screenshot runs unless `VOX_PERF_HUD` asks for it in a screenshot. So measurements and pictures stay comparable.[^s5][^s1]
- GPU pass times are not collected in the browser.[^s4]
- The game's rows come from the last whole second of the same record that `perf.json` keeps.[^s3]

To change the overlay, change its own repository and move the pinned `rev`.[^s1][^s2] Cargo could not fetch that repository while it used SHA-256 objects, so it must stay SHA-1. If it becomes private, CI needs access.[^s1]

[^s1]: [Old note: context and decision](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/perf-overlay-vox-hud.md)
[^s2]: [The pinned git dependency](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L33-L33)
[^s3]: [The game's rows](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/overlay.rs#L1-L32)
[^s4]: [Adding the plugin](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L576-L589)
[^s5]: [When it is left out](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L384-L388)
[^s6]: [What F3 shows](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/controls.md#L31-L35)
[^s7]: [It replaced the 0.5.5 overlay](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.6.0.md#L31-L36)

## Related

- relates-to: [vox-client](../programs/vox-client.md)
- relates-to: [Measure performance](../playbooks/measure-performance.md)
- relates-to: [HUD and menus](../systems/hud-and-menus.md)
- relates-to: [Bevy 0.20.1](../technologies/bevy.md)
