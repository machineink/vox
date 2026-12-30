---
type: Technology
id: cloudflare
title: Cloudflare
description: "vox.fail runs on Cloudflare: a Worker, a Durable Object that runs one container with the servers, R2 buckets for data and downloads, and Email Service for codes."
tags:
  - technology
  - cloudflare
  - hosting
  - production
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L6-L29"
    title: Request flow and container behaviour
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L26-L66"
    title: Routes, bindings, container and variables
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container.ts#L1-L51"
    title: The Durable Object and container size
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/build.ts#L1-L22"
    title: Worker file size limit
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L31-L44"
    title: Plan and one-time setup
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L170-L188"
    title: Email
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L504-L513"
    title: Tunnel for self-hosting
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/cloudflare-setup.sh#L156-L184"
    title: R2 buckets
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L789"
    title: Paths that go to the container
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L428-L440"
    title: Zone settings that must stay
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/cloudflare-setup.sh#L77-L78"
    title: The script turns both rewriters off
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L78-L80"
    title: The API, auth, world and OAuth metadata paths
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/ports.ts#L7-L8"
    title: The MCP paths
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L471-L475"
    title: Hosting Vox yourself
links:
  - rel: derived-from
    to: host-on-cloudflare-containers
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: edge-worker
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: r2-storage
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: deploy-vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What Vox uses

| Product | Use |
| --- | --- |
| Workers | `vox-edge` serves the site and assets, has routes for vox.fail and vox.directory (no live check of vox.directory is recorded), and passes `/api/`, `/auth/`, `/w/`, `/mcp` and the OAuth metadata paths on[^s1][^s2][^s9][^s12][^s13] |
| Durable Objects | `VoxServers` starts, watches and relays to the container[^s2][^s3] |
| Containers | One container with the directory, `vox-host` and Litestream[^s1][^s2] |
| R2 | Database replicas, downloads, packs, support bundles, debug symbols[^s2][^s8] |
| Email Service | Verification codes, when configured[^s6] |

# Limits and behaviour

- Containers need the Workers Paid plan.[^s5]
- The container sleeps after 15 minutes with no requests and no open world sockets; the disk is then restored from R2 at the next start.[^s1][^s3]
- Its size is `standard-1` (4 GiB). A planet tile alone holds about 1 GB with a player on it (measured 2026-12-04), so `basic` froze the servers.[^s3] The diagram in `deploy/README.md` still says `basic`.[^s1]
- A Worker file may be at most 25 MiB, so the browser client ships compressed.[^s4]
- `VOX_SHARDS` is `1`: one container. More shards are possible and off.[^s2]

Cloudflare Tunnel is only used for self-hosting, not by vox.fail.[^s7][^s14]

# Zone settings that must stay

- Rocket Loader and Email Address Obfuscation stay off: they rewrite pages, which the content policy then blocks.[^s10][^s11]
- Bot Fight Mode stays off, or is skipped for `/w/`, because the desktop client cannot answer a challenge.[^s10]

`cloudflare-setup.sh` sets the first two but not Bot Fight Mode, so check that one by hand.[^s11]

[^s1]: [Request flow and container behaviour](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L6-L29)
[^s2]: [Routes, bindings, container and variables](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L26-L66)
[^s3]: [The Durable Object and container size](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container.ts#L1-L51)
[^s4]: [Worker file size limit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/build.ts#L1-L22)
[^s5]: [Plan and one-time setup](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L31-L44)
[^s6]: [Email](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L170-L188)
[^s7]: [Tunnel for self-hosting](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L504-L513)
[^s8]: [R2 buckets](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/cloudflare-setup.sh#L156-L184)
[^s9]: [Paths that go to the container](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L789)
[^s10]: [Zone settings that must stay](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L428-L440)
[^s11]: [The script turns both rewriters off](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/cloudflare-setup.sh#L77-L78)
[^s12]: [The API, auth, world and OAuth metadata paths](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L78-L80)
[^s13]: [The MCP paths](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/ports.ts#L7-L8)
[^s14]: [Hosting Vox yourself](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L471-L475)

## Related

- implements: [Host vox.fail on Cloudflare Containers](../decisions/host-on-cloudflare-containers.md)
- relates-to: [vox.fail production](../services/vox-fail.md)
- relates-to: [Edge Worker (apps/edge)](../apps/edge-worker.md)
- relates-to: [R2 buckets](../services/r2-storage.md)
- relates-to: [Deploy vox.fail](../playbooks/deploy-vox-fail.md)
