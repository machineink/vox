---
type: Decision
id: adr-0012-workspaces-roles-and-visibility
title: "ADR 0012: Workspaces, roles and visibility"
description: "ADR 0012, built: workspaces own content; members hold any mix of owner, admin, content manager and builder, checked through may(); listings are internal, private or public."
tags:
  - decision
  - adr
  - workspaces
  - roles
  - permissions
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0012-workspaces-roles-and-visibility.md#L1-L43"
    title: ADR 0012
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/workspaces.rs#L64-L83"
    title: What each role allows
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/workspaces.rs#L141-L147"
    title: The may() check
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L180-L202"
    title: "B9: workspaces, worlds, structures"
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/listings.rs#L1-L22"
    title: Visibility and ratings
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L245-L262"
    title: "C3: releases"
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L280-L290"
    title: "C4b and C4c: sessions and raids"
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L291-L307"
    title: "C5: invites"
links:
  - rel: relates-to
    to: creator-platform
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0013-entitlements-and-sessions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0009-vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

Dated 2026-12-06; the record still says proposed.[^s1]

- **Workspaces** are teams that own worlds, packs, structures and listings. Every account gets a personal one.[^s1]
- **Roles combine.** No role implies another. Code checks permissions, never role names, through one function, `may()`.[^s1]

| Role | May |
| --- | --- |
| owner | Billing, transfer, delete, grant the owner role |
| admin | Members, invites, settings |
| content_manager | Listings, visibility, ratings, releases, featuring |
| builder | Edit and upload |

Any member may play and see internal content.[^s2]

- **Visibility** is `internal`, `private` (shared with accounts and crews) or `public`.[^s1]
- Teams edit working copies and release numbered versions. Launches use a release.[^s1]

# Why

Teams build and release together. Ownership was per account, with no team and no shared rules.[^s1]

# Alternatives

Rejected: a fixed role ladder, which gives admins publishing rights they may not need, and access lists per resource only.[^s1]

# Today

Built.

- `may(account, action, workspace)` reads roles from the database on each call.[^s3]
- A workspace always keeps one owner. Its maker holds all four roles.[^s4]
- Worlds and structures now belong to workspaces. The old owner and editor tables were folded in once.[^s4]
- Listings, visibility and releases are built.[^s5][^s6]
- Featuring a listing is site staff's job, not the workspace's.[^s5] The role table still lists a feature permission.[^s2]
- Raid parties' dungeons have not moved onto sessions yet.[^s7]

A member can be added without accepting. Invite links, built later, let a person accept.[^s4][^s8] The record says `may()` also applies entitlements and ratings;[^s1] the function itself checks roles only, and listings apply ratings separately.[^s3][^s5]

[^s1]: [ADR 0012](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0012-workspaces-roles-and-visibility.md#L1-L43)
[^s2]: [What each role allows](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/workspaces.rs#L64-L83)
[^s3]: [The may() check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/workspaces.rs#L141-L147)
[^s4]: [B9: workspaces, worlds, structures](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L180-L202)
[^s5]: [Visibility and ratings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/listings.rs#L1-L22)
[^s6]: [C3: releases](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L245-L262)
[^s7]: [C4b and C4c: sessions and raids](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L280-L290)
[^s8]: [C5: invites](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L291-L307)

## Related

- relates-to: [Workspaces, listings and releases](../systems/creator-platform.md)
- relates-to: [vox-directory](../programs/vox-directory.md)
- relates-to: [ADR 0013: Entitlements and sessions](adr-0013-entitlements-and-sessions.md)
- relates-to: [ADR 0009: vox.directory, built on vox-directory](adr-0009-vox-directory.md)
