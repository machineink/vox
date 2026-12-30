---
type: Decision
id: signed-release-downloads
title: Release downloads are packed reproducibly and signed
description: Release files are packed so the same files give the same bytes, listed in a per-product checksum file signed with cosign, and attested by GitHub. The programs are not yet reproducible.
tags:
  - release
  - signing
  - ci
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/signed-release-downloads.md
    title: "Old note: decision and reasons"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/release/pack.py#L1-L28"
    title: The packing rules
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/release/publish.sh#L1-L27"
    title: Draft, fill, then publish
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L301-L335"
    title: Signing and attesting the client
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/stream.yml#L1-L29"
    title: The stream's release
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/verify-downloads.md
    title: How people check a download
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L289-L330"
    title: Signing and publishing rules
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L556-L562"
    title: The workflow that signs vox-stream
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/servers.yml#L3-L9"
    title: What the server downloads are built on
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L274-L279"
    title: Server downloads and glibc
links:
  - rel: relates-to
    to: github-actions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: release-vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: download-channel
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-unsigned-windows-builds
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

Every file on a GitHub release is packed reproducibly, listed in a signed checksum file and attested.[^s1]

- `tools/release/pack.py` makes one top folder with a `MANIFEST.sha256` inside. Entries are sorted, owners and modes fixed, and dates set to the tagged commit's time.[^s2][^s4]
- Each product has `<product>-<version>-SHA256SUMS.txt`, signed keylessly with cosign, and its files get a GitHub build attestation.[^s4]

# Why

Downloads had been flat files with at best an unsigned checksum list. Keyless signing needs no long-lived key.[^s1]

# Today

| Product | Tag | Workflow |
| --- | --- | --- |
| vox-client, vox-server | `v*` | `steam.yml`, `servers.yml` |
| vox-stream | `stream-v*` | `stream.yml` |
| vox-launcher | `launcher-v*` | `launcher.yml`[^s5][^s6][^s7] |

The self-hosting server downloads are built on Debian bookworm, so they need glibc 2.36 or newer.[^s9][^s10]

A release is made as a draft, filled, then published, because a published release takes no new files. A `v*` release publishes only when both of its products are on it. Publishing a draft by hand breaks this.[^s3][^s7]

The same input files pack to the same bytes. The programs themselves are not built reproducibly.[^s7] Windows programs have no Authenticode certificate (see [the risk](../risks/risk-unsigned-windows-builds.md)).[^s6]

**The help page is out of date for vox-stream.** It says the tags are `avatar-v…`, and its cosign command allows only `avatar.yml`. The workflow is `stream.yml` on `stream-v*`, so that command would reject a vox-stream file. Use the `gh attestation verify` way, or name `stream.yml` as the release workflow does.[^s6][^s5][^s8]

[^s1]: [Old note: decision and reasons](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/signed-release-downloads.md)
[^s2]: [The packing rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/release/pack.py#L1-L28)
[^s3]: [Draft, fill, then publish](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/release/publish.sh#L1-L27)
[^s4]: [Signing and attesting the client](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L301-L335)
[^s5]: [The stream's release](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/stream.yml#L1-L29)
[^s6]: [How people check a download](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/verify-downloads.md)
[^s7]: [Signing and publishing rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L289-L330)
[^s8]: [The workflow that signs vox-stream](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L556-L562)
[^s9]: [What the server downloads are built on](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/servers.yml#L3-L9)
[^s10]: [Server downloads and glibc](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L274-L279)

## Related

- relates-to: [GitHub Actions](../technologies/github-actions.md)
- relates-to: [Release Vox](../playbooks/release-vox.md)
- relates-to: [Launcher downloads (/dl/)](../services/download-channel.md)
- relates-to: [Windows builds are not code-signed](../risks/risk-unsigned-windows-builds.md)
