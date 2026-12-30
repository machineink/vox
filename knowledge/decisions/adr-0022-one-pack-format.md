---
type: Decision
id: adr-0022-one-pack-format
title: "ADR 0022: One pack format"
description: "pack.json schema 2 drops the pack kind: folders decide whether a file changes the world's rules or only looks. Built with protocol 21, except moving the built-in wardrobe into an official pack."
tags:
  - decision
  - packs
  - wardrobe
  - moderation
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0022-one-pack-format-world-and-look-parts.md
    title: ADR 0022
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/pack.rs#L1-L23"
    title: The pack rules for both schemas
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L71-L100"
    title: The server-built look in protocol 21
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L69-L77"
    title: What others are shown of a player
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/packs.rs#L165-L275"
    title: Look parts, collections and rejected items
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/collections.rs#L1-L10"
    title: Collections in the launcher
  - id: s7
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/source/packs/vox-christmas/pack.json
    title: The first schema 2 pack
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/README.md#L30"
    title: The decisions index
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/look.rs#L1-L16"
    title: The checks on look files
links:
  - rel: relates-to
    to: content-pack-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: signed-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: gear-and-wardrobe
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: content-pack-delivery
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-dist
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Decision

- `pack.json` schema 2 has no `kind`. The folder decides the rules. Schema 1 stays readable.[^s1]
- **World parts** (blocks, props, scripts, triggers) need moderator approval, may be required by a world, and a client without them cannot join.[^s1]
- **Look parts** (`look/`: tiles, ambience, fonts, wardrobe, emotes, characters) are never required. A player sees another's item or character only with the part installed, otherwise the default. Emotes are streamed, so everyone sees them. A moderator approves any pack with emotes, characters or wardrobe items; tiles, ambience and fonts need no review because they can only be sideloaded.[^s1]
- Worn ids are bound to an approved pack hash, and the server, not the client, says how each player looks.[^s1]
- The launcher's Packs becomes Collections, with a Wardrobe page.[^s1]

# Why

There were three pack systems with no shared pipeline, and the wardrobe was outside all of them. Other players could not see your hat.[^s1]

# Alternatives

A third `cosmetic` kind (a themed pack with one block would split in two), folding everything into resource packs (loosens world rules), merging all pipelines at once, and recoloured body textures were rejected.[^s1]

# Today

Built:

- Schema 2 reading and look checks.[^s2][^s9]
- From protocol 21 the world sends a look made from the verified sign-in or ticket. A guest gets only the model they asked for.[^s3][^s4]
- The directory records look parts, lists approved ones at `/api/collections` and strips a rejected pack's items from accounts.[^s5]
- Collections in the launcher.[^s6]
- `vox-christmas`, a schema 2 pack in `source/packs`.[^s7]

Not built, per the record: the built-in wardrobe as an official pack `vox-wardrobe` (pack items do not use the built-in head fit), and pack emotes for web players. It also says `vox-christmas` was unsigned and unapproved; its state on the live directory was not checked here.[^s1]

The record lists open follow-ups from review, not rechecked here: a rejected collection stays installed, updating one leaves worn items naming the old hash, and remote players' pack characters use the default head fit.[^s1]

The decisions index still calls this record "proposed"; the record itself says accepted and built.[^s1][^s8]

[^s1]: [ADR 0022](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0022-one-pack-format-world-and-look-parts.md)
[^s2]: [The pack rules for both schemas](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/pack.rs#L1-L23)
[^s3]: [The server-built look in protocol 21](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L71-L100)
[^s4]: [What others are shown of a player](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L69-L77)
[^s5]: [Look parts, collections and rejected items](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/packs.rs#L165-L275)
[^s6]: [Collections in the launcher](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/collections.rs#L1-L10)
[^s7]: [The first schema 2 pack](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/source/packs/vox-christmas/pack.json)
[^s8]: [The decisions index](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/README.md#L30)
[^s9]: [The checks on look files](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/look.rs#L1-L16)

## Related

- relates-to: [Content pack](../formats/content-pack-format.md)
- relates-to: [Signed pack](../formats/signed-pack.md)
- relates-to: [Gear and wardrobe](../game/gear-and-wardrobe.md)
- relates-to: [Pack delivery](../systems/content-pack-delivery.md)
- relates-to: [vox-dist](../crates/vox-dist.md)
