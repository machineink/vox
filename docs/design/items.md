# Design: items, crops, carrying and trade

Status: **phase 1 built (2026-12-19): 80 items with models**; phases 2 to 4 proposed. John asked for real
crop blocks, villagers who carry and trade, and 80 items with models (2026-12-18).

Related: [animals.md](animals.md) section 5 (the inventory plan this follows), [controls-and-hud.md](controls-and-hud.md)
(inventory phase 5), [props.md](props.md) (the model pipeline), [ai-navigation.md](ai-navigation.md) (agents).

![the 80 items](img/items-sheet.png)

## 1. Items (built)

An item is a thing held, not a block. `data/items.json` lists 80: id, name, group (crop, fruit, food, seed,
animal, tool, material, valuable, household), the stack a slot holds (1 to 99) and a value in copper coins.
`vox_core::item::Items` reads it as untrusted data. The copper coin is the unit (value 1); a silver coin is 10
and a gold coin 100, so trade is whole numbers.

Each item's model is a prop recipe (a few boxes in a small grid, 10 cm voxels), made by
`tools/assets/build_items.py` into `source/items/` and built by `vox-props` into `data/items/` (blobs and
thumbnails, the same pipeline and checks as props). A test ties every id to its model and the committed
folder to the sources.

## 2. Crop blocks (next)

Crops become blocks, so a field is built from the world's own rules (light, fire, the laws, undo):
a growth ladder per crop (seeds, sprout, young, ripe), with the ripe stage dropping the crop item and a seed.
Blocks need materials (photo textures in `data/materials`), entries in `data/blocks.json` and the official
signed pack to be re-signed, so the owner signs that release. Until then the farmer cycles existing blocks.

## 3. Carrying (agents built 2026-12-19; players next)

The server keeps an inventory per player and per agent: slots of an item id and a count, checked by the same
rules as edits (`ToClient::Inventory`, `ToServer::MoveItem`, `ToServer::UseAgent`; animals.md section 5).
Agents carry a bag (built: see ai-navigation.md, "carrying and selling"; items sit on the blackboard as `item_<id>`): a farmer fills a basket at harvest, a companion with a `carries` flag takes items
from its owner. Drops are item entities (`Component::Drop`), capped like props.

## 4. Trade (last)

A villager's trade table is data (profession pack): what it buys and sells, priced from `value` with a
margin, paid in coins. A deal is one server-checked message (`ToServer::Trade`): both stacks are checked, then
swapped at once, so a modified client cannot mint items. Prices drift with what the village holds (a farmer
who has too much wheat pays less), which makes the farmers' fields matter.


## Players buying and selling (2026-12-19, built)

A dialogue choice with the effect `{"shop": "open"}` turns the talk into the agent's shop (`agents/shop.rs`),
shown in the ordinary talk panel: "You have N coins." and a choice for each thing to buy or sell, one item at
a time (three of each at most). No new wire message. A player's bag is the table `player_bag(account, item,
count)`, coins being the item `coin_copper`, kept in the planet's database on a planet tile and in the world's
own otherwise; a new account starts with 100 coins and a guest has no bag. A shopkeeper sells what it carries
at 125 per cent of an item's value and buys at 80 per cent from its own purse. A farmer (village farmers
now talk, `farm_talk`) sells what it carries at 70 per cent and buys nothing, so wheat bought at the farm
and sold at the shop earns a small profit until the farm's stock runs out. Every trade is checked on the
server and moves coins and items in one step. Not built: a bag panel on the client (the bag shows only as the
coin count), paging past three offers, players trading with players, ways to earn items other than buying.
