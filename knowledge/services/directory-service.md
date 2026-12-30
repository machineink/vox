---
type: Service
id: directory-service
title: Directory service in production
description: "vox-directory in vox.fail's container on port 7700: issuer https://vox.fail, database under /var/lib/vox, the list of worlds, and its secrets."
tags:
  - production
  - service
  - accounts
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args
    title: Flags
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/vox-supervise#L51-L116"
    title: Start order and stopping
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L45-L60"
    title: Signing key
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/Dockerfile#L96-L103"
    title: The release tag flag
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container_env.ts#L5-L57"
    title: Environment variables
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L80-L90"
    title: Refused paths
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L94-L133"
    title: Moving the issuer
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/main.rs#L1-L12"
    title: Default dungeon copies per hour
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L4-L5"
    title: The signing key must not change
links:
  - rel: depends-on
    to: vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: runs
  - rel: part-of
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: launch-tokens-and-tickets
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: depends-on
    to: oauth-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: depends-on
    to: directory-world-api
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: depends-on
    to: litestream-backup
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-host-service
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What runs

[vox-directory](../programs/vox-directory.md) starts first. It writes `directory.key.pub`, which the world host reads; the host starts only once that file is there. If either server stops, the container ends.[^s2]

# Flags

| Flag | Value |
| --- | --- |
| `--listen` | `0.0.0.0:7700` |
| `--db`, `--key` | `/var/lib/vox/directory.db`, `directory.key` |
| `--public-url` | `https://vox.fail`, also the OAuth issuer |
| `--secure`, `--behind-proxy`, `--steam` | on |
| `--world` | Limbo, Home, Ember, Lumen, The Moon, Generated Town, The Dark Sea, Orbit |
| `--atlas` | `home=200x200`, `ember=100x100`, `lumen=100x100`, `moon=40x40` |
| `--instances-at` | `http://127.0.0.1:7790` |
| `--solo-dungeons` | on |
| `--packs-dir` | `/var/lib/vox/packs` |
| `--witness` | `witness-runner` |

[^s1][^s7] A release image adds `--release <tag>`.[^s4] A planet is listed by its landing tile's id, so travel tickets name the world that checks them.[^s1] No flag changes the party's dungeon copies per hour, so the default of 3 applies.[^s1][^s8]

# Secrets and environment

`start.sh` writes the signing key from `VOX_DIRECTORY_KEY` and removes it from the environment. It must be the same at every start, or every sign-in token stops working.[^s3][^s9] The container also gets the world secret, the Discord, Steam, GitHub, OAuth, mail and passkey variables when the Worker has them.[^s5] Which of the optional ones are set on the live site is not in the repository.

# Exposure

The server listens on all addresses so the Durable Object can reach it. The edge refuses `/api/world/`, `/api/host/` and the support admit routes.[^s1][^s6]

# Issuer

The issuer is to move to `vox.directory` in a release that carries nothing else. That line is still commented out.[^s1][^s7]

[^s1]: [Flags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args)
[^s2]: [Start order and stopping](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/vox-supervise#L51-L116)
[^s3]: [Signing key](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L45-L60)
[^s4]: [The release tag flag](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/Dockerfile#L96-L103)
[^s5]: [Environment variables](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container_env.ts#L5-L57)
[^s6]: [Refused paths](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L80-L90)
[^s7]: [Moving the issuer](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L94-L133)
[^s8]: [Default dungeon copies per hour](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/main.rs#L1-L12)
[^s9]: [The signing key must not change](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L4-L5)

## Related

- runs: [vox-directory](../programs/vox-directory.md)
- part-of: [vox.fail production](vox-fail.md)
- speaks: [Launch tokens and tickets](../protocols/launch-tokens-and-tickets.md)
- speaks: [OAuth 2.1 server](../protocols/oauth-server.md)
- speaks: [Directory world API (/api/world/*)](../protocols/directory-world-api.md)
- depends-on: [Litestream backup to R2](litestream-backup.md)
- relates-to: [World host service in production](world-host-service.md)
