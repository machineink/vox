---
type: Decision
id: world-editor-scope
title: The world editor's scope
description: "The owner's answers on editor scope: shipped worlds change through a workshop and review, three free workshops, visit links later, no touch editing, props inside the editor. Workshops are not built."
tags:
  - editor
  - scope
  - levels
  - workshops
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-editor-workshops.md#L1-L30"
    title: "Workshop design: proposed, nothing built"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-editor-workshops.md#L263-L283"
    title: The owner's decisions
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/editor.md#L38-L55"
    title: "Player help: the Prop tool"
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/world-editor-scope.md
    title: "Old note: why, and what was left open"
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/editor-camera-and-volumes.md#L1-L15"
    title: Fills came to every world first
links:
  - rel: relates-to
    to: world-editor
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: edit-worlds-live
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: amends
  - rel: relates-to
    to: editor-camera-and-fills
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: level-file
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Decision

On 2026-11-27 the owner took the recommendations on the design's open questions.[^s2]

1. Public worlds are not edited in place. Copy one into a workshop, build, export a level. Changes to worlds the game ships are reviewed as a pull request against `data/levels/` or its builder.
2. Three workshops an account, at 512 x 128 x 512 blocks, free to begin with, with a week of snapshots.
3. Read-only visit links later, unlisted and revocable.
4. No touch editing in the first version.
5. Props get a tool inside the editor, not a page of their own.[^s2]

# Why

Each keeps the first version small and safe: no unreviewed live edits to shared worlds, bounded storage, and no input model the client lacked.[^s4]

# Today

| Point | State |
| --- | --- |
| Workshops and export to a level | Not built. The design is still "proposed"[^s1] |
| Visit links to a workshop | Waits on workshops[^s2] |
| Props in the editor | Built as a Prop tool[^s3] |
| Fill in every world | Built ahead of workshops[^s5] |

The [live editor](edit-worlds-live.md) already lets an owner and named editors change a running world. The old note says how point 1 applies to that was not settled, such as which worlds count as shipped public ones. This note found no later answer.[^s4] That is a question for the owner.[^s4]

[^s1]: [Workshop design: proposed, nothing built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-editor-workshops.md#L1-L30)
[^s2]: [The owner's decisions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-editor-workshops.md#L263-L283)
[^s3]: [Player help: the Prop tool](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/editor.md#L38-L55)
[^s4]: [Old note: why, and what was left open](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/world-editor-scope.md)
[^s5]: [Fills came to every world first](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/editor-camera-and-volumes.md#L1-L15)

## Related

- relates-to: [World editor](../game/world-editor.md)
- amends: [The editor edits the running world](edit-worlds-live.md)
- relates-to: [The editor's own camera, and box fills](editor-camera-and-fills.md)
- relates-to: [Level file (JSON)](../formats/level-file.md)
