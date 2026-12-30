---
type: Decision
id: adr-0019-first-party-sign-in
title: "ADR 0019: First-party sites sign in through vox.directory"
description: "vox.fail would sign in through vox.directory: a PKCE code traded on the site's own host for a session cookie. The code is built but inert until the issuer moves to vox.directory."
tags:
  - decision
  - oauth
  - sign-in
  - directory
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0019-first-party-sites-sign-in-through-vox-directory.md
    title: ADR 0019
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L276-L295"
    title: The sites listed for signing in through
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L884-L920"
    title: The session endpoint
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/oauth/through.ts#L1-L14"
    title: The site's side
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L78-L95"
    title: The three steps and their state
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args
    title: The directory's public URL
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L94-L123"
    title: Moving the issuer
links:
  - rel: relates-to
    to: adr-0009-vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: amends
  - rel: relates-to
    to: adr-0015-oauth-authorization-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: amends
  - rel: relates-to
    to: oauth-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: identity-and-accounts
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: site
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Decision

- An operator may register a **session client**: a first-party web page with no scopes. It authorizes like any client (PKCE, exact redirect, `state`, `iss`) but names no resource.[^s1]
- Its code buys no tokens. The site's return page posts it to `POST /api/oauth/session` on its own host and gets a host-only `vox_session` cookie.[^s1]
- A request whose `Origin` is not the redirect URI's origin is refused, so nobody can sign a visitor into someone else's account.[^s1]
- A page learns where to sign in from the directory (`sign_in_through`). Two hosts keep two sessions; signing out of one does not sign out the other.[^s1]

# Why

vox.directory is to be the issuer, but vox.fail's pages use a cookie on their own host, and the two domains cannot share one.[^s1]

# Alternatives

Bearer tokens in vox.fail's pages (a rewrite, and easier to steal), a shared cookie (impossible across domains), a Worker that tells the directory who the user is, and keeping the issuer on vox.fail were rejected.[^s1]

# Today

The endpoint, the site list and the page code are built.[^s2][^s3][^s4] They do nothing yet: the public URL, and so the issuer, is still `https://vox.fail`.[^s6][^s5]

The move (task B1c) is one release: register `vox-fail` with the redirect `https://vox.fail/signed-in`, add Discord's new redirect, change `--public-url`, and switch every app that names the issuer. Everyone is signed out of the site once, and every app signs in again. The steps are in the deploy README.[^s7][^s1][^s5]

The record says "proposed (built in pull request #129)".[^s1]

[^s1]: [ADR 0019](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0019-first-party-sites-sign-in-through-vox-directory.md)
[^s2]: [The sites listed for signing in through](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L276-L295)
[^s3]: [The session endpoint](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L884-L920)
[^s4]: [The site's side](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/oauth/through.ts#L1-L14)
[^s5]: [The three steps and their state](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L78-L95)
[^s6]: [The directory's public URL](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args)
[^s7]: [Moving the issuer](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L94-L123)

## Related

- amends: [ADR 0009: vox.directory, built on vox-directory](adr-0009-vox-directory.md)
- amends: [ADR 0015: An OAuth 2.1 authorization server](adr-0015-oauth-authorization-server.md)
- relates-to: [OAuth 2.1 server](../protocols/oauth-server.md)
- relates-to: [Identity and accounts](../systems/identity-and-accounts.md)
- relates-to: [vox.fail site (apps/site)](../apps/site.md)
