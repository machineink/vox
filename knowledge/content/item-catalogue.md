---
type: Catalogue
id: item-catalogue
title: Items
description: data/items.json defines 84 items (things that are not blocks) in 12 groups, each with a stack size and a value in copper coins.
tags:
  - items
  - economy
  - assets
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/items.json
    title: The items
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/item.rs#L1-L40"
    title: What an item is and the caps on the file
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/gear.json
    title: Which items are gear
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_items.py#L1-L10"
    title: How item models are built
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/quests.json#L9-L11"
    title: A quest's own item
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/gear.rs#L3-L5"
    title: Damage and heal are in half-hearts
links:
  - rel: relates-to
    to: bag-and-items
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: loot
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: gear-and-wardrobe
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

Items are things a player or villager can hold that are not blocks, such as a carrot, an axe or a coin. `data/items.json` lists 84. Each has an id, a name, a group, a stack size and a value in copper coins, which is all that trade needs.[^s1][^s2]

| Group | Count | Items |
| --- | --- | --- |
| tool | 18 | hoe, shears, bucket, scythe, watering can, basket, sack, lead, axe, pickaxe, shovel, hammer, saw, fishing rod, knife, lantern, torch, whistle |
| material | 14 | stick, rope, cloth, thread, brick, iron and copper ingots, coal, flour, salt, bottle, candle, paper, ink |
| valuable | 12 | three coins, three gems, ring, amulet, key, map scroll, compass, bell |
| crop | 10 | wheat, carrot, potato, tomato, pumpkin, cabbage, corn, beet, onion, mushroom |
| food | 7 | bread, egg, honey, cheese, fish, meat, pie |
| animal | 6 | wool, feather, milk, leather, bone, scute |
| household | 6 | cup, bowl, pot, plate, jug, book |
| seed | 4 | wheat, carrot, tomato, pumpkin |
| fruit | 3 | apple, pear, berries |
| weapon | 2 | iron sword, hunting bow |
| ammo | 1 | arrow |
| consumable | 1 | healing potion |

[^s1]

# Gear

Four items have gear rules: the iron sword (warrior, 3 to 5 damage), the hunting bow (ranger, 2 to 4, 18 m, uses arrows), the arrow, and the healing potion (heals 10 half-hearts).[^s3][^s6]

# Limits and models

A file may list at most 1,024 items, with stacks of at most 99.[^s2] Each item's model is in `data/items`, named by its id in the model catalogue there, and built by `vox-props` from `source/items`.[^s2][^s4]

A quest's own item, such as the Heart of the Crypt, is declared in the quest file, not here.[^s5]

[^s1]: [The items](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/items.json)
[^s2]: [What an item is and the caps on the file](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/item.rs#L1-L40)
[^s3]: [Which items are gear](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/gear.json)
[^s4]: [How item models are built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_items.py#L1-L10)
[^s5]: [A quest's own item](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/quests.json#L9-L11)
[^s6]: [Damage and heal are in half-hearts](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/gear.rs#L3-L5)

## Related

- relates-to: [Bag and items](../game/bag-and-items.md)
- relates-to: [Loot](../game/loot.md)
- relates-to: [Gear and wardrobe](../game/gear-and-wardrobe.md)
- part-of: [Vox](../project/vox.md)
