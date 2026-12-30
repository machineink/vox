---
type: Decision
id: block-catalogue-and-resource-packs
title: Photo-textured blocks and signed resource packs
description: Blocks match the reference block game by function under our own names, with CC0 photo textures. Asset sets ship as Ed25519-signed, data-only packs that any host can serve. Built in 0.4.0.
tags:
  - blocks
  - textures
  - signed-packs
  - circuits
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-catalogue.md#L1-L77"
    title: "Block catalogue design: status and owner decisions"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L1-L61"
    title: "Signed packs design: rules and owner decisions"
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L75-L94"
    title: The closed list of signed pack file kinds
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L405-L421"
    title: The official publisher key and prefix
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/materials.rs#L205-L269"
    title: Texture formats and sizes
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L973-L979"
    title: Texture size per device profile
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L1747-L1790"
    title: Test that the committed official pack matches the repository
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L325-L338"
    title: "Signed packs in R2: uploading is the owner's step"
  - id: s9
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/block-catalogue-and-resource-packs.md
    title: "Old note: owner decisions"
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_materials.py#L991-L1023"
    title: The pack build makes every size in every format
  - id: s11
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/packs/vox-textures.signed
    title: The signed official textures pack
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L28-L28"
    title: The official pack on R2
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_materials.py#L850-L851"
    title: The sizes and formats built by default
links:
  - rel: relates-to
    to: signed-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: block-catalogue
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: official-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: content-packs
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: block-state-fire-and-snow
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

The block set grew to match the best-known block game by function: full cubes, slabs, stairs, fences, doors and other shapes, working blocks and circuits. Names and textures are our own. Textures are CC0 photographs, and one texture covers 1 m, which is 4 x 4 blocks. Blocks also gained a `Charged` state and a data-driven reaction table.[^s1]

Every asset set is a signed pack. A pack holds data only, never a shader or a script. A manifest signed with Ed25519 names each file by hash, so a host is not trusted. Only keys the directory approves may publish.[^s2] The file kinds are a closed list in code.[^s3]

# Why

A world could not name art that differed from what the build shipped, and a new texture set needed a release.[^s2] The CC0 rule keeps the licence of every asset provable.[^s1]

# Alternatives

The old note records that Basis Universal was rejected because it did not build for wasm32 in the browser. Textures are compressed ahead of time per GPU format.[^s9]

# Today

- The official public key is built in. The private key stays with the owner, outside the repository and CI.[^s2][^s4]
- Names `vox` and `vox-*` are reserved for official packs.[^s4]
- Pack formats are BC, ASTC and raw (uncompressed). The build script makes all three at 128, 256, 512 and 1024 px by default.[^s10][^s13] The signed official textures pack in the repository holds BC and ASTC only.[^s11] The client draws raw at 256 px at most, and at 128 in a browser.[^s5] Default size is 512 on desktop, 256 in a browser and 128 on mobile. A browser without compressed texture support draws 128.[^s5][^s6]
- The official pack is committed to the repository. A test fails when data, fonts or block art differ from the signed file.[^s7]
- Uploading packs to R2 is the owner's step.[^s8] A status note from late December 2026 records `vox` 13 on R2 with the head pointer naming it; no record was found for `vox-textures`. The bucket itself was not checked.[^s12]

The owner later allowed Luau scripts as a new signed pack kind for world servers. The design says it is not built, and the list of kinds in code has no script kind.[^s2][^s3] See [Content packs](content-packs.md) for the other pack system.[^s2]

[^s1]: [Block catalogue design: status and owner decisions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/block-catalogue.md#L1-L77)
[^s2]: [Signed packs design: rules and owner decisions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L1-L61)
[^s3]: [The closed list of signed pack file kinds](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L75-L94)
[^s4]: [The official publisher key and prefix](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/signed_pack.rs#L405-L421)
[^s5]: [Texture formats and sizes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/materials.rs#L205-L269)
[^s6]: [Texture size per device profile](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/detail.rs#L973-L979)
[^s7]: [Test that the committed official pack matches the repository](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L1747-L1790)
[^s8]: [Signed packs in R2: uploading is the owner's step](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L325-L338)
[^s9]: [Old note: owner decisions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/block-catalogue-and-resource-packs.md)
[^s10]: [The pack build makes every size in every format](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_materials.py#L991-L1023)
[^s11]: [The signed official textures pack](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/packs/vox-textures.signed)
[^s12]: [The official pack on R2](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L28-L28)
[^s13]: [The sizes and formats built by default](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_materials.py#L850-L851)

## Related

- relates-to: [Signed pack](../formats/signed-pack.md)
- relates-to: [Blocks](../content/block-catalogue.md)
- relates-to: [The official pack (vox)](../content/official-pack.md)
- relates-to: [Content packs use id ranges that are never reused](content-packs.md)
- relates-to: [Block state, fire and snow](block-state-fire-and-snow.md)
