---
type: Decision
id: props-hybrid-authoring
title: Props come from recipes and MagicaVoxel files
description: "Prop art has two routes into one library: recipes that Rust expands, and hand-made MagicaVoxel files. Recipes are wired up; the .vox importer exists but the prop build does not use it."
tags:
  - props
  - art
  - authoring
  - magicavoxel
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L139-L193"
    title: The two lanes
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/props-hybrid-authoring.md
    title: "Old note: the owner's choice and reasons"
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/import.rs#L1-L20"
    title: The .vox importer and its palette limit
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L1-L18"
    title: The prop build reads recipes
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/source/props/README.md
    title: The sources of the accepted props
  - id: s6
    resource: https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/source/vox/props
    title: MagicaVoxel sources of the Vox Stream props
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/lib.rs#L17"
    title: Where the importer module is declared
links:
  - rel: relates-to
    to: props-are-a-third-kind
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: amends
  - rel: relates-to
    to: vox-props
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-art
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: author-a-prop
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Decision

The owner chose "hybrid" on 2026-11-26.[^s2] Most props are recipes: data that Rust code in `vox-art` turns into voxels, the same on native and wasm. What a recipe cannot express comes in as a MagicaVoxel `.vox` file. Both routes end as a voxel grid plus a definition and pass the same checks.[^s1][^s2]

# Why

The Vox Stream props already had `.vox` sources, so importing them would fill the library early. Recipes let a language model and the browser make art without running code.[^s2]

# Alternatives

Recipes only (most reproducible, most limiting), or hand-made first with recipes later.[^s2]

# Today

- `vox-props` builds `data/props/` from recipes in `source/props/`. A prop that fails a check stops the build.[^s4]
- `vox-art` has the importer. It snaps each colour to the project palette and refuses the file if a colour is too far (squared RGB distance over 48 squared, the owner's limit of 2026-11-27).[^s3]
- `vox-props` does not call it, a search found no other crate that does, and no accepted prop comes from a `.vox` file.[^s4][^s5][^s7]
- `source/props/README.md` says `source/vox/props/` does not exist. It does, and holds Vox Stream's prop sources.[^s5][^s6]

The export and touch-up loop in the design (recipe to `.vox`, fix by hand, re-import) is a plan.[^s1]

[^s1]: [The two lanes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/props.md#L139-L193)
[^s2]: [Old note: the owner's choice and reasons](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/props-hybrid-authoring.md)
[^s3]: [The .vox importer and its palette limit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/import.rs#L1-L20)
[^s4]: [The prop build reads recipes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L1-L18)
[^s5]: [The sources of the accepted props](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/source/props/README.md)
[^s6]: [MagicaVoxel sources of the Vox Stream props](https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/source/vox/props)
[^s7]: [Where the importer module is declared](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-art/src/lib.rs#L17)

## Related

- amends: [Props are a third kind of thing](props-are-a-third-kind.md)
- relates-to: [vox-props](../programs/vox-props.md)
- relates-to: [vox-art](../crates/vox-art.md)
- relates-to: [Author a prop](../playbooks/author-a-prop.md)
