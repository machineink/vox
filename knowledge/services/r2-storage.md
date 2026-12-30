---
type: Service
id: r2-storage
title: R2 buckets
description: "Cloudflare R2 buckets behind vox.fail: database copies, launcher downloads, signed packs and their originals, support bundles and debug symbols."
tags:
  - cloudflare
  - r2
  - storage
  - production
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/cloudflare-setup.sh#L36-L43"
    title: Bucket names
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/cloudflare-setup.sh#L157-L185"
    title: Buckets created and lifecycle
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L36-L44"
    title: Worker bindings
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/litestream.yml
    title: Database replication
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L651-L761"
    title: Download and symbol uploads
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L324-L343"
    title: Signed pack buckets
  - id: s7
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/README.md
    title: What the Worker serves
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L418-L428"
    title: Debug symbols
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/launcher.yml#L303-L362"
    title: Launcher uploads
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/stream.yml#L175-L230"
    title: Stream uploads
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L611-L767"
    title: Support bundle writes and reads
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/vox-supervise#L14-L15"
    title: Servers do not get the R2 keys
links:
  - rel: depends-on
    to: cloudflare
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: part-of
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: litestream-backup
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: download-channel
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: edge-worker
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: signed-pack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: support-bundle-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
---

# Buckets

| Bucket | Holds | Written by | Served by |
| --- | --- | --- | --- |
| `vox-data` | copies of the SQLite databases | Litestream in the container[^s4] | nobody |
| `vox-dl` | launcher downloads: indexes, manifests, objects, launcher updates | the release workflows[^s5][^s9][^s10] | the Worker at `/dl/`[^s3][^s7] |
| `vox-packs` | signed pack files, manifests and head pointers | the owner, with the commands `vox-pack` prints[^s6] | the Worker at `/packs/`[^s3] |
| `vox-originals` | source files the packs are built from | the owner (no workflow writes it in the sources read) | nobody[^s6] |
| `vox-support` | support bundles | the Worker[^s11] | the Worker, to a moderator or with the owner's grant[^s3][^s11] |
| `vox-symbols` | desktop debug info under `<commit>/<target>/` | `steam.yml` on `v*` tags[^s5][^s8] | nobody |

[^s1][^s2]

# Rules

- The setup script gives no bucket a public URL. Public access is only through the Worker's bindings.[^s2]
- Only `vox-support` has a lifecycle rule: bundles are deleted after 30 days. `vox-symbols` keeps files until someone deletes them.[^s2]
- The Worker binds `vox-dl`, `vox-packs` and `vox-support` only.[^s3]
- The container gets R2 keys for Litestream, scoped to `vox-data`; the servers themselves are not given them.[^s4][^s12]
- The upload jobs use separate keys for downloads and symbols, and run only when the matching variables and secrets are set.[^s5]

The script lets `VOX_PACKS_BUCKET` and `VOX_ORIGINALS_BUCKET` rename those two. If the packs bucket is renamed, the Worker's `PACKS` binding and `vox-pack upload --bucket` must name it too.[^s1][^s6]

[^s1]: [Bucket names](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/cloudflare-setup.sh#L36-L43)
[^s2]: [Buckets created and lifecycle](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/cloudflare-setup.sh#L157-L185)
[^s3]: [Worker bindings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L36-L44)
[^s4]: [Database replication](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/litestream.yml)
[^s5]: [Download and symbol uploads](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L651-L761)
[^s6]: [Signed pack buckets](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L324-L343)
[^s7]: [What the Worker serves](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/README.md)
[^s8]: [Debug symbols](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L418-L428)
[^s9]: [Launcher uploads](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/launcher.yml#L303-L362)
[^s10]: [Stream uploads](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/stream.yml#L175-L230)
[^s11]: [Support bundle writes and reads](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L611-L767)
[^s12]: [Servers do not get the R2 keys](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/vox-supervise#L14-L15)

## Related

- uses: [Cloudflare](../technologies/cloudflare.md)
- part-of: [vox.fail production](vox-fail.md)
- relates-to: [Litestream backup to R2](litestream-backup.md)
- relates-to: [Launcher downloads (/dl/)](download-channel.md)
- relates-to: [Edge Worker (apps/edge)](../apps/edge-worker.md)
- uses: [Signed pack](../formats/signed-pack.md)
- uses: [Support bundle](../formats/support-bundle-format.md)
