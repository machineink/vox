---
type: Decision
id: signed-tokens-instead-of-callbacks
title: Signed tokens instead of server call-backs
description: The directory signs who a player is with Ed25519, so a world server checks a sign-in token or portal ticket with only the public key and no call to the directory.
tags:
  - security
  - auth
  - identity
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/ed25519-signed-launch-tokens.md
    title: "Old note: the context and consequences"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L1-L33"
    title: Tokens, tickets, witness tokens and lifetimes
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L87-L111"
    title: Checking a sign-in token
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L182-L232"
    title: Checking a ticket
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L45-L60"
    title: Where a shard gets only the public key
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L113-L126"
    title: A tickets-only world refuses sign-in tokens
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L67-L78"
    title: The claims in a token
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/release.rs#L9-L14"
    title: A released world's session takes tickets only
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L571-L593"
    title: A world server reporting to the directory
links:
  - rel: relates-to
    to: launch-tokens-and-tickets
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: identity-and-accounts
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-token-valid-on-every-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: directory-world-api
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

The directory signs a player's identity with its Ed25519 private key. World servers hold only the public key, so they check the signature themselves.[^s2] The claims are account number, name, character, issue time and expiry, and a token lasts 24 hours.[^s2][^s7]

# Why

Many world servers must trust the directory's sign-in without calling it on every join.[^s1] Worlds can then run anywhere. A shard with no directory is given only the public key.[^s1][^s5]

# Today

Three forms of token now use the same idea.[^s2]

| Token | Prefix | Lasts | Note |
| --- | --- | --- | --- |
| Sign-in | `v1.` | 24 h | Claims in postcard, base64url[^s2] |
| Portal ticket | `t1.` | 60 s | Names one world and arrival point, carries a nonce so it is used once[^s2] |
| Witness | `w1.`, `wt1.` | 15 min for a witness token | Signed over its own domain, so it never passes as a player's[^s2] |

A sign-in check rejects a bad signature, an expired token, one issued more than 5 minutes in the future and an oversized wear list.[^s3] A sign-in token names no world, so any world that trusts the key accepts it, except a session of a released world, which refuses it.[^s3][^s6][^s8] A ticket is refused for any world but the one it names.[^s4]

The costs:[^s1]

- A leaked private key lets anyone make identities.
- A stolen token works until it expires. There is no revocation list.
- A name or character change shows only in the next token.[^s1]

"No call-backs" covers sign-in only. The world server still calls the directory for other things, through the [directory world API](../protocols/directory-world-api.md), and asks it for tickets.[^s2][^s9] See also the [token risk](../risks/risk-token-valid-on-every-world.md).[^s3]

[^s1]: [Old note: the context and consequences](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/ed25519-signed-launch-tokens.md)
[^s2]: [Tokens, tickets, witness tokens and lifetimes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L1-L33)
[^s3]: [Checking a sign-in token](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L87-L111)
[^s4]: [Checking a ticket](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L182-L232)
[^s5]: [Where a shard gets only the public key](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L45-L60)
[^s6]: [A tickets-only world refuses sign-in tokens](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L113-L126)
[^s7]: [The claims in a token](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L67-L78)
[^s8]: [A released world's session takes tickets only](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/release.rs#L9-L14)
[^s9]: [A world server reporting to the directory](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L571-L593)

## Related

- relates-to: [Launch tokens and tickets](../protocols/launch-tokens-and-tickets.md)
- relates-to: [Identity and accounts](../systems/identity-and-accounts.md)
- relates-to: [vox-core](../crates/vox-core.md)
- relates-to: [A sign-in token is valid on every world](../risks/risk-token-valid-on-every-world.md)
- relates-to: [Directory world API (/api/world/*)](../protocols/directory-world-api.md)
