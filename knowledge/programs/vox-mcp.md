---
type: Program
id: vox-mcp
title: vox-mcp
description: "The vox MCP server: a person's own AI reads their account, workspaces, listings and support bundles, and may delete a bundle, using vox OAuth tokens."
tags:
  - mcp
  - oauth
  - ai
  - accounts
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/src/lib.rs#L1-L30"
    title: Design of the server
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/src/tools.rs#L22-L76"
    title: The tools and scopes
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/src/main.rs
    title: Flags and environment
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/Cargo.toml
    title: Dependencies
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/src/bundles.rs#L1-L12"
    title: Where support bundle bytes come from
links:
  - rel: depends-on
    to: vox-oauth
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-support
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: oauth-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: depends-on
    to: support-bundle-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: derived-from
    to: adr-0015-oauth-authorization-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: adr-0017-creating-with-your-own-ai
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
---

# What it is for

`vox-mcp` lets a person's own AI (any MCP client) read their vox account. It is a resource server, separate from [vox-directory](vox-directory.md). The client signs the person in with the directory's [OAuth server](../protocols/oauth-server.md) and sends the access token on every request.[^s1] It uses `vox-oauth` to check tokens and `vox-support` to read bundles; it uses the directory only in tests.[^s4]

# Tools

| Tool | Scope | Changes data |
| --- | --- | --- |
| `whoami` | `vox:profile` | no |
| `my_workspaces` | `vox:workspaces.read` | no |
| `browse_listings` | `vox:listings.read` | no |
| `my_support_bundles` | `vox:support.read` | no |
| `support_bundle` (read and analyse one) | `vox:support.read` | no |
| `delete_support_bundle` | `vox:support.delete` | yes, for good |

[^s2]

There are no creation tools yet.[^s1]

# Rules

- A request with no usable token gets 401 with a pointer to its metadata; a tool call without the scope gets 403.[^s1]
- It checks the token's signature, issuer, audience (this server only) and expiry itself.[^s1]
- It never passes a token to anything else: data comes from the directory's `/api/oauth/reads/*`, which takes this server's own secret and checks the sign-in again, so signing an app out takes effect at once.[^s1] A support bundle's bytes are read, and deleted, at the edge Worker with a one-use grant from the directory; the token never goes there.[^s5]
- It speaks MCP over Streamable HTTP with JSON answers only and no sessions.[^s1]

# Running it

It needs `--resource` and `--issuer`, and the secret in `VOX_MCP_SECRET` (never a flag). It listens on `127.0.0.1:7710` by default. The directory must list the resource URL and the secret's SHA-256.[^s3] For production see [the MCP service](../services/mcp-service.md).

[^s1]: [Design of the server](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/src/lib.rs#L1-L30)
[^s2]: [The tools and scopes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/src/tools.rs#L22-L76)
[^s3]: [Flags and environment](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/src/main.rs)
[^s4]: [Dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/Cargo.toml)
[^s5]: [Where support bundle bytes come from](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/src/bundles.rs#L1-L12)

## Related

- depends-on: [vox-oauth](../crates/vox-oauth.md)
- depends-on: [vox-support](../crates/vox-support.md)
- speaks: [OAuth 2.1 server](../protocols/oauth-server.md)
- uses: [Support bundle](../formats/support-bundle-format.md)
- implements: [ADR 0015: An OAuth 2.1 authorization server](../decisions/adr-0015-oauth-authorization-server.md)
- implements: [ADR 0017: Creating with your own AI](../decisions/adr-0017-creating-with-your-own-ai.md)
