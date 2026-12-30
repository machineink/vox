---
type: Game System
id: world-editor
title: World editor
description: "vox.fail/edit: the browser game in edit mode, changing the live world. Basic mode works in your own plots; Advanced is for owners and editors. Workshops are not built."
tags:
  - editor
  - web
  - building
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-editor.md#L1-L62"
    title: Design and decisions
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-editor.md#L464-L506"
    title: As built
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/editor.md
    title: Editor guide
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/editor/mod.rs#L1-L14"
    title: The client's editor module
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-editor-workshops.md#L1-L22"
    title: Workshops are proposed
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/message.rs#L451-L471"
    title: "Single block edits: only others' plots are closed"
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L595-L632"
    title: Who may fill what
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/scripting.md#L805-L807"
    title: Scripts panel and trigger form
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/editor/EditorPage.tsx#L563-L566"
    title: Paint, script and trigger panels are Advanced
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L247-L254"
    title: Save as template
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit/hand.rs#L8-L28"
    title: "The hand rule: thickness and twice the reach"
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L36-L39"
    title: Reach is 8 m
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L278-L291"
    title: Which portal addresses are refused
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-editor-workshops.md#L267-L272"
    title: Shipped worlds change through review
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-editor-workshops.md#L80-L81"
    title: What a workshop is
links:
  - rel: derived-from
    to: edit-worlds-live
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: world-editor-scope
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: editor-camera-and-fills
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: building
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: plots-and-land-rights
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: props
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: site
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# What it is

`/edit?world=<id>` runs the real game in the browser, in edit mode, with React panels round it. Every change goes to the running world server, which checks it and sends it to everyone there. There are no drafts.[^s1] The editor exists only in the browser client.[^s4]

| Mode | Who | What |
| --- | --- | --- |
| Basic | any signed-in player | blocks, portals and props in their own plots[^s1][^s3] |
| Advanced | the world's owner and named editors | any portal destination, world settings, spawn, objective, graph nodes, biome painting, scripts and triggers[^s3][^s8][^s9] |

# Tools

- Its own camera (orbit and plan) and a slice that hides blocks above a layer.[^s3]
- Box fills (solid, hollow, walls, replace, clear), copy and paste with turns and a mirror, and brushes up to 4 m.[^s3]
- Gizmos to move, turn and resize portals and props.[^s3][^s4]
- Undo and redo of your own changes, the last 100. It never overwrites someone else's later change.[^s3][^s2]

# Rules worth knowing

- For blocks the server is looser than the Basic row says. A plot builder's single blocks are refused only in other people's plots, not on unclaimed ground, and a solid row or plane one block thick within 16 m may be filled there too.[^s6][^s7][^s11][^s12]
- A portal costs 30 Authority. Undo refunds it only within a minute.[^s3]
- A prop needs a surface; if its support goes, the prop goes.[^s2]
- The server never accepts an arbitrary `wss://` address as a destination.[^s1][^s13]
- `--editors-all` lets guests edit a world with no directory. It is refused with a directory and must never be on a production host.[^s2]

# Not built

Workshops (worlds you own for building), saving as a level or structure from the editor, and review of changes to shipped worlds are a separate, proposed design.[^s5][^s14][^s15]

One kind of saving is built: an editor can save a copied box as a generator template, if the host runs with `--templates-out`.[^s10]

[^s1]: [Design and decisions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-editor.md#L1-L62)
[^s2]: [As built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-editor.md#L464-L506)
[^s3]: [Editor guide](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/editor.md)
[^s4]: [The client's editor module](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/editor/mod.rs#L1-L14)
[^s5]: [Workshops are proposed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-editor-workshops.md#L1-L22)
[^s6]: [Single block edits: only others' plots are closed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/message.rs#L451-L471)
[^s7]: [Who may fill what](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L595-L632)
[^s8]: [Scripts panel and trigger form](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/scripting.md#L805-L807)
[^s9]: [Paint, script and trigger panels are Advanced](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/editor/EditorPage.tsx#L563-L566)
[^s10]: [Save as template](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-generators.md#L247-L254)
[^s11]: [The hand rule: thickness and twice the reach](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit/hand.rs#L8-L28)
[^s12]: [Reach is 8 m](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L36-L39)
[^s13]: [Which portal addresses are refused](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L278-L291)
[^s14]: [Shipped worlds change through review](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-editor-workshops.md#L267-L272)
[^s15]: [What a workshop is](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-editor-workshops.md#L80-L81)

## Related

- implements: [The editor edits the running world](../decisions/edit-worlds-live.md)
- implements: [The world editor's scope](../decisions/world-editor-scope.md)
- implements: [The editor's own camera, and box fills](../decisions/editor-camera-and-fills.md)
- relates-to: [Building](building.md)
- relates-to: [Plots and laws of a place](plots-and-land-rights.md)
- relates-to: [Props](props.md)
- part-of: [vox.fail site (apps/site)](../apps/site.md)
- part-of: [vox-world](../crates/vox-world.md)
