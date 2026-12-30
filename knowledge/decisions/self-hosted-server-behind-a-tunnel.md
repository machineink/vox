---
type: Decision
id: self-hosted-server-behind-a-tunnel
title: Host vox.fail on one server behind a tunnel (superseded)
description: "Superseded on 2026-11-27: vox.fail was to run on one server behind a Cloudflare Tunnel and pull its own releases. No server ever ran the pull deploy. The tunnel setup remains only for people who host Vox themselves."
tags:
  - hosting
  - deployment
  - cloudflare
  - tunnel
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: deprecated
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/cloudflare-tunnel-hosting.md
    title: "Old note: tunnel decision, 2026-11-25"
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/cloudflare-managed-tunnel.md
    title: "Old note: scripted setup and managed tunnel"
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/pull-based-auto-deploy.md
    title: "Old note: pull-based deploys"
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L186-L193"
    title: What was retired
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L471-L516"
    title: Hosting Vox yourself today
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/cloudflared/config.yml#L1-L54"
    title: The tunnel config kept for self-hosting
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L94-L96"
    title: No server ever ran the pull deploy
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L42-L56"
    title: The dev server and its tunnel are retired
links:
  - rel: depends-on
    to: cloudflare
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: relates-to
    to: deploy-vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: superseded-by
    to: host-on-cloudflare-containers
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
superseded_by: /decisions/host-on-cloudflare-containers.md
x-vox-state: superseded
---

# Decision

vox.fail's first hosting design was one server, reached through a Cloudflare Tunnel. `cloudflared` was to dial out, so the machine needed no open ports or certificates, and its address stayed private. This dates from 2026-11-25 and replaced a Caddyfile.[^s1][^s6] On 2026-11-27 the zone and a tunnel managed in Cloudflare were set up by script.[^s2] The Cloudflare design calls the machine the owner's dev server, and retired it with its tunnel.[^s8]

Releases were to be pulled, not pushed. A `v*` tag built a bundle on GitHub. A timer on the server was to install it, check the directory answered, and roll back a release that failed.[^s3] No server ever ran this.[^s7]

# Why

The tunnel meant nothing had to be open on the machine.[^s1] Pulling meant GitHub needed no credential that could write to production.[^s3]

# Alternatives

For deploys, CI pushing over SSH was rejected because it put a production write credential in GitHub. A self-hosted runner was rejected because it would build Bevy and run CI code on the production box.[^s3]

# Today

Superseded the same day by [Cloudflare Containers](host-on-cloudflare-containers.md). The plan deleted the tunnel `vox` and removed the pull deploy (`vox-update` and its timer).[^s4][^s8] No server ever ran that deploy, so there was no production data to move.[^s7]

The server path is still documented for self-hosting: systemd units, the container image, a Helm chart and a locally managed tunnel.[^s5] That tunnel config sends `/w/<port>/` to each world and the rest to the directory, and refuses `/w/<id>/link` and `/api/world/`.[^s6] The guide describes no automatic update for such a server.[^s5]

[^s1]: [Old note: tunnel decision, 2026-11-25](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/cloudflare-tunnel-hosting.md)
[^s2]: [Old note: scripted setup and managed tunnel](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/cloudflare-managed-tunnel.md)
[^s3]: [Old note: pull-based deploys](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/pull-based-auto-deploy.md)
[^s4]: [What was retired](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L186-L193)
[^s5]: [Hosting Vox yourself today](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L471-L516)
[^s6]: [The tunnel config kept for self-hosting](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/cloudflared/config.yml#L1-L54)
[^s7]: [No server ever ran the pull deploy](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L94-L96)
[^s8]: [The dev server and its tunnel are retired](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L42-L56)

## Related

- uses: [Cloudflare](../technologies/cloudflare.md)
- relates-to: [Deploy vox.fail](../playbooks/deploy-vox-fail.md)
- superseded-by: [Host vox.fail on Cloudflare Containers](host-on-cloudflare-containers.md)
