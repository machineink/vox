---
type: Decision
id: account-name-changes
title: Account name changes
description: A signed-in player can change their name once every 30 days and the old name is held for 37 days. ADR 0011 proposes a new ladder, but the code still applies this rule.
tags:
  - accounts
  - identity
  - names
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/name-change.md#L1-L49"
    title: Status and the owner's decisions, 2026-11-27
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/routes.rs#L180-L255"
    title: The rename route
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L5-L20"
    title: Hold lengths and the held-name check
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0011-accounts-and-names.md
    title: ADR 0011, proposed
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/names.rs#L1-L32"
    title: Tags built; rename ladder written but not applied
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/accounts.md#L24-L38"
    title: What players are told
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/routes.rs#L113-L117"
    title: Sign-in uses the same try limiter
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L353-L356"
    title: The name and sign-in routes
links:
  - rel: relates-to
    to: adr-0011-accounts-and-names
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: identity-and-accounts
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

Settled with the owner on 2026-11-27.[^s1]

- A new name follows the sign-up rules and is unique whatever its capitals.[^s1]
- A full change is allowed once every 30 days. A change of capitals only is free and does not start the wait.[^s1][^s2]
- The old name is held for its owner for 37 days: the 30 days plus one week to take it back.[^s2][^s3]
- Sign-in tokens already issued are left alone, so they show the old name for up to 24 hours. Permissions use the account id.[^s1]
- No password is asked for again; the session is enough.[^s1]

# Why

The hold stops someone else taking the old name and passing as its owner.[^s1]

# Today

`POST /api/name` works as above, inside one database transaction, with the same try limiter as sign-in.[^s2][^s7][^s8] It also gives the account a tag if the old one is taken under the new name, and renames the personal workspace.[^s2]

[ADR 0011](adr-0011-accounts-and-names.md) says it supersedes this design: names would no longer be unique, held names would go, and the wait would climb through 7, 14, 30 and 90 days. The ADR is still marked proposed.[^s4] In the code only part of it exists. Tags such as `Sam#0420` are built. The ladder is written as functions that the rename route does not call. Names stay unique until password sign-in goes.[^s5][^s2]

The owner still has to confirm how the ADR's level drop should be read before the ladder replaces the 30-day wait.[^s5]

Player help gives the same rules.[^s6]

[^s1]: [Status and the owner's decisions, 2026-11-27](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/name-change.md#L1-L49)
[^s2]: [The rename route](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/routes.rs#L180-L255)
[^s3]: [Hold lengths and the held-name check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L5-L20)
[^s4]: [ADR 0011, proposed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0011-accounts-and-names.md)
[^s5]: [Tags built; rename ladder written but not applied](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/names.rs#L1-L32)
[^s6]: [What players are told](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/accounts.md#L24-L38)
[^s7]: [Sign-in uses the same try limiter](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/routes.rs#L113-L117)
[^s8]: [The name and sign-in routes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L353-L356)

## Related

- relates-to: [ADR 0011: Sign-in providers, verified email, names with tags](adr-0011-accounts-and-names.md)
- part-of: [Identity and accounts](../systems/identity-and-accounts.md)
- relates-to: [vox-directory](../programs/vox-directory.md)
