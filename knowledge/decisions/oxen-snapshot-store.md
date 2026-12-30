---
type: Decision
id: oxen-snapshot-store
title: Oxen as a snapshot store
description: With --oxen, world snapshots are commits in an Oxen repository, squashed after a week. The Helm chart turns it on; vox.fail runs with snapshots off, so it does not use Oxen.
tags:
  - world-format
  - snapshots
  - storage
  - deploy
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/snapshot.rs#L13-L29"
    title: The two snapshot stores
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/oxen.rs#L1-L21"
    title: The Oxen store and how it squashes
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L200-L208"
    title: The --oxen flag and VOX_OXEN
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/Dockerfile#L16-L19"
    title: The pinned oxen binary
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/helm/vox/values.yaml#L125-L131"
    title: The Helm chart's oxen setting
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L1-L29"
    title: World host flags on Cloudflare
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.shard.args#L20-L26"
    title: Flags of a second shard
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/oxen-snapshot-store.md
    title: "Old note: why Oxen, and the measurement"
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/oxen.rs#L103-L111"
    title: When history is squashed
links:
  - rel: depends-on
    to: oxen
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: part-of
    to: world-persistence
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: world-snapshot
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
x-vox-state: built
---

# Decision

A world server can keep its snapshots in an Oxen repository instead of a plain folder. It does so with `--oxen [<binary>]` or `VOX_OXEN`.[^s1][^s3] It runs the `oxen` command line as a subprocess, so the build takes in no RocksDB or DuckDB.[^s2]

Oxen cannot rewrite history. So old history is squashed by rebuilding the repository: the newest commit before the cutoff (the snapshot retention, a week) becomes the base and later commits are replayed on it.[^s2] This runs only once there is a day of older history to drop.[^s9]

# Why

It adds history (diffs, branches, copying a world) that lasts longer than the week of snapshots.[^s2] An old note records an earlier test (256 regions, 100 rounds): about 29 ms a commit, with no space saving and no retention of its own. The owner accepted the cost and the squashing.[^s8]

# Alternatives

Embed the `liboxen` library, or run a shared `oxen-server`. The owner chose the command line over both.[^s8] The plain folder store is still the default.[^s1]

# Today

| Where | Oxen |
| --- | --- |
| Without the flag | Plain folder store[^s1] |
| Container image | Carries a pinned `oxen` binary (version and SHA-256)[^s4] |
| Helm chart | `oxen: true` by default[^s5] |
| vox.fail on Cloudflare | Not used: both world host flag files say `--no-snapshots`[^s6][^s7] |

So production vox.fail takes no world snapshots at all. Its history is the Litestream copy of the databases in R2.[^s6] The repository does not show Oxen running anywhere in production.[^s6][^s7] Older notes describe the Helm chart setup and do not say this.[^s8]

[^s1]: [The two snapshot stores](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/snapshot.rs#L13-L29)
[^s2]: [The Oxen store and how it squashes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/oxen.rs#L1-L21)
[^s3]: [The --oxen flag and VOX_OXEN](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L200-L208)
[^s4]: [The pinned oxen binary](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/Dockerfile#L16-L19)
[^s5]: [The Helm chart's oxen setting](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/helm/vox/values.yaml#L125-L131)
[^s6]: [World host flags on Cloudflare](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L1-L29)
[^s7]: [Flags of a second shard](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.shard.args#L20-L26)
[^s8]: [Old note: why Oxen, and the measurement](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/oxen-snapshot-store.md)
[^s9]: [When history is squashed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/oxen.rs#L103-L111)

## Related

- uses: [Oxen](../technologies/oxen.md)
- part-of: [World persistence](../systems/world-persistence.md)
- uses: [World snapshot (regions and zones)](../formats/world-snapshot.md)
