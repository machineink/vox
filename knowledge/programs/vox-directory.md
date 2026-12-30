---
type: Program
id: vox-directory
title: vox-directory
description: "The account service: sign-in, characters, signed tokens and tickets, the economy, packs, listings and sessions, an OAuth 2.1 server and the site's API."
tags:
  - accounts
  - server
  - economy
  - oauth
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/lib.rs#L1-L39"
    title: Crate doc
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/main.rs#L1-L96"
    title: Flags, environment and operator jobs
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L347-L520"
    title: The router
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1-L22"
    title: Currencies, feats and world reports
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L1-L27"
    title: The authorization server
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L24-L34"
    title: Token lifetimes
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/site.rs#L31-L42"
    title: Site settings and their defaults
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/Cargo.toml
    title: Dependencies
  - id: s9
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/releases.rs
    title: Releases
  - id: s10
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/sessions.rs
    title: Private sessions
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/routes.rs#L55-L75"
    title: Password sign-up
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/support.rs#L1-L19"
    title: Support bundle admission
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L272-L281"
    title: Who may reach /api/world/ from outside
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/lib.rs#L134-L136"
    title: The database is a SQLite file
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L773-L775"
    title: Internal paths answer 404
links:
  - rel: depends-on
    to: vox-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-support
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-core
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-dist
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-oauth
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: sqlite
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: directory-world-api
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: depends-on
    to: oauth-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: depends-on
    to: launch-tokens-and-tickets
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: relates-to
    to: identity-and-accounts
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is for

`vox-directory` is where people sign in, make a character and go into a world. It keeps everything in one SQLite database and serves the site's JSON API and the site's files (`--web` picks the folder).[^s1][^s2][^s3][^s14] It depends on `vox-core`, `vox-support`, `vox-format`, `vox-dist` and `vox-oauth`.[^s8]

# Parts

| Area | What it holds |
| --- | --- |
| Accounts | Steam, Discord, passkeys, or a name and password (Argon2id, 8 to 128 characters); verified email; web sessions stored as SHA-256 of the cookie[^s1][^s3][^s11] |
| Launcher | browser sign-in, device credentials, pairing from a phone, Steam tickets[^s1] |
| Economy | authority, world currencies, ledger, inventory, plots, portals, raids[^s4] |
| Social | friends, groups, raid parties, presence[^s1][^s3] |
| Creators | workspaces, structures, packs, listings, releases, private sessions, reviews, invites[^s3][^s9][^s10] |
| Operators | site roles, settings, audit log[^s3][^s7] |
| Support | admits support bundles and decides who may read them[^s12] |

# Tokens

A launch token is signed with the directory's Ed25519 key and lasts 24 hours. A world with the public key lets you in without calling back. A travel ticket is for one world and lasts 60 seconds; a witness token lasts 15 minutes.[^s1][^s4][^s6]

# Worlds

World servers share `VOX_WORLD_SECRET` with it. They report who is present, fetch plots and portals, and ask for travel tickets under `/api/world/`.[^s2][^s3][^s4] The edge Worker answers 404 for that path from outside, except to a caller with the world secret when there is more than one shard.[^s13][^s15]

# OAuth

With apps registered it is an OAuth 2.1 authorization server: code with PKCE only, ten-minute EdDSA access tokens for one resource each, and single-use refresh tokens.[^s5]

# Running it

It listens on `127.0.0.1:7700` by default and writes `directory.key.pub` beside its key for world servers. `admin own-world` and `admin grant` are operator jobs.[^s2] The sign-up gates (alpha code, age question, verified email) default to off and `free_content` to on. These are stored settings, so their values on the live site are not known from the repository.[^s7]

[^s1]: [Crate doc](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/lib.rs#L1-L39)
[^s2]: [Flags, environment and operator jobs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/main.rs#L1-L96)
[^s3]: [The router](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L347-L520)
[^s4]: [Currencies, feats and world reports](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1-L22)
[^s5]: [The authorization server](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L1-L27)
[^s6]: [Token lifetimes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L24-L34)
[^s7]: [Site settings and their defaults](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/site.rs#L31-L42)
[^s8]: [Dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/Cargo.toml)
[^s9]: [Releases](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/releases.rs)
[^s10]: [Private sessions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/sessions.rs)
[^s11]: [Password sign-up](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/routes.rs#L55-L75)
[^s12]: [Support bundle admission](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/support.rs#L1-L19)
[^s13]: [Who may reach /api/world/ from outside](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L272-L281)
[^s14]: [The database is a SQLite file](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/lib.rs#L134-L136)
[^s15]: [Internal paths answer 404](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L773-L775)

## Related

- depends-on: [vox-format](../crates/vox-format.md)
- depends-on: [vox-support](../crates/vox-support.md)
- depends-on: [vox-core](../crates/vox-core.md)
- depends-on: [vox-dist](../crates/vox-dist.md)
- depends-on: [vox-oauth](../crates/vox-oauth.md)
- uses: [SQLite (rusqlite)](../technologies/sqlite.md)
- speaks: [Directory world API (/api/world/*)](../protocols/directory-world-api.md)
- speaks: [OAuth 2.1 server](../protocols/oauth-server.md)
- speaks: [Launch tokens and tickets](../protocols/launch-tokens-and-tickets.md)
- relates-to: [Identity and accounts](../systems/identity-and-accounts.md)
