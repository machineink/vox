---
type: Game System
id: bag-and-items
title: Bag and items
description: "One bag per account on a host: copper coins in a purse, 24 stacks of items and equipped slots. Drops lie in memory for five minutes and are picked up by walking."
tags:
  - items
  - economy
  - server
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/inventory.rs#L1-L22"
    title: Purse, bag and caps
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/item.rs#L13-L55"
    title: Item catalogue format
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/inventory.rs#L1-L34"
    title: Where the bag is stored, starter coins
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/drops.rs#L1-L103"
    title: Drop limits
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/drops.rs#L305-L374"
    title: Pickup and dropping rules
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/bag.rs#L1-L9"
    title: Bag slot layout, hand and belt
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/items.md#L45-L60"
    title: Shops and shards
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L330-L342"
    title: Bag page as built
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/bag.rs#L1-L3"
    title: The page cannot rearrange the bag while you play
  - id: s9
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/items.json
    title: The item catalogue
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/drops.rs#L252-L270"
    title: Taking a drop
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1-L14"
    title: Authority and world coins
links:
  - rel: depends-on
    to: item-catalogue
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: sqlite
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: relates-to
    to: loot
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: gear-and-wardrobe
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: economy-and-authority
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Items

Items are things that are not blocks, listed in `data/items.json`. Each has an id, name, group, stack size (at most 99) and a value in copper coins.[^s2][^s9] The list is in the [item catalogue](../content/item-catalogue.md).

# The bag

| Rule | Value |
| --- | --- |
| Coins | the item `coin_copper`, kept as a purse, at most 1,000,000[^s1] |
| Room | 24 stacks, at most 9,999 of one item[^s1] |
| Page layout | 24 bag slots, one hand and 4 belt slots[^s6] |
| New account | 100 coins, if no older bag exists[^s3] |
| Guests | no bag[^s7] |

The bag is per account, not per world. `vox-host` keeps it in `<data>/bags.db`, shared by all its worlds. A bare `vox-server` uses the planet's database, else the world's. An instance keeps nothing on disk, so a host must give it a bag database. Every change is one transaction.[^s3] Each shard would keep its own `bags.db`; production runs one shard.[^s7]

The Character page in the launcher and on the site arranges the bag. It is refused while you play.[^s10][^s8] The belt and the held tool are not built in the game.[^s8]

# Drops

Items on the floor are in memory only and are lost when the world closes. A world holds at most 256. Past that, the oldest drop not held for someone goes; if all are held, no new drop can be laid. They last 5 minutes. A signed-in, living player takes one by walking within 1.5 m or by clicking it within 3 m. What does not fit stays on the floor.[^s4][^s5][^s11] What you drop is yours alone for 2 seconds; loot is held 30 seconds for the players it was made for.[^s4]

# Money

Copper coins are separate from the directory's world coins and Authority. Shopkeepers sell at 125% of value and buy at 80% from their own purse. Players cannot trade with each other.[^s7][^s1][^s12]

[^s1]: [Purse, bag and caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/inventory.rs#L1-L22)
[^s2]: [Item catalogue format](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/item.rs#L13-L55)
[^s3]: [Where the bag is stored, starter coins](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/inventory.rs#L1-L34)
[^s4]: [Drop limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/drops.rs#L1-L103)
[^s5]: [Pickup and dropping rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/drops.rs#L305-L374)
[^s6]: [Bag slot layout, hand and belt](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/bag.rs#L1-L9)
[^s7]: [Shops and shards](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/items.md#L45-L60)
[^s8]: [Bag page as built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/wearable-outfits.md#L330-L342)
[^s10]: [The page cannot rearrange the bag while you play](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/bag.rs#L1-L3)
[^s9]: [The item catalogue](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/items.json)
[^s11]: [Taking a drop](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/drops.rs#L252-L270)
[^s12]: [Authority and world coins](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1-L14)

## Related

- uses: [Items](../content/item-catalogue.md)
- uses: [SQLite (rusqlite)](../technologies/sqlite.md)
- relates-to: [Loot](loot.md)
- relates-to: [Gear and wardrobe](gear-and-wardrobe.md)
- relates-to: [Authority, currencies and the ledger](economy-and-authority.md)
- part-of: [vox-server](../programs/vox-server.md)
