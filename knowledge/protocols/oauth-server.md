---
type: Protocol
id: oauth-server
title: OAuth 2.1 server
description: "The OAuth 2.1 authorization server inside vox-directory: endpoints, client kinds, token lifetimes, scopes, and what is still not done."
tags:
  - protocol
  - oauth
  - directory
  - security
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L1-L57"
    title: Profile and lifetimes
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L432-L439"
    title: OAuth routes
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L490-L492"
    title: Consent and apps routes
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L66-L85"
    title: Registered clients
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/cimd.rs#L1-L18"
    title: Client ID Metadata Documents
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth/reads.rs#L1-L40"
    title: Reads and scopes
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L13-L95"
    title: Task list, what is built and open
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/oauth-conformance-2026-12-07.md#L1-L20"
    title: Conformance run
  - id: s9
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0015-oauth-authorization-server.md
    title: ADR 0015
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L191-L215"
    title: Off until configured
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container_env.ts#L5-L27"
    title: Variables the container gets
  - id: s12
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args
    title: Production directory flags
links:
  - rel: derived-from
    to: adr-0015-oauth-authorization-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: part-of
    to: vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: creator-platform
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

Apps act for a Vox account with short access tokens, never with its session or password. The server is part of `vox-directory`. It is off until operators give it an issuer, clients and resources.[^s1][^s10] The code is built, although ADR 0015 still says "proposed".[^s1][^s9] The build notes say it has been live on vox.fail since release 0.5.2, with issuer `https://vox.fail`. Moving the issuer to vox.directory is not done.[^s7]

# Profile

Authorization code with PKCE (S256) only. All clients are public: no client secrets, no implicit or password grant. Each token is for one resource.[^s1]

| Item | Lifetime |
| --- | --- |
| Authorization code | 60 s |
| Access token (JWT, EdDSA) | 10 minutes |
| Refresh token | Used once; stale after 30 days unused; family ends at 180 days |

Reusing a spent refresh token or a code revokes the family.[^s1]

# Endpoints

`/.well-known/oauth-authorization-server`, `/auth/oauth/authorize`, and `/api/oauth/` `token`, `revoke`, `jwks`, `session`, `introspect` and `reads/{read}`.[^s2] The site uses `/api/oauth/consent`, `/api/me/apps` and `/api/me/apps/sign-out`.[^s3]

# Client kinds

| Kind | How it is known | Consent |
| --- | --- | --- |
| Registered | Operators' list | No screen |
| Session | Listed with `session: true`; a first-party site that gets a cookie, not tokens | No screen |
| Third party | Client ID Metadata Document at an https URL, fetched with SSRF guards; only when operators set the allowed scopes | Person allows it first |

[^s1][^s4][^s5]

# Scopes

Each client lists its scopes.[^s4] The directory's reads use `vox:profile`, `vox:workspaces.read`, `vox:listings.read`, `vox:support.read` and `vox:support.delete`. They serve APIs such as [vox-mcp](../programs/vox-mcp.md), which sends its own secret plus the person's token.[^s6]

# Not done

- External security review (task A11). The build notes say to leave third-party scopes unset in production until then. As deployed from the repository they are unset: the Worker does not pass `VOX_OAUTH_CIMD_SCOPES` and `directory.args` has no `--oauth-cimd-scope`.[^s7][^s11][^s12]
- The OpenID Foundation conformance suite and the comparison with workers-oauth-provider were not run. Only the project's own tests ran.[^s8]

[^s1]: [Profile and lifetimes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L1-L57)
[^s2]: [OAuth routes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L432-L439)
[^s3]: [Consent and apps routes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L490-L492)
[^s4]: [Registered clients](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L66-L85)
[^s5]: [Client ID Metadata Documents](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/cimd.rs#L1-L18)
[^s6]: [Reads and scopes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth/reads.rs#L1-L40)
[^s7]: [Task list, what is built and open](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L13-L95)
[^s8]: [Conformance run](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/oauth-conformance-2026-12-07.md#L1-L20)
[^s9]: [ADR 0015](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0015-oauth-authorization-server.md)
[^s10]: [Off until configured](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L191-L215)
[^s11]: [Variables the container gets](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container_env.ts#L5-L27)
[^s12]: [Production directory flags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args)

## Related

- implements: [ADR 0015: An OAuth 2.1 authorization server](../decisions/adr-0015-oauth-authorization-server.md)
- part-of: [vox-directory](../programs/vox-directory.md)
- relates-to: [Workspaces, listings and releases](../systems/creator-platform.md)
