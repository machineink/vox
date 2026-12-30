---
type: Decision
id: editor-camera-and-fills
title: The editor's own camera, and box fills
description: The editor got a camera separate from the body, a layer slice that hides what is above, and server-checked box fills of up to 64 blocks a side that can be undone.
tags:
  - editor
  - camera
  - building
  - protocol
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/editor-camera-and-volumes.md#L1-L50"
    title: "Design summary: the problem and the changes"
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/editor-camera-and-fills.md
    title: "Old note: rules and what implementation settled"
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L558-L565"
    title: Fill limits
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L145-L148"
    title: Fill cells a minute
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/editor.md#L15-L37"
    title: "Player help: camera and slice"
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L595-L632"
    title: Who may fill what
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit/hand.rs#L8-L28"
    title: The hand rule
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/builds.rs#L299-L341"
    title: Hand fills on the server and cells left out
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.0.md#L57-L62"
    title: "0.5.0: copy and paste in the editor"
links:
  - rel: relates-to
    to: world-editor
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: edit-worlds-live
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: building
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: streaming-by-view
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

1. **A free editor camera.** It orbits, pans and zooms round a focus point, has a top-down Plan view, and streams chunks round the focus. The body stays where it was.[^s1]
2. **A layer slice.** Blocks above a chosen height are not drawn or picked.[^s1][^s5]
3. **Box fills.** One server-checked message fills, hollows, walls or replaces a box, in any world, for editors anywhere and for plot builders in their own plots. A later hand rule adds an exception for builders (below).[^s1][^s2][^s6]

# Why

The owner found the editor unusable: moving was hard and blocks went in one at a time. The cause was that the edit camera was the player's body, with collision, the move check and an 8 m reach. At 0.25 m blocks a 1 m cube took 64 clicks.[^s1][^s2]

# Today

| Limit | Value |
| --- | --- |
| Side of one fill | 64 blocks (16 m)[^s1][^s3] |
| Cells a player may fill | 262,144 a minute[^s4] |

An editor's fill has no reach check, nor does a builder's fill inside their own plots, but every fill's box must touch a chunk the player holds. A plot builder's box must lie wholly inside their plots, with one exception: a solid box one block thick on some axis, with every corner block within 16 m of their eyes (twice the 8 m reach), may be filled by hand outside them. Such a hand fill places only the water a builder may place block by block, and leaves out cells a prop stands in. Any fill leaves out cells in other people's plots. In edit mode a single block is a 1 x 1 x 1 fill, so it can be undone.[^s1][^s2][^s6][^s7][^s8]

The slice lives in an existing material uniform. A separate one gave the block shader 13 uniform buffers, past WebGPU's limit of 12, and the browser client stopped drawing.[^s2]

# Left open

The old note lists moving the editor's body to the focus, an orthographic Plan view and client prediction of fills as not decided. Copy and paste, also on that list, was built later.[^s2][^s9]

[^s1]: [Design summary: the problem and the changes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/editor-camera-and-volumes.md#L1-L50)
[^s2]: [Old note: rules and what implementation settled](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/editor-camera-and-fills.md)
[^s3]: [Fill limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L558-L565)
[^s4]: [Fill cells a minute](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L145-L148)
[^s5]: [Player help: camera and slice](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/editor.md#L15-L37)
[^s6]: [Who may fill what](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L595-L632)
[^s7]: [The hand rule](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit/hand.rs#L8-L28)
[^s8]: [Hand fills on the server and cells left out](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/builds.rs#L299-L341)
[^s9]: [0.5.0: copy and paste in the editor](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.0.md#L57-L62)

## Related

- relates-to: [World editor](../game/world-editor.md)
- relates-to: [The editor edits the running world](edit-worlds-live.md)
- relates-to: [Building](../game/building.md)
- relates-to: [Streaming by view radius](streaming-by-view.md)
