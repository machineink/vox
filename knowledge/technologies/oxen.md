---
type: Technology
id: oxen
title: Oxen
description: Oxen is an optional store for world snapshots, one commit per snapshot through the oxen command line; vox.fail keeps no snapshots, so it is not used there.
tags:
  - technology
  - snapshots
  - storage
  - oxen
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/oxen.rs#L1-L35"
    title: The Oxen store
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/main.rs#L9-L20"
    title: Flag and behaviour
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L202-L209"
    title: How the flag and variable resolve
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/Dockerfile#L14-L20"
    title: Pinned version in the image
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/helm/vox/values.yaml#L125-L132"
    title: Helm turns it on
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/oxen-snapshot-store.md
    title: Why, and what was measured
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L1-L24"
    title: vox.fail runs without snapshots
links:
  - rel: derived-from
    to: oxen-snapshot-store
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: world-snapshot
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: world-persistence
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

[Oxen](https://github.com/Oxen-AI/Oxen) is a version control tool for data. Vox can keep a world's snapshot folder as an Oxen repository, with a commit for every snapshot.[^s1]

# How it is used

- Off unless `--oxen [<binary>]` or `VOX_OXEN` is given. Without it, snapshots are plain files.[^s2][^s3]
- Vox runs the `oxen` command line; it does not link the library. The binary must be installed.[^s1]
- Oxen cannot rewrite history, so old history is squashed by rebuilding the repository, about once a day.[^s1]
- Restore and `--list-snapshots` work the same with either store.[^s2][^s6]

# Where it is on

The container image carries `oxen` 0.68.2, pinned by SHA-256.[^s4] The Helm chart sets `oxen: true`.[^s5] vox.fail does not use it: its `vox-host` is started with `--no-snapshots`, so Litestream's copy in R2 is the only history there.[^s7] The binary is in the image but unused on vox.fail.[^s4][^s7]

# Why

The owner chose the command line over embedding the library (which would bring RocksDB and DuckDB into the build). An earlier measurement found it fast but with no space saving; the owner wanted the history.[^s6] Each blob is held twice, in the working tree and in Oxen's versions.[^s6]

[^s1]: [The Oxen store](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/oxen.rs#L1-L35)
[^s2]: [Flag and behaviour](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/main.rs#L9-L20)
[^s3]: [How the flag and variable resolve](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L202-L209)
[^s4]: [Pinned version in the image](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/Dockerfile#L14-L20)
[^s5]: [Helm turns it on](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/helm/vox/values.yaml#L125-L132)
[^s6]: [Why, and what was measured](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/oxen-snapshot-store.md)
[^s7]: [vox.fail runs without snapshots](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L1-L24)

## Related

- implements: [Oxen as a snapshot store](../decisions/oxen-snapshot-store.md)
- relates-to: [World snapshot (regions and zones)](../formats/world-snapshot.md)
- part-of: [World persistence](../systems/world-persistence.md)
- relates-to: [vox-format](../crates/vox-format.md)
