---
type: Playbook
id: author-a-prop
title: Author a prop
description: Write a recipe in source/props, build with vox-props, pass the vox-art checks and look at the thumbnail; the MagicaVoxel importer exists but no tool runs it yet.
tags:
  - playbook
  - props
  - assets
generated:
  by: pi-agent/claude-opus-5-6
  at: 2026-12-30T20:30:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/source/props/README.md
    title: Sources and build command
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L1-L8"
    title: What the build writes
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L86-L100"
    title: Only JSON recipes are read
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/check.rs#L1-L31"
    title: Checks and limits
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/import.rs#L1-L23"
    title: MagicaVoxel import
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L3-L6"
    title: Built and not built
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L201-L222"
    title: The designed checks
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/pack_official.sh#L86-L95"
    title: Props are in the official pack
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L1768-L1788"
    title: Test that the pack matches the tree
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/prop.rs#L170-L179"
    title: Closed behaviour list
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L187-L193"
    title: Which Vox Stream props stay out
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L36-L136"
    title: No behaviour field, and none written
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L292-L295"
    title: vox-forge is not built
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L224-L230"
    title: The designed contact sheet review
  - id: s90
    resource: "https://github.com/machineink/vox/blob/85c0461c31a347cd04ce8e991b215895f04ce3d2/data/wardrobe.json"
    title: What can be held
links:
  - rel: derived-from
    to: props-hybrid-authoring
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: props-closed-behaviours
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: vox-props
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: prop-file
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: publish-the-official-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Steps (recipe lane)

1. Add `source/props/<name>.json`: `{ "def": {...}, "recipe": {...} }`. The def gives `id`, `name`, `tags`, `pivot`, `place`, `collide` and `palette_version`; size and parts come from the recipe. Colours come from `source/props/palette.json`.[^s1][^s2]
2. Do not add behaviours to the source file: it has no field for them, and an unknown field fails the build. `vox-props` writes every prop with none, although the prop format has a closed list: light, seat, door, switch, readable, sound, motion, marker.[^s10][^s12]
3. Build from the repository root:[^s1]

```bash
cargo run -p vox-props -- --source source/props --out data/props
```

4. Fix every error it prints; one failing prop means nothing is written. It writes `catalogue.json`, a `.voxp` blob and a `.png` thumbnail per prop.[^s2]
5. Look at the thumbnail, then run `cargo test -p vox-props`, which fails when `data/props` is out of step.[^s1]
6. `data/props` is in the signed official pack, so the owner must sign it again.[^s8][^s9]

# What not to add

Keep politically specific props out of the shared prop library.[^s11] The placards, vote cards and similar props Vox Stream had were removed on 2026-12-30 with the characters who used them. A picket sign is still in the wardrobe.[^s90]

# Checks

At most 64 voxels a side, 20,000 voxels, 24 colours and 4 lights; floating parts, pivot and footprint are errors, thin walls are checked too.[^s4][^s7] The designed triangle budget, silhouette and proportion checks are not in the checker.[^s4][^s7] A person judges those.

# MagicaVoxel lane

`vox-art` can import a `.vox` model and snap its colours to the palette, refusing colours too far off.[^s5] `vox-props` reads only JSON recipes, so there is no command for this lane yet.[^s3] The `vox-forge` contact sheet review in the design is not built either.[^s13][^s14]

# What works in a world

Placing, collision, light and motion are built. The design note says the other behaviours are not.[^s6] A prop built by this recipe lane has no behaviour, so it gives no light and does not move.[^s12]

[^s1]: [Sources and build command](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/source/props/README.md)
[^s2]: [What the build writes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L1-L8)
[^s3]: [Only JSON recipes are read](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L86-L100)
[^s4]: [Checks and limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/check.rs#L1-L31)
[^s5]: [MagicaVoxel import](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/import.rs#L1-L23)
[^s6]: [Built and not built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L3-L6)
[^s7]: [The designed checks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L201-L222)
[^s8]: [Props are in the official pack](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/pack_official.sh#L86-L95)
[^s9]: [Test that the pack matches the tree](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L1768-L1788)
[^s10]: [Closed behaviour list](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/prop.rs#L170-L179)
[^s11]: [Which Vox Stream props stay out](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L187-L193)
[^s12]: [No behaviour field, and none written](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L36-L136)
[^s13]: [vox-forge is not built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L292-L295)
[^s14]: [The designed contact sheet review](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L224-L230)
[^s90]: [What can be held](https://github.com/machineink/vox/blob/85c0461c31a347cd04ce8e991b215895f04ce3d2/data/wardrobe.json)

## Related

- implements: [Props come from recipes and MagicaVoxel files](../decisions/props-hybrid-authoring.md)
- implements: [Prop behaviours are a closed list](../decisions/props-closed-behaviours.md)
- relates-to: [vox-props](../programs/vox-props.md)
- relates-to: [Prop file (VOXP) and prop definition](../formats/prop-file.md)
- relates-to: [Publish the official pack](publish-the-official-pack.md)
