---
type: Web App
id: edge-worker
title: Edge Worker (apps/edge)
description: "The Cloudflare Worker for vox.fail and vox.directory: serves the site, packs and downloads, refuses internal paths, passes the rest to a Durable Object's container."
tags:
  - cloudflare
  - edge
  - web
  - production
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L1-L7"
    title: What the Worker does
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L77-L90"
    title: Passed-on and refused paths
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/README.md
    title: Routes, offline behaviour, build
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container.ts#L1-L32"
    title: The Durable Object
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container.ts#L91-L246"
    title: Cold start answers, replacing hung servers, socket relay
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc
    title: Routes, buckets, container
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/offline.tsx#L1-L4"
    title: The offline page
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/ports.ts
    title: Ports by path
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L343-L440"
    title: World list copy and signed-out answer
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L561-L604"
    title: Installer redirect
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L611-L722"
    title: Support bundle upload
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L217-L223"
    title: Caching not verified on Cloudflare
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L773-L775"
    title: Internal paths answer 404
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L789"
    title: What is passed to the servers, /mcp included
links:
  - rel: depends-on
    to: cloudflare
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: bun-and-web-stack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: derived-from
    to: edge-worker-offline-page
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: host-on-cloudflare-containers
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: part-of
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: site
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: r2-storage
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is for

`vox-edge` is the front door of vox.fail, and has a route for vox.directory too (no live check of that one is recorded). It answers what it can from its own files and R2, and sends only what needs the servers on to the container.[^s1][^s6]

| Path | Answered by |
| --- | --- |
| pages, `/assets/`, `/data/`, `/pkg/` | the Worker's files (`/pkg/` in the brotli or gzip copy)[^s1][^s3] |
| `/packs/` | the `vox-packs` bucket, by hash or head name only[^s6][^s3] |
| `/dl/` | the `vox-dl` bucket, a fixed list of key shapes[^s3][^s6] |
| `/download/<platform>` | a redirect to the current launcher installer on GitHub[^s10] |
| `/api/support` | checks a support bundle and keeps it in `vox-support`[^s6][^s11] |
| `/api/`, `/auth/`, `/w/`, OAuth metadata, `/mcp` | the servers[^s2][^s8][^s14] |

# Refused from outside

`/api/world/`, `/api/host/`, `/w/<id>/link`, `/link` and the directory's support admit, may-read and grant routes get 404. With more than one shard, `/api/world/` with the world secret passes.[^s2][^s13]

# The Durable Object

`VoxServers` starts the container on the first request, waits for both servers, and relays world sockets. It sleeps after 15 idle minutes and stays awake while sockets are open. A world socket during a cold start gets 503 with a retry time. Servers that stop answering are stopped and replaced.[^s4][^s5]

# When the servers are down

`/api/` answers 503 JSON, a page request gets the offline page (`/_offline/`), and a socket gets the error.[^s1][^s3][^s7] `GET /api/worlds` is kept in the edge cache for up to an hour, and a signed-out `/api/me` is answered from it, so in the code a page view need not wake the container. This has not been verified on Cloudflare.[^s9][^s12]

# Build

`bun run build` puts the site, `assets/`, `data/` and the offline page in `dist/`; `bun test` checks it against stand-ins. Releases deploy it.[^s3]

[^s1]: [What the Worker does](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L1-L7)
[^s2]: [Passed-on and refused paths](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L77-L90)
[^s3]: [Routes, offline behaviour, build](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/README.md)
[^s4]: [The Durable Object](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container.ts#L1-L32)
[^s5]: [Cold start answers, replacing hung servers, socket relay](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container.ts#L91-L246)
[^s6]: [Routes, buckets, container](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc)
[^s7]: [The offline page](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/offline.tsx#L1-L4)
[^s8]: [Ports by path](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/ports.ts)
[^s9]: [World list copy and signed-out answer](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L343-L440)
[^s10]: [Installer redirect](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L561-L604)
[^s11]: [Support bundle upload](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L611-L722)
[^s12]: [Caching not verified on Cloudflare](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L217-L223)
[^s13]: [Internal paths answer 404](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L773-L775)
[^s14]: [What is passed to the servers, /mcp included](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L789)

## Related

- uses: [Cloudflare](../technologies/cloudflare.md)
- uses: [Bun and the web stack](../technologies/bun-and-web-stack.md)
- implements: [The edge Worker shows an offline page](../decisions/edge-worker-offline-page.md)
- implements: [Host vox.fail on Cloudflare Containers](../decisions/host-on-cloudflare-containers.md)
- part-of: [vox.fail production](../services/vox-fail.md)
- relates-to: [vox.fail site (apps/site)](site.md)
- relates-to: [R2 buckets](../services/r2-storage.md)
