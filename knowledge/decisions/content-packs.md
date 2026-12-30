---
type: Decision
id: content-packs
title: Content packs use id ranges that are never reused
description: A world can require content packs (blocks, props, server-run scripts). Each pack gets a 255-id block range that the world never reuses. Built; the pack format is now extended by ADR 0022.
tags:
  - content-packs
  - blocks
  - mods
  - protocol
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/content-packs.md#L1-L85"
    title: "Content packs design: contents, names and ids"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/pack.rs#L1-L38"
    title: The id ranges in code
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L160-L160"
    title: Most packs a world may require
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/packs.rs#L1-L40"
    title: The directory's pack registry and gate
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L488-L496"
    title: Content packs cannot join signed block packs
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/content-packs.md#L106-L118"
    title: Start-up cases and --drop-pack
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0022-one-pack-format-world-and-look-parts.md#L40-L86"
    title: ADR 0022 decision
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/content-packs.md
    title: "Old note: decisions and known gaps"
links:
  - rel: relates-to
    to: content-pack-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: content-pack-delivery
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0022-one-pack-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0003-lua-triggers
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: block-catalogue-and-resource-packs
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

A world can require content packs. A player needs every required pack to join. A pack may hold blocks, props, Luau scripts and triggers. Scripts run only on the world server. Shaders, native code and biomes were left out.[^s1]

Every pack a world has ever required gets its own block id range, saved in the world and never reused.[^s1][^s2]

| Ids | Owner |
| --- | --- |
| 0 | Air[^s2] |
| 1 to 2047 | The base palette, including shape variants[^s2] |
| 2048 + 255 x k | Pack range k, 255 ids, at most 64 ranges per world[^s2] |

A world requires at most 16 packs at once.[^s3] A new version of a pack may only append blocks. Removing a pack keeps its range. `--drop-pack` turns a removed range's cells to air, after a snapshot.[^s1][^s6]

# Why

Saved chunks and edit logs store ids. Because ranges never move, adding, removing or re-adding a pack rewrites no saved block.[^s1][^s6]

# Alternatives

A global id registry (worlds run offline and every upload would have to ask it), sorting by pack id (a new pack would shift later ids), per-chunk name tables, and hashing names to ids.[^s1]

# Today

Uploads go to the directory. A pack is pending until a moderator approves its hash. A public world may require only approved packs.[^s4] A world cannot use content packs together with signed packs that add blocks; it refuses to start.[^s5]

[ADR 0022](adr-0022-one-pack-format.md) extends the format: `pack.json` schema 2 drops `kind`, and packs may also carry look parts. The id and approval rules for world parts stay.[^s7]

An old note lists open gaps: pack blobs grow the directory database with no global cap, and a crash during `--drop-pack` can leave a newer snapshot that still holds the dropped blocks.[^s8]

[^s1]: [Content packs design: contents, names and ids](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/content-packs.md#L1-L85)
[^s2]: [The id ranges in code](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/pack.rs#L1-L38)
[^s3]: [Most packs a world may require](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L160-L160)
[^s4]: [The directory's pack registry and gate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/packs.rs#L1-L40)
[^s5]: [Content packs cannot join signed block packs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L488-L496)
[^s6]: [Start-up cases and --drop-pack](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/content-packs.md#L106-L118)
[^s7]: [ADR 0022 decision](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0022-one-pack-format-world-and-look-parts.md#L40-L86)
[^s8]: [Old note: decisions and known gaps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/content-packs.md)

## Related

- relates-to: [Content pack](../formats/content-pack-format.md)
- relates-to: [Pack delivery](../systems/content-pack-delivery.md)
- relates-to: [ADR 0022: One pack format](adr-0022-one-pack-format.md)
- relates-to: [ADR 0003: Luau triggers run by the world server](adr-0003-lua-triggers.md)
- relates-to: [Photo-textured blocks and signed resource packs](block-catalogue-and-resource-packs.md)
