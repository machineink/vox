---
type: Decision
id: adr-0013-entitlements-and-sessions
title: "ADR 0013: Entitlements and sessions"
description: Entitlements are checked when a session of a released world is launched or joined, free by default. Built in vox-directory, but vox.fail's host cannot pin releases, so no session starts there.
tags:
  - decision
  - directory
  - entitlements
  - sessions
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0013-entitlements-and-sessions.md
    title: ADR 0013
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/entitlements.rs#L1-L96"
    title: Grants, free defaults and the checks
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/sessions.rs#L1-L24"
    title: Pinning, launching and joining sessions
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/sessions.rs#L244-L385"
    title: The launch and join handlers
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args
    title: vox-host flags on Cloudflare
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/release.rs#L1-L75"
    title: Pinned snapshots on the host
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.6.0.md#L94-L112"
    title: Server notes for 0.6.0
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/site.rs#L36-L40"
    title: The free_content and free_sessions settings
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/sessions.rs#L33-L45"
    title: Session length, capacity and launch limits
links:
  - rel: part-of
    to: vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-host
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: creator-platform
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: dungeons-and-instances
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Decision

An entitlement is a grant held by an account or a workspace: a string such as `world.launch`, an optional scope, a source and a time window. Free defaults cover launch and join during alpha and beta, but the check runs from the first day. Launching makes a private copy of a released world. Joining checks visibility, capacity and entitlement, then issues a single-use signed ticket. The record still says "proposed".[^s1]

# Why

People will launch or join worlds by what they are entitled to, and creators will later offer free or paid content. With the check in place early, turning paid content on is data, not code.[^s1]

# Alternatives

- No checks until money is involved: rejected, because they would arrive late and touch every path.[^s1]
- Persistent, owned worlds at launch: wanted later, with forking.[^s1]

# Today

| Piece | State |
| --- | --- |
| Grants | `world.launch`, `world.join`, `world.fork`, `sessions.concurrent`; site admins give and revoke them, and both are audited[^s2] |
| Free default | Site setting `free_content` (on) gives launch and join; `free_sessions` (default 1) limits concurrent sessions[^s2][^s8] |
| Check | `Directory::holds` and `sessions_allowed`, not the workspace `may()` the record names[^s2] |
| Sold products | The `products` table is reserved and empty; nothing asks for `world.fork`[^s2] |
| Sessions | Pin, launch, join and list are built. Visibility is invite, friends or crew. A session lasts at most 4 hours, holds 8 players by default and 24 at most[^s3][^s4][^s9] |
| Raid dungeons | Still use their own path, not `world_sessions`[^s3] |

The checks cover sessions. They are not a gate on entering the persistent worlds.[^s2][^s3]

**Not working on vox.fail as configured.** The host only pins a release when started with `--releases <folder>`, and a launch needs a pinned release. The Cloudflare flags pass `--instances` but not `--releases`.[^s5][^s6][^s4] The 0.6.0 notes say sessions there wait for pins kept in R2, because the container's disk does not last.[^s7]

[^s1]: [ADR 0013](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0013-entitlements-and-sessions.md)
[^s2]: [Grants, free defaults and the checks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/entitlements.rs#L1-L96)
[^s3]: [Pinning, launching and joining sessions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/sessions.rs#L1-L24)
[^s4]: [The launch and join handlers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/sessions.rs#L244-L385)
[^s5]: [vox-host flags on Cloudflare](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args)
[^s6]: [Pinned snapshots on the host](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/release.rs#L1-L75)
[^s7]: [Server notes for 0.6.0](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.6.0.md#L94-L112)
[^s8]: [The free_content and free_sessions settings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/site.rs#L36-L40)
[^s9]: [Session length, capacity and launch limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/sessions.rs#L33-L45)

## Related

- part-of: [vox-directory](../programs/vox-directory.md)
- depends-on: [vox-host](../programs/vox-host.md)
- relates-to: [Workspaces, listings and releases](../systems/creator-platform.md)
- relates-to: [Dungeons and instances](../game/dungeons-and-instances.md)
