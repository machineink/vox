---
type: System
id: world-persistence
title: World persistence
description: Each world saves to its own SQLite database every few seconds, a host keeps all bags in bags.db, snapshots give a week of history, and vox.fail relies on Litestream instead.
tags:
  - server
  - persistence
  - database
  - hosting
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L10-L20"
    title: World database tables
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/persist.rs#L41-L139"
    title: Flush and what it writes
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L229-L240"
    title: Flush and snapshot intervals
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/snapshot.rs#L1-L30"
    title: Snapshot store
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/snapshot.rs#L139-L215"
    title: Taking, pruning and restoring
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/main.rs#L4-L20"
    title: Snapshot and restore flags
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/bag.rs#L1-L10"
    title: Bag layout
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L130-L136"
    title: The host's bags.db
  - id: s9
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/litestream.yml
    title: Litestream config
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L1-L8"
    title: Production keeps no snapshot folders
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L24-L24"
    title: The --no-snapshots flag
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L60-L122"
    title: Restore at container start
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L34-L40"
    title: Unverified list
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-format.md#L38-L44"
    title: Decisions of 2026-11-26
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-format.md#L405-L405"
    title: Owners' restore as a phase
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/waypoints.rs#L38-L42"
    title: The waypoints found table
  - id: s17
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-format.md#L3-L4"
    title: Only phases 1 and 2 built
links:
  - rel: depends-on
    to: sqlite
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: world-snapshot
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: part-of
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: litestream-backup
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: bag-and-items
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-planet-edits-not-backed-up
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# World database

Each world has one SQLite file in WAL mode: `meta`, `chunks`, `chunk_state`, the `edits` log and waypoints, plus entities, scripts and agents.[^s1][^s2][^s16] Changes are flushed every 3 s in one transaction. Nothing is forgotten until the commit succeeds.[^s2][^s3] `meta` holds the edit number, palette, pack list, settings and clocks.[^s2]

A planet tile keeps an emptied chunk as a row, because its ground is generated again at each open.[^s2]

# Bags

A host keeps one `bags.db` in its data folder. All its worlds share it. It holds counts, equipment and the slot layout.[^s7][^s8]

# Snapshots

Every 300 s and on closing, a world writes changed zones to a snapshot store: a folder, or an [Oxen](../decisions/oxen-snapshot-store.md) repository. Snapshots are kept a week and the edit log is trimmed to match.[^s3][^s4][^s5] With the world closed, `--list-snapshots`, `--restore <id|latest>` and `--restore-at <unix>` work. A restore takes a snapshot first, so it can be undone.[^s5][^s6]

Decided 2026-11-26: world owners restore their own worlds, from a week of snapshots.[^s14] The restore list on the site and in the game is not built, so today only an operator can restore, with the world closed.[^s15][^s17][^s6]

# vox.fail

Production runs with `--no-snapshots`, because the container disk is lost at every restart.[^s10][^s11] History is [Litestream's](../services/litestream-backup.md) copy in R2 of every `*.db` under the data folder, including tile folders: a full copy daily, kept 168 h.[^s9] At start the container restores the directory, bags, the named worlds and the tiles their tile lists name.[^s12]

An older warning, still in the 0.9.3 state note, says no backup of the planet tile's database was found in R2, so planet edits may not survive a restart.[^s13] The note names bags too, but the code streams `bags.db` and restores it by name at start.[^s9][^s12][^s13] See [the risk](../risks/risk-planet-edits-not-backed-up.md).

[^s1]: [World database tables](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L10-L20)
[^s2]: [Flush and what it writes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/persist.rs#L41-L139)
[^s3]: [Flush and snapshot intervals](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L229-L240)
[^s4]: [Snapshot store](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/snapshot.rs#L1-L30)
[^s5]: [Taking, pruning and restoring](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/snapshot.rs#L139-L215)
[^s6]: [Snapshot and restore flags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/main.rs#L4-L20)
[^s7]: [Bag layout](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/bag.rs#L1-L10)
[^s8]: [The host's bags.db](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L130-L136)
[^s9]: [Litestream config](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/litestream.yml)
[^s10]: [Production keeps no snapshot folders](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L1-L8)
[^s11]: [The --no-snapshots flag](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L24-L24)
[^s12]: [Restore at container start](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L60-L122)
[^s13]: [Unverified list](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L34-L40)
[^s14]: [Decisions of 2026-11-26](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-format.md#L38-L44)
[^s15]: [Owners' restore as a phase](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-format.md#L405-L405)
[^s16]: [The waypoints found table](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/waypoints.rs#L38-L42)
[^s17]: [Only phases 1 and 2 built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-format.md#L3-L4)

## Related

- uses: [SQLite (rusqlite)](../technologies/sqlite.md)
- uses: [World snapshot (regions and zones)](../formats/world-snapshot.md)
- part-of: [vox-server](../programs/vox-server.md)
- relates-to: [Litestream backup to R2](../services/litestream-backup.md)
- relates-to: [Bag and items](../game/bag-and-items.md)
- relates-to: [Planet edits may not be backed up](../risks/risk-planet-edits-not-backed-up.md)
