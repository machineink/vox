---
type: Playbook
id: release-vox
title: Release Vox
description: "A release is a merged pull request that raises the workspace version: CI passes on main, tag.yml tags it, and the deploy, Steam and server workflows run."
tags:
  - playbook
  - release
  - ci
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L227-L271"
    title: Releasing checklist and what runs
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/tag.yml#L1-L58"
    title: Automatic tagging
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L289-L317"
    title: Signed downloads and drafts
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L342-L365"
    title: Launcher releases
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L281-L287"
    title: Vox Stream releases
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L532-L537"
    title: Release pull requests wait for the owner
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L9-L11"
    title: Workspace version
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/verify-downloads.md#L1-L52"
    title: Verifying a download
  - id: s9
    resource: "https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/.agents/skills/knowledge-base/SKILL.md#L87-L92"
    title: Refresh and check the knowledge base
links:
  - rel: relates-to
    to: deploy-vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: github-actions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: derived-from
    to: signed-release-downloads
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: download-channel
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: merge-a-pull-request
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Steps

1. In one pull request, bring `README.md` up to date, write `docs/releases/<version>.md`, update `knowledge/` (with akb, then `tools/dev/knowledge.sh check`) and raise `version` under `[workspace.package]` in `Cargo.toml`.[^s1][^s7][^s9] Redraw screenshots with `tools/dev/screenshots.sh` if the look changed.[^s1]
2. Check that the production account `witness-runner` exists (it has since 2026-12-04).[^s1]
3. Open the pull request and leave it for the owner to merge. Agents do not merge release pull requests.[^s6]
4. When CI passes on `main`, `tag.yml` tags `v<version>` and starts `release.yml`, `steam.yml` and `servers.yml`. A merge that leaves the version alone ships nothing. Tagging by hand also works.[^s1][^s2]
5. Watch the three runs. The browser client is slow to build, so vox.fail updates after about half an hour.[^s1]

# The GitHub release

It is made as a draft and published only by `tools/release/publish.sh` when both the game and the servers are on it. **Never publish a draft by hand**: a published release takes no more files. If a job fails, fix the cause and rerun that job.[^s3]

# Separate releases

- Launcher: `git tag launcher-v<x.y.z>`, matching both `bins/vox-launcher/Cargo.toml` and `tauri.conf.json`.[^s4]
- Vox Stream: `git tag stream-v<x.y.z>`.[^s5]

# It worked if

The release is published with its `SHA256SUMS` files, and `gh attestation verify <file> -R machineink/vox` says `Verification succeeded!`.[^s8][^s3]

`docs/help/verify-downloads.md` still names `avatar-v` tags and `avatar.yml` for Vox Stream; the workflow is `stream.yml` on `stream-v` tags.[^s8][^s5]

[^s1]: [Releasing checklist and what runs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L227-L271)
[^s2]: [Automatic tagging](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/tag.yml#L1-L58)
[^s3]: [Signed downloads and drafts](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L289-L317)
[^s4]: [Launcher releases](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L342-L365)
[^s5]: [Vox Stream releases](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L281-L287)
[^s6]: [Release pull requests wait for the owner](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L532-L537)
[^s7]: [Workspace version](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L9-L11)
[^s8]: [Verifying a download](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/verify-downloads.md#L1-L52)
[^s9]: [Refresh and check the knowledge base](https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/.agents/skills/knowledge-base/SKILL.md#L87-L92)

## Related

- relates-to: [Deploy vox.fail](deploy-vox-fail.md)
- relates-to: [GitHub Actions](../technologies/github-actions.md)
- implements: [Release downloads are packed reproducibly and signed](../decisions/signed-release-downloads.md)
- relates-to: [Launcher downloads (/dl/)](../services/download-channel.md)
- relates-to: [Merge a pull request](merge-a-pull-request.md)
