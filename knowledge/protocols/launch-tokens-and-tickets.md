---
type: Protocol
id: launch-tokens-and-tickets
title: Launch tokens and tickets
description: "Ed25519 sign-in tokens, one-use portal tickets, witness tokens and world resume tokens: their lifetimes and what a world server checks."
tags:
  - protocol
  - auth
  - security
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L1-L56"
    title: Token design, lifetimes and signing domains
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L68-L145"
    title: Claims and token checks
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L147-L199"
    title: Tickets
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L89-L164"
    title: Admission, resume and one-use check
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/routes.rs#L343-L364"
    title: Launch token issue
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1618-L1637"
    title: Portal ticket issue
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/resume.rs#L1-L77"
    title: Resume token
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/sessions.rs#L369-L386"
    title: Session ticket issue
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/main.rs#L58-L60"
    title: Signing key file and public half
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/tickets.rs#L1-L10"
    title: Steam ticket sign-in
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L201-L232"
    title: Ticket checks
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L360"
    title: The /api/token route
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1564-L1568"
    title: The world asks for a portal ticket
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/sessions.rs#L331"
    title: Joining a session
links:
  - rel: part-of
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: serialization-and-cryptography
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: relates-to
    to: risk-token-valid-on-every-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

The directory signs who a player is with its Ed25519 key. A world server holds only the public key, so it checks a token without calling the directory.[^s1] The directory keeps the key in a file and serves the public half at `/api/key`.[^s9]

| Kind | Prefix | Life | Signed by | Good for |
| --- | --- | --- | --- | --- |
| Launch token | `v1.` | 24 h | Directory | Any world that trusts the key, but not a session |
| Ticket | `t1.` | 60 s | Directory | One named world, once |
| Witness token | `w1.` | 15 min | Directory | Joining as a witness |
| Witness ticket | `wt1.` | 60 s | Directory | A witness crossing |
| Resume token | `r1.` | 300 s | The world | The same world and account |

[^s1][^s3][^s4][^s7]

Claims hold the account number, name, character, issue time and expiry.[^s2] A ticket adds the world, arrival point, nonce and motion.[^s3] Ticket and witness signatures each cover their own domain bytes, so one kind cannot pass as another.[^s1]

# What a world checks

- Signature, expiry, and an issue time no more than 300 s ahead. At most 6 worn items, each id at most 130 bytes (launch token).[^s1][^s2]
- A witness token that lasts longer than 15 minutes is refused.[^s2]
- A ticket must name this world, last no more than 60 s and not be issued more than 300 s ahead. Its nonce is remembered in memory until it expires, and a second use is refused.[^s11][^s4]
- With no directory key, anyone joins as a guest. With a key, a player without a token joins only if guests are allowed.[^s4]
- A `tickets_only` world (a session) refuses launch tokens and ignores the ticket's arrival point.[^s4]

# Who issues them

`POST /api/token` gives a signed-in account a launch token. It needs a verified email while the site requires one, and a saved character.[^s5][^s12] A world asks the directory for a ticket when a player goes through a portal (see [directory world API](directory-world-api.md)). The motion in it is clamped to what a player can do.[^s6][^s13] Joining a session also returns a ticket.[^s8][^s14]

A resume token is not a sign-in. The world takes it only with a valid launch token of the same account. A bad one is ignored and the player starts at the normal place.[^s4][^s7]

The file `vox-directory/src/tickets.rs` is something else: it trades a Steam ticket for a launch token.[^s10]

[^s1]: [Token design, lifetimes and signing domains](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L1-L56)
[^s2]: [Claims and token checks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L68-L145)
[^s3]: [Tickets](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L147-L199)
[^s4]: [Admission, resume and one-use check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L89-L164)
[^s5]: [Launch token issue](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/routes.rs#L343-L364)
[^s6]: [Portal ticket issue](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1618-L1637)
[^s7]: [Resume token](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/resume.rs#L1-L77)
[^s8]: [Session ticket issue](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/sessions.rs#L369-L386)
[^s9]: [Signing key file and public half](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/main.rs#L58-L60)
[^s10]: [Steam ticket sign-in](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/tickets.rs#L1-L10)
[^s11]: [Ticket checks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L201-L232)
[^s12]: [The /api/token route](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L360)
[^s13]: [The world asks for a portal ticket](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1564-L1568)
[^s14]: [Joining a session](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/sessions.rs#L331)

## Related

- part-of: [vox-core](../crates/vox-core.md)
- uses: [Serialization and cryptography](../technologies/serialization-and-cryptography.md)
- relates-to: [A sign-in token is valid on every world](../risks/risk-token-valid-on-every-world.md)
