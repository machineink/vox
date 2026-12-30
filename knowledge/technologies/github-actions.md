---
type: Technology
id: github-actions
title: GitHub Actions
description: "Twelve workflows: a pull request gate, path and visual checks, two avatar bots, a tag maker, and release workflows for vox.fail, Steam, servers, launcher and stream."
tags:
  - technology
  - ci
  - github-actions
  - release
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L1-L33"
    title: The gate
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/edge.yml#L1-L22"
    title: Worker checks
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/visual.yml#L1-L50"
    title: Visual tests
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/pr-windows.yml#L1-L20"
    title: Windows client on pull requests
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/avatar-request.yml#L25-L40"
    title: Avatar request bot
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/avatar-review.yml
    title: Avatar review bot
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/tag.yml#L1-L58"
    title: Tagging a release
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/release.yml#L1-L31"
    title: Deploying vox.fail
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L51-L60"
    title: Steam builds
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/servers.yml#L1-L22"
    title: Server downloads
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/launcher.yml#L1-L34"
    title: Launcher release
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/stream.yml#L1-L40"
    title: Vox Stream release
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L526-L537"
    title: Who merges CI changes
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L469"
    title: Actions pinned by tag
links:
  - rel: relates-to
    to: test-and-check-changes
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: release-vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: merge-a-pull-request
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: developer-tooling
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# The twelve workflows

| Workflow | Runs on | Does |
| --- | --- | --- |
| `ci.yml` | pull request, push to `main`, manual | Rust, site, launcher, docs, then `gate`[^s1] |
| `edge.yml` | pull request and `main`, by path | Worker tests and build; deploys nothing[^s2] |
| `visual.yml` | pull request, `main`, manual | Vox Stream renders compared with references[^s3] |
| `pr-windows.yml` | pull request, manual | Windows `vox-client` zip, kept 7 days[^s4] |
| `avatar-request.yml` | issue labelled `avatar-go` | Builds the requested avatar[^s5] |
| `avatar-review.yml` | pull request, or called | Reviews an avatar pull request[^s6] |
| `tag.yml` | after CI succeeds on `main` | Tags a new version and starts three workflows[^s7] |
| `release.yml` | `v*` tag, manual | Deploys vox.fail[^s8] |
| `steam.yml` | `v*` tag, manual | Game builds, release files, Steam upload[^s9] |
| `servers.yml` | `v*` tag, manual | Self-hosting server archives[^s10] |
| `launcher.yml` | `launcher-v*` tag, manual | Launcher installers and updater files[^s11] |
| `stream.yml` | `stream-v*` tag, manual | Vox Stream installers and index[^s12] |

# Things to know

- A tag pushed with a workflow token starts nothing, so `tag.yml` dispatches `release.yml`, `steam.yml` and `servers.yml` by name.[^s7]
- `gate` is the one check meant to be required. Whether branch protection requires it cannot be seen from the repository.[^s1]
- Third-party actions are pinned by tag, not by commit SHA. Pinning by SHA is still to do.[^s14]
- Agents must not merge changes under `.github/`; the owner does.[^s13]

[^s1]: [The gate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L1-L33)
[^s2]: [Worker checks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/edge.yml#L1-L22)
[^s3]: [Visual tests](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/visual.yml#L1-L50)
[^s4]: [Windows client on pull requests](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/pr-windows.yml#L1-L20)
[^s5]: [Avatar request bot](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/avatar-request.yml#L25-L40)
[^s6]: [Avatar review bot](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/avatar-review.yml)
[^s7]: [Tagging a release](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/tag.yml#L1-L58)
[^s8]: [Deploying vox.fail](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/release.yml#L1-L31)
[^s9]: [Steam builds](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/steam.yml#L51-L60)
[^s10]: [Server downloads](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/servers.yml#L1-L22)
[^s11]: [Launcher release](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/launcher.yml#L1-L34)
[^s12]: [Vox Stream release](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/stream.yml#L1-L40)
[^s13]: [Who merges CI changes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L526-L537)
[^s14]: [Actions pinned by tag](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L469)

## Related

- relates-to: [Test and check a change](../playbooks/test-and-check-changes.md)
- relates-to: [Release Vox](../playbooks/release-vox.md)
- relates-to: [Merge a pull request](../playbooks/merge-a-pull-request.md)
- relates-to: [Developer and agent tooling](developer-tooling.md)
