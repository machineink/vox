---
type: Decision
id: solo-dungeons-on-vox-fail
title: Solo dungeons are on for vox.fail
description: "Since 0.9.1 vox.fail runs with --solo-dungeons: a signed-in player with no party enters a dungeon as a party of one. The flag stays off by default elsewhere."
tags:
  - dungeons
  - deployment
  - raids
  - release-0-9
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.1.md
    title: "0.9.1 release notes"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/people.rs#L252-L280"
    title: The party of one
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args#L50-L52"
    title: Production directory flag
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L22-L24"
    title: Production host flag
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L45-L48"
    title: What the world does with the flag
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1646-L1649"
    title: The cap on dungeon copies per party
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.shard.args#L24"
    title: The sharded host's flag
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0020-one-world-portals-and-instances.md#L27"
    title: Instances are for raid parties
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L40"
    title: The crypt on vox.fail is listed as unverified
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md#L15"
    title: "0.9.0: a raid party was needed"
links:
  - rel: relates-to
    to: adr-0020-one-world-portals-and-instances
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: amends
  - rel: relates-to
    to: dungeons-and-instances
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: friends-groups-and-raids
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: quest-crypt-heart
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

The vox.fail container runs `vox-directory` and `vox-host` with `--solo-dungeons`.[^s1][^s3][^s4][^s7] The flag stays off by default for self-hosting.[^s1]

# Why

In 0.9.0 the Warden's quest needed a raid party, even a party of one made by hand on the Friends and raids page. 0.9.1 lets a player take it alone.[^s1][^s10]

# How it works

- The world shows the dungeon doorway open to every signed-in player and asks the directory, which still decides.[^s5]
- The directory makes a real party for an account that has none. It appears on the Friends and raids page, and counts against the per-person limit on groups.[^s2][^s1]
- That party has no raid target, so finishing alone pays no raid reward. The Warden still pays for the quest.[^s2][^s1]

A raid party still goes in together.[^s1] Each party, a party of one included, may open 3 dungeon copies an hour by default.[^s6]

# Today

This changes the earlier rule that instances exist only for raid parties: on vox.fail a lone player gets a party automatically.[^s2][^s8]

There is no record of a signed-in player trying solo entry on the live site.[^s9]

[^s1]: [0.9.1 release notes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.1.md)
[^s2]: [The party of one](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/people.rs#L252-L280)
[^s3]: [Production directory flag](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args#L50-L52)
[^s4]: [Production host flag](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L22-L24)
[^s5]: [What the world does with the flag](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L45-L48)
[^s6]: [The cap on dungeon copies per party](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1646-L1649)
[^s7]: [The sharded host's flag](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.shard.args#L24)
[^s8]: [Instances are for raid parties](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0020-one-world-portals-and-instances.md#L27)
[^s9]: [The crypt on vox.fail is listed as unverified](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L40)
[^s10]: [0.9.0: a raid party was needed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md#L15)

## Related

- amends: [ADR 0020: One connected world](adr-0020-one-world-portals-and-instances.md)
- relates-to: [Dungeons and instances](../game/dungeons-and-instances.md)
- relates-to: [Friends, groups and raid parties](../game/friends-groups-and-raids.md)
- relates-to: [The Crypt's Heart](../content/quest-crypt-heart.md)
- relates-to: [vox.fail production](../services/vox-fail.md)
