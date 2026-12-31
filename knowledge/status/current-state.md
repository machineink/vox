---
type: Status Report
id: current-state
title: Current state
description: "As of 2026-12-31: release 0.10.0, wire protocol 23, what ships on vox.fail and the desktop, what has not been checked live, and what waits."
tags:
  - status
  - release
  - snapshot
generated:
  by: pi-agent/claude-opus-5-6
  at: 2026-12-31T18:00:00Z
status: stable
stale_after: 2027-01-30
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/33823069a7c5b338842ee1956c90a1480d4cb944/Cargo.toml#L9-L11"
    title: "Workspace version"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/33823069a7c5b338842ee1956c90a1480d4cb944/crates/vox-core/src/wire.rs#L81-L83"
    title: "Protocol 23"
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/neighbour.rs#L29"
    title: Neighbour link protocol 3
  - id: s4
    resource: "https://github.com/machineink/vox/blob/33823069a7c5b338842ee1956c90a1480d4cb944/bins/vox-launcher/Cargo.toml#L3-L5"
    title: "Launcher 0.3.8"
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args
    title: Worlds and flags on vox.fail
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md
    title: M1, pack 13, authoritative movement
  - id: s7
    resource: "https://github.com/machineink/vox/blob/33823069a7c5b338842ee1956c90a1480d4cb944/docs/releases/0.10.0.md"
    title: "The latest release: what is new and known issues"
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.8.5.md#L1-L25"
    title: The MCP server in production
  - id: s9
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/steam/stream-release.txt
    title: No stream release yet
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L36-L46"
    title: Unverified items
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L62"
    title: One shard
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/witness.md#L803-L810"
    title: Scripted runs on vox.fail
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-scale.md#L1-L6"
    title: Globe not built
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/realms-and-identity.md#L1-L5"
    title: Realm split not built
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L62-L64"
    title: CI tests and checks the whole workspace
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/litestream.yml#L11-L27"
    title: Which databases Litestream streams
  - id: s17
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L62-L124"
    title: Restores the tiles, then replicates
links:
  - rel: part-of
    to: vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: history
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: roadmap
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: verification-gaps
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-register
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: owner-decisions-waiting
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Versions (2026-12-31)

| Thing | Value |
| --- | --- |
| Release | 0.10.0 (tag `v0.10.0`, once its pull request is merged)[^s1][^s7] |
| World protocol / neighbour link | 23 / 3[^s2][^s3] |
| Launcher | 0.3.8[^s4] |
| Official pack `vox` | version 16 with 0.10.0;[^s7] version 13 with 0.9.0 to 0.9.3[^s6] |

# What ships

- vox.fail runs Limbo, Home, Ember, Lumen, the Moon, a generated town, the Dark Sea and Orbit, with 24 players and 20 watchers to a world, dungeon instances and solo entry.[^s5]
- 71 characters: the first 41 and 30 folk of the old MUDs, on seven bodies, with 179 social emotes.[^s7]
- M1: one quest, a generated crypt, real-time combat, loot and a bag; the view from above is the default; the server decides movement.[^s6]
- The vox MCP server at `https://vox.fail/mcp`, for reading your own support reports and more.[^s8]
- [Vox Stream](../programs/vox-stream.md) builds in CI but has no release yet: the Steam upload names `stream-v0.1.0`, which is not published.[^s9][^s15]

# Not verified

- The quest, solo crypt entry and server-decided movement have not been tested signed in on the live site. DLSS has not run on an RTX card.[^s6][^s10]
- Witness scripts passed on vox.fail on 0.5.2. They say nothing about later features.[^s12]
- Shards work locally; vox.fail runs one.[^s10][^s11]
- An older note found no backup of the planet tile's database in R2, and said planet edits and bags may not survive a restart. The code is written to replicate and restore it. See [the risk](../risks/risk-planet-edits-not-backed-up.md).[^s10][^s16][^s17]

# Known issues in 0.10.0

Horns and armour can poke through clothes; feet slide when walking. A step or two can still be lost on arriving; players on the next planet tile can nudge you out of step with the server; a changed client can walk around with a character of no size.[^s7]

# Waiting

- Not built: the [cube-sphere globe](m2-globe.md) and the realm split.[^s13][^s14]
- Small follow-ups: the leftovers of server-decided movement, and the belt and held tool in the game.[^s10]
- Owner: see [Decisions waiting](owner-decisions-waiting.md).

[^s1]: [Workspace version](https://github.com/machineink/vox/blob/33823069a7c5b338842ee1956c90a1480d4cb944/Cargo.toml#L9-L11)
[^s2]: [Protocol 23](https://github.com/machineink/vox/blob/33823069a7c5b338842ee1956c90a1480d4cb944/crates/vox-core/src/wire.rs#L81-L83)
[^s3]: [Neighbour link protocol 3](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/neighbour.rs#L29)
[^s4]: [Launcher 0.3.8](https://github.com/machineink/vox/blob/33823069a7c5b338842ee1956c90a1480d4cb944/bins/vox-launcher/Cargo.toml#L3-L5)
[^s5]: [Worlds and flags on vox.fail](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args)
[^s6]: [M1, pack 13, authoritative movement](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md)
[^s7]: [The latest release: what is new and known issues](https://github.com/machineink/vox/blob/33823069a7c5b338842ee1956c90a1480d4cb944/docs/releases/0.10.0.md)
[^s8]: [The MCP server in production](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.8.5.md#L1-L25)
[^s9]: [No stream release yet](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/steam/stream-release.txt)
[^s10]: [Unverified items](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L36-L46)
[^s11]: [One shard](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L62)
[^s12]: [Scripted runs on vox.fail](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/witness.md#L803-L810)
[^s13]: [Globe not built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/planet-scale.md#L1-L6)
[^s14]: [Realm split not built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/realms-and-identity.md#L1-L5)
[^s15]: [CI tests and checks the whole workspace](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L62-L64)
[^s16]: [Which databases Litestream streams](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/litestream.yml#L11-L27)
[^s17]: [Restores the tiles, then replicates](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/start.sh#L62-L124)

## Related

- part-of: [Vox](../project/vox.md)
- relates-to: [Project timeline](../project/history.md)
- relates-to: [Roadmap](roadmap.md)
- relates-to: [What has never been run](verification-gaps.md)
- relates-to: [Risk register](risk-register.md)
- relates-to: [Decisions waiting for the owner](owner-decisions-waiting.md)
- relates-to: [vox.fail production](../services/vox-fail.md)
