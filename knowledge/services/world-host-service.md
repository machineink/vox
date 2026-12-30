---
type: Service
id: world-host-service
title: World host service in production
description: "vox-host in vox.fail's container on port 7790: eight worlds, on-demand start, 24 players and 20 watchers per world, no local snapshots, shards off."
tags:
  - production
  - service
  - server
  - caps
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args
    title: Flags on the first container
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.shard.args
    title: Flags on later shards
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/vox-supervise#L12-L20"
    title: Memory setting
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L57-L66"
    title: Shard count
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L35-L53"
    title: Movement defaults
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container.ts#L30-L35"
    title: Container size
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L497-L502"
    title: Caps are estimates
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.6.0.md#L105-L112"
    title: Sessions wait on pins
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L40"
    title: Unverified on the live site
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/vox-supervise#L83-L99"
    title: The host starts after the directory
links:
  - rel: depends-on
    to: vox-host
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: runs
  - rel: part-of
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: world-wire-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: depends-on
    to: directory-service
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: litestream-backup
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: shards
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: dungeons-and-instances
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What runs

[vox-host](../programs/vox-host.md) holds every world in one process, after the [directory](directory-service.md) is up.[^s1][^s10]

| Setting | Value |
| --- | --- |
| Listen, data | `0.0.0.0:7790`, `/var/lib/vox` |
| Worlds (port alias) | `limbo` 7780, `home` 7781, `ember` 7782, `sea` 7783, `orbit` 7784, `lumen` 7785, `moon` 7786, `town` 7787 |
| Players, watchers per world | 24, 20 |
| `--idle-stop` | 10 minutes |
| `--warm-max` | 3 empty worlds |
| `--keep`, `--limbo` | `limbo`, `:7780` |
| Dungeons | `--instances`, `--solo-dungeons` |
| Snapshots | `--no-snapshots` |
| `--packs` | `/var/lib/vox/packs` |
| `--shard-warm` | `https://vox.fail` |

[^s1]

No flag sets movement, so server-decided movement is on and shadow walk off (the program's defaults).[^s1][^s5] As last recorded, nobody had checked it over a real network on vox.fail.[^s9]

The caps are estimates from the code, not measurements.[^s1][^s7] There is no `--releases`, so pinned world sessions do not run here; the 0.6.0 notes said they wait for pins kept in R2.[^s1][^s8]

# Memory

The container is `standard-1` (4 GiB). A planet tile with a player takes about 1 GB.[^s6][^s1] `MALLOC_ARENA_MAX=2` is set because a tile with one player held about 1.2 GB without it, against about 370 MB with it (measured 2026-12-04).[^s3]

# Shards

`VOX_SHARDS` is 1, so there is one container.[^s4] A later shard would run `vox-host` alone with `host.shard.args`: only the planets and the town, the directory reached at `https://vox.fail`, and no Limbo, Sea, Orbit or instances.[^s2]

[^s1]: [Flags on the first container](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args)
[^s2]: [Flags on later shards](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.shard.args)
[^s3]: [Memory setting](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/vox-supervise#L12-L20)
[^s4]: [Shard count](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L57-L66)
[^s5]: [Movement defaults](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L35-L53)
[^s6]: [Container size](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container.ts#L30-L35)
[^s7]: [Caps are estimates](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L497-L502)
[^s8]: [Sessions wait on pins](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.6.0.md#L105-L112)
[^s9]: [Unverified on the live site](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L40)
[^s10]: [The host starts after the directory](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/vox-supervise#L83-L99)

## Related

- runs: [vox-host](../programs/vox-host.md)
- part-of: [vox.fail production](vox-fail.md)
- speaks: [World wire protocol (version 22)](../protocols/world-wire-protocol.md)
- depends-on: [Directory service in production](directory-service.md)
- depends-on: [Litestream backup to R2](litestream-backup.md)
- relates-to: [Shards](../systems/shards.md)
- relates-to: [Dungeons and instances](../game/dungeons-and-instances.md)
