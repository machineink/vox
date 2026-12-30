---
type: Decision
id: adr-0009-vox-directory
title: "ADR 0009: vox.directory, built on vox-directory"
description: "ADR 0009: vox.directory is vox-directory extended and owns every account, with alpha codes and site roles. Codes, roles, workspaces and settings are built; the move to vox.directory is not."
tags:
  - decision
  - adr
  - directory
  - accounts
  - platform
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0009-vox-directory.md#L1-L48"
    title: ADR 0009
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L76-L94"
    title: "B1: the domain and vox.fail's sign-in"
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L160-L202"
    title: "B7, B8, B9: codes, roles, workspaces"
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/site.rs#L31-L44"
    title: Site settings and roles
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args#L13-L18"
    title: The directory's public URL today
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L109-L125"
    title: "B3: passwords and the data wipe"
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-handoff.md#L23-L37"
    title: Where the build stood on 2026-12-09
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L24-L29"
    title: The vox.directory route
links:
  - rel: relates-to
    to: identity-and-accounts
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: creator-platform
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0019-first-party-sign-in
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Decision

Dated 2026-12-06; the record still says proposed.[^s1]

1. vox.directory is `bins/vox-directory` extended, with pages in `apps/site`. There is no second service and no second source of accounts.[^s1]
2. It owns every account. vox.fail is the game, and signs in through it.[^s1]
3. vox.fail's data is wiped before launch. Nothing is migrated.[^s1]
4. Sign-up is gated by alpha codes, stored hashed. Signing in and browsing public content are never gated.[^s1]
5. Site roles `site_admin`, `staff` and `moderator`, with settings at `/admin` and an audit log.[^s1]

# Why

Vox needed a home for people rather than worlds (accounts, teams, friends, content, the launch button), and one sign-in for Machine Ink's other apps. vox-directory already held accounts, friends, crews, packs and the tokens worlds check.[^s1]

# Alternatives

Rejected: a new service beside vox-directory (two databases of people), a managed identity product, and migrating vox.fail's accounts.[^s1]

# Today

| Item | State |
| --- | --- |
| Extending vox-directory | Done. |
| Alpha codes | Built. The `alpha_gate` setting is off by default.[^s3][^s4] |
| Site roles, settings, audit log | Built. A fourth role, `review_agent`, was added.[^s4][^s3] |
| Workspaces | Built.[^s3] |
| Sign-in through vox.directory | The Worker has a route for the domain (the cited plan records no check that it is live) and the session flow is built, but it does nothing until the issuer moves.[^s2][^s8] The public URL is still `https://vox.fail`.[^s5] |
| Data wipe | Passwords are retired with it, and both are still to come.[^s6][^s7] |

The owner's release moves the issuer.[^s7] It is not recorded as done in the repository. See [ADR 0019](adr-0019-first-party-sign-in.md).

[^s1]: [ADR 0009](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0009-vox-directory.md#L1-L48)
[^s2]: [B1: the domain and vox.fail's sign-in](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L76-L94)
[^s3]: [B7, B8, B9: codes, roles, workspaces](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L160-L202)
[^s4]: [Site settings and roles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/site.rs#L31-L44)
[^s5]: [The directory's public URL today](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args#L13-L18)
[^s6]: [B3: passwords and the data wipe](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L109-L125)
[^s7]: [Where the build stood on 2026-12-09](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-handoff.md#L23-L37)
[^s8]: [The vox.directory route](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L24-L29)

## Related

- relates-to: [Identity and accounts](../systems/identity-and-accounts.md)
- relates-to: [vox-directory](../programs/vox-directory.md)
- relates-to: [Workspaces, listings and releases](../systems/creator-platform.md)
- relates-to: [ADR 0019: First-party sites sign in through vox.directory](adr-0019-first-party-sign-in.md)
