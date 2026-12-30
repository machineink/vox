---
type: Service
id: download-channel
title: Launcher downloads (/dl/)
description: "How builds reach players: CI puts signed indexes and files in R2 and GitHub releases, and the Worker serves /dl/. Stream's /dl/stream/ paths are not served."
tags:
  - release
  - downloads
  - launcher
  - r2
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/launcher.md#L70-L136"
    title: Index, manifests, objects and channels
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L478-L559"
    title: What /dl/ serves
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L651-L718"
    title: Game downloads job
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/launcher.yml#L303-L362"
    title: Launcher updater files
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/stream.yml#L175-L230"
    title: Stream downloads job
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/release/dl_publish.py#L1-L37"
    title: Publish order and channels
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L561-L604"
    title: /download/<platform>
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.4.1.md#L18-L19"
    title: "Release note: downloads live"
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L283-L305"
    title: Signed release archives
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/lib.rs#L143-L160"
    title: The stream's base path
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/content-packs.md#L258-L261"
    title: The p/ keys are not filled
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L354-L357"
    title: The launcher release's signed files
links:
  - rel: depends-on
    to: download-index
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: cloudflare
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: github-actions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: r2-storage
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: edge-worker
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-launcher
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What runs

| Route | What a player gets | Filled by |
| --- | --- | --- |
| `/dl/index.json`, `.sig`, `/dl/v/`, `/dl/o/` | game builds for the launcher | `steam.yml` on a `v*` tag[^s3] |
| `/dl/launcher/` | the launcher's own updates | `launcher.yml` on a `launcher-v*` tag[^s4] |
| `/download/<platform>` | redirect to the launcher installer on GitHub | `launcher/latest.json`[^s7] |
| GitHub releases | signed archives of the game, servers, launcher and stream | the tag's workflows[^s9][^s12] |

The R2 upload jobs run only when `VOX_DL_BUCKET` is set.[^s3][^s4][^s5] The 0.4.1 release notes say the launcher's downloads are live.[^s8]

# How the launcher reads it

One Ed25519 signature covers `index.json`. The index pins each manifest by hash, and each manifest pins its files by hash. Files are stored once by SHA-256, so unchanged files are not downloaded again.[^s1] Files upload first, then manifests, then the index.[^s6]

A tag with a dash moves only the `beta` channel; others move `beta` and `stable`. A channel does not move back without `--allow-older-channel`.[^s1][^s6]

# Stream downloads are not served

`stream.yml` uploads a second index to `stream/index.json`, and the launcher asks for `/dl/stream/`.[^s5][^s10] The Worker's allow-list for `/dl/` has no `stream/` entry, so as written those requests get 404.[^s2] No `stream-v*` release was checked for this note. Before relying on it, add the keys to `DL_KEYS`, and `stream/index.json` and its `.sig` to `DL_SHORT`, or the index is served as immutable for a year.[^s2]

# Limits

The Worker answers GET and HEAD only, for a fixed list of key shapes. `index.json`, its signature and `launcher/latest.json` are cached for 60 seconds; other files for a year.[^s2] The `p/` keys for content packs are allowed, but the content pack design says nothing fills them yet.[^s11]

[^s1]: [Index, manifests, objects and channels](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/launcher.md#L70-L136)
[^s2]: [What /dl/ serves](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L478-L559)
[^s3]: [Game downloads job](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L651-L718)
[^s4]: [Launcher updater files](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/launcher.yml#L303-L362)
[^s5]: [Stream downloads job](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/stream.yml#L175-L230)
[^s6]: [Publish order and channels](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/release/dl_publish.py#L1-L37)
[^s7]: [/download/<platform>](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L561-L604)
[^s8]: [Release note: downloads live](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.4.1.md#L18-L19)
[^s9]: [Signed release archives](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L283-L305)
[^s10]: [The stream's base path](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/lib.rs#L143-L160)
[^s11]: [The p/ keys are not filled](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/content-packs.md#L258-L261)
[^s12]: [The launcher release's signed files](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L354-L357)

## Related

- uses: [Launcher download index](../formats/download-index.md)
- uses: [Cloudflare](../technologies/cloudflare.md)
- uses: [GitHub Actions](../technologies/github-actions.md)
- depends-on: [R2 buckets](r2-storage.md)
- depends-on: [Edge Worker (apps/edge)](../apps/edge-worker.md)
- relates-to: [vox-launcher](../programs/vox-launcher.md)
- part-of: [vox.fail production](vox-fail.md)
