---
type: Crate
id: vox-art
title: vox-art
description: "The engine-free voxel art library: scales, sparse grids, the project palette, a seeded RNG, prop definitions, recipes, and plants and creatures grown from seeds."
tags:
  - crate
  - art
  - voxels
  - props
  - wasm
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/lib.rs#L1-L31"
    title: Module list and public types
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/Cargo.toml
    title: Dependencies
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/scale.rs#L1-L36"
    title: The three scales and the grid limit
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/palette.rs#L3-L19"
    title: Palette caps
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/grid.rs#L1-L4"
    title: The sparse grid
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/recipe/mod.rs#L1-L11"
    title: Recipes
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/grow.rs#L1-L20"
    title: Plants
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/creature.rs#L1-L11"
    title: Wildlife shapes
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/prop.rs#L1-L7"
    title: Prop definitions
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L89-L96"
    title: Dependency direction
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/render.rs#L1-L19"
    title: Review renders
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/Cargo.toml#L7-L9"
    title: The prop builder uses it
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-bots/Cargo.toml#L12-L12"
    title: The bots use it
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml#L13-L13"
    title: Vox Stream uses it
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/export/mod.rs#L1-L6"
    title: Export into level cells
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/vox.rs#L1-L2"
    title: Reading .vox files
  - id: s17
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/import.rs#L1-L4"
    title: Snapping colours to the palette
  - id: s18
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/check.rs#L1-L2"
    title: Prop checks
  - id: s19
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/prop.rs#L1-L26"
    title: Prop blobs use vox-art types
  - id: s20
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-graph/src/expand.rs#L1-L7"
    title: vox-graph builds recipes with vox-art
  - id: s21
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/plants.rs#L1-L3"
    title: vox-world draws the grown plants
links:
  - rel: part-of
    to: vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: prop-file
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

`vox-art` builds voxel objects in the project's style, with no game engine in it. It runs natively and in wasm: no threads, clocks or file system in the library's own design.[^s1] It depends on no other Vox crate, only serde, BLAKE3 and (natively) a PNG encoder.[^s2][^s10]

| Module | Holds |
| --- | --- |
| `scale`, `grid`, `palette`, `rng` | Sizes, the sparse voxel grid, named material colour ramps, one seeded generator |
| `grow`, `creature` | Plants and wildlife grown from a seed |
| `prop`, `check` | A prop's definition and the checks on it |
| `recipe`, `export` | Building a grid from a closed list of operations, and turning it into block cells |
| `vox`, `import` | Reading MagicaVoxel files and snapping their colours to the palette |
| `render` | Flat pictures of a grid for review, without a GPU |

[^s1][^s6][^s9][^s11][^s15][^s16][^s17][^s18]

## Rules and numbers

- Three scales: character (5 cm voxels), prop (10 cm) and world (0.25 m, one block per voxel). A grid is at most 64 voxels a side.[^s3]
- A grid stores only filled voxels, in a sorted map, so iteration order is the same on every machine. Index 0 is empty.[^s5]
- A palette holds at most 255 materials and 255 colours, 1 to 4 colours a ramp.[^s4]
- Recipes are JSON that a person or a language model writes. Operations are closed: an unknown one is a parse error.[^s6]
- Plants use 6.25 cm voxels and only exactly rounded float operations, so a seed grows the same plant natively and in wasm. The plant code calls itself a prototype: species are built into the code, not read from data.[^s7]
- Creatures (six species) are look only. Where they live and walk is decided in [vox-core](vox-core.md).[^s8]

## Who uses it

[vox-core](vox-core.md) uses it for the grown plants' shapes, [vox-format](vox-format.md) for prop blobs, [vox-graph](vox-graph.md) for recipes and [vox-world](vox-world.md) for drawing. The server and several tools use it too.[^s10][^s12][^s13][^s14][^s19][^s20][^s21]

[^s1]: [Module list and public types](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/lib.rs#L1-L31)
[^s2]: [Dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/Cargo.toml)
[^s3]: [The three scales and the grid limit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/scale.rs#L1-L36)
[^s4]: [Palette caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/palette.rs#L3-L19)
[^s5]: [The sparse grid](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/grid.rs#L1-L4)
[^s6]: [Recipes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/recipe/mod.rs#L1-L11)
[^s7]: [Plants](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/grow.rs#L1-L20)
[^s8]: [Wildlife shapes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/creature.rs#L1-L11)
[^s9]: [Prop definitions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/prop.rs#L1-L7)
[^s10]: [Dependency direction](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L89-L96)
[^s11]: [Review renders](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/render.rs#L1-L19)
[^s12]: [The prop builder uses it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/Cargo.toml#L7-L9)
[^s13]: [The bots use it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-bots/Cargo.toml#L12-L12)
[^s14]: [Vox Stream uses it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml#L13-L13)
[^s15]: [Export into level cells](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/export/mod.rs#L1-L6)
[^s16]: [Reading .vox files](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/vox.rs#L1-L2)
[^s17]: [Snapping colours to the palette](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/import.rs#L1-L4)
[^s18]: [Prop checks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/check.rs#L1-L2)
[^s19]: [Prop blobs use vox-art types](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/prop.rs#L1-L26)
[^s20]: [vox-graph builds recipes with vox-art](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-graph/src/expand.rs#L1-L7)
[^s21]: [vox-world draws the grown plants](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/plants.rs#L1-L3)

## Related

- part-of: [Vox](../project/vox.md)
- supports: [Prop file (VOXP) and prop definition](../formats/prop-file.md)
