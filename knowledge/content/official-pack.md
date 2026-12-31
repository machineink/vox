---
type: Pack
id: official-pack
title: The official pack (vox)
description: "The signed pack named vox, version 15: models, block textures for the browser, game data, props, fonts and sounds. The owner signs it offline; its id is pinned in the client."
tags:
  - packs
  - assets
  - signing
  - release
generated:
  by: pi-agent/claude-opus-5-6
  at: 2026-12-31T12:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/e2b0a1a96869e711dd188946da821780d45f7ebd/data/packs/vox.signed
    title: The signed manifest
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/pack_official.sh#L1-L24"
    title: What the pack holds and leaves out
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/pack_official.sh#L76-L105"
    title: The folders and files packed
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/sign_official.sh
    title: How the owner signs it
  - id: s5
    resource: "https://github.com/machineink/vox/blob/e2b0a1a96869e711dd188946da821780d45f7ebd/bins/vox-client/src/lib.rs#L1122-L1126"
    title: The pinned pack id
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L40-L58"
    title: Signing and pinning rules
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md#L40-L45"
    title: Version 13 in release 0.9.0
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L325-L342"
    title: Where packs are served and how they are uploaded
  - id: s9
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/packs/vox-textures.signed
    title: The block texture pack
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L1-L6"
    title: The design note's version numbers
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L28-L28"
    title: The official pack on R2
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L113-L131"
    title: What the manifest lists and how it is signed
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L175-L182"
    title: Files are stored and fetched by hash
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L3-L3"
    title: The date of the status note
links:
  - rel: depends-on
    to: signed-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: relates-to
    to: content-pack-delivery
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: publish-the-official-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: block-catalogue
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

The official base pack, name `vox`, version 15. It was signed on 2026-12-31 with all characters on the humanoid rig. Version 14 was signed and never uploaded.[^s1] Its id is the BLAKE3 of the signed file:

`d09aa678dccf7f5c417b85ed440f93cc9aff16f415992388d86bcbfc2b6028a2`[^s5]

The signed file is a manifest listing each file's path, kind, size and hash, followed by the signature. The files themselves are fetched by hash.[^s1][^s12][^s13]

# What it holds

| Pack path | From |
| --- | --- |
| `models/` | `assets/models/*.glb` |
| `blocks/tiles/`, `blocks/materials/` | block textures, mainly for the browser |
| `data/*.json`, `data/props/` | game data and accepted props |
| `props/` | `assets/props/` |
| `fonts/` (lower-cased), `sounds/` | fonts, ambience and six effects |

[^s2][^s3]

Not in it: `data/levels`, `assets/sets`, and, by the folder list, `data/worlds` and the item models in `data/items`.[^s2][^s3] The full-size block textures are a second pack, `data/packs/vox-textures.signed`.[^s9]

# Signing

The official key lives outside the repository on the owner's machine, never in CI.[^s6] `tools/assets/sign_official.sh --key <file>` builds, signs, verifies, copies the result to `data/packs/vox.signed` and writes the new id into the client. It uploads nothing.[^s4]

The owner uploads with the commands `vox-pack upload --dry-run` prints. Players fetch from `https://vox.fail/packs/`.[^s8] A status note from late December 2026 records version 13, the one before, on R2 with the head pointer naming it.[^s7][^s11][^s14] Version 14 had not been uploaded when this was written.

Any change to a packed file needs a new signed version before the pack matches the repository.[^s2][^s4][^s12] The design note's "version 5" is out of date.[^s1][^s7][^s10]

[^s1]: [The signed manifest](https://github.com/machineink/vox/blob/e2b0a1a96869e711dd188946da821780d45f7ebd/data/packs/vox.signed)
[^s2]: [What the pack holds and leaves out](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/pack_official.sh#L1-L24)
[^s3]: [The folders and files packed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/pack_official.sh#L76-L105)
[^s4]: [How the owner signs it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/sign_official.sh)
[^s5]: [The pinned pack id](https://github.com/machineink/vox/blob/e2b0a1a96869e711dd188946da821780d45f7ebd/bins/vox-client/src/lib.rs#L1122-L1126)
[^s6]: [Signing and pinning rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L40-L58)
[^s7]: [Version 13 in release 0.9.0](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md#L40-L45)
[^s8]: [Where packs are served and how they are uploaded](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L325-L342)
[^s9]: [The block texture pack](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/packs/vox-textures.signed)
[^s10]: [The design note's version numbers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L1-L6)
[^s11]: [The official pack on R2](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L28-L28)
[^s12]: [What the manifest lists and how it is signed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L113-L131)
[^s13]: [Files are stored and fetched by hash](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L175-L182)
[^s14]: [The date of the status note](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L3-L3)

## Related

- uses: [Signed pack](../formats/signed-pack.md)
- relates-to: [Pack delivery](../systems/content-pack-delivery.md)
- relates-to: [Publish the official pack](../playbooks/publish-the-official-pack.md)
- relates-to: [Blocks](block-catalogue.md)
- relates-to: [vox-pack](../programs/vox-pack.md)
