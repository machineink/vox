---
type: System
id: identity-and-accounts
title: Identity and accounts
description: How people sign in to the directory, what sessions, device credentials and witness tokens are, what names allow, and which kinds of secret the services hold.
tags:
  - auth
  - security
  - directory
  - accounts
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/identities.rs#L1-L12"
    title: Linked sign-in methods
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/passkeys.rs#L1-L24"
    title: Passkeys
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/routes.rs#L55-L75"
    title: Password sign-up
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/lib.rs#L108-L117"
    title: Session and try limits
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L596-L612"
    title: Session cookie
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/launcher.rs#L1-L18"
    title: Device credentials
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/pairing.rs#L1-L22"
    title: Pairing from a phone
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/tickets.rs#L1-L10"
    title: Steam tickets
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/witness.rs#L1-L12"
    title: Witness tokens
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/accounts.md#L29-L35"
    title: Name rules
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/names.rs#L1-L20"
    title: Tags and the unused rename ladder
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L95-L170"
    title: What is built of accounts
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L38-L65"
    title: Secrets
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/social.rs#L1-L8"
    title: Steam and Discord flow
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L1-L4"
    title: Apps use tokens, not sessions
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L178-L215"
    title: Mail token and OAuth keys
  - id: s17
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/passkeys.rs#L44-L44"
    title: Most passkeys per account
  - id: s18
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L520-L522"
    title: Secrets stay out of the repository
links:
  - rel: derived-from
    to: adr-0011-accounts-and-names
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: part-of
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
  - rel: depends-on
    to: serialization-and-cryptography
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
x-vox-state: built
---

# Ways to sign in

- A name and password (Argon2; 8 to 128 characters).[^s3]
- Steam or Discord in the browser.[^s14][^s1]
- A passkey, when the operators set a relying party id; at most 16.[^s2][^s17]
- A Steam ticket from the game or launcher, off unless the publisher key and app ids are set.[^s8]

One account can hold several. Linking happens while signed in, never merges two accounts, and the last way in cannot be removed.[^s1][^s2] Google and Apple are not built. Password sign-in is to be retired later.[^s12]

# Sessions and credentials

| Kind | What it is |
| --- | --- |
| Web session | Cookie `vox_session` (HttpOnly, SameSite=Lax), 30 days, only its hash stored |
| Launcher credential | `vl1_…`, from a browser sign-in with PKCE or a Steam ticket; ends after 180 days unused or when revoked |
| Pairing | An 8-letter code approved on a phone, good for 10 minutes |
| Witness token | 15 minutes, only for accounts the operators name with `--witness` |

[^s4][^s5][^s6][^s7][^s9]

Sign-in tries are limited to 10 per 5 minutes per key.[^s4] Worlds get [launch tokens and tickets](../protocols/launch-tokens-and-tickets.md). Apps use the [OAuth server](../protocols/oauth-server.md).[^s15]

# Names and other checks

Names are 3 to 20 characters and unique ignoring case. A full change is allowed every 30 days; the old name is held 37 days.[^s10] Every account also has a tag (`Sam#0420`). A longer rename ladder is coded but not enforced.[^s11][^s12]

Built but off by default: verified email before playing, an age gate (birth month, 13 or more), and alpha codes.[^s12]

# Kinds of secret

The directory's signing key, the world secret, sign-in site ids, secrets and API keys, a GitHub report token, OAuth signing keys and client lists, a mail token, and Litestream's R2 keys. Changing the signing key signs everyone out. Values never go in the repository.[^s13][^s16][^s18]

[^s1]: [Linked sign-in methods](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/identities.rs#L1-L12)
[^s2]: [Passkeys](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/passkeys.rs#L1-L24)
[^s3]: [Password sign-up](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/routes.rs#L55-L75)
[^s4]: [Session and try limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/lib.rs#L108-L117)
[^s5]: [Session cookie](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L596-L612)
[^s6]: [Device credentials](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/launcher.rs#L1-L18)
[^s7]: [Pairing from a phone](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/pairing.rs#L1-L22)
[^s8]: [Steam tickets](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/tickets.rs#L1-L10)
[^s9]: [Witness tokens](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/witness.rs#L1-L12)
[^s10]: [Name rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/accounts.md#L29-L35)
[^s11]: [Tags and the unused rename ladder](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/names.rs#L1-L20)
[^s12]: [What is built of accounts](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L95-L170)
[^s13]: [Secrets](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L38-L65)
[^s14]: [Steam and Discord flow](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/social.rs#L1-L8)
[^s15]: [Apps use tokens, not sessions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L1-L4)
[^s16]: [Mail token and OAuth keys](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L178-L215)
[^s17]: [Most passkeys per account](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/passkeys.rs#L44-L44)
[^s18]: [Secrets stay out of the repository](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L520-L522)

## Related

- implements: [ADR 0011: Sign-in providers, verified email, names with tags](../decisions/adr-0011-accounts-and-names.md)
- part-of: [vox-directory](../programs/vox-directory.md)
- relates-to: [Launch tokens and tickets](../protocols/launch-tokens-and-tickets.md)
- relates-to: [OAuth 2.1 server](../protocols/oauth-server.md)
- uses: [Serialization and cryptography](../technologies/serialization-and-cryptography.md)
