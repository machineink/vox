---
type: Service
id: vox-fail
title: vox.fail production
description: "The live site: a Cloudflare Worker, a Durable Object and one container with the directory, world host and MCP server, sleeping after 15 idle minutes."
tags:
  - production
  - cloudflare
  - hosting
  - vox-fail
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L1-L37"
    title: How vox.fail runs
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container.ts#L1-L39"
    title: Durable Object, idle time and size
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc
    title: Routes, buckets and shard settings
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args
    title: Listed worlds and directory flags
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args
    title: World host flags and caps
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L195-L265"
    title: What wakes it, costs and limits
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/release.yml#L1-L40"
    title: Releases deploy it
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L1-L17"
    title: Start sequence
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L40"
    title: Unverified on the live site
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.4.1.md#L10-L21"
    title: Container size change
  - id: s11
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/deployment.md
    title: Older tunnel deployment
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L789"
    title: Paths that go to the container
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/vox-supervise#L98-L116"
    title: When MCP starts
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L497-L503"
    title: Caps and program defaults
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/cloudflare-hosting-design.md#L17"
    title: The tunnel deploy is retired
links:
  - rel: derived-from
    to: host-on-cloudflare-containers
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: scale-production-in-steps
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: edge-worker
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: world-host-service
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: directory-service
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: litestream-backup
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: r2-storage
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: cloudflare
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
---

# What runs

| Part | Job |
| --- | --- |
| [Edge Worker](../apps/edge-worker.md) | serves the site, packs and downloads; routed for `vox.fail` and `vox.directory`[^s3] |
| Durable Object `VoxServers` | starts and watches the container[^s2] |
| Container | the [directory](directory-service.md), the [world host](world-host-service.md), [MCP](mcp-service.md) if its secret is set, and [Litestream](litestream-backup.md)[^s1][^s8][^s13] |

Older notes describe one Linux machine behind a Cloudflare Tunnel. That path is retired.[^s11][^s1][^s15]

# Worlds and caps

The directory lists Limbo, Home, Ember, Lumen, The Moon, Generated Town, The Dark Sea and Orbit.[^s4] Each world takes 24 players and 20 watchers. These are estimates, not measurements.[^s5]

# Differences from program defaults

- 24 and 20 instead of 100 and 200.[^s5][^s14]
- Worlds start on demand and stop after 10 idle minutes; Limbo stays.[^s5]
- No world snapshots; R2 holds the history.[^s5]
- Solo dungeons are on, in both the directory and the host.[^s4][^s5]
- One shard (`VOX_SHARDS=1`).[^s3]

# Sleep and wake

The container sleeps after 15 minutes with no requests and no open sockets. The next call to `/api/`, `/auth/`, `/w/`, `/mcp` or the OAuth metadata paths starts it: restore from R2, then the servers. The Worker's own files do not wake it. In the code, a signed-out visit is answered from a cached world list, and only a visit at a location with no copy (kept for up to an hour) wakes the container. This has not been verified on Cloudflare.[^s1][^s2][^s6][^s8][^s12] It is `standard-1` (4 GiB, half a vCPU) since a fall to the planet froze the 1 GiB `basic` size.[^s6][^s10] The diagram in `deploy/README.md` still says basic.[^s1]

# Releases

A `v*` tag builds the image and deploys Worker and container. A running container keeps its old image until it next sleeps.[^s7][^s1]

# Not checked live

As last recorded: server-decided movement and the crypt over a real network, the bag routes, crossing and wake timings, shards, and a backup of planet tiles. So nobody is recorded as having played signed in there to test the quest, solo crypt entry or movement.[^s9]

Also not checked live: that the cached world list keeps the container asleep.[^s1][^s6]

[^s1]: [How vox.fail runs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L1-L37)
[^s2]: [Durable Object, idle time and size](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container.ts#L1-L39)
[^s3]: [Routes, buckets and shard settings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc)
[^s4]: [Listed worlds and directory flags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args)
[^s5]: [World host flags and caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args)
[^s6]: [What wakes it, costs and limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L195-L265)
[^s7]: [Releases deploy it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/release.yml#L1-L40)
[^s8]: [Start sequence](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L1-L17)
[^s9]: [Unverified on the live site](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L40)
[^s10]: [Container size change](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.4.1.md#L10-L21)
[^s11]: [Older tunnel deployment](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/deployment.md)
[^s12]: [Paths that go to the container](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L789)
[^s13]: [When MCP starts](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/vox-supervise#L98-L116)
[^s14]: [Caps and program defaults](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L497-L503)
[^s15]: [The tunnel deploy is retired](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/cloudflare-hosting-design.md#L17)

## Related

- implements: [Host vox.fail on Cloudflare Containers](../decisions/host-on-cloudflare-containers.md)
- relates-to: [Scale production in four steps](../decisions/scale-production-in-steps.md)
- depends-on: [Edge Worker (apps/edge)](../apps/edge-worker.md)
- depends-on: [World host service in production](world-host-service.md)
- depends-on: [Directory service in production](directory-service.md)
- depends-on: [Litestream backup to R2](litestream-backup.md)
- depends-on: [R2 buckets](r2-storage.md)
- uses: [Cloudflare](../technologies/cloudflare.md)
