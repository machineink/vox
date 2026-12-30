---
type: Technology
id: media-tools
title: Media and asset tools
description: Asset work uses Python scripts with numpy and Pillow, KTX tools for texture arrays, three.js with Playwright for review renders, and optional ffmpeg in Vox Stream.
tags:
  - technology
  - assets
  - media
  - tooling
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L1-L19"
    title: Character builder
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_blocks.py#L1-L22"
    title: Block tiles
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_materials.py#L847-L876"
    title: Texture packs and tools
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/pack_materials.sh#L1-L17"
    title: Laying out the textures pack
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/review/render_sheet.mjs#L1-L12"
    title: Avatar review sheet
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/control.rs#L594-L620"
    title: ffmpeg check
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml#L25-L29"
    title: Image and font libraries
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L199-L210"
    title: Asset checks in CI
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/output/cards.rs#L1-L7"
    title: Text on shorts and strips
links:
  - rel: relates-to
    to: add-an-avatar
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: author-a-prop
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: avatar-model
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: block-catalogue-and-resource-packs
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-props
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Asset builders

The builders in `tools/assets/` are Python. `build_animals.py` starts from a shared rig and writes a `.glb` and a MagicaVoxel `.vox` for each animal; `build_blocks.py` draws tiling textures from noise, with nothing copied from a game or photo.[^s1][^s2] No Blender step was found: the models come from these scripts.[^s1]

Block materials are packed as KTX2 array textures in three formats (BC, ASTC, raw) and four sizes (1024 to 128 px). The script needs three external tools, `ctt`, `b3sum` and `ktx` (or the `CTT`, `B3SUM`, `KTX` variables).[^s3] `pack_materials.sh` lays them out as the textures pack, unsigned.[^s4]

# Review renders

`tools/review/render_sheet.mjs` draws an avatar's poses with three.js in headless Chromium on SwiftShader, so it needs no GPU.[^s5]

# Vox Stream

ffmpeg is external and optional: it saves shorts as videos, and the setup page says when it is missing.[^s6] Frames are JPEG in memory, strips are PNG, and text is drawn with `ab_glyph`.[^s7][^s9]

# Checks

CI runs the material tests and data check and the animal rig tests, with numpy and Pillow.[^s8]

[^s1]: [Character builder](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_animals.py#L1-L19)
[^s2]: [Block tiles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_blocks.py#L1-L22)
[^s3]: [Texture packs and tools](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_materials.py#L847-L876)
[^s4]: [Laying out the textures pack](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/pack_materials.sh#L1-L17)
[^s5]: [Avatar review sheet](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/review/render_sheet.mjs#L1-L12)
[^s6]: [ffmpeg check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/control.rs#L594-L620)
[^s7]: [Image and font libraries](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/Cargo.toml#L25-L29)
[^s8]: [Asset checks in CI](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L199-L210)
[^s9]: [Text on shorts and strips](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/output/cards.rs#L1-L7)

## Related

- relates-to: [Add an avatar](../playbooks/add-an-avatar.md)
- relates-to: [Author a prop](../playbooks/author-a-prop.md)
- relates-to: [Avatar model (glTF rig)](../formats/avatar-model.md)
- relates-to: [Photo-textured blocks and signed resource packs](../decisions/block-catalogue-and-resource-packs.md)
- relates-to: [vox-props](../programs/vox-props.md)
