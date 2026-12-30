---
type: Term
id: term-authority
title: Authority
description: "Two different words: Authority is the shared currency (AUTH) spent on feats; \"authoritative\" means the server, not the client, decides what happens."
tags:
  - term
  - economy
  - server
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1-L33"
    title: Currencies and the ledger
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L42-L68"
    title: Amounts
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L131-L133"
    title: The server is authoritative
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md#L33-L34"
    title: Server-decided movement
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/items.json
    title: Coins are items
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/m1-outcome-2026-12-24.md#L22-L22"
    title: The acceptance run is scripted
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L36"
    title: What is unverified
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/loot.json#L4-L10"
    title: Monsters drop coins
links:
  - rel: relates-to
    to: economy-and-authority
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: authoritative-movement
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: authority-is-not-transferable
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Authority, the currency

**Authority** (`AUTH`) is the one currency every world shares. It is kept in the directory's ledger and cannot be sent to anyone.[^s1]

| Earned by | Amount |
| --- | --- |
| A new account | 25 |
| Time moving in a world | 1 per 10 minutes |
| Blocks added | 1 per 200 |
| Cap on those two | 60 a day |
| A raid | 15, at most twice a day |

| Spent on | Cost |
| --- | --- |
| Plot | 20 |
| Portal | 30 |
| World currency | 100 |
| Raid | 10 |

[^s1][^s2]

World currencies (a world's own coin) can be sent between players.[^s1] The coins that drop from monsters are items, not Authority.[^s5][^s8]

# Server authority

"The server is **authoritative**" means the server decides. A client predicts its own edits and the server confirms or refuses them with the same rules.[^s3] Since 0.9.0 the server also works out signed-in players' positions from their key presses (`--authoritative-moves`, on by default).[^s4] Its gate was run with a scripted client.[^s6] Movement over a real network on vox.fail is listed as unverified.[^s7]

[^s1]: [Currencies and the ledger](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1-L33)
[^s2]: [Amounts](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L42-L68)
[^s3]: [The server is authoritative](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L131-L133)
[^s4]: [Server-decided movement](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md#L33-L34)
[^s5]: [Coins are items](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/items.json)
[^s6]: [The acceptance run is scripted](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/m1-outcome-2026-12-24.md#L22-L22)
[^s7]: [What is unverified](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L36)
[^s8]: [Monsters drop coins](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/loot.json#L4-L10)

## Related

- relates-to: [Authority, currencies and the ledger](../game/economy-and-authority.md)
- relates-to: [Server-authoritative movement](../systems/authoritative-movement.md)
- relates-to: [Authority cannot be sent](../decisions/authority-is-not-transferable.md)
