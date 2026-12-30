---
type: Game System
id: economy-and-authority
title: Authority, currencies and the ledger
description: "The directory's money: Authority, earned by playing and spent on feats, cannot be sent; a world's owner may issue one coin that can. Every movement is a ledger row. No payments exist."
tags:
  - economy
  - directory
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1-L32"
    title: Economy rules
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L42-L75"
    title: Costs and earning numbers
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L290-L320"
    title: Sending, and why Authority is refused
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1050-L1089"
    title: Issuing a world currency
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L988-L1010"
    title: Portal refunds
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1238-L1248"
    title: Daily earning
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/main.rs#L219-L226"
    title: Operator commands
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0013-entitlements-and-sessions.md#L34-L38"
    title: Payment sources are later
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/items.md#L45-L60"
    title: Copper coins in the game
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/issue-sweep-2026-11-29.md#L17"
    title: "Old note: the open farming gaps"
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/edit_helpers.rs#L142-L169"
    title: Net blocks are counted per world, against the breaker
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1264-L1290"
    title: Which raid members count
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L78"
    title: Refund window
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/talk.rs#L327-L331"
    title: Quest rewards go into the bag
links:
  - rel: derived-from
    to: authority-is-not-transferable
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: term-authority
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: plots-and-land-rights
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: friends-groups-and-raids
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: bag-and-items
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

# Authority

`AUTH` is the one currency all worlds share. It cannot be sent.[^s1][^s3]

| Way to earn | Amount |
| --- | --- |
| New account | 25[^s2] |
| Time in a world, moving | 1 per 10 minutes[^s2] |
| Blocks placed, net | 1 per 200[^s1][^s2] |
| Daily cap on the two above | 60[^s2][^s6] |
| Winning a raid | 15, at most twice a day[^s2] |

World servers report presence and blocks each minute, so the directory trusts them.[^s1]

Farming gaps across worlds and across accounts are still open (beads `vox-6iq.2.13` to `.18`).[^s10] For example, a block debt stays in the world where it was made, a break charges only the breaker and not the account that placed the block,[^s11] and a raid counts party members who are present but idle.[^s12]

# Feats

| Feat | Cost |
| --- | --- |
| Claim a [plot](plots-and-land-rights.md) | 20 |
| Open a portal in your plot | 30 |
| Issue a world currency | 100 |
| Start a raid | 10 |

[^s2][^s1]

A portal taken back within a minute is refunded.[^s5][^s13] Operators can grant Authority and set a world's owner with `vox-directory --db … admin grant` and `admin own-world`.[^s7]

# World coins

The owner of a world may issue one coin for it, with a 3 to 5 letter code and a fixed supply of up to 1,000,000,000, all minted to them. Players can send these to each other.[^s1][^s4]

# Ledger

Each movement is a row: minted (no source), spent (no destination) or sent.[^s1]

# Not the same, and not built

The copper coins that shops and quests use live in the player's bag, not in the directory.[^s9][^s14] There is no buying of anything with real money: payment sources are a later decision.[^s8]

[^s1]: [Economy rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1-L32)
[^s2]: [Costs and earning numbers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L42-L75)
[^s3]: [Sending, and why Authority is refused](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L290-L320)
[^s4]: [Issuing a world currency](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1050-L1089)
[^s5]: [Portal refunds](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L988-L1010)
[^s6]: [Daily earning](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1238-L1248)
[^s7]: [Operator commands](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/main.rs#L219-L226)
[^s8]: [Payment sources are later](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0013-entitlements-and-sessions.md#L34-L38)
[^s9]: [Copper coins in the game](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/items.md#L45-L60)
[^s10]: [Old note: the open farming gaps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/issue-sweep-2026-11-29.md#L17)
[^s11]: [Net blocks are counted per world, against the breaker](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/edit_helpers.rs#L142-L169)
[^s12]: [Which raid members count](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1264-L1290)
[^s13]: [Refund window](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L78)
[^s14]: [Quest rewards go into the bag](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/talk.rs#L327-L331)

## Related

- implements: [Authority cannot be sent](../decisions/authority-is-not-transferable.md)
- relates-to: [Authority](../terms/term-authority.md)
- relates-to: [Plots and laws of a place](plots-and-land-rights.md)
- relates-to: [Friends, groups and raid parties](friends-groups-and-raids.md)
- relates-to: [Bag and items](bag-and-items.md)
- depends-on: [Directory service in production](../services/directory-service.md)
- part-of: [vox-directory](../programs/vox-directory.md)
