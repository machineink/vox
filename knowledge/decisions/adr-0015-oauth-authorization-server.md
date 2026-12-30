---
type: Decision
id: adr-0015-oauth-authorization-server
title: "ADR 0015: An OAuth 2.1 authorization server"
description: vox-directory is an OAuth 2.1 authorization server for apps and MCP clients. The server is built; the external security review that gates third-party clients is not done, and the issuer is still vox.fail.
tags:
  - decision
  - oauth
  - directory
  - security
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0015-oauth-authorization-server.md
    title: ADR 0015
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L1-L40"
    title: The authorization server's profile
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L11-L74"
    title: Build state of the token tasks
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args
    title: The directory's flags on Cloudflare
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-oauth/src/lib.rs#L1-L18"
    title: Token checks for resource servers
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/src/tools.rs#L22-L75"
    title: The MCP server's tools
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L134-L150"
    title: Turning the MCP server on
links:
  - rel: depends-on
    to: oauth-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: part-of
    to: vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-oauth
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: mcp-service
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0016-portable-hosting-and-postgres
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Decision

vox.directory is an [OAuth 2.1 server](../protocols/oauth-server.md): authorization code with PKCE S256 only, exact redirect URIs, resource indicators, revocation and introspection. Clients are Client ID Metadata Documents or pre-registered first-party apps, with no dynamic registration. Access tokens are 10-minute JWTs and refresh tokens rotate on every use. It is written in Rust inside vox-directory. The vox MCP server never passes a user's token on. An external security review comes before third-party clients. The record still says "proposed".[^s1]

# Why

Machine Ink's apps, MCP clients and MCP Apps need to act for a vox account, and the MCP authorization spec asks for OAuth 2.1.[^s1]

# Alternatives

- Cloudflare's workers-oauth-provider in production: it runs only on Workers, against [ADR 0016](adr-0016-portable-hosting-and-postgres.md). It stays as a reference.[^s1]
- A separate server (Ory Hydra): another service, and Postgres early.[^s1]

# Today

| Piece | State |
| --- | --- |
| Server: code, refresh, revocation, introspection, key rotation, consent page, metadata documents | Built[^s2][^s3] |
| Token checker for APIs | Built as [vox-oauth](../crates/vox-oauth.md)[^s5] |
| Live on vox.fail | Recorded as live since release 0.5.2[^s3] |
| Issuer | Still `https://vox.fail`, not `https://vox.directory`[^s4][^s3] |
| Third-party apps | Off until the operators name scopes for them; to stay off until the review[^s3] |
| Conformance | Our own scripted suite passes. The OpenID Foundation suite and the comparison server have not been run[^s3] |
| External security review | Not done[^s3] |

The [MCP server](../programs/vox-mcp.md) lists account, workspaces and listings, and lists, reads and deletes the person's support bundles. It starts only when `VOX_MCP_SECRET` is set.[^s6][^s7] This note did not check whether it is on in production.

[^s1]: [ADR 0015](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0015-oauth-authorization-server.md)
[^s2]: [The authorization server's profile](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L1-L40)
[^s3]: [Build state of the token tasks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L11-L74)
[^s4]: [The directory's flags on Cloudflare](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args)
[^s5]: [Token checks for resource servers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-oauth/src/lib.rs#L1-L18)
[^s6]: [The MCP server's tools](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/src/tools.rs#L22-L75)
[^s7]: [Turning the MCP server on](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L134-L150)

## Related

- speaks: [OAuth 2.1 server](../protocols/oauth-server.md)
- part-of: [vox-directory](../programs/vox-directory.md)
- relates-to: [vox-oauth](../crates/vox-oauth.md)
- relates-to: [MCP service in production](../services/mcp-service.md)
- relates-to: [ADR 0016: Cloudflare first, portable always](adr-0016-portable-hosting-and-postgres.md)
