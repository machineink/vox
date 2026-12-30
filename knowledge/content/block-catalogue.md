---
type: Catalogue
id: block-catalogue
title: Blocks
description: data/blocks.json defines 173 base blocks in 0.25 m, plus shape variants from shapes.json. Names are permanent, ids follow file order, and all materials are CC0.
tags:
  - blocks
  - assets
  - licences
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/blocks.json
    title: The base blocks
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/shapes.json
    title: Shape families and the blocks that take them
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/lib.rs#L164-L186"
    title: How the palette and ids are built
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-catalogue.md#L37-L77"
    title: Owner decisions on sources, names and ids
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/materials/sources.json
    title: Where each material comes from
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/blocks/materials/CREDITS.md
    title: Credits, all CC0
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/pack_official.sh#L19-L21"
    title: The block tiles and materials are packed
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/packs/vox.signed
    title: The signed manifest lists the block textures
links:
  - rel: derived-from
    to: block-catalogue-and-resource-packs
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: term-block
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: official-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: building
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: circuits-and-reactions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

`data/blocks.json` lists 173 base blocks and says the block size is 0.25 m.[^s1]

| Group | Count |
| --- | --- |
| No group: the original 25 | 25 |
| No group: hidden (`sodden_dirt`, `water_1` to `water_8`) | 9 |
| colour (cloth, stucco, clay) | 49 |
| works (levers, plates, wires, logic) | 17 |
| glass | 16 |
| wood | 15 |
| ore | 15 |
| natural | 14 |
| stone | 13 |

[^s1]

# Shapes

`data/shapes.json` names families (slab, stairs, fence, wall, pane, carpet, gate, door, trapdoor and others) and the base blocks that take each.[^s2] The full palette is the base blocks followed by the variants these produce.[^s3]

# Ids and names

- A block's id is its position in the list plus 1; 0 is air.[^s3]
- A name is never renamed or removed. The first 25 keep their places.[^s4]
- A saved world keeps its own palette by name, so adding a block does not move ids in it.[^s4]
- Orientation is part of the block id.[^s4]

# Textures and licences

One photo texture covers 1 m, which is 4 x 4 blocks.[^s4] Every material is CC0 1.0: from ambientCG, derived as a variant of another, or made by the project from noise. The manifest records the origin of each.[^s5][^s6] Names are Vox's own, never another game's.[^s4]

The textures ship in a signed pack; see [the official pack](official-pack.md).[^s7][^s8]

[^s1]: [The base blocks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/blocks.json)
[^s2]: [Shape families and the blocks that take them](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/shapes.json)
[^s3]: [How the palette and ids are built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/lib.rs#L164-L186)
[^s4]: [Owner decisions on sources, names and ids](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-catalogue.md#L37-L77)
[^s5]: [Where each material comes from](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/materials/sources.json)
[^s6]: [Credits, all CC0](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/blocks/materials/CREDITS.md)
[^s7]: [The block tiles and materials are packed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/pack_official.sh#L19-L21)
[^s8]: [The signed manifest lists the block textures](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/packs/vox.signed)

## Related

- implements: [Photo-textured blocks and signed resource packs](../decisions/block-catalogue-and-resource-packs.md)
- relates-to: [Block](../terms/term-block.md)
- part-of: [The official pack (vox)](official-pack.md)
- relates-to: [Building](../game/building.md)
- relates-to: [Circuits and reactions](../game/circuits-and-reactions.md)
