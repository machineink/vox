---
type: Data Format
id: world-snapshot
title: World snapshot (regions and zones)
description: Snapshots store changed zones as content-addressed zstd blobs, grouped into regions and listed by a manifest, kept a week. vox.fail runs with snapshots turned off.
tags:
  - data-format
  - snapshots
  - storage
  - backup
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/zone.rs#L1-L62"
    title: Zone blob layout, hash and written version
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/zone.rs#L63-L79"
    title: Zone caps
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/region.rs#L1-L35"
    title: Region blob
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/store.rs#L1-L21"
    title: Store, manifests, retention
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/store.rs#L178-L216"
    title: Manifest fields
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/snapshot.rs#L139-L187"
    title: When a snapshot is taken and what is trimmed
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/main.rs#L9-L18"
    title: Flags and restore
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/oxen.rs#L1-L12"
    title: Oxen store
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L1-L25"
    title: Production flags
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L232-L236"
    title: Defaults
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/store.rs#L466-L500"
    title: Copying a snapshot
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/store.rs#L506-L548"
    title: Pruning
  - id: s13
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/zones-and-regions.md
    title: The older note on zone size
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/snapshot.rs#L87-L96"
    title: A planet tile writes only edited chunks
links:
  - rel: part-of
    to: vox-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: world-persistence
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: derived-from
    to: oxen-snapshot-store
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: zones-and-regions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: litestream-backup
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

A snapshot is a world's state at a moment, stored so that unchanged parts are shared.[^s4]

| Piece | What it is |
| --- | --- |
| Zone blob (`VOXR`) | 16 x 16 chunk columns (128 m at 0.25 m blocks): chunks, entities, light, each section zstd |
| Region blob (`VOXG`) | 32 x 32 zones (4,096 m): the hashes of its zones |
| Manifest (format 2) | `snapshots/<id>.json`: region hashes, a root hash, edit number, palette version, scripts, pack identity |

[^s1][^s3][^s5]

Older notes give zones as 256 m; that was at 0.5 m blocks.[^s13][^s1] The magic `VOXR` stays from when zones were called regions, so stored hashes stay valid.[^s1]

## Rules

- A hash is the first 16 bytes of BLAKE3. A zone's hash covers the uncompressed data, so compressing differently does not change its identity.[^s1][^s4]
- Zone formats 1, 2 and 3 are read; 3 (with light) is written.[^s1]
- At most 4,096 chunks and 4,000 entities a zone.[^s2]
- Blobs live at `blobs/<first two of hash>/<hash>`.[^s4]
- Snapshots older than 7 days are dropped, the newest is always kept, and blobs no kept snapshot names are deleted.[^s4][^s12]

## On a server

`vox-server` snapshots by default every 5 minutes and on closing, into `<db>.snapshots/`. The server then trims its edit log back to the oldest snapshot kept.[^s6][^s7][^s10] A planet tile writes only edited chunks, because its ground is generated.[^s14] Restore with the world closed: `--list-snapshots`, `--restore <id|latest>` or `--restore-at <unix time>`; the present state is snapshotted first.[^s7] With `--oxen` the folder is an Oxen repository with a commit per snapshot, and old history is squashed.[^s8] A release can copy a snapshot to a folder that is never pruned.[^s11]

## Production

vox.fail runs `vox-host` with `--no-snapshots`: the container's disk is lost at restart, and [Litestream's copy](../services/litestream-backup.md) is the history.[^s9] So none of this restores a world on vox.fail.[^s9]

[^s1]: [Zone blob layout, hash and written version](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/zone.rs#L1-L62)
[^s2]: [Zone caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/zone.rs#L63-L79)
[^s3]: [Region blob](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/region.rs#L1-L35)
[^s4]: [Store, manifests, retention](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/store.rs#L1-L21)
[^s5]: [Manifest fields](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/store.rs#L178-L216)
[^s6]: [When a snapshot is taken and what is trimmed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/snapshot.rs#L139-L187)
[^s7]: [Flags and restore](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/main.rs#L9-L18)
[^s8]: [Oxen store](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/oxen.rs#L1-L12)
[^s9]: [Production flags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L1-L25)
[^s10]: [Defaults](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L232-L236)
[^s11]: [Copying a snapshot](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/store.rs#L466-L500)
[^s12]: [Pruning](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-format/src/store.rs#L506-L548)
[^s13]: [The older note on zone size](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/zones-and-regions.md)
[^s14]: [A planet tile writes only edited chunks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/snapshot.rs#L87-L96)

## Related

- part-of: [vox-format](../crates/vox-format.md)
- supports: [World persistence](../systems/world-persistence.md)
- implements: [Oxen as a snapshot store](../decisions/oxen-snapshot-store.md)
- implements: [Zones are 16 x 16 chunk columns, regions are 32 x 32 zones](../decisions/zones-and-regions.md)
- relates-to: [Litestream backup to R2](../services/litestream-backup.md)
