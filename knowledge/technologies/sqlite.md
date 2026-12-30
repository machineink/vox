---
type: Technology
id: sqlite
title: SQLite (rusqlite)
description: SQLite through rusqlite (bundled) holds the directory's data and each world's chunks, edit log and state; queries are parameterised and production streams copies to R2.
tags:
  - technology
  - sqlite
  - persistence
  - database
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L55"
    title: rusqlite with bundled SQLite
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L24-L45"
    title: Directory database settings and tables
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L11-L21"
    title: World database tables
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/persist.rs#L30-L61"
    title: Periodic save and snapshot
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L228-L239"
    title: Default save and snapshot intervals
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/main.rs#L9-L20"
    title: Snapshots and restore
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/inventory.rs#L76-L94"
    title: The shared bag database
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L270-L294"
    title: The atlas tile list
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/litestream.yml#L11-L28"
    title: Streaming to R2
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L187"
    title: SQL is parameterised
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L1-L24"
    title: Snapshots off on vox.fail
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0016-portable-hosting-and-postgres.md#L26-L28"
    title: SQLite until a later move to Postgres
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/main.rs#L112-L112"
    title: The default database name
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/technologies/sqlite-persistence.md#L19-L19"
    title: The older note saying no backup job
links:
  - rel: relates-to
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-persistence
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: litestream-backup
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-planet-edits-not-backed-up
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

SQLite is the only database. It comes through `rusqlite` 0.37 with the `bundled` feature, so no system SQLite is needed.[^s1][^s12]

# The files

| File | Owner | Holds |
| --- | --- | --- |
| `directory.db` (by `--db`) | `vox-directory` | Accounts, sessions, characters, identities and the rest; WAL, 5 s busy timeout[^s2][^s13] |
| one per world | `vox-server`, `vox-host` | `meta`, `chunks`, `chunk_state`, `edits` and the world's other tables; WAL[^s3] |
| bag database | host's worlds | Players' bags, shared between worlds, WAL, 1 s busy timeout[^s7] |
| `atlas-<name>.db` | `vox-host` | Which atlas tiles exist[^s8] |

Sessions are stored as a hash, not the cookie value.[^s2]

# Saving

A world writes changed chunks, states and the edit log in one transaction. The default is every 3 s. Snapshots are separate: every 300 s and on closing by default, kept a week, in `<db>.snapshots/`.[^s4][^s5][^s6] A closed world can be rolled back with `--restore` or `--restore-at`; the restore snapshots first, so it can be undone.[^s6]

# Production

vox.fail runs `vox-host` with `--no-snapshots`, so it has no snapshot folders and no `--restore` to use.[^s11] Instead Litestream streams every `*.db` under the data folder to R2, takes a full copy each day and keeps 168 hours of history.[^s9]

# Rule

All SQL is parameterised. No string-built queries.[^s10]

Older notes said no backup job existed in the repository. Litestream is configured there now.[^s9][^s14]

[^s1]: [rusqlite with bundled SQLite](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L55)
[^s2]: [Directory database settings and tables](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L24-L45)
[^s3]: [World database tables](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/open.rs#L11-L21)
[^s4]: [Periodic save and snapshot](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/persist.rs#L30-L61)
[^s5]: [Default save and snapshot intervals](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L228-L239)
[^s6]: [Snapshots and restore](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/main.rs#L9-L20)
[^s7]: [The shared bag database](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/inventory.rs#L76-L94)
[^s8]: [The atlas tile list](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L270-L294)
[^s9]: [Streaming to R2](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/litestream.yml#L11-L28)
[^s10]: [SQL is parameterised](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L187)
[^s11]: [Snapshots off on vox.fail](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L1-L24)
[^s12]: [SQLite until a later move to Postgres](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0016-portable-hosting-and-postgres.md#L26-L28)
[^s13]: [The default database name](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/main.rs#L112-L112)
[^s14]: [The older note saying no backup job](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/technologies/sqlite-persistence.md#L19-L19)

## Related

- relates-to: [vox-server](../programs/vox-server.md)
- relates-to: [vox-directory](../programs/vox-directory.md)
- relates-to: [World persistence](../systems/world-persistence.md)
- relates-to: [Litestream backup to R2](../services/litestream-backup.md)
- relates-to: [Planet edits may not be backed up](../risks/risk-planet-edits-not-backed-up.md)
