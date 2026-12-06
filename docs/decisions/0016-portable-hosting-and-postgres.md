# ADR 0016: Cloudflare first, portable always; Postgres later

- **Status:** proposed
- **Date:** 2026-12-06
- **Decider:** the owner
- **Builds on:** [cloudflare-hosting.md](../design/cloudflare-hosting.md),
  [deploy/helm](../../deploy/helm/README.md)

## Context

vox.fail runs on Cloudflare (a Worker in front, the servers in Cloudflare Containers, SQLite
replicated to R2 by Litestream). A Helm chart exists too. The platform should run on Cloudflare
but be movable to self-managed Kubernetes or another provider, and outgrow SQLite.

## Decision

1. **The Worker stays thin:** routing, caching, rate limits, waking containers. No business rules
   and no data of record in it; the directory enforces its own limits too.
2. **vox-directory stays a container image**, run on Cloudflare Containers or, unchanged, by the
   Helm chart. It is not rewritten as a Worker.
3. **No Cloudflare-only store as a source of truth** (D1, KV, Durable Object state). A cache, if
   any, sits behind an interface with a portable twin.
4. **Storage through the S3 API**, so R2, S3, MinIO or GCS work alike. Configuration and secrets
   from environment variables named the same on every platform.
5. **CI deploys the Helm chart** to a throwaway cluster and runs the smoke tests on each release.
6. **Postgres later.** The move happens when the directory needs more than one instance, writes
   queue behind SQLite's one writer, or replicas are wanted. Until then: one storage layer
   (a `Store` trait), numbered migrations written for both engines, portable SQL only (no
   `COLLATE NOCASE`, no SQLite-only upserts or pragmas), sqlx instead of rusqlite, pack blobs
   moved to object storage, and tests run against both engines. Cutover is rehearsed on a copy,
   done in a short read-only window, with the last SQLite snapshot kept 30 days for rollback.

## Considered

- **All in on Workers** (D1, KV, Durable Objects for data). Fast to build, impossible to move.
- **Kubernetes now.** More to run than an alpha of 50 users needs.

## Consequences

- Some Cloudflare conveniences go unused.
- Database work costs a little more now so the Postgres move is a cutover, not a rewrite.
