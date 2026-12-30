---
type: Data Format
id: avatar-model
title: Avatar model (glTF rig)
description: An avatar is a binary glTF of rigid voxel parts on one shared node rig, with swappable face and prop nodes and shared animation clips. No skinning and no blendshapes.
tags:
  - data-format
  - avatar
  - gltf
  - rig
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/look.rs#L32-L46"
    title: The rig's joints
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/look.rs#L66-L112"
    title: Caps for pack GLBs
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/look.rs#L377-L400"
    title: "Pack characters: opaque, no clips"
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L17-L27"
    title: Voxel size, face parts and joints
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/character/face.rs#L525-L540"
    title: Face parts shown by scale
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/review/avatar_pr.py#L22-L26"
    title: Shared clip count
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/review/avatar_pr.py#L86-L132"
    title: What a complete avatar needs
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/avatar-workflow.md#L18-L40"
    title: How an avatar is made
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/models/blue.glb#L1-L1"
    title: "An example model: the JSON chunk with its nodes, materials and clips"
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/asset-pipeline.md#L60-L60"
    title: The older note on the pipeline
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0022-one-pack-format-world-and-look-parts.md#L60-L96"
    title: Pack characters
  - id: s12
    resource: https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/models
    title: The committed models
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/review/avatar_pr.py#L270-L283"
    title: The audit lets the cast skip face clips
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/avatar-workflow.md#L35-L36"
    title: Original designs only
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L93-L93"
    title: Finer parts
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/fluid.rs#L1-L25"
    title: The fluid material
  - id: s17
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L887-L889"
    title: Pub's finer head
  - id: s18
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L14-L17"
    title: Rigid parts with no skins
  - id: s19
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/review/avatar_pr.py#L54-L70"
    title: Prop nodes and the clips that show them
  - id: s20
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_outfits.py#L156-L157"
    title: VoxelTranslucent blends
links:
  - rel: supports
    to: avatar-rendering
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: add-an-avatar
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: character-catalogue
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: no-real-likenesses
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

A character is a `.glb` file (binary glTF 2) in `assets/models/`, built from voxel blocks. Each moving part is its own node; the files have no skins and no morph targets (blendshapes).[^s4][^s9][^s12][^s18]

## The rig

The joints are `Rig`, `Hips`, `Head`, `UpperArm_L`, `LowerArm_L`, `UpperArm_R`, `LowerArm_R`, `UpperLeg_L`, `LowerLeg_L`, `UpperLeg_R` and `LowerLeg_R`, under a `Character` root.[^s1][^s9] Voxels are 5 cm, though a part may be finer: the Brain's head and shirt and Pub's head use 1.25 cm.[^s4][^s15][^s17]

## Faces, props and clips

- 23 face nodes (`eyes_*`, `brows_*`, `mouth_*`). One of each group shows; the app sets the others to scale 0.[^s4][^s5]
- Props are `prop_*` nodes, shown by the clips that use them.[^s7][^s19]
- The shared set is 124 clips (100 body, 24 face). A new avatar needs all of them plus 1 to 25 of its own. The human cast models carry the body clips but not the face clips.[^s6][^s7][^s13]
- Materials are named `Voxel`, `VoxelTranslucent` (it blends) and, for a model's fluid, `VoxelFluid`.[^s9][^s16][^s20]

## What a new built-in avatar needs

The model (under 8 MB), its source `source/vox/characters/<id>.vox`, a portrait, two review sheets, entries in `data/characters.json`, `data/head_fit.json` and `data/surfaces.json`, and a row in the manual. `tools/review/avatar_pr.py check <id>` checks this. Build it with `tools/assets/build_animals.py`.[^s7][^s8] Designs must be original (see [the constraint](../constraints/no-real-likenesses.md)).[^s14] See [add an avatar](../playbooks/add-an-avatar.md).[^s8]

## Pack characters

A character in a [pack](content-pack-format.md) is held to: 8 MiB, 100,000 triangles, 512 nodes, 128 joints, 1024 px textures, height 0.2 to 4 m.[^s2] It must be opaque and hold no animation clips.[^s3][^s11] The built-in rig models have a blending material and clips, so they would not pass as they are.[^s9][^s12][^s3]

Animals that walk in worlds use separate fauna rigs, not this one.[^s10]

[^s1]: [The rig's joints](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/look.rs#L32-L46)
[^s2]: [Caps for pack GLBs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/look.rs#L66-L112)
[^s3]: [Pack characters: opaque, no clips](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/look.rs#L377-L400)
[^s4]: [Voxel size, face parts and joints](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L17-L27)
[^s5]: [Face parts shown by scale](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/character/face.rs#L525-L540)
[^s6]: [Shared clip count](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/review/avatar_pr.py#L22-L26)
[^s7]: [What a complete avatar needs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/review/avatar_pr.py#L86-L132)
[^s8]: [How an avatar is made](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/avatar-workflow.md#L18-L40)
[^s9]: [An example model: the JSON chunk with its nodes, materials and clips](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/models/blue.glb#L1-L1)
[^s10]: [The older note on the pipeline](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/asset-pipeline.md#L60-L60)
[^s11]: [Pack characters](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0022-one-pack-format-world-and-look-parts.md#L60-L96)
[^s12]: [The committed models](https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/models)
[^s13]: [The audit lets the cast skip face clips](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/review/avatar_pr.py#L270-L283)
[^s14]: [Original designs only](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/avatar-workflow.md#L35-L36)
[^s15]: [Finer parts](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L93-L93)
[^s16]: [The fluid material](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/fluid.rs#L1-L25)
[^s17]: [Pub's finer head](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L887-L889)
[^s18]: [Rigid parts with no skins](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L14-L17)
[^s19]: [Prop nodes and the clips that show them](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/review/avatar_pr.py#L54-L70)
[^s20]: [VoxelTranslucent blends](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_outfits.py#L156-L157)

## Related

- supports: [Vox Stream rendering and outputs](../systems/avatar-rendering.md)
- supports: [Add an avatar](../playbooks/add-an-avatar.md)
- relates-to: [Characters](../content/character-catalogue.md)
- relates-to: [No likenesses of real people, no trademarked characters](../constraints/no-real-likenesses.md)
