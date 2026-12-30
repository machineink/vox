---
type: Decision
id: adr-0010-urns-for-every-resource
title: "ADR 0010: URNs for every resource"
description: "ADR 0010: every resource gets a lifelong random URN. The registry, resolver and OAuth token subjects are built; world launch tokens still carry the numeric account id."
tags:
  - decision
  - adr
  - urn
  - directory
  - identifiers
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0010-urns-for-every-resource.md#L1-L42"
    title: ADR 0010
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/urn.rs#L1-L36"
    title: The URN registry
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L137-L147"
    title: "B5: what has URNs"
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/urn.rs#L136-L212"
    title: The resolver
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L797-L808"
    title: Access token claims
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L68-L78"
    title: Launch token claims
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
    to: launch-tokens-and-tickets
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: oauth-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Decision

Dated 2026-12-06; the record still says proposed.[^s1]

- Every resource has a URN, `urn:vox:<type>:<id>`, from the moment it is made and for life.[^s1]
- The id is 128 random bits in base32, never a row number or a name.[^s1]
- URNs are the reference everywhere outside a database join, including API answers and token subjects. Integer keys do not leave the database.[^s1]
- A registry records every URN. A deleted one keeps a tombstone and is never reused.[^s1]
- `GET /urn/<urn>` resolves it for whoever may see the resource. Unknown, deleted and hidden all answer 404.[^s1]
- Secrets (invite codes, alpha codes, tokens) get no URN.[^s1]

# Why

Resources were named by guessable row ids, by names that would stop being unique, or by hashes. Outside services need ids that last.[^s1]

# Alternatives

Rejected: row ids in APIs, and names or slugs as ids. Using URNs as database keys was left open.[^s1]

# Today

Partly built.

- The registry and the types `user`, `workspace`, `crew`, `listing`, `release`, `world`, `session`, `pack`, `structure`, `entitlement` and `product` exist.[^s2]
- The resolver is served, with the same 404 for unknown and hidden. It answers for `user`, `crew`, `structure`, `pack`, `listing`, `release` and `world`; a `workspace`, `session`, `entitlement` or `product` URN always gets the 404.[^s4][^s3]
- OAuth access tokens name the person by URN.[^s5]
- The launch token a world checks still carries the directory's account number and name.[^s6] So the rule that integer keys never leave the database does not hold there.

When you add a kind of resource, name it in the same transaction that creates it.[^s2]

[^s1]: [ADR 0010](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0010-urns-for-every-resource.md#L1-L42)
[^s2]: [The URN registry](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/urn.rs#L1-L36)
[^s3]: [B5: what has URNs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L137-L147)
[^s4]: [The resolver](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/urn.rs#L136-L212)
[^s5]: [Access token claims](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L797-L808)
[^s6]: [Launch token claims](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L68-L78)

## Related

- relates-to: [Identity and accounts](../systems/identity-and-accounts.md)
- relates-to: [vox-directory](../programs/vox-directory.md)
- relates-to: [Launch tokens and tickets](../protocols/launch-tokens-and-tickets.md)
- relates-to: [OAuth 2.1 server](../protocols/oauth-server.md)
