---
type: Term
id: term-realm
title: Realm
description: A realm, in ADR 0023, is one server deployment under one operator, owning characters, items and rules. It is proposed, not built.
tags:
  - term
  - identity
  - proposed
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0023-engine-realms-and-identity.md
    title: The proposal
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/realms-and-identity.md
    title: The design behind it
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/quest.rs#L30-L36"
    title: A comment that says realm
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/social.rs#L136-L146"
    title: Steam's openid.realm
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/inventory.rs#L6-L10"
    title: Where bags are kept
links:
  - rel: relates-to
    to: adr-0023-engine-realms-and-identity
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: identity-and-accounts
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Definition

A **realm** is one deployment under one operator. It would trust a list of sign-in providers and own its characters, inventory, currency, quests, plots, friends and rules. A realm may hold several worlds.[^s1][^s2]

# The three layers proposed

| Layer | Is |
| --- | --- |
| Account | an OpenID Connect provider: who you are |
| Realm | one deployment: what you have and may do |
| World | a place in a realm: a planet, a world, an instance |

[^s1]

Nothing a character has would cross to another realm by default. vox.fail would be one realm, the reference deployment.[^s1]

# State

ADR 0023 is **proposed**.[^s1] Today `vox-directory` holds accounts and much of what a realm would hold (characters, currencies, plots, friends), with no split between the two. Players' bags are not there: the world servers keep them, on a host in its `bags.db`.[^s2][^s5] Some code comments already say "realm" for the server's side, such as who grants a quest's reward.[^s3]

# Not the same as

A [world](term-world.md) is one place. The `openid.realm` field in Steam sign-in is an unrelated protocol word.[^s4]

[^s1]: [The proposal](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0023-engine-realms-and-identity.md)
[^s2]: [The design behind it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/realms-and-identity.md)
[^s3]: [A comment that says realm](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/quest.rs#L30-L36)
[^s4]: [Steam's openid.realm](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/social.rs#L136-L146)
[^s5]: [Where bags are kept](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/inventory.rs#L6-L10)

## Related

- relates-to: [ADR 0023: The engine is the product, realms own play](../decisions/adr-0023-engine-realms-and-identity.md)
- relates-to: [World](term-world.md)
- relates-to: [Identity and accounts](../systems/identity-and-accounts.md)
