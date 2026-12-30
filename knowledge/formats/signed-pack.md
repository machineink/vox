---
type: Data Format
id: signed-pack
title: Signed pack
description: A signed pack is a postcard manifest plus an Ed25519 signature, listing data files by length and BLAKE3. Hosts are not trusted; the official key signs offline.
tags:
  - data-format
  - packs
  - signing
  - security
generated:
  by: pi-agent/claude-opus-5-6
  at: 2026-12-30T20:30:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L1-L24"
    title: Module rules
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L31-L67"
    title: Caps and signing domain
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L75-L137"
    title: Manifest types
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L144-L160"
    title: Canonical form
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L312-L360"
    title: Signing, verifying, pack id
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L406-L419"
    title: Official key and prefix
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L898-L925"
    title: Whether a pack satisfies a world
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-pack/src/main.rs#L1-L51"
    title: The vox-pack tool
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L40-L61"
    title: Owner decisions
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L173-L215"
    title: Hosting, heads and high-water mark
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L263-L320"
    title: How a world names packs
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L423-L447"
    title: The /packs/ route
  - id: s13
    resource: "https://github.com/machineink/vox/blob/85c0461c31a347cd04ce8e991b215895f04ce3d2/data/packs/vox.signed#L1-L1"
    title: "First bytes of the official base pack: format 1, name vox, version byte 0x0d (13)"
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/packs/vox-textures.signed#L1-L1"
    title: "First bytes of the official texture pack: format 1, name vox-textures, version byte 0x02"
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/sign_official.sh#L1-L13"
    title: Owner-run signing
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L325-L340"
    title: Upload is the owner's step
  - id: s17
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L3-L10"
    title: The design's status line
  - id: s18
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L28-L28"
    title: The official pack on R2
  - id: s19
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L637-L642"
    title: A revoked key is not trusted
  - id: s20
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L3-L4"
    title: Date of the status note
links:
  - rel: relates-to
    to: content-pack-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: official-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: serialization-and-cryptography
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: part-of
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

A signed pack is a set of data files (block definitions, textures, models, sounds, fonts and so on) with a signed manifest. A world names the packs it uses; any host can serve them.[^s1][^s10]

## Layout

The signed file is the manifest's postcard bytes followed by a 64-byte Ed25519 signature over `vox-pack-v1\0` and the body.[^s1][^s2][^s5] Its pack id is BLAKE3 over the whole signed file.[^s5]

| Manifest field | Meaning |
| --- | --- |
| `format` | 1 |
| `name`, `version` | Version only goes up |
| `publisher` | Ed25519 public key |
| `depends` | Name, publisher, minimum version |
| `entries` | `path`, `kind`, `format` tag, `px`, `len`, BLAKE3 `hash`; sorted by path |
| `mirrors` | Hints for where to fetch |

[^s2][^s3]

Kinds are a closed list: blocks, shapes, reactions, materials, texture, prop, model, sound, font, image, data, circuits.[^s3] A decoder accepts only the bytes the encoder would write.[^s4]

## Rules

- Data only: no shaders, WASM or anything that runs. The owner later allowed a `script` kind for server-only Luau; the design says it is not built, and the kind list has none.[^s9][^s3]
- Caps: body 1 MiB, 4,096 entries, one file 256 MiB (128 MiB on wasm), 4 GiB a pack.[^s2]
- `vox` and `vox-*` names belong to the official key, whose public half is compiled in.[^s6]
- A world accepts a newer version at or above its minimum, or only a pinned pack id. A revoked key is refused.[^s7][^s19]
- The server and desktop client remember the highest version accepted, so a host cannot roll them back. The browser relies on the server's list.[^s10]
- A world with no `signed_packs` setting uses `vox` and `vox-textures` when it has them.[^s11]

## Signing and hosting

The official private key stays in a file on the owner's machine; CI only verifies.[^s9][^s15] `vox-pack` builds, lists, verifies and signs. It never uploads: `upload --dry-run` prints the commands.[^s8] The edge Worker serves `/packs/<hash>` and `/packs/heads/<publisher>/<name>`.[^s12]

The committed files are `vox` version 14 and `vox-textures` version 2.[^s13][^s14] The design's status line still says `vox` 5.[^s17] Uploading to R2 is the owner's step.[^s16] A status note from late December 2026 records `vox` 13, the version before, on R2 with the head pointer naming it.[^s18][^s20] No record was found for `vox-textures` 2.[^s16]

This is a different format from [content packs](content-pack-format.md).[^s11]

[^s1]: [Module rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L1-L24)
[^s2]: [Caps and signing domain](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L31-L67)
[^s3]: [Manifest types](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L75-L137)
[^s4]: [Canonical form](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L144-L160)
[^s5]: [Signing, verifying, pack id](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L312-L360)
[^s6]: [Official key and prefix](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L406-L419)
[^s7]: [Whether a pack satisfies a world](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L898-L925)
[^s8]: [The vox-pack tool](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-pack/src/main.rs#L1-L51)
[^s9]: [Owner decisions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L40-L61)
[^s10]: [Hosting, heads and high-water mark](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L173-L215)
[^s11]: [How a world names packs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L263-L320)
[^s12]: [The /packs/ route](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L423-L447)
[^s13]: [First bytes of the official base pack: format 1, name vox, version byte 0x0d (13)](https://github.com/machineink/vox/blob/85c0461c31a347cd04ce8e991b215895f04ce3d2/data/packs/vox.signed#L1-L1)
[^s14]: [First bytes of the official texture pack: format 1, name vox-textures, version byte 0x02](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/packs/vox-textures.signed#L1-L1)
[^s15]: [Owner-run signing](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/sign_official.sh#L1-L13)
[^s16]: [Upload is the owner's step](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L325-L340)
[^s17]: [The design's status line](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L3-L10)
[^s18]: [The official pack on R2](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L28-L28)
[^s19]: [A revoked key is not trusted](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L637-L642)
[^s20]: [Date of the status note](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L3-L4)

## Related

- relates-to: [Content pack](content-pack-format.md)
- supports: [The official pack (vox)](../content/official-pack.md)
- uses: [Serialization and cryptography](../technologies/serialization-and-cryptography.md)
- part-of: [vox-core](../crates/vox-core.md)
