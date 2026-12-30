---
type: Game System
id: props
title: Props
description: Small authored objects placed in worlds from a catalogue of accepted blobs. They collide; light and motion work, but no built-in prop has them. Using one only fires scripts and opens chests.
tags:
  - props
  - building
  - server
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L1-L30"
    title: Design and what is built
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/props.rs#L1-L22"
    title: Accepted props and orphans
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/props/README.md
    title: The catalogue folder
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/props/catalogue.json
    title: Accepted props
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L266-L329"
    title: Placing, drawing, collision, use
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/editor.md#L49-L54"
    title: Placing props in the editor
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/message.rs#L124-L146"
    title: What a use does
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/drops.rs#L160-L165"
    title: A used chest
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/props.rs#L26-L28"
    title: Light and motion on the client
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/prop.rs#L168-L179"
    title: The behaviour list
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L19-L22"
    title: Caps
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/ground.rs#L1-L6"
    title: Props stop agents
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/props.rs#L13-L14"
    title: Static props are not merged
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/props.rs#L26-L29"
    title: Motion moves the whole mesh
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L116-L116"
    title: The door behaviour
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L384-L400"
    title: Open questions
  - id: s17
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L36-L136"
    title: The builder leaves behaviours empty
links:
  - rel: derived-from
    to: props-are-a-third-kind
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: props-closed-behaviours
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: props-hybrid-authoring
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: depends-on
    to: prop-file
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: prop-catalogue
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: relates-to
    to: world-editor
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: scripting
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# What a prop is

A prop is one small object with behaviours, such as a crate or a lamp. It is not a block (finer voxels, moving parts) and not a structure (a blueprint of blocks). A world holds instances as entities.[^s1]

# Catalogue

A world accepts only props in `data/props/catalogue.json` (or `--props`), plus the props of the packs it requires.[^s2] The folder is built from recipes by `vox-props`.[^s3] Today it holds a barrel, a crate, a stool and the Fastback's body and wheel.[^s4] A prop whose hash leaves the catalogue stays as an orphan: it blocks nothing and can only be removed.[^s2]

# Placing

Props are placed with the [editor](world-editor.md). A prop needs a surface it accepts and free cells. Nobody can put a block where it stands, and it is removed if its support is broken. A plot holds 64.[^s6][^s5][^s11] A colliding prop's cells stop players and agents; client and server derive them from the same instances.[^s5][^s12]

# Behaviours

The behaviour list is closed: light, seat, door, switch, readable, sound, motion and marker.[^s10] Only `light` and `motion` do anything.[^s1][^s9] `vox-props` writes every prop with no behaviours, so no prop in `data/props/` gives light or moves today.[^s17]

Static props are not merged per chunk, and named parts of a prop do not move on their own: `motion` moves the whole mesh.[^s13][^s14] The design makes a `door` a swing or slide of named parts, so it needs part movement first.[^s15]

Some design questions are still open; see [owner decisions waiting](../status/owner-decisions-waiting.md).[^s16]

# Use

Using a prop within reach tells script triggers that watch it, and opens an encounter chest.[^s7][^s8] There is no built-in sitting, opening, switching, reading or sound.[^s1]

Older notes said nothing of the prop design was built. Placing, collision, light and motion are built.[^s1]

[^s1]: [Design and what is built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L1-L30)
[^s2]: [Accepted props and orphans](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/props.rs#L1-L22)
[^s3]: [The catalogue folder](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/props/README.md)
[^s4]: [Accepted props](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/props/catalogue.json)
[^s5]: [Placing, drawing, collision, use](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L266-L329)
[^s6]: [Placing props in the editor](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/editor.md#L49-L54)
[^s7]: [What a use does](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/message.rs#L124-L146)
[^s8]: [A used chest](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/drops.rs#L160-L165)
[^s9]: [Light and motion on the client](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/props.rs#L26-L28)
[^s10]: [The behaviour list](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/prop.rs#L168-L179)
[^s11]: [Caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L19-L22)
[^s12]: [Props stop agents](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/ground.rs#L1-L6)
[^s13]: [Static props are not merged](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/props.rs#L13-L14)
[^s14]: [Motion moves the whole mesh](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/props.rs#L26-L29)
[^s15]: [The door behaviour](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L116-L116)
[^s16]: [Open questions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L384-L400)
[^s17]: [The builder leaves behaviours empty](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L36-L136)

## Related

- implements: [Props are a third kind of thing](../decisions/props-are-a-third-kind.md)
- implements: [Prop behaviours are a closed list](../decisions/props-closed-behaviours.md)
- implements: [Props come from recipes and MagicaVoxel files](../decisions/props-hybrid-authoring.md)
- uses: [Prop file (VOXP) and prop definition](../formats/prop-file.md)
- uses: [Props catalogue](../content/prop-catalogue.md)
- relates-to: [World editor](world-editor.md)
- relates-to: [Scripting (Luau triggers)](scripting.md)
- part-of: [vox-server](../programs/vox-server.md)
