---
type: Risk
id: risk-token-valid-on-every-world
title: A sign-in token is valid on every world
description: The day-long sign-in token names no world, so any world server that receives it could replay it on another world of the same directory until it expires.
tags:
  - security
  - sign-in
  - tokens
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
stale_after: 2027-02-28
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L25-L78"
    title: Lifetimes and the claims in a token
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L96-L126"
    title: How a world admits a token or ticket
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L478-L479"
    title: Recorded as not yet fixed
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/mod.rs#L231-L232"
    title: The client keeps the token to its starting host
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0023-engine-realms-and-identity.md#L63-L66"
    title: The proposed fix
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/release.rs#L127"
    title: Sessions take tickets only
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L911-L937"
    title: How a dungeon copy is configured
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L145-L150"
    title: Dungeon tickets go only to the party
links:
  - rel: relates-to
    to: launch-tokens-and-tickets
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: relates-to
    to: identity-and-accounts
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: relates-to
    to: adr-0023-engine-realms-and-identity
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-severity: medium
---

# What could happen

A sign-in token holds the account, name, character, issue time and expiry. It has no audience: no world or host is named. It lasts 24 hours.[^s1] A world server, or anyone who copies a token, can present it to any other world that trusts the same directory key and be admitted as that player.[^s2]

# Where it stands

The gap is known and open.[^s3] A check of the code at 0.9.3 finds no audience field in the claims.[^s1]

A second point follows from reading the code, and was not tested. A dungeon copy is not set to take tickets only, and the admission code checks no party membership. So a signed-in account that knew a copy's id could join it with its day token, even though the directory gives that dungeon's tickets only to the party.[^s2][^s7][^s8]

# What limits it

- The client sends the token only to the host it started on. Going through a portal it sends a ticket.[^s4][^s2]
- A ticket is good for one world, once, for 60 seconds.[^s1][^s2]
- Worlds that run released sessions refuse the day token and take tickets only.[^s2][^s6]

So the risk is small while one operator runs every world. It grows when other people host worlds.

# What would close it

[ADR 0023](../decisions/adr-0023-engine-realms-and-identity.md), still proposed, says every hop uses a ticket bound to one world and the token with no audience is retired from world sign-in.[^s5]

[^s1]: [Lifetimes and the claims in a token](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L25-L78)
[^s2]: [How a world admits a token or ticket](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L96-L126)
[^s3]: [Recorded as not yet fixed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L478-L479)
[^s4]: [The client keeps the token to its starting host](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/mod.rs#L231-L232)
[^s5]: [The proposed fix](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0023-engine-realms-and-identity.md#L63-L66)
[^s6]: [Sessions take tickets only](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/release.rs#L127)
[^s7]: [How a dungeon copy is configured](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L911-L937)
[^s8]: [Dungeon tickets go only to the party](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L145-L150)

## Related

- threatens: [Launch tokens and tickets](../protocols/launch-tokens-and-tickets.md)
- threatens: [Identity and accounts](../systems/identity-and-accounts.md)
- relates-to: [ADR 0023: The engine is the product, realms own play](../decisions/adr-0023-engine-realms-and-identity.md)
