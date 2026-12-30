---
type: Game System
id: friends-groups-and-raids
title: Friends, groups and raid parties
description: Mutual friends, friend groups of up to 24 who build together, raid parties of up to 8, and presence shown to friends only if a player switches it on.
tags:
  - social
  - directory
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/people.rs#L1-L12"
    title: Friends, groups and parties
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/people.rs#L24-L28"
    title: Caps
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/presence.rs#L1-L18"
    title: Presence rules
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1095-L1133"
    title: Starting a raid
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1262-L1312"
    title: Winning a raid
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/people.rs#L252-L256"
    title: Party of one
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L50-L67"
    title: Raid cost, length and reward
links:
  - rel: relates-to
    to: dungeons-and-instances
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: economy-and-authority
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: plots-and-land-rights
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: identity-and-accounts
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-voice
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: directory-service
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# The social graph

- **Friends** are mutual: one asks and the other accepts.[^s1]
- **Groups** are friends who build together. A plot shared with a group lets every member build.[^s1]
- **Raid parties** go somewhere together.[^s1]

Groups and parties are both "crews". You invite friends, who accept or decline. When a leader leaves, the longest-standing member leads; the last to leave ends the crew.[^s1]

| Cap | Value |
| --- | --- |
| Friends | 500[^s2] |
| Members of a group / a party | 24 / 8[^s2] |
| Crews one person may be in | 20[^s2] |

# Raids

Only the party's leader starts one, for 10 Authority, on a listed world or a dungeon (`dungeon:crypt`). It lasts an hour.[^s4][^s7] On a world, it is won after 10 minutes in which two or more members are there together. Those present get 15 Authority (at most twice a day) and a trophy.[^s5][^s7] A party made for solo dungeon entry has no raid target.[^s6] See [dungeons](dungeons-and-instances.md).

# Presence

Presence is off until the player turns it on. Only friends see it. Worlds report each minute and the directory keeps the last world in memory only; after 2 minutes without a report the player shows as in no world. A planet tile shows as its planet. A dungeon copy shows as "a dungeon", with no address.[^s3]

[^s1]: [Friends, groups and parties](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/people.rs#L1-L12)
[^s2]: [Caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/people.rs#L24-L28)
[^s3]: [Presence rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/presence.rs#L1-L18)
[^s4]: [Starting a raid](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1095-L1133)
[^s5]: [Winning a raid](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1262-L1312)
[^s6]: [Party of one](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/people.rs#L252-L256)
[^s7]: [Raid cost, length and reward](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L50-L67)

## Related

- relates-to: [Dungeons and instances](dungeons-and-instances.md)
- relates-to: [Authority, currencies and the ledger](economy-and-authority.md)
- relates-to: [Plots and laws of a place](plots-and-land-rights.md)
- relates-to: [Identity and accounts](../systems/identity-and-accounts.md)
- relates-to: [Voice chat in worlds](world-voice.md)
- depends-on: [Directory service in production](../services/directory-service.md)
- part-of: [vox-directory](../programs/vox-directory.md)
