---
type: Decision
id: host-on-cloudflare-containers
title: Host vox.fail on Cloudflare Containers
description: "vox.fail runs on Cloudflare (2026-11-27): a Worker serves the site, one container runs the directory and worlds and sleeps when idle, and Litestream streams SQLite to R2."
tags:
  - hosting
  - deployment
  - cloudflare
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L1-L56"
    title: Status, as-built notes and the owner's choices
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L1-L7"
    title: What the Worker serves and passes on
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container.ts#L20-L35"
    title: Idle time and container size
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L19-L66"
    title: Routes, R2 buckets, shard settings
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L1-L18"
    title: The container's start
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L247-L271"
    title: Releases and rollback
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L242-L262"
    title: Costs and limits
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/cloudflare-hosting-design.md
    title: "Old design note: storage and Container storage reasons"
  - id: s9
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md
    title: Unverified items at 0.9.3
  - id: s20
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L62-L121"
    title: What is restored at start
  - id: s11
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/litestream.yml
    title: Every database under the data folder is streamed
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L789"
    title: Paths that go to the containers
links:
  - rel: supersedes
    to: self-hosted-server-behind-a-tunnel
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: cloudflare
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: relates-to
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: litestream-backup
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: edge-worker
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

On 2026-11-27 the owner approved moving vox.fail off a server he ran onto Cloudflare. The dev server and its tunnel were retired.[^s1] The choices were:[^s1]

- Keep SQLite and stream it to R2 with Litestream. Do not rewrite for D1.
- Sleep when idle, not always on.
- Start with the `basic` instance (1/4 vCPU, 1 GiB) and raise it if needed.[^s1]

# Why

The design states the choices but gives few reasons for leaving the tunnel host.[^s1] A sleeping container keeps a quiet month near the $5 Workers Paid plan. That is an estimate, not a bill.[^s7] Container disks are temporary, and container snapshots were tied to one image version, so the data lives in R2.[^s8]

# Alternatives

- Cloudflare D1 instead of SQLite: rejected, it needs a rewrite.[^s1][^s8]
- Always on: rejected in favour of sleeping.[^s1]

# Today

- The `vox-edge` Worker has routes for `vox.fail/*` and `vox.directory/*` (no live check of vox.directory is recorded). It serves the site itself and passes `/api/`, `/auth/`, `/w/`, `/mcp` and the OAuth metadata paths to the containers.[^s2][^s4][^s12]
- The container sleeps after 15 minutes without requests or open world sockets. It is `standard-1` (4 GiB), not `basic`: a planet tile holds about 1 GB and froze the servers in 1 GiB (measured 2026-12-04).[^s3][^s7]
- Each start writes the signing key from a secret, restores the databases from R2, then runs the servers under Litestream.[^s5]
- Shards are built but off (`VOX_SHARDS` is `1`).[^s4]
- A release builds the image and deploys with Wrangler. A running container keeps its old image until it sleeps.[^s6]
- Cold start and the cost of a real month are not recorded.[^s1][^s8] Litestream streams every database, and the start script restores `bags.db` and each listed planet tile from R2.[^s20][^s11] But the 0.9.3 state note still carries an older warning that no backup of the planet tile's database was found there, so planet edits may not survive a restart (see [the risk](../risks/risk-planet-edits-not-backed-up.md)). No record shows either restore checked on the live site.[^s9]

The [edge Worker](../apps/edge-worker.md) and [deploy steps](../playbooks/deploy-vox-fail.md) have their own notes.[^s6]

[^s1]: [Status, as-built notes and the owner's choices](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L1-L56)
[^s2]: [What the Worker serves and passes on](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L1-L7)
[^s3]: [Idle time and container size](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container.ts#L20-L35)
[^s4]: [Routes, R2 buckets, shard settings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L19-L66)
[^s5]: [The container's start](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L1-L18)
[^s6]: [Releases and rollback](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L247-L271)
[^s7]: [Costs and limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L242-L262)
[^s8]: [Old design note: storage and Container storage reasons](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/architecture/cloudflare-hosting-design.md)
[^s9]: [Unverified items at 0.9.3](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md)
[^s20]: [What is restored at start](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L62-L121)
[^s11]: [Every database under the data folder is streamed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/litestream.yml)
[^s12]: [Paths that go to the containers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L789)

## Related

- supersedes: [Host vox.fail on one server behind a tunnel (superseded)](self-hosted-server-behind-a-tunnel.md)
- uses: [Cloudflare](../technologies/cloudflare.md)
- relates-to: [vox.fail production](../services/vox-fail.md)
- relates-to: [Litestream backup to R2](../services/litestream-backup.md)
- relates-to: [Edge Worker (apps/edge)](../apps/edge-worker.md)
