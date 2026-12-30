---
type: Decision
id: edit-worlds-live
title: The editor edits the running world
description: The browser editor at /edit changes the running world through server-checked messages, with no drafts. Basic mode is for plot builders; advanced mode is for the world's owner and editors.
tags:
  - editor
  - entities
  - permissions
  - protocol
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-editor.md#L1-L47"
    title: World editor design and decisions
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-editor.md#L167-L214"
    title: Who may edit what
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-editor.md#L464-L507"
    title: As built
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/world-editor.md
    title: "Old note: what was rejected"
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L34-L40"
    title: Protocol 9 added world entities
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/editor.md#L1-L20"
    title: Player help for the editor
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/message.rs#L451-L471"
    title: "Single block edits: only others' plots are closed"
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L595-L632"
    title: Who may fill what
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/entity.rs#L291-L305"
    title: The entity kinds today
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/entity_edits.rs#L167-L187"
    title: A script is kept by its hash
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/trigger.rs#L35-L46"
    title: A trigger names a script by hash
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit/hand.rs#L8-L28"
    title: "The hand rule: thickness and twice the reach"
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L36-L39"
    title: Reach is 8 m
links:
  - rel: relates-to
    to: world-editor
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-editor-scope
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: editor-camera-and-fills
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0012-workspaces-roles-and-visibility
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-persistence
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

The editor edits the running world. There are no drafts. The page at `/edit?world=<id>` runs the real wasm client in the middle, with web panels round it.[^s1][^s6]

- What the editor places and sets, apart from blocks, is a world entity. The first kinds were portal, spawn, objective, settings, prop and graph node; biome paint, triggers, agents and waypoints came later.[^s1][^s9] A script's source is not an entity: the world keeps it by hash, and a trigger names it.[^s10][^s11] The entities are plain serde types in `vox-core`, with no engine, sent over the wire since protocol 9.[^s1][^s5]
- The server checks every edit and sends it to everyone.[^s1]
- World-wide undo is the snapshot restore. The editor also undoes the author's own edits.[^s1]
- Portal destinations stay on this host's worlds. The editor never takes an arbitrary `wss://` address.[^s1]

# Why

One model, one pair of messages and one store cover every editable thing, and edits work as block edits already did.[^s1]

# Alternatives

Drafts published over a live world, an editor built in Bevy's UI, a separate three.js preview, reflected entity types (it would bring Bevy into the server) and a client-side build undo sent block by block.[^s4]

# Today

| Mode | Who | Where |
| --- | --- | --- |
| Basic | Plot builders | Inside their plot[^s2] |
| Advanced | Builders of the world's workspace and accounts it is shared with | Anywhere in the world[^s2] |

For blocks the server is looser than the Basic row says. A plot builder's single blocks are refused only in other people's plots, not on unclaimed ground, and a solid row or plane one block thick within 16 m may be filled there too.[^s7][^s8][^s12][^s13]

Advanced rights are asked of the directory, cached 5 s, and refused if there is no answer. Basic rights come from plot rules fetched every 30 s. Guests edit nothing.[^s2] Workspaces replaced the older `world_editors` list.[^s2] See [ADR 0012](adr-0012-workspaces-roles-and-visibility.md).[^s2]

The server owns prop owners and portal keys. A local world with no directory can let guests edit with `--editors-all`; it is never for production.[^s3]

[^s1]: [World editor design and decisions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-editor.md#L1-L47)
[^s2]: [Who may edit what](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-editor.md#L167-L214)
[^s3]: [As built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-editor.md#L464-L507)
[^s4]: [Old note: what was rejected](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/world-editor.md)
[^s5]: [Protocol 9 added world entities](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L34-L40)
[^s6]: [Player help for the editor](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/editor.md#L1-L20)
[^s7]: [Single block edits: only others' plots are closed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/message.rs#L451-L471)
[^s8]: [Who may fill what](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L595-L632)
[^s9]: [The entity kinds today](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/entity.rs#L291-L305)
[^s10]: [A script is kept by its hash](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/entity_edits.rs#L167-L187)
[^s11]: [A trigger names a script by hash](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/trigger.rs#L35-L46)
[^s12]: [The hand rule: thickness and twice the reach](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit/hand.rs#L8-L28)
[^s13]: [Reach is 8 m](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L36-L39)

## Related

- relates-to: [World editor](../game/world-editor.md)
- relates-to: [The world editor's scope](world-editor-scope.md)
- relates-to: [The editor's own camera, and box fills](editor-camera-and-fills.md)
- relates-to: [ADR 0012: Workspaces, roles and visibility](adr-0012-workspaces-roles-and-visibility.md)
- relates-to: [World persistence](../systems/world-persistence.md)
