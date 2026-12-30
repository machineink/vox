---
type: Decision
id: fine-voxel-parts
title: Finer voxel parts and the sloshing fluid
description: Avatar parts may use voxels finer than 5 cm, and a glTF material named VoxelFluid is drawn by a slosh shader, as in the Brain's jar. Both avatar app and game use it.
tags:
  - avatars
  - voxels
  - shaders
  - brain
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L91-L98"
    title: Finer grids for a part
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L219-L243"
    title: Merging and the bevel guard
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/fluid.rs#L1-L43"
    title: The fluid module
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/bevel/mesh.rs#L12-L27"
    title: How the bevel pass finds a grid
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/fine-voxel-parts-and-jar-fluid.md
    title: "Old note: the owner's request"
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L662-L675"
    title: The Brain's build and fluid colour
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/review/avatar_pr.py#L128-L129"
    title: The 8 MB model limit
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/pub_firefighter.py#L331-L364"
    title: Later fine parts
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L887-L888"
    title: Pub's head is built at 1.25 cm
links:
  - rel: relates-to
    to: avatar-rendering
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: avatar-model
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: media-tools
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: bevy
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

- A part may be built on a grid of 5/N cm, one grid per part. The Brain's head and shirt use N = 4, which is 1.25 cm.[^s1][^s6]
- Fine parts are merged into rectangles to keep the file small. A model must stay under 8 MB.[^s2][^s7]
- A model's fluid is its own primitive with the material `VoxelFluid`, which the apps swap for a slosh shader.[^s3]

# Why

The owner asked for more head detail, a plaid flannel shirt and sloshing fluid.[^s5] The Brain's folds, round glasses and woven plaid need the finer grid.[^s6]

# How it works

The bevel pass guesses a mesh's grid from its quad sides and picks 5 cm when half of them fit it. The model builder therefore asserts that under 40% of a fine part's sides look like 5 cm.[^s2][^s4]

The fluid is cut at a plane in world space, so it stays level when the head tips. A damped spring fed by the jar's movement tilts it, with ripples and bubbles. The bevel pass skips it.[^s3]

The fluid is a pale blue aqua.[^s6] The old note gives the reason: a green screen key will not remove it.[^s5]

# Today

Vox Stream and the game client share the code.[^s3] Pub and his firefighter outfits also have fine parts.[^s8][^s9]

[^s1]: [Finer grids for a part](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L91-L98)
[^s2]: [Merging and the bevel guard](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L219-L243)
[^s3]: [The fluid module](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/fluid.rs#L1-L43)
[^s4]: [How the bevel pass finds a grid](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/bevel/mesh.rs#L12-L27)
[^s5]: [Old note: the owner's request](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/fine-voxel-parts-and-jar-fluid.md)
[^s6]: [The Brain's build and fluid colour](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L662-L675)
[^s7]: [The 8 MB model limit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/review/avatar_pr.py#L128-L129)
[^s8]: [Later fine parts](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/pub_firefighter.py#L331-L364)
[^s9]: [Pub's head is built at 1.25 cm](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L887-L888)

## Related

- relates-to: [Vox Stream rendering and outputs](../systems/avatar-rendering.md)
- relates-to: [Avatar model (glTF rig)](../formats/avatar-model.md)
- relates-to: [Media and asset tools](../technologies/media-tools.md)
- relates-to: [Bevy 0.20.1](../technologies/bevy.md)
