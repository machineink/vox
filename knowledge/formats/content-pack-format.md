---
type: Data Format
id: content-pack-format
title: Content pack
description: "A pack a world can require: blocks, props, Luau scripts and triggers, named by the BLAKE3 of pack.json, approved by a moderator. Block ids get ranges that are never reused."
tags:
  - data-format
  - packs
  - blocks
  - scripting
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/content-packs.md#L16-L53"
    title: What a pack may hold and its names
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/content-packs.md#L54-L86"
    title: Block id ranges
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/pack.rs#L1-L65"
    title: Id and name rules in code
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/pack.rs#L29-L63"
    title: Zip limits
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/pack.rs#L1-L14"
    title: Zip reader
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/pack.rs#L1-L38"
    title: pack.json schemas and parts
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/content-packs.md#L227-L272"
    title: Registry and approval
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0022-one-pack-format-world-and-look-parts.md#L38-L67"
    title: World parts and look parts
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L488-L496"
    title: Not with signed block packs
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/packs.rs#L1-L14"
    title: The server's loading
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0022-one-pack-format-world-and-look-parts.md#L119-L141"
    title: Not built
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/source/packs/crate-counter/README.md#L1-L7"
    title: Example pack
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/content-packs.md#L273-L306"
    title: Untrusted zips and limits
links:
  - rel: derived-from
    to: content-packs
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: adr-0022-one-pack-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: signed-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: content-pack-delivery
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: prop-file
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: supports
    to: scripting
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

A content pack is a zip holding `pack.json` and the files it lists. The pack is named by the BLAKE3 of `pack.json`, which pins every other file by SHA-256 and size.[^s5][^s6]

| Content | Files |
| --- | --- |
| Blocks | `blocks.json`, `blocks/tiles/<name>.png`, optional `.height.png` and `.glow.png` |
| Props | `props/catalogue.json`, `props/palette.json`, `props/<hash>.voxp` and `.png` |
| Scripts | `scripts/<name>.luau`, run only by the world server |
| Triggers | `triggers.json` |

[^s1]

`pack.json` schema 2 has no `kind`: folders decide the rules. These are the world parts. Look parts under `look/` change only appearance and a world never requires them. Schema 1 is still read.[^s6][^s8]

## Names and ids

- A pack id is `a-z`, `0-9`, `-`, 3 to 32 characters. A block is `<pack>:<name>`.[^s1][^s3]
- The base owns ids 1 to 2047. Each pack a world has ever required gets 255 ids from `2048 + 255k`, at most 64 ranges, never reused.[^s2][^s3]
- A new version may only append blocks. A removed pack keeps its range.[^s2]

## Limits

Zip 16 MiB, 64 MiB unpacked, 1,024 entries, ratio at most 100 to 1; `pack.json` 64 KiB; 255 blocks; 256 props; 32 scripts of 64 KiB; tiles 128 px.[^s4][^s13] Unknown files, links and repeated names are refused.[^s5][^s13]

## Approval and use

Approval is per hash, by a moderator. Public worlds may require only approved packs.[^s7] A world that lacks or cannot check a required pack does not start.[^s10] A world cannot use content packs together with signed packs that add blocks.[^s9]

`source/packs/crate-counter` is the worked example of a pack with a script (see [scripting](../game/scripting.md)).[^s12]

## Not built

The built-in wardrobe as an official pack, and several follow-ups listed in ADR 0022.[^s11] See [signed packs](signed-pack.md) for the other pack format.[^s9]

[^s1]: [What a pack may hold and its names](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/content-packs.md#L16-L53)
[^s2]: [Block id ranges](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/content-packs.md#L54-L86)
[^s3]: [Id and name rules in code](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/pack.rs#L1-L65)
[^s4]: [Zip limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/pack.rs#L29-L63)
[^s5]: [Zip reader](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/pack.rs#L1-L14)
[^s6]: [pack.json schemas and parts](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/pack.rs#L1-L38)
[^s7]: [Registry and approval](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/content-packs.md#L227-L272)
[^s8]: [World parts and look parts](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0022-one-pack-format-world-and-look-parts.md#L38-L67)
[^s9]: [Not with signed block packs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L488-L496)
[^s10]: [The server's loading](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/packs.rs#L1-L14)
[^s11]: [Not built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0022-one-pack-format-world-and-look-parts.md#L119-L141)
[^s12]: [Example pack](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/source/packs/crate-counter/README.md#L1-L7)
[^s13]: [Untrusted zips and limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/content-packs.md#L273-L306)

## Related

- implements: [Content packs use id ranges that are never reused](../decisions/content-packs.md)
- implements: [ADR 0022: One pack format](../decisions/adr-0022-one-pack-format.md)
- relates-to: [Signed pack](signed-pack.md)
- supports: [Pack delivery](../systems/content-pack-delivery.md)
- uses: [Prop file (VOXP) and prop definition](prop-file.md)
- supports: [Scripting (Luau triggers)](../game/scripting.md)
