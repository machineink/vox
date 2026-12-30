---
type: Decision
id: structure-entitlements
title: Structures have an owner and use, copy and edit rights
description: A structure belongs to a workspace and can be shared for use, copy or edit. The directory keeps the rules and answers checks, but no world places structures yet.
tags:
  - structures
  - entitlements
  - directory
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/structure-entitlements.md
    title: "Old note: the owner's choice"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/entitle.rs#L1-L30"
    title: The rules, with no database
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/structures.rs#L1-L22"
    title: Workspace ownership and the API
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/structures.rs#L43-L46"
    title: Limits
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/structures.rs#L498-L517"
    title: The check a world server can make
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-format.md#L1-L12"
    title: Placing structures is a later phase
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L193-L201"
    title: Structures moved into workspaces
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-format.md#L211-L213"
    title: Plots becoming structures
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/structures.rs#L206-L242"
    title: Making a structure
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/structures.rs#L401-L436"
    title: Copying a structure
links:
  - rel: relates-to
    to: building
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0012-workspaces-roles-and-visibility
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Decision

A structure is a named blueprint with immutable versions. There are three rights, and each includes the ones before it: use (place it), copy (make your own from it) and edit (save new versions). Public access gives use or copy, never edit, and guests have no rights.[^s2]

The owner chose "owner plus grants" over owner-only and over use priced in authority.[^s1]

# Why

The rules sit in `vox_core::entitle` so the directory, which keeps the records, and a world server, which would enforce them, agree.[^s2] The older note gives no further reason for the choice.[^s1]

# Today

Ownership has since moved from one account to a workspace.[^s3][^s7]

| Who | May |
| --- | --- |
| Any member | use |
| Builder | save versions |
| Admin | share with named accounts |
| Content manager | open to everyone |
| Owner | delete, or move to another workspace they own[^s3] |

A structure is made in the maker's personal workspace unless they name another where they may upload. A copy always goes to the copier's personal workspace. Someone with no right is told it does not exist.[^s3][^s9][^s10]

Limits: 200 structures an account, 500 versions each, 256 accounts shared with.[^s4][^s2]

`GET /api/world/structures/{id}` answers whether an account may place a version. Only editors get older versions.[^s3][^s5] Placing structures in worlds is not built, so nothing enforces this in play yet.[^s6] The older note says a world server checks on every placement and a revoke takes effect at once. That describes the plan.[^s1][^s6]

When plots become structures, a plot's builders are to get edit rights on its structure for as long as they remain builders. This is not built.[^s8]

[^s1]: [Old note: the owner's choice](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/structure-entitlements.md)
[^s2]: [The rules, with no database](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/entitle.rs#L1-L30)
[^s3]: [Workspace ownership and the API](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/structures.rs#L1-L22)
[^s4]: [Limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/structures.rs#L43-L46)
[^s5]: [The check a world server can make](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/structures.rs#L498-L517)
[^s6]: [Placing structures is a later phase](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-format.md#L1-L12)
[^s7]: [Structures moved into workspaces](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L193-L201)
[^s8]: [Plots becoming structures](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-format.md#L211-L213)
[^s9]: [Making a structure](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/structures.rs#L206-L242)
[^s10]: [Copying a structure](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/structures.rs#L401-L436)

## Related

- relates-to: [Building](../game/building.md)
- part-of: [vox-directory](../programs/vox-directory.md)
- relates-to: [ADR 0012: Workspaces, roles and visibility](adr-0012-workspaces-roles-and-visibility.md)
- relates-to: [vox-core](../crates/vox-core.md)
