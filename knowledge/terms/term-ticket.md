---
type: Term
id: term-ticket
title: Ticket
description: "A ticket is a directory-signed pass for one trip: one account, one world, one arrival point, used once, valid for 60 seconds."
tags:
  - term
  - auth
  - travel
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L1-L33"
    title: Tokens, tickets and witness forms
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L145-L170"
    title: What a ticket carries
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L152-L165"
    title: A ticket is used once
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L134-L139"
    title: How the client uses them
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L113-L126"
    title: A tickets-only world refuses sign-in tokens
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L183-L187"
    title: Checking a ticket
links:
  - rel: relates-to
    to: launch-tokens-and-tickets
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-portal
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: derived-from
    to: signed-tokens-instead-of-callbacks
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: world-crossings
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Definition

A **ticket** lets one signed-in player into one world, once. It is `t1.<claims>.<signature>`, signed with the directory's Ed25519 key, and lasts 60 seconds.[^s1]

It carries the sign-in claims (account, name, character), the world id, the arrival point, a random number used once, and the player's motion as they crossed.[^s2]

# Checks

The world checks the signature with the directory's public key, without calling it, then the world name and the time.[^s6][^s1] It remembers the number until the ticket expires and refuses a second use.[^s3]

# Not the same as

| Thing | Lasts | Good for |
| --- | --- | --- |
| Sign-in token (`v1.`) | 24 hours | any world that trusts the key, except a session of a released world |
| Ticket (`t1.`) | 60 seconds | one named world, once |
| Witness forms (`w1.`, `wt1.`) | 15 minutes or 60 seconds | the test character |

[^s1][^s5]

The client sends its day token only to the host it started on; through a doorway it sends a ticket.[^s4]

[^s1]: [Tokens, tickets and witness forms](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L1-L33)
[^s2]: [What a ticket carries](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L145-L170)
[^s3]: [A ticket is used once](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L152-L165)
[^s4]: [How the client uses them](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L134-L139)
[^s5]: [A tickets-only world refuses sign-in tokens](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L113-L126)
[^s6]: [Checking a ticket](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L183-L187)

## Related

- relates-to: [Launch tokens and tickets](../protocols/launch-tokens-and-tickets.md)
- relates-to: [Portal](term-portal.md)
- implements: [Signed tokens instead of server call-backs](../decisions/signed-tokens-instead-of-callbacks.md)
- relates-to: [World crossings](../systems/world-crossings.md)
