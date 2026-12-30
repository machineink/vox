---
type: Service
id: mcp-service
title: MCP service in production
description: "vox-mcp in vox.fail's container: started only when VOX_MCP_SECRET is set, reached at /mcp, and allowed to die without stopping the worlds."
tags:
  - mcp
  - production
  - service
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/vox-supervise#L98-L116"
    title: When it starts and what its death does
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/mcp.args
    title: Flags
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/ports.ts
    title: Routing to port 7710
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L135-L151"
    title: Turning it on
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.8.5.md#L1-L24"
    title: "Release note: in production"
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/release.yml#L107-L133"
    title: Secrets a release sets
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container_env.ts#L5-L27"
    title: Secrets passed to the container
links:
  - rel: depends-on
    to: vox-mcp
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: runs
  - rel: depends-on
    to: directory-service
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: oauth-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
---

# What runs

[vox-mcp](../programs/vox-mcp.md) runs beside the directory and vox-host in the first container. `vox-supervise` starts it only when `VOX_MCP_SECRET` is set and `mcp.args` is there, and never on a shard after the first. If it stops, the worlds keep running; only `/mcp` is lost.[^s1]

# Configuration

| Flag | Value in production |
| --- | --- |
| `--listen` | `0.0.0.0:7710` |
| `--resource` | `https://vox.fail/mcp` |
| `--issuer` | `https://vox.fail` |
| `--directory` | `http://127.0.0.1:7700` |
| `--bundles` | `https://vox.fail` |

[^s2]

The edge Worker sends `/mcp`, `/mcp/...` and `/.well-known/oauth-protected-resource` to this port.[^s3] The secret is a Worker secret passed to the container.[^s7] `cloudflare-setup.sh` sets it from the owner's computer.[^s4] It is not among the secrets a release puts on the Worker.[^s6]

The directory must list `https://vox.fail/mcp` in `VOX_OAUTH_RESOURCES`, with the secret's SHA-256 in `VOX_OAUTH_INTROSPECT`, and each AI app must be a registered client. The README also offers metadata-document clients through `VOX_OAUTH_CIMD_SCOPES`, but the Worker does not pass that variable to the container.[^s4][^s7]

# Is it on?

The 0.8.5 release notes say it runs in production.[^s5] The repository cannot show whether the secret is set now, and holds no record of a live check. To check: `curl -i https://vox.fail/mcp` should answer 401 with a `WWW-Authenticate` challenge.[^s4]

When the sign-in issuer moves to vox.directory, both URLs in `mcp.args` move with it.[^s2]

[^s1]: [When it starts and what its death does](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/vox-supervise#L98-L116)
[^s2]: [Flags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/mcp.args)
[^s3]: [Routing to port 7710](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/ports.ts)
[^s4]: [Turning it on](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L135-L151)
[^s5]: [Release note: in production](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.8.5.md#L1-L24)
[^s6]: [Secrets a release sets](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/release.yml#L107-L133)
[^s7]: [Secrets passed to the container](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container_env.ts#L5-L27)

## Related

- runs: [vox-mcp](../programs/vox-mcp.md)
- depends-on: [Directory service in production](directory-service.md)
- part-of: [vox.fail production](vox-fail.md)
- speaks: [OAuth 2.1 server](../protocols/oauth-server.md)
