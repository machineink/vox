---
type: Decision
id: adr-0011-accounts-and-names
title: "ADR 0011: Sign-in providers, verified email, names with tags"
description: "ADR 0011: five sign-in providers without passwords, verified email, and names with tags. Tags, email codes and passkeys are built; passwords, unique names and the 30-day rename wait remain."
tags:
  - decision
  - adr
  - accounts
  - sign-in
  - names
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0011-accounts-and-names.md#L1-L46"
    title: ADR 0011
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L95-L136"
    title: "B2 to B4: email, providers, names"
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L148-L159"
    title: "B6: the age gate"
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/names.rs#L1-L40"
    title: Tags and the rename ladder
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/site.rs#L33-L37"
    title: Gate settings and their defaults
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/consent_ages.json
    title: Least age by country
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-handoff.md#L32-L35"
    title: What waits on the owner
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/name-change.md#L1-L22"
    title: The earlier name rules
links:
  - rel: relates-to
    to: account-name-changes
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: amends
  - rel: relates-to
    to: identity-and-accounts
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Decision

Dated 2026-12-06; the record still says proposed.[^s1]

1. Sign in with Steam, Discord, Google, Apple or a passkey, several per account. A provider linked elsewhere is refused, never merged. The last method cannot be removed. **No passwords.**[^s1]
2. Every account verifies an email address before it can play, invite or publish.[^s1]
3. Names are not unique. Each account has a tag, shown as `Sam#0420`.[^s1]
4. A rename waits 7, 14, 30 then 90 days, and the level drops after quiet time.[^s1]
5. A neutral age gate; under 13 is refused without saying why.[^s1]

It supersedes the rules in `name-change.md`: unique names, held old names and one change every 30 days.[^s1]

# Why

Players should be able to call themselves what they like, sign in the way they already do, and recover an account when a provider is lost.[^s1]

# Alternatives

Rejected: unique names with held names, and keeping passwords.[^s1]

# Today

| Item | State |
| --- | --- |
| Linking and unlinking | Built.[^s2] |
| Passkeys | Built, off until the owner sets the relying party id.[^s2] |
| Google, Apple | Not built. They need the owner's credentials.[^s2] |
| Passwords | Still there, until the data wipe.[^s2] |
| Email | Built, with a six-digit code, not the link in the record.[^s2] Required only if `require_verified_email` is on; it is off by default.[^s5] |
| Tags | Built.[^s4] |
| Rename ladder | Coded, not enforced. The single 30-day wait and unique names still apply.[^s4][^s8] |
| Age gate | Built, off by default.[^s3][^s5] The default least age is 13 and no country is listed.[^s6] |

# Open, for the owner

- The record's sentence about how the level drops reads two ways. Confirm the reading in the code.[^s4]
- EU consent ages (13 to 16) must be checked before the EU opens.[^s3]
- A mail sending domain and secrets, and Google and Apple developer accounts.[^s2][^s7]

[^s1]: [ADR 0011](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0011-accounts-and-names.md#L1-L46)
[^s2]: [B2 to B4: email, providers, names](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L95-L136)
[^s3]: [B6: the age gate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L148-L159)
[^s4]: [Tags and the rename ladder](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/names.rs#L1-L40)
[^s5]: [Gate settings and their defaults](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/site.rs#L33-L37)
[^s6]: [Least age by country](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/consent_ages.json)
[^s7]: [What waits on the owner](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-handoff.md#L32-L35)
[^s8]: [The earlier name rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/name-change.md#L1-L22)

## Related

- amends: [Account name changes](account-name-changes.md)
- relates-to: [Identity and accounts](../systems/identity-and-accounts.md)
- relates-to: [vox-directory](../programs/vox-directory.md)
