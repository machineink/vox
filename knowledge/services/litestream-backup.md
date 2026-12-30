---
type: Service
id: litestream-backup
title: Litestream backup to R2
description: Litestream streams every SQLite database in vox.fail's container to R2 and start.sh restores the listed ones on each start. Other files on disk are lost.
tags:
  - backup
  - sqlite
  - r2
  - production
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/litestream.yml
    title: What is replicated, and retention
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L62-L121"
    title: What is restored
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L123-L124"
    title: Servers run under Litestream
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/vox-supervise#L21-L41"
    title: The log file is not replicated
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L248-L250"
    title: Data loss on stop and kill
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args
    title: Worlds and snapshot setting
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L383-L396"
    title: Backups and point-in-time restore
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L40"
    title: "Older note: planet backup not found"
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L253-L272"
    title: Planet tile database paths
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/litestream_probe.sh#L1-L17"
    title: The restore check
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/packs.rs#L39-L42"
    title: Pack zips are in the database
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L17-L23"
    title: Instances keep nothing on disk
links:
  - rel: depends-on
    to: sqlite
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: r2-storage
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: world-persistence
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-host-service
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: directory-service
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What runs

Litestream replicates every `*.db` under `/var/lib/vox`, including folders, to `vox-data` as it changes. It picks up databases made after start. It takes a full copy each day, keeps a week of history, and syncs once more on shutdown (30 s timeout).[^s1] The servers run as its child.[^s3]

# Restored at start

The disk is empty at every start. `start.sh` restores only the databases it can name:[^s2]

| Database | Holds |
| --- | --- |
| `directory.db` | accounts, economy, plots, structures, uploaded packs[^s7][^s11] |
| `bags.db` | players' bags, shared by all worlds on the host |
| `<id>.db` for each `--world` in `host.args` | a world |
| `atlas-<id>.db` | a planet's list of tiles made |
| `atlas-<id>/<i>-<j>.db` | each tile on that list |

[^s2][^s6][^s9] A shard after the first restores no `directory.db` and uses the prefix `vox-s<n>`.[^s2][^s7] A failed restore stops the start.[^s2]

# Not streamed

- Anything that is not `*.db`: the server log, crash records and downloaded pack folders.[^s1][^s4]
- World snapshots: vox.fail runs with `--no-snapshots`, so R2 history is the only history.[^s6]
- Dungeon instances, which live in memory.[^s12]

# Loss and restore

A planned stop or sleep loses nothing. A hard kill loses about a second of writes.[^s5] A point-in-time restore is done by hand with `litestream restore` while the container sleeps.[^s7] `tools/dev/litestream_probe.sh` checks the start against a test bucket.[^s10]

# Planet edits

An older note says no backup of the planet tile's database was found in R2, and that planet edits and bags may not survive a restart.[^s8] In the code `bags.db` is restored by name.[^s2] A planet has no `home.db`: its tiles are `atlas-home/<i>-<j>.db`, restored from the list.[^s9][^s2] Nobody is recorded as having checked the bucket since, so treat this as open.

[^s1]: [What is replicated, and retention](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/litestream.yml)
[^s2]: [What is restored](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L62-L121)
[^s3]: [Servers run under Litestream](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L123-L124)
[^s4]: [The log file is not replicated](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/vox-supervise#L21-L41)
[^s5]: [Data loss on stop and kill](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L248-L250)
[^s6]: [Worlds and snapshot setting](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args)
[^s7]: [Backups and point-in-time restore](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L383-L396)
[^s8]: [Older note: planet backup not found](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L40)
[^s9]: [Planet tile database paths](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L253-L272)
[^s10]: [The restore check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/litestream_probe.sh#L1-L17)
[^s11]: [Pack zips are in the database](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/packs.rs#L39-L42)
[^s12]: [Instances keep nothing on disk](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L17-L23)

## Related

- uses: [SQLite (rusqlite)](../technologies/sqlite.md)
- depends-on: [R2 buckets](r2-storage.md)
- part-of: [vox.fail production](vox-fail.md)
- supports: [World persistence](../systems/world-persistence.md)
- relates-to: [World host service in production](world-host-service.md)
- relates-to: [Directory service in production](directory-service.md)
