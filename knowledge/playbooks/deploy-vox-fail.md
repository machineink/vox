---
type: Playbook
id: deploy-vox-fail
title: Deploy vox.fail
description: A v* tag runs release.yml, which builds one image and deploys the Worker and its container with wrangler; roll back with wrangler rollback or an older tag.
tags:
  - playbook
  - deploy
  - cloudflare
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/release.yml#L1-L31"
    title: What the workflow does
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L252-L271"
    title: Release steps and rollback
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/release.yml#L157-L180"
    title: A failed deploy
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L397-L404"
    title: Rolling back past the world editor
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L385-L395"
    title: Restoring data
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L222-L225"
    title: The production environment
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L1-L16"
    title: Secrets and manual deploy
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L64-L68"
    title: OAuth check
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L40"
    title: Unverified on vox.fail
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
    to: release-vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-live-movement-unproven
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Normal deploy

1. Merge a version bump ([Release Vox](release-vox.md)). `release.yml` runs on the `v*` tag.[^s1][^s2]
2. It builds `deploy/docker/Dockerfile`, takes the site, assets and data out for the Worker, tests the Worker, pushes the image by digest, puts any secrets set in the `production` environment, and runs `wrangler deploy`.[^s1][^s2]
3. To rerun, dispatch the workflow again. Deploying by hand is `bunx wrangler deploy` in `apps/edge` (needs Docker and the account's token).[^s1][^s7]

Only `main` and `v*` tags may use the `production` environment.[^s6]

# It worked if

The run is green. A running container keeps its old image until it next sleeps, so check again after 15 idle minutes.[^s2] If OAuth apps are registered, `curl https://vox.fail/.well-known/oauth-authorization-server` names the issuer.[^s8]

If it failed, the run's summary says whether the Worker was uploaded. If it was, the new version may already serve: check before rerunning. Do not touch the GitHub release; other workflows publish it.[^s3]

# Roll back

`bunx wrangler rollback` in `apps/edge` (the Worker and its image reference), or tag the older commit again.[^s2]

Data does not roll back with code. Before going back past a world format change, restore worlds with the newer binary first; on Cloudflare there is no shell for that.[^s4] Litestream can restore a database to a time within a week, with the container asleep.[^s5]

# Not proven

Nobody has yet played signed in on the live site to test the quest, solo crypt entry or server-decided movement.[^s9]

[^s1]: [What the workflow does](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/release.yml#L1-L31)
[^s2]: [Release steps and rollback](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L252-L271)
[^s3]: [A failed deploy](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/release.yml#L157-L180)
[^s4]: [Rolling back past the world editor](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L397-L404)
[^s5]: [Restoring data](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L385-L395)
[^s6]: [The production environment](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L222-L225)
[^s7]: [Secrets and manual deploy](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L1-L16)
[^s8]: [OAuth check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L64-L68)
[^s9]: [Unverified on vox.fail](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L40)

## Related

- relates-to: [vox.fail production](../services/vox-fail.md)
- relates-to: [Edge Worker (apps/edge)](../apps/edge-worker.md)
- relates-to: [Cloudflare](../technologies/cloudflare.md)
- relates-to: [Release Vox](release-vox.md)
- relates-to: [Server movement is unproven on the live site](../risks/risk-live-movement-unproven.md)
