---
type: Playbook
id: publish-the-official-pack
title: Publish the official pack
description: The owner builds and signs the vox pack offline with sign_official.sh, commits the signed manifest and new pack id, and uploads files, manifest and head to R2 in order.
tags:
  - playbook
  - packs
  - signing
  - release
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/sign_official.sh#L1-L47"
    title: Sign script
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/pack_official.sh#L1-L20"
    title: Layout of the pack
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L325-L341"
    title: Buckets and upload
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L216-L222"
    title: The official key
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L1122-L1127"
    title: The pack id in the client
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L1746-L1788"
    title: Test that pack matches the tree
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L71-L78"
    title: CI verification
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/pack_materials.sh#L1-L17"
    title: The textures pack
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L695-L707"
    title: Owner run and acceptance
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-pack/src/main.rs#L777-L797"
    title: The key must be the manifest's publisher
links:
  - rel: relates-to
    to: official-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: signed-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: content-pack-delivery
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: secrets-stay-out-of-the-repository
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Rules

The official private key is a file on the owner's machine. It is never in the repository, and CI only verifies.[^s4] Only the owner signs and uploads.[^s1][^s3]

# Steps (vox pack)

1. Change the art or data in `assets/` or `data/`. A test fails until the pack is signed again if you changed packed files in `data/`, `assets/fonts` or `assets/blocks`. It does not compare models, `assets/props` or sounds, so nothing warns you about those.[^s6]
2. Run `tools/assets/sign_official.sh --key <key file>`. It builds `build/packs/vox/` with `pack_official.sh`, raises the version by one, signs, copies to `data/packs/vox.signed`, verifies with `--official`, and writes the new id into `OFFICIAL_VOX_PACK` in `bins/vox-client/src/lib.rs`.[^s1][^s2][^s5]
3. Run the `npx wrangler r2 object put` lines it prints, in order: files, then the manifest, then the head. Use your own Cloudflare login.[^s1][^s3]
4. Commit `data/packs/vox.signed` and the client change.[^s1]

To preview without copying anything: `tools/assets/pack_official.sh --dry-run`.[^s2]

# Textures pack

`tools/assets/pack_materials.sh` lays out `vox-textures` from the built materials (`build_materials.py pack` makes them) and writes an unsigned manifest.[^s8]

1. Run `tools/assets/pack_materials.sh --publisher <official public key> --version <n>`. Without `--publisher` the manifest names a placeholder key and `vox-pack sign` refuses it.[^s8][^s10]
2. Sign it: `vox-pack sign build/packs/vox-textures.manifest --key <key file>`. Copy `build/packs/vox-textures.manifest.signed` to `data/packs/vox-textures.signed` and commit it.[^s9][^s10]
3. Run `vox-pack upload data/packs/vox-textures.signed build/packs/vox-textures --dry-run`, then the commands it prints.[^s9][^s3]

# It worked if

`cargo test --workspace` passes, CI's `vox-pack verify --official` passes for each signed manifest, and `https://vox.fail/packs/<pack id>` answers 200.[^s6][^s7][^s9][^s3]

[^s1]: [Sign script](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/sign_official.sh#L1-L47)
[^s2]: [Layout of the pack](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/pack_official.sh#L1-L20)
[^s3]: [Buckets and upload](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L325-L341)
[^s4]: [The official key](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L216-L222)
[^s5]: [The pack id in the client](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L1122-L1127)
[^s6]: [Test that pack matches the tree](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L1746-L1788)
[^s7]: [CI verification](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L71-L78)
[^s8]: [The textures pack](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/pack_materials.sh#L1-L17)
[^s9]: [Owner run and acceptance](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/signed-packs.md#L695-L707)
[^s10]: [The key must be the manifest's publisher](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-pack/src/main.rs#L777-L797)

## Related

- relates-to: [The official pack (vox)](../content/official-pack.md)
- relates-to: [Signed pack](../formats/signed-pack.md)
- relates-to: [vox-pack](../programs/vox-pack.md)
- relates-to: [Pack delivery](../systems/content-pack-delivery.md)
- relates-to: [Secrets stay out of the repository](../constraints/secrets-stay-out-of-the-repository.md)
