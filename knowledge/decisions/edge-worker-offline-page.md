---
type: Decision
id: edge-worker-offline-page
title: The edge Worker shows an offline page
description: When the servers cannot be reached, the edge Worker answers the API with a 503 and page requests to the servers with a static offline page, instead of a Cloudflare error.
tags:
  - hosting
  - cloudflare
  - site
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/edge-worker-offline-page.md
    title: "Old note: the first decision and its reasons"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L106-L113"
    title: Which statuses count as down
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L204-L219"
    title: The offline answers
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/offline.tsx#L1-L62"
    title: The offline page
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/api/client.ts#L15-L43"
    title: The site sends the visitor to the offline page
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L28-L29"
    title: Offline as built on Containers
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L217-L229"
    title: What visitors see during an outage
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/build.ts#L68-L84"
    title: The page is built into the Worker's files
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/back.ts#L1-L18"
    title: Where Try again goes
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L44-L50"
    title: The servers run in a container behind the Worker
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L124-L124"
    title: "The offline answer's headers: never stored"
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L36-L43"
    title: The Worker's buckets for downloads and packs
links:
  - rel: relates-to
    to: edge-worker
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: host-on-cloudflare-containers
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: cloudflare
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
x-vox-state: built
---

# Decision

On 2026-11-27 a Worker on `vox.fail/*` was put in front of the servers. When they could not be reached, it showed a static page about Vox that said it was offline.[^s1]

# Why

The server was then a dev machine behind a tunnel and was sometimes off. Visitors should see what Vox is, not a Cloudflare error. Cloudflare's custom error pages were rejected because they give less control over which request gets which answer.[^s1]

# Today

The servers now run in a container, and the Worker serves the site itself. The offline behaviour stayed, with a changed trigger.[^s6][^s10]

- "Down" means status 502, 504, 520 to 527 or 530. A 503 is left alone, because the directory uses it for "busy".[^s2]
- `/api/` gets a 503 JSON error that starts "vox is offline".[^s3]
- A page request that goes to the servers gets the offline page with status 503, never cached.[^s3][^s11]
- A world's socket gets the error itself.[^s3]
- Normal pages load from the Worker even in an outage. The site's API client sees the offline answer and moves to the offline page.[^s5][^s6]
- The page has a Try again button, which only returns to a path on this site, a link to report a problem on GitHub, and screenshots from the repository.[^s4][^s8][^s9]
- A signed-out visitor may still see the normal front page from a cached world list, until they sign in or press Play. The caching has not been verified on Cloudflare.[^s7]

The older note said every request passed through unchanged while the server was up. That is no longer true: the [edge Worker](../apps/edge-worker.md) now serves files, downloads and packs itself.[^s1][^s6][^s12]

[^s1]: [Old note: the first decision and its reasons](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/edge-worker-offline-page.md)
[^s2]: [Which statuses count as down](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L106-L113)
[^s3]: [The offline answers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L204-L219)
[^s4]: [The offline page](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/offline.tsx#L1-L62)
[^s5]: [The site sends the visitor to the offline page](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/api/client.ts#L15-L43)
[^s6]: [Offline as built on Containers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L28-L29)
[^s7]: [What visitors see during an outage](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L217-L229)
[^s8]: [The page is built into the Worker's files](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/build.ts#L68-L84)
[^s9]: [Where Try again goes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/back.ts#L1-L18)
[^s10]: [The servers run in a container behind the Worker](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L44-L50)
[^s11]: [The offline answer's headers: never stored](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L124-L124)
[^s12]: [The Worker's buckets for downloads and packs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L36-L43)

## Related

- relates-to: [Edge Worker (apps/edge)](../apps/edge-worker.md)
- depends-on: [Host vox.fail on Cloudflare Containers](host-on-cloudflare-containers.md)
- uses: [Cloudflare](../technologies/cloudflare.md)
