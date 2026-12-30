---
type: Game System
id: dungeons-and-instances
title: Dungeons and instances
description: A dungeon portal (dungeon:name) sends a party to its own in-memory copy of a level or generated world. Copies last an hour, die when empty for five minutes, and are limited per party.
tags:
  - dungeon
  - server
  - directory
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1641-L1742"
    title: How a party gets an instance
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L293-L319"
    title: Instance settings on the host
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L328-L335"
    title: Host defaults
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/people.rs#L252-L278"
    title: Party of one for solo entry
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1335-L1372"
    title: Objective reached wins a raid
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1257-L1312"
    title: Raids on worlds and rewards
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-network.md#L156-L209"
    title: Instance design and what is built
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args#L49-L52"
    title: Production directory flags
  - id: s9
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.1.md
    title: Solo entry on vox.fail
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world.rs#L409-L415"
    title: How an objective is reached
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L36"
    title: What is unverified
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L50-L67"
    title: Raid cost, length and reward
links:
  - rel: derived-from
    to: adr-0020-one-world-portals-and-instances
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: solo-dungeons-on-vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: depends-on
    to: world-host-service
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: directory-service
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: encounters
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: friends-groups-and-raids
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-instance
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: launch-tokens-and-tickets
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# How you get in

A portal whose url is `dungeon:<name>` leads to your party's own copy. The directory looks for a live instance of that dungeon for your party, or asks `vox-host` to make one. Its id is the name plus 12 hex digits. Only that party gets tickets for it.[^s1][^s7]

You need a party. With `--solo-dungeons` (off by default) a signed-in player with no party gets a party of one.[^s4][^s9] vox.fail runs with it.[^s8][^s9] No source records a signed-in solo entry on the live site; the crypt there is listed as unverified.[^s11]

# Limits

| Rule | Default |
| --- | --- |
| Lifetime | 3,600 s[^s1][^s12] |
| Thrown away when empty | 5 minutes[^s3] |
| New copies a party may make | 3 an hour (`--instances-per-hour`)[^s1] |
| Instances a host holds | 50 (`--instances-most`)[^s3] |
| Players in one | 8 (`--instance-players`)[^s3] |

A copy lives in memory only and is never saved. If it has gone, the next ticket makes a fresh one, which counts against the hourly limit.[^s1][^s2][^s7] Templates are level files or world folders, not frozen snapshots as the design proposed.[^s2][^s7]

The same machinery runs sessions of released worlds.[^s2]

# Objectives and raids

A dungeon may name an objective, a place to reach, which a script can also complete.[^s7][^s10] When it is reached, the world tells the directory who was there.[^s7][^s5] If the party has a running raid on that dungeon, the members present win it.[^s5]

A raid costs 10 Authority and lasts an hour. Each win gives a trophy, and 15 Authority at most twice a day per account.[^s6][^s12] A raid on an ordinary world is won by two or more members spending 10 minutes there together.[^s6][^s12] A solo party made for entry has no raid target, so it wins nothing.[^s4]

[^s1]: [How a party gets an instance](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1641-L1742)
[^s2]: [Instance settings on the host](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L293-L319)
[^s3]: [Host defaults](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L328-L335)
[^s4]: [Party of one for solo entry](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/people.rs#L252-L278)
[^s5]: [Objective reached wins a raid](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1335-L1372)
[^s6]: [Raids on worlds and rewards](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1257-L1312)
[^s7]: [Instance design and what is built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-network.md#L156-L209)
[^s8]: [Production directory flags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args#L49-L52)
[^s9]: [Solo entry on vox.fail](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.1.md)
[^s10]: [How an objective is reached](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world.rs#L409-L415)
[^s11]: [What is unverified](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L36)
[^s12]: [Raid cost, length and reward](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L50-L67)

## Related

- implements: [ADR 0020: One connected world](../decisions/adr-0020-one-world-portals-and-instances.md)
- implements: [Solo dungeons are on for vox.fail](../decisions/solo-dungeons-on-vox-fail.md)
- depends-on: [World host service in production](../services/world-host-service.md)
- depends-on: [Directory service in production](../services/directory-service.md)
- relates-to: [Encounters](encounters.md)
- relates-to: [Friends, groups and raid parties](friends-groups-and-raids.md)
- relates-to: [Instance](../terms/term-instance.md)
- relates-to: [Launch tokens and tickets](../protocols/launch-tokens-and-tickets.md)
