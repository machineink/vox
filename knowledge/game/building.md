---
type: Game System
id: building
title: Building
description: Placing and breaking blocks, drag rows and planes, box fills, copy and paste and stock blueprints. The server checks reach, plots and rate, and keeps recent builds for undo.
tags:
  - building
  - server
  - client
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/building.md
    title: Player guide
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L30-L45"
    title: Edit reach
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L555-L580"
    title: Box fill limits
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit/hand.rs#L1-L34"
    title: The hand rule for drags and stamps
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/builds.rs#L411-L450"
    title: Stamp and paste
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/blueprint.rs#L1-L16"
    title: Blueprints
  - id: s7
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/blueprints.json
    title: Stock blueprints
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L310-L330"
    title: Kept builds for undo
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/consts.rs#L179-L184"
    title: Build batching
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/drag.rs#L1-L7"
    title: Drag building
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/build-prefabs-and-drag.md#L1-L6"
    title: Drag and blueprint design status
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/settings_rules.rs#L7-L9"
    title: Worlds that forbid building
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/copy-paste.md#L1-L6"
    title: Copy and paste status
  - id: s17
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/controls-and-hud.md#L184-L187"
    title: World modes
  - id: s18
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/controls-and-hud.md#L264-L266"
    title: What of survival is built
  - id: s20
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L595-L632"
    title: Who may fill what
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/controls.md#L37-L48"
    title: Mouse buttons in each view
links:
  - rel: relates-to
    to: plots-and-land-rights
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-editor
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: block-catalogue
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-block
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Blocks

Every block is a quarter-metre cube. In first person or behind the shoulder, the left mouse button breaks and the right places. In the default view from above, left click walks, right click places and Shift + right click removes. Keys 1 to 9 choose a quick block, and the middle button picks the one you aim at.[^s1][^s16] A player edits within 8 m of their eyes.[^s2] A world with `"build": false` in its settings refuses building.[^s12] In [plots](plots-and-land-rights.md), only the owner and those they share with may build.[^s1]

New worlds default to creative: unlimited building and no damage (decided 2026-11-25). Survival is to be opted into per world.[^s17] The survival mode is not built; only the `damage` setting is.[^s18]

# Bigger builds

| Tool | Rule |
| --- | --- |
| Drag | hold Place or Break to stretch a row or plane one block thick, within 16 m[^s4][^s2][^s10] |
| Box fill | at most 64 blocks a side; a builder inside their plots, or outside them only a solid row or plane one block thick within 16 m; an editor anywhere (other people's plots are skipped)[^s3][^s1][^s4][^s2][^s20] |
| Copy and paste | the server holds the clipboard; paste may turn and mirror[^s5][^s13] |
| Blueprint | stamp a stock shape and swap its material slots[^s5][^s6] |

The stock blueprints are stairs, columns, walls, floors, roofs and fences, compiled in from `data/blueprints.json`. The client names a blueprint and its blocks, never the cells.[^s7][^s5][^s6]

A big job applies 4,096 blocks a tick, so other players' edits fit between; a fill of 64 blocks or fewer applies at once.[^s9] The server keeps the last 8 builds of a player for undo.[^s8] Ctrl+Z takes back the newest drag.[^s10]

# Design status

The drag and blueprint design says "proposed, waiting on the owner". Both are in the code.[^s11][^s10][^s5]

[^s1]: [Player guide](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/building.md)
[^s2]: [Edit reach](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L30-L45)
[^s3]: [Box fill limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L555-L580)
[^s4]: [The hand rule for drags and stamps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit/hand.rs#L1-L34)
[^s5]: [Stamp and paste](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/builds.rs#L411-L450)
[^s6]: [Blueprints](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/blueprint.rs#L1-L16)
[^s7]: [Stock blueprints](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/blueprints.json)
[^s8]: [Kept builds for undo](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L310-L330)
[^s9]: [Build batching](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/consts.rs#L179-L184)
[^s10]: [Drag building](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/drag.rs#L1-L7)
[^s11]: [Drag and blueprint design status](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/build-prefabs-and-drag.md#L1-L6)
[^s12]: [Worlds that forbid building](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/settings_rules.rs#L7-L9)
[^s13]: [Copy and paste status](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/copy-paste.md#L1-L6)
[^s17]: [World modes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/controls-and-hud.md#L184-L187)
[^s18]: [What of survival is built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/controls-and-hud.md#L264-L266)
[^s20]: [Who may fill what](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L595-L632)
[^s16]: [Mouse buttons in each view](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/controls.md#L37-L48)

## Related

- relates-to: [Plots and laws of a place](plots-and-land-rights.md)
- relates-to: [World editor](world-editor.md)
- relates-to: [Blocks](../content/block-catalogue.md)
- relates-to: [Block](../terms/term-block.md)
- part-of: [vox-server](../programs/vox-server.md)
