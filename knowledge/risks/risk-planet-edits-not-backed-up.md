---
type: Risk
id: risk-planet-edits-not-backed-up
title: Planet edits may not be backed up
description: Edits on planet tiles are meant to be streamed to R2 and restored at start, but no record shows a tile ever restored in production, and an old check found no tile backup.
tags:
  - persistence
  - planet
  - backup
  - operations
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
stale_after: 2027-02-28
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/litestream.yml#L11-L27"
    title: Which databases Litestream streams
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L62-L121"
    title: The restore steps at container start
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L250-L283"
    title: Where a tile's database lives and how tiles are listed
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L652-L683"
    title: A failed tile listing only logs a warning
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/release-0-4-3-features.md#L15-L24"
    title: Note of 2026-12-05 about the missing tile backup
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.0.md#L134-L146"
    title: What the R2 backup held before 0.5.0
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L11-L40"
    title: The warning still carried at 0.9.2
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/litestream_probe.sh#L1-L45"
    title: The restart probe
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L150-L152"
    title: Turning on shards leaves a moved tile's edits behind
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L21"
    title: The R2 prefix is vox
links:
  - rel: relates-to
    to: litestream-backup
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: relates-to
    to: world-persistence
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: relates-to
    to: planet-home
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: relates-to
    to: world-host-service
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-severity: high
---

# What could happen

The container's disk is empty at every start. If a planet tile's database is not in R2, or is not restored, every block players changed on that tile is gone and the ground is generated afresh.[^s2][^s3]

# What the code does

- Litestream watches the data folder, streams every `*.db` including those in subfolders, and keeps a week of history.[^s1]
- A tile's edits live in `atlas-<name>/<i>-<j>.db`. The tiles made are listed in `atlas-<name>.db`.[^s3]
- At start, `start.sh` restores the list, then each tile the list names.[^s2]

So on reading the code, tile edits are backed up. The weak point: a tile missing from the list is never restored, and a failed write to the list only logs a warning.[^s3][^s4]

A separate, accepted loss: raising `VOX_SHARDS` above 1 moves some tiles to a shard with a fresh backup prefix, and those tiles are generated again without their edits.[^s9]

# Why it is still open

- A note of 2026-12-05 found no planet tile database in R2 and said to investigate. It looked for `vox/home`; the code keeps tiles under `atlas-home`, so that check may have looked in the wrong place.[^s5][^s3]
- The 0.5.0 release notes say the landing tile (39,154) is the only tile production has kept, and that R2 held no tile list (`atlas-home.db`) and no other tile's database.[^s6] They do not say why the list was absent. Without the list, `start.sh` restores no tile, so even a landing tile stored in R2 would not come back.[^s2]
- The warning was still in the state note at 0.9.2.[^s7]
- The restart probe uses one top-level database. It does not test a tile in a subfolder.[^s8]

No record shows a later check of the bucket, or an edit on Home surviving a production restart. I did not look at R2.

# What would close it

1. List the R2 bucket and confirm `vox/atlas-home.db` and `vox/atlas-home/39-154.db` (the landing tile) exist with recent changes.[^s3][^s6][^s10]
2. Change a block on Home, let the container sleep, start it again and see the block.[^s2]
3. Add a tile in a subfolder to the restart probe.[^s8]

[^s1]: [Which databases Litestream streams](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/litestream.yml#L11-L27)
[^s2]: [The restore steps at container start](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L62-L121)
[^s3]: [Where a tile's database lives and how tiles are listed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L250-L283)
[^s4]: [A failed tile listing only logs a warning](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L652-L683)
[^s5]: [Note of 2026-12-05 about the missing tile backup](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/release-0-4-3-features.md#L15-L24)
[^s6]: [What the R2 backup held before 0.5.0](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.0.md#L134-L146)
[^s7]: [The warning still carried at 0.9.2](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L11-L40)
[^s8]: [The restart probe](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/litestream_probe.sh#L1-L45)
[^s9]: [Turning on shards leaves a moved tile's edits behind](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L150-L152)
[^s10]: [The R2 prefix is vox](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L21)

## Related

- threatens: [Litestream backup to R2](../services/litestream-backup.md)
- threatens: [World persistence](../systems/world-persistence.md)
- threatens: [Home](../worlds/planet-home.md)
- relates-to: [World host service in production](../services/world-host-service.md)
