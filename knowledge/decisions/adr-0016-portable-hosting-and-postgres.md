---
type: Decision
id: adr-0016-portable-hosting-and-postgres
title: "ADR 0016: Cloudflare first, portable always"
description: Run on Cloudflare first but stay movable to Kubernetes or elsewhere, and prepare for Postgres. The container images and Helm chart exist; the Postgres preparation and CI Helm test do not.
tags:
  - decision
  - hosting
  - cloudflare
  - database
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0016-portable-hosting-and-postgres.md
    title: ADR 0016
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/helm/README.md#L1-L40"
    title: The Helm chart
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L36-L50"
    title: R2 buckets, Durable Object and containers
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container.ts#L55-L82"
    title: What the Durable Object stores
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/litestream.yml
    title: Litestream replication over S3
  - id: s6
    resource: https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows
    title: CI workflows
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L55"
    title: The SQLite dependency
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L28-L35"
    title: Accounts table in SQLite
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/packs.rs#L39-L48"
    title: Where uploaded packs are kept
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L605-L618"
    title: Support bundles in the Worker
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/helm/vox/values.yaml#L142-L146"
    title: The edge's own image
links:
  - rel: relates-to
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: edge-worker
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: cloudflare
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: litestream-backup
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: sqlite
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: host-on-cloudflare-containers
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Decision

1. The Worker stays thin: routing, caching, rate limits and waking containers.
2. vox-directory stays a container image, on Cloudflare Containers or the Helm chart.
3. No Cloudflare-only store (D1, KV, Durable Object state) is a source of truth.
4. Storage goes through the S3 API, and settings come from environment variables with the same names everywhere.
5. CI deploys the Helm chart to a throwaway cluster and smoke tests each release.
6. Postgres comes later, when one SQLite writer or one instance is not enough. Until then: a `Store` trait, numbered migrations for both engines, portable SQL, sqlx, pack blobs in object storage, and tests on both engines.

The record still says "proposed".[^s1]

# Why

vox.fail runs on Cloudflare, but should be movable to self-managed Kubernetes or another provider and be able to outgrow SQLite.[^s1]

# Alternatives

All on Workers with D1, KV and Durable Objects (fast to build, impossible to move) and Kubernetes now (more to run than an alpha needs) were rejected.[^s1]

# Today

- A Helm chart runs the directory and the world servers from one image, behind an nginx edge with its own image.[^s2][^s11]
- On Cloudflare, Litestream replicates the SQLite databases to R2 through an `s3://` URL. The Durable Object stores which shard it is.[^s5][^s4]
- The Worker uses R2 through Workers bindings, not the S3 API, for downloads, signed packs and support bundles. The support bundle code lives in the Worker.[^s3][^s10]
- No workflow in `.github/workflows` deploys the Helm chart.[^s6]
- The Postgres preparation has not been done: the code uses rusqlite, the schema uses `COLLATE NOCASE`, and uploaded pack zips are blobs in the database.[^s7][^s8][^s9]

[^s1]: [ADR 0016](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0016-portable-hosting-and-postgres.md)
[^s2]: [The Helm chart](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/helm/README.md#L1-L40)
[^s3]: [R2 buckets, Durable Object and containers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L36-L50)
[^s4]: [What the Durable Object stores](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container.ts#L55-L82)
[^s5]: [Litestream replication over S3](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/litestream.yml)
[^s6]: [CI workflows](https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows)
[^s7]: [The SQLite dependency](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L55)
[^s8]: [Accounts table in SQLite](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L28-L35)
[^s9]: [Where uploaded packs are kept](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/packs.rs#L39-L48)
[^s10]: [Support bundles in the Worker](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L605-L618)
[^s11]: [The edge's own image](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/helm/vox/values.yaml#L142-L146)

## Related

- relates-to: [vox.fail production](../services/vox-fail.md)
- relates-to: [Edge Worker (apps/edge)](../apps/edge-worker.md)
- relates-to: [Cloudflare](../technologies/cloudflare.md)
- relates-to: [Litestream backup to R2](../services/litestream-backup.md)
- relates-to: [SQLite (rusqlite)](../technologies/sqlite.md)
- relates-to: [Host vox.fail on Cloudflare Containers](host-on-cloudflare-containers.md)
