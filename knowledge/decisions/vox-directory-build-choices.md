---
type: Decision
id: vox-directory-build-choices
title: vox.directory build choices
description: Judgement calls made while building the vox.directory accounts, workspaces and OAuth work (2026-12-07 on), such as guarded metadata fetches and codes instead of email links.
tags:
  - vox-directory
  - oauth
  - accounts
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/vox-directory-build-choices-2026-12-07.md
    title: "Old note: the choices and what was left to the owner"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/cimd.rs#L1-L22"
    title: Guarded fetch of client metadata
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L311-L313"
    title: Stored consent
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/gate.rs#L1-L16"
    title: The gates on a new account
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/consent_ages.json
    title: Least ages
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/email.rs#L1-L30"
    title: Email codes and mailers
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/names.rs#L1-L17"
    title: Tags and the unenforced ladder
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L41-L77"
    title: A7 to A11
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L160-L171"
    title: Alpha codes and the policy gap
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L180-L201"
    title: Workspaces
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-handoff.md#L21-L36"
    title: What waits on the owner
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/routes.rs#L86-L90"
    title: What each refusal says
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/site.rs#L33-L37"
    title: Gate settings and their defaults
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-handoff.md#L38-L48"
    title: How the issuer moves to vox.directory
links:
  - rel: relates-to
    to: adr-0009-vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0015-oauth-authorization-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: identity-and-accounts
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: oauth-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

The ADRs left details open. These were settled while building.[^s1]

| Area | Choice |
| --- | --- |
| Third-party app documents | https only, every resolved address public, no redirect followed, 5 KiB, 5 s;[^s2] off until an operator names the allowed scopes[^s1][^s8] |
| Consent | Stored per account and app, with the address it sends to[^s3] |
| New accounts | Age first, then the alpha code, in the same transaction; an age refusal does not say why, a missing alpha code does; both gates are off by default; an unknown country behind the proxy gets the strictest age[^s1][^s4][^s12][^s13] |
| Email | A six-digit code, not the ADR's link[^s6] |
| Names | Tags are built; the 7/14/30/90-day ladder is written but not enforced[^s7] |
| Workspaces | The maker holds all four roles; an owner who is not an admin only gives and takes the owner role[^s10] |

# Why

The fetch of an app's document is a request to an address a stranger chose, so it is guarded.[^s2] A code works the same on a phone and needs no landing page.[^s6] Someone must be able to add a workspace's first member.[^s10]

# Today

The old note said token introspection (A7) was not built. It is now built, and off until an operator lists an API.[^s1][^s8][^s11] Passkeys and the move of worlds and structures into workspaces were also open then and are built now.[^s1][^s10][^s11]

Still open for the owner:[^s11]

- An external security review of the OAuth server, before third-party apps are allowed.[^s8]
- EU consent ages: the list is empty and everyone's least age is 13.[^s5]
- The alpha quota gap: anyone can make a workspace, so with the gate on every account can issue codes.[^s9]
- How to read the ADR's level drop, before the ladder replaces the 30-day wait.[^s7]
- Moving the issuer to vox.directory, Google and Apple credentials, the passkey relying party and retiring passwords.[^s1][^s11][^s14]

[^s1]: [Old note: the choices and what was left to the owner](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/vox-directory-build-choices-2026-12-07.md)
[^s2]: [Guarded fetch of client metadata](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/cimd.rs#L1-L22)
[^s3]: [Stored consent](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L311-L313)
[^s4]: [The gates on a new account](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/gate.rs#L1-L16)
[^s5]: [Least ages](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/consent_ages.json)
[^s6]: [Email codes and mailers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/email.rs#L1-L30)
[^s7]: [Tags and the unenforced ladder](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/names.rs#L1-L17)
[^s8]: [A7 to A11](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L41-L77)
[^s9]: [Alpha codes and the policy gap](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L160-L171)
[^s10]: [Workspaces](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L180-L201)
[^s11]: [What waits on the owner](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-handoff.md#L21-L36)
[^s12]: [What each refusal says](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/routes.rs#L86-L90)
[^s13]: [Gate settings and their defaults](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/site.rs#L33-L37)
[^s14]: [How the issuer moves to vox.directory](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-handoff.md#L38-L48)

## Related

- relates-to: [ADR 0009: vox.directory, built on vox-directory](adr-0009-vox-directory.md)
- relates-to: [ADR 0015: An OAuth 2.1 authorization server](adr-0015-oauth-authorization-server.md)
- relates-to: [Identity and accounts](../systems/identity-and-accounts.md)
- relates-to: [vox-directory](../programs/vox-directory.md)
- relates-to: [OAuth 2.1 server](../protocols/oauth-server.md)
