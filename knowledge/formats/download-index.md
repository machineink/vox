---
type: Data Format
id: download-index
title: Launcher download index
description: "The launcher's download documents: a signed index of versions and channels, a manifest per platform pinned by hash, and files fetched by SHA-256 from /dl/."
tags:
  - data-format
  - launcher
  - downloads
  - signing
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/index.rs#L19-L53"
    title: Index fields
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/index.rs#L100-L147"
    title: Signature and encoding
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/index.rs#L177-L230"
    title: Index checks
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/manifest.rs#L15-L135"
    title: Manifest fields and checks
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/lib.rs#L39-L54"
    title: Limits
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/launcher.md#L129-L166"
    title: Publishing and path rules
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/lib.rs#L140-L190"
    title: Products
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/dl.rs#L625-L650"
    title: Old index refused
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L478-L499"
    title: The keys the Worker serves
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/release/dl_publish.py#L1-L43"
    title: Publisher script
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/release/dl_publish.py#L283-L285"
    title: Where the stream's files go
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L695-L722"
    title: The release job
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/dl.rs#L186-L200"
    title: The built-in key
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/lib.rs#L91-L101"
    title: Platform names
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L654-L657"
    title: The job runs on v* tags
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L523-L524"
    title: A key not on the list is answered 404
links:
  - rel: part-of
    to: download-channel
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: launcher-system
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: derived-from
    to: signed-release-downloads
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: adr-0007-launcher-updates-and-links
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: r2-storage
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

| Path | Holds |
| --- | --- |
| `/dl/index.json` | `schema` 1, `generated`, `channels`, `versions` (id, `protocol`, `released`, per platform a manifest's SHA-256 and size) |
| `/dl/index.json.sig` | Ed25519 signature over the exact bytes, 128 hex digits |
| `/dl/v/<id>/<platform>.json` | `schema` 1, `version`, `platform`, `entry`, `files` (`path`, `sha256`, `size`, `exec`) |
| `/dl/o/<sha256>` | A file's bytes |

[^s1][^s2][^s4][^s6]

Platforms are `windows-x64`, `linux-x64` and `macos-universal`.[^s14]

## Checks

- The signature is verified before the index is parsed. The launcher's release key is built in; only a debug build reads another from the environment.[^s2][^s13]
- The manifest must match the size and hash the index gives, and name the same version and platform. Its `entry` must be a listed file marked `exec`.[^s4]
- Version ids are unique ignoring case. A channel must name a listed version.[^s3]
- Paths are relative, with no `..`, device names, trailing dots or case-only clashes.[^s6]
- An index older than the newest one seen is refused, so an old signed index cannot roll a channel back.[^s8]

## Limits

Index 1 MiB and 256 versions; manifest 4 MiB and 20,000 files; one file 1 GiB; one version 4 GiB.[^s5]

## Publishing

On a `v*` tag, CI uploads files, then manifests, then the index, then its signature. A tag with a dash moves only `beta`; others move `beta` and `stable`.[^s10][^s12][^s15]

## Vox Stream

Vox Stream has its own index under `/dl/stream/`, with protocol 0 and no macOS build.[^s7][^s11] **In the code at 0.9.3 the edge Worker does not serve it:** its list of allowed `/dl/` keys has no `stream/` entry, so those paths answer 404.[^s9][^s16] The publisher writes them to the bucket under `stream/`.[^s11] This was read in the code, not tried on the live site.[^s9]

[^s1]: [Index fields](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/index.rs#L19-L53)
[^s2]: [Signature and encoding](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/index.rs#L100-L147)
[^s3]: [Index checks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/index.rs#L177-L230)
[^s4]: [Manifest fields and checks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/manifest.rs#L15-L135)
[^s5]: [Limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/lib.rs#L39-L54)
[^s6]: [Publishing and path rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/launcher.md#L129-L166)
[^s7]: [Products](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/lib.rs#L140-L190)
[^s8]: [Old index refused](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/dl.rs#L625-L650)
[^s9]: [The keys the Worker serves](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L478-L499)
[^s10]: [Publisher script](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/release/dl_publish.py#L1-L43)
[^s11]: [Where the stream's files go](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/release/dl_publish.py#L283-L285)
[^s12]: [The release job](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L695-L722)
[^s13]: [The built-in key](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/dl.rs#L186-L200)
[^s14]: [Platform names](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-dist/src/lib.rs#L91-L101)
[^s15]: [The job runs on v* tags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L654-L657)
[^s16]: [A key not on the list is answered 404](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L523-L524)

## Related

- part-of: [Launcher downloads (/dl/)](../services/download-channel.md)
- supports: [Launcher](../systems/launcher-system.md)
- implements: [Release downloads are packed reproducibly and signed](../decisions/signed-release-downloads.md)
- implements: [ADR 0007: The launcher's release key and vox://](../decisions/adr-0007-launcher-updates-and-links.md)
- relates-to: [R2 buckets](../services/r2-storage.md)
