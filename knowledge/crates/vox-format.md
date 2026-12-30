---
type: Crate
id: vox-format
title: vox-format
description: "How a Vox world is stored: zone and region blobs, the blob store and week of snapshots, world folders, templates, prop blobs, and the checked unpacking of pack zips."
tags:
  - crate
  - storage
  - world-format
  - snapshots
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/lib.rs#L1-L41"
    title: Module list
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/Cargo.toml
    title: Dependencies
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/pack.rs#L1-L14"
    title: Pack zip reader
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/zone.rs#L33-L40"
    title: Untrusted input rules
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/oxen.rs#L1-L12"
    title: The Oxen store
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L89-L96"
    title: Who uses it
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/Cargo.toml#L7-L9"
    title: The converter uses it
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/Cargo.toml#L7-L9"
    title: The prop builder uses it
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/region.rs#L1-L18"
    title: A region blob lists zone hashes
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/template.rs#L1-L5"
    title: Template folders
links:
  - rel: depends-on
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-art
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-dist
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: world-snapshot
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: world-folder
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: prop-file
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: content-pack-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

`vox-format` is how a world is stored and sent. It has no rendering, so the world server, the clients and the tools share it.[^s1][^s2]

| Module | Holds |
| --- | --- |
| `zone`, `region` | Content-addressed blobs: a zone's blocks, entities and light, compressed; a region's list of zone hashes |
| `store` | The blob store and snapshot manifests |
| `oxen` | An Oxen repository as the store (native only) |
| `level` | A world as a folder (`world.ron` plus zone blobs) |
| `template` | A generator's template as a folder |
| `prop` | A prop blob (`VOXP`) and the prop catalogue |
| `script` | A script's source as a checked, content-addressed blob |
| `pack` | A pack zip, unpacked only if it passes every rule (native only) |

[^s1][^s3][^s4][^s9][^s10]

## Rules

- Readers treat every blob as untrusted: sizes are checked before allocation, decompression stops at a cap, and records go through bounds-checked decoders.[^s4]
- Decoding uses the pure Rust `ruzstd`, so it works in the browser. Encoding uses the C `zstd` library and is not built for wasm.[^s2]
- The Oxen store runs the `oxen` command line rather than linking the library.[^s5]

## Dependencies and users

It uses [vox-core](vox-core.md), [vox-art](vox-art.md) and, natively, [vox-dist](vox-dist.md) for pack checks.[^s2] The world server and host, the directory, the launcher, the converter, the prop builder and [vox-world](vox-world.md) use it.[^s6][^s7][^s8]

See [snapshots](../formats/world-snapshot.md), [world folders](../formats/world-folder.md) and [prop files](../formats/prop-file.md).[^s1]

[^s1]: [Module list](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/lib.rs#L1-L41)
[^s2]: [Dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/Cargo.toml)
[^s3]: [Pack zip reader](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/pack.rs#L1-L14)
[^s4]: [Untrusted input rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/zone.rs#L33-L40)
[^s5]: [The Oxen store](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/oxen.rs#L1-L12)
[^s6]: [Who uses it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L89-L96)
[^s7]: [The converter uses it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/Cargo.toml#L7-L9)
[^s8]: [The prop builder uses it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-props/Cargo.toml#L7-L9)
[^s9]: [A region blob lists zone hashes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/region.rs#L1-L18)
[^s10]: [Template folders](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/template.rs#L1-L5)

## Related

- depends-on: [vox-core](vox-core.md)
- depends-on: [vox-art](vox-art.md)
- depends-on: [vox-dist](vox-dist.md)
- supports: [World snapshot (regions and zones)](../formats/world-snapshot.md)
- supports: [World folder (world.ron)](../formats/world-folder.md)
- supports: [Prop file (VOXP) and prop definition](../formats/prop-file.md)
- supports: [Content pack](../formats/content-pack-format.md)
- part-of: [Vox](../project/vox.md)
