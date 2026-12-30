---
type: Program
id: vox-props
title: vox-props
description: "A build tool that turns the prop recipes in source/props into the accepted props in data/props: VOXP blobs, a catalogue, a palette and thumbnails."
tags:
  - tools
  - props
  - assets
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L1-L16"
    title: What it builds
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/main.rs
    title: The command line
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L76-L194"
    title: Checks, outputs and stale file removal
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/source/props/README.md
    title: Source files and the rebuild command
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/Cargo.toml
    title: Dependencies
links:
  - rel: depends-on
    to: vox-art
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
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
  - rel: part-of
    to: props
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: author-a-prop
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is for

`vox-props` builds the accepted props. The source folder holds `palette.json` and one `<name>.json` per prop, made of a `def` and a `recipe`. The recipe becomes voxels, with its scale, size and parts. The `def` holds what a recipe cannot say: id, name, tags, pivot, placement, collision and palette version.[^s1][^s4]

```sh
cargo run -p vox-props -- --source source/props --out data/props
```

Those two paths are the defaults.[^s2][^s4]

# Output

For each prop it writes `<hash>.voxp` and a `<hash>.png` thumbnail, plus `catalogue.json` and `palette.json` (the palette of each version the props use). This is the folder `vox-server --props` reads. The same sources give the same bytes.[^s1]

# Rules

- A prop that fails any check is refused and nothing is written. Warnings are printed and do not stop it.[^s2][^s3]
- A recipe must be prop or fine scale, not world scale.[^s3]
- Two props may not share an id, and a `def`'s palette version must match the source palette's.[^s3]
- A rebuild removes blobs and thumbnails whose hash left the catalogue. Other files stay.[^s3]
- `cargo test -p vox-props` fails when `data/props` is out of step with the sources.[^s4]

It depends on `vox-art` and `vox-format`.[^s5] The sources today are recipes only; there are no `.vox` files among them.[^s4]

[^s1]: [What it builds](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L1-L16)
[^s2]: [The command line](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/main.rs)
[^s3]: [Checks, outputs and stale file removal](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/src/lib.rs#L76-L194)
[^s4]: [Source files and the rebuild command](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/source/props/README.md)
[^s5]: [Dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/Cargo.toml)

## Related

- depends-on: [vox-art](../crates/vox-art.md)
- depends-on: [vox-format](../crates/vox-format.md)
- uses: [Prop file (VOXP) and prop definition](../formats/prop-file.md)
- uses: [Props catalogue](../content/prop-catalogue.md)
- part-of: [Props](../game/props.md)
- supports: [Author a prop](../playbooks/author-a-prop.md)
