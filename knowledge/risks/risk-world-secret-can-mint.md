---
type: Risk
id: risk-world-secret-can-mint
title: A holder of the world secret can mint Authority
description: Any holder of the shared world secret can get a ticket to enter a world as any account, and can send false reports that create Authority for existing accounts within daily caps.
tags:
  - security
  - economy
  - directory
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
stale_after: 2027-02-28
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L204-L213"
    title: The only check on a world's request
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1168-L1265"
    title: Reports and what they earn
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1294-L1376"
    title: Raid rewards and dungeon objectives
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1-L70"
    title: The currency rules, earning rates and caps
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L271-L282"
    title: When /api/world/ is reachable from outside
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/quests.rs#L68-L105"
    title: Quest progress takes the same secret
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-network.md#L262-L267"
    title: Planned credential per world
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1564-L1638"
    title: Tickets for any named account
links:
  - rel: relates-to
    to: economy-and-authority
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: relates-to
    to: directory-world-api
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: relates-to
    to: shards
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-severity: medium
---

# What could happen

World servers prove themselves to the directory with one shared bearer secret, `VOX_WORLD_SECRET`. The directory cannot tell one world from another.[^s1] A holder can send false reports and objectives:

- A report names a world and the accounts in it. Each earns Authority for "active" minutes and for blocks placed.[^s2]
- A raid pays its reward when enough minutes are reported, or at once when a dungeon objective is reported.[^s2][^s3]

The same secret also reads and writes quest progress.[^s6] It also gets a signed ticket for any account the caller names, so a holder can enter a world as that player.[^s8]

# What limits it

| Limit | Value |
| --- | --- |
| Authority from play | 60 per account per day[^s4] |
| Raid reward | 15, at most 2 per account per day[^s4] |
| Reports | one per world per interval ("one report a minute")[^s2] |

Raid rewards need a raid the players themselves started.[^s3][^s4] Authority cannot be sent to another account.[^s4] So the holder can inflate balances but cannot move them into one pocket. The report limit is per world, so it does not slow a holder who names many worlds; the daily caps per account still apply.[^s2]

With one shard the edge Worker answers `/api/world/` with a 404 from outside, so a leaked secret alone does not reach production. With more than one shard the route is open to a caller that holds the secret.[^s5]

# Where it stands

This is the design: the directory trusts its worlds.[^s1] A secret for each world is designed but not built: the directory would give each world its own credential and accept reports, travel requests and objectives only for that world.[^s7] It matters more if people outside the operator ever run worlds against the same directory: do not give them this secret.[^s1]

[^s1]: [The only check on a world's request](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L204-L213)
[^s2]: [Reports and what they earn](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1168-L1265)
[^s3]: [Raid rewards and dungeon objectives](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1294-L1376)
[^s4]: [The currency rules, earning rates and caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1-L70)
[^s5]: [When /api/world/ is reachable from outside](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L271-L282)
[^s6]: [Quest progress takes the same secret](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/quests.rs#L68-L105)
[^s7]: [Planned credential per world](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/world-network.md#L262-L267)
[^s8]: [Tickets for any named account](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1564-L1638)

## Related

- threatens: [Authority, currencies and the ledger](../game/economy-and-authority.md)
- threatens: [Directory world API (/api/world/*)](../protocols/directory-world-api.md)
- relates-to: [Shards](../systems/shards.md)
