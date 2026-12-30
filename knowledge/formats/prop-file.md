---
type: Data Format
id: prop-file
title: Prop file (VOXP) and prop definition
description: A prop is a PropDef (size, pivot, placement, collision, parts, states, a closed list of behaviours) plus voxels, stored as a VOXP blob named by its version hash.
tags:
  - data-format
  - props
  - voxels
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/prop.rs#L58-L110"
    title: Scales, placement and collision
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/prop.rs#L167-L283"
    title: Behaviours and PropDef fields
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/prop.rs#L17-L56"
    title: Caps
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/prop.rs#L605-L634"
    title: Version hash
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/prop.rs#L1-L50"
    title: VOXP layout and caps
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L1-L20"
    title: The builder
  - id: s7
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/props/README.md
    title: The accepted props folder
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/props.rs#L1-L23"
    title: What the server keeps
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/entity.rs#L183-L212"
    title: The placed instance
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L1-L11"
    title: What is built
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/prop-definition.md#L40-L52"
    title: The older note
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L462-L465"
    title: Using a prop
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L259-L261"
    title: The palette only grows
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L113-L120"
    title: Voxels hold palette indices
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L36-L136"
    title: The builder leaves behaviours empty
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/scale.rs#L19-L20"
    title: Most voxels a side
  - id: s17
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/prop.rs#L322-L333"
    title: Id characters
  - id: s18
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/prop.rs#L126-L134"
    title: Voxels out of order are refused
  - id: s19
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/prop.rs#L181-L196"
    title: Trailing bytes are refused
links:
  - rel: derived-from
    to: props-closed-behaviours
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: props-are-a-third-kind
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: props-hybrid-authoring
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: supports
    to: props
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: prop-catalogue
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

A prop is a small authored object (a lamp, a crate, a door) with its own voxels. It has a definition (`PropDef`) and a grid, stored together as one blob.[^s2][^s5]

## PropDef fields

| Field | Meaning |
| --- | --- |
| `id`, `name`, `tags` | `id` uses `a-z 0-9 . _ -` |
| `scale` | `fine` (5 cm voxels) or `prop` (10 cm) |
| `size`, `pivot` | At most 64 voxels a side |
| `place` | Surfaces (floor, wall, ceiling, table, water), footprint in 0.5 m cells, height |
| `collide` | `none`, `footprint` or `boxes` |
| `parts`, `sockets`, `states`, `variants` | Named voxel groups, points, states, palette swaps |
| `behaviours` | `light`, `seat`, `door`, `switch`, `readable`, `sound`, `motion`, `marker` |
| `palette_version` | Which palette colours it |

[^s1][^s2][^s3][^s16][^s17]

Unknown fields and behaviours fail to parse, and nothing runs code.[^s2]

The prop palette may only grow. Voxels hold palette indices, so changing or removing an entry would recolour props already placed.[^s13][^s14]

## The blob

`VOXP`, format 1, definition length, definition JSON (at most 64 KiB), voxel count, then a zstd frame of `x, y, z, index` records.[^s5] Its name is the version: BLAKE3 over a tag, the canonical JSON and the voxels, cut to 16 bytes.[^s4] A reader recomputes it and refuses a wrong name, voxels out of order and trailing bytes.[^s5][^s18][^s19]

## In a world

A placed prop stores the hash, a position in 5 cm units, yaw in 15 degree steps, variant, state, channel, text and owner.[^s9] The server reads `data/props/` (or `--props`) once when a world opens and keeps only footprint and placement rules. A placed prop whose hash left the catalogue stays but takes no cells.[^s7][^s8]

Build the folder with `cargo run -p vox-props -- --source source/props --out data/props`. Do not edit it by hand.[^s6][^s7]

## Not built

The client can run `light` and `motion`, but `vox-props` writes every prop with no sockets, states, behaviours or variants, and its source format has no field for them. So no prop built into `data/props/` has a behaviour today.[^s15][^s10] Seat, door, switch, readable, sound and marker are declared but not acted on.[^s10] Older notes described what each does as if it ran.[^s11] A player can still use a prop to fire a script [trigger](../game/scripting.md) on it.[^s12]

[^s1]: [Scales, placement and collision](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/prop.rs#L58-L110)
[^s2]: [Behaviours and PropDef fields](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/prop.rs#L167-L283)
[^s3]: [Caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/prop.rs#L17-L56)
[^s4]: [Version hash](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/prop.rs#L605-L634)
[^s5]: [VOXP layout and caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/prop.rs#L1-L50)
[^s6]: [The builder](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L1-L20)
[^s7]: [The accepted props folder](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/props/README.md)
[^s8]: [What the server keeps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/props.rs#L1-L23)
[^s9]: [The placed instance](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/entity.rs#L183-L212)
[^s10]: [What is built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L1-L11)
[^s11]: [The older note](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/prop-definition.md#L40-L52)
[^s12]: [Using a prop](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L462-L465)
[^s13]: [The palette only grows](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L259-L261)
[^s14]: [Voxels hold palette indices](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L113-L120)
[^s15]: [The builder leaves behaviours empty](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L36-L136)
[^s16]: [Most voxels a side](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/scale.rs#L19-L20)
[^s17]: [Id characters](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/prop.rs#L322-L333)
[^s18]: [Voxels out of order are refused](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/prop.rs#L126-L134)
[^s19]: [Trailing bytes are refused](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/prop.rs#L181-L196)

## Related

- implements: [Prop behaviours are a closed list](../decisions/props-closed-behaviours.md)
- implements: [Props are a third kind of thing](../decisions/props-are-a-third-kind.md)
- implements: [Props come from recipes and MagicaVoxel files](../decisions/props-hybrid-authoring.md)
- supports: [Props](../game/props.md)
- supports: [Props catalogue](../content/prop-catalogue.md)
- part-of: [vox-format](../crates/vox-format.md)
