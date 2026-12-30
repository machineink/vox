---
type: Decision
id: adr-0023-engine-realms-and-identity
title: "ADR 0023: The engine is the product, realms own play"
description: "Proposed: the engine is the product, accounts come from OpenID Connect providers, realms own characters and progression, and vox.fail is one realm. None of the realm split is built."
tags:
  - decision
  - engine
  - realms
  - identity
  - proposed
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0023-engine-realms-and-identity.md
    title: ADR 0023
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/realms-and-identity.md#L1-L5"
    title: Design status
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/realms-and-identity.md#L69-L125"
    title: Directory modes, defaults, build order and owner answers
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L386-L394"
    title: The split is deferred past the first milestone
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L1-L40"
    title: The OAuth server has no OpenID Connect
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/engine-realms-and-planet-scale.md#L16"
    title: "Old note: what the owner said"
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0015-oauth-authorization-server.md#L17-L20"
    title: OAuth 2.1 only; OpenID Connect can be added later
links:
  - rel: relates-to
    to: term-realm
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: identity-and-accounts
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0009-vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: amends
  - rel: relates-to
    to: adr-0015-oauth-authorization-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: amends
  - rel: relates-to
    to: adr-0016-portable-hosting-and-postgres
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: amends
  - rel: relates-to
    to: adr-0019-first-party-sign-in
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: amends
  - rel: relates-to
    to: adr-0024-planet-scale
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: proposed
---

# Decision

Proposed. It would amend ADRs 0009, 0015, 0016 and 0019.[^s1]

- **The engine is the product.** What is specific to vox.fail is realm data or deployment configuration.
- **Three layers.** An *account* is who you are, at an OpenID Connect provider. A *realm* is one deployment under one operator and owns characters, items, currency, skills, quests and friends. A *world* is a place in a realm.
- Realms identify people by `(iss, sub)` and trust an explicit list of issuers.
- World servers never see OIDC tokens. The realm signs short-lived, one-use tickets for one world.
- Progression does not cross realms. A realm may publish signed stats, which are claims, not power. Federation is about places and content.
- A small realm runs as one container or unit.[^s1]

# Why

The owner's direction on 2026-12-19: a self-hostable, federated engine for an action MORPG played like a MUD. The code had no line between who you are and what you have.[^s1]

The owner also asked that the engine stay within the technologies already in use.[^s6]

# Alternatives

Global accounts with global characters (unsafe to federate), a federated economy, trusting any issuer (bans stop working) and worlds checking OIDC tokens themselves were rejected.[^s1]

# Today

Nothing of the split is built.[^s2] The directory's authorization server does OAuth 2.1 without OpenID Connect.[^s5][^s7] The first milestone's plan deferred the split, with quest progress to move with characters then.[^s4]

The owner answered the design's questions on 2026-12-19, among them: several characters per realm account (default cap 4), and vox.fail trusting vox.directory, Google, Apple and others.[^s3] The owner also answered that PvP is by zone (opt-in and opt-out zones, off by default) and that vox.directory is a public identity provider for any realm.[^s3] The repository is to be split, with realm content and deployment under something like `realms/vox.fail/`, as its own epic after the ADRs are accepted.[^s1][^s3]

The record itself still waits for acceptance. Each build step touches sign-in or tokens and needs the owner's review.[^s1][^s3]

For the meaning of the word, see [Realm](../terms/term-realm.md).

[^s1]: [ADR 0023](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0023-engine-realms-and-identity.md)
[^s2]: [Design status](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/realms-and-identity.md#L1-L5)
[^s3]: [Directory modes, defaults, build order and owner answers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/realms-and-identity.md#L69-L125)
[^s4]: [The split is deferred past the first milestone](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L386-L394)
[^s5]: [The OAuth server has no OpenID Connect](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L1-L40)
[^s6]: [Old note: what the owner said](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/engine-realms-and-planet-scale.md#L16)
[^s7]: [OAuth 2.1 only; OpenID Connect can be added later](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0015-oauth-authorization-server.md#L17-L20)

## Related

- relates-to: [Realm](../terms/term-realm.md)
- relates-to: [Identity and accounts](../systems/identity-and-accounts.md)
- amends: [ADR 0009: vox.directory, built on vox-directory](adr-0009-vox-directory.md)
- amends: [ADR 0015: An OAuth 2.1 authorization server](adr-0015-oauth-authorization-server.md)
- amends: [ADR 0016: Cloudflare first, portable always](adr-0016-portable-hosting-and-postgres.md)
- amends: [ADR 0019: First-party sites sign in through vox.directory](adr-0019-first-party-sign-in.md)
- relates-to: [ADR 0024: Planet scale](adr-0024-planet-scale.md)
