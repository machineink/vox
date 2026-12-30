---
type: Protocol
id: directory-world-api
title: Directory world API (/api/world/*)
description: "The private /api/world/* routes of the directory that world servers call with the world secret: presence, rules, tickets, portals, packs, quests and editor checks."
tags:
  - protocol
  - directory
  - server
  - security
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L202-L213"
    title: The bearer check
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L401-L431"
    title: Routes under /api/world/
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L515-L575"
    title: Rules and report loop
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L249-L250"
    title: Default report and rules intervals
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1404-L1408"
    title: What rules returns
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L1108-L1140"
    title: Portal calls
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/cloudflared/config.yml#L44-L48"
    title: Tunnel refuses the path
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L80-L90"
    title: Internal paths at the edge
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L272-L281"
    title: The shard exception
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/packs.rs#L1-L70"
    title: Host fetches packs
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1340-L1345"
    title: Dungeon objective
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1637-L1637"
    title: Ticket response
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1168-L1178"
    title: One report a minute
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L17-L21"
    title: Reports and travel tickets
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L851-L853"
    title: A portal a player places
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/editors.rs#L279-L281"
    title: The editor check
  - id: s17
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/quests.rs#L67-L68"
    title: Quest rows read
  - id: s18
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/quests.rs#L100-L101"
    title: Quest state stored
  - id: s19
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/packs.rs#L625-L634"
    title: A pack and its files
  - id: s20
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/structures.rs#L496-L498"
    title: The structure check
links:
  - rel: part-of
    to: vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: launch-tokens-and-tickets
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-world-secret-can-mint
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

The routes a world server calls on the directory. Each needs `Authorization: Bearer <VOX_WORLD_SECRET>`. The same secret is set on both sides.[^s3] With no secret configured, the routes answer 404.[^s1]

| Route | Use |
| --- | --- |
| `POST /api/world/report` | Who is there, where, and blocks placed |
| `GET /api/world/{id}/rules` | Plots, portals, parties and doorway addresses |
| `POST /api/world/travel` | A ticket for a player going through a portal |
| `POST /api/world/objective` | A dungeon's objective was reached |
| `POST /api/world/portal` and `/link`, `/update`, `/remove`, `/refund` | A player's portals |
| `GET /api/world/{id}/editor` | May this account make advanced edits |
| `GET`, `PUT /api/world/quests` | Stored quest state |
| `GET /api/world/pack/{blake3}` and `/{path}` | A registered content pack and its files |
| `GET /api/world/structures/{id}` | May this account place a structure |

[^s2][^s5][^s11][^s14][^s15][^s16][^s17][^s18][^s19][^s20]

# How worlds use it

By default a world fetches its rules every 30 s and reports every 60 s. It also fetches rules at once after a portal change. A directory that is down is tried again later, and the world goes on.[^s3][^s4] The directory refuses a second report inside its report interval.[^s13] Portal calls give up after 5 s.[^s6] A travel answer holds the destination world, its address, the ticket and the packs it requires.[^s12] The [world host](../programs/vox-host.md) also fetches the content packs a world requires, by hash, before that world starts.[^s10]

I found no caller of the structures route in `vox-server` or `vox-host`.[^s2]

# Blocked from outside

The path is for servers only. The cloudflared config answers it with 404.[^s7] The edge Worker treats it as internal.[^s8] The one exception: with more than one [shard](../systems/shards.md), the Worker lets a request through if it carries the world secret, so worlds on other shards can reach the directory.[^s9]

Anyone who holds the secret can call all of these. See [the world secret risk](../risks/risk-world-secret-can-mint.md).[^s1]

[^s1]: [The bearer check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L202-L213)
[^s2]: [Routes under /api/world/](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L401-L431)
[^s3]: [Rules and report loop](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/connection.rs#L515-L575)
[^s4]: [Default report and rules intervals](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/config.rs#L249-L250)
[^s5]: [What rules returns](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1404-L1408)
[^s6]: [Portal calls](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/lib.rs#L1108-L1140)
[^s7]: [Tunnel refuses the path](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/cloudflared/config.yml#L44-L48)
[^s8]: [Internal paths at the edge](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L80-L90)
[^s9]: [The shard exception](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L272-L281)
[^s10]: [Host fetches packs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/packs.rs#L1-L70)
[^s11]: [Dungeon objective](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1340-L1345)
[^s12]: [Ticket response](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1637-L1637)
[^s13]: [One report a minute](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1168-L1178)
[^s14]: [Reports and travel tickets](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L17-L21)
[^s15]: [A portal a player places](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L851-L853)
[^s16]: [The editor check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/editors.rs#L279-L281)
[^s17]: [Quest rows read](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/quests.rs#L67-L68)
[^s18]: [Quest state stored](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/quests.rs#L100-L101)
[^s19]: [A pack and its files](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/packs.rs#L625-L634)
[^s20]: [The structure check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/structures.rs#L496-L498)

## Related

- part-of: [vox-directory](../programs/vox-directory.md)
- relates-to: [Launch tokens and tickets](launch-tokens-and-tickets.md)
- relates-to: [A holder of the world secret can mint Authority](../risks/risk-world-secret-can-mint.md)
