# Design: items, crops, carrying and trade

Status: **phase 1 built (2026-12-19)**, 84 items with models now (M1 added four); phases 2 to 4 proposed. John
asked for real crop blocks, villagers who carry and trade, and 80 items with models (2026-12-18).

Related: [animals.md](animals.md) section 5 (the inventory plan this follows), [controls-and-hud.md](controls-and-hud.md)
(inventory phase 5), [props.md](props.md) (the model pipeline), [ai-navigation.md](ai-navigation.md) (agents).

![the items](img/items-sheet.png)

## 1. Items (built)

An item is a thing held, not a block. `data/items.json` lists 84: id, name, group (crop, fruit, food, seed,
animal, tool, material, valuable, household, weapon, ammo, consumable), the stack a slot holds (1 to 99) and a value in copper coins.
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
count)`, coins being the item `coin_copper`. A world on its own keeps it in the planet's database on a
planet tile and in the world's own otherwise. A host keeps one for all its worlds, `<data>/bags.db`, and copies
an account's bag (and the Character page's arrangement of it) from the planet's database the first time it is
touched. An account's first touch gives 100 coins if there was no old bag, and a guest has no bag. A shopkeeper sells what it carries
at 125 per cent of an item's value and buys at 80 per cent from its own purse. A farmer (village farmers
now talk, `farm_talk`) sells what it carries at 70 per cent and buys nothing, so wheat bought at the farm
and sold at the shop earns a small profit until the farm's stock runs out. Every trade is checked on the
server and moves coins and items in one step. Each shard keeps its own `bags.db` (`VOX_SHARDS` is 1 today), so with
more than one shard an account would have a separate bag, and starter coins, on each. The client's Bag
screen (Pause, Bag) lists it. Not built: paging past three offers, players trading with players.


## Crop blocks (2026-12-19, built; waiting for the pack to be signed)

Four blocks at the end of `data/blocks.json`: `farmland`, `wheat_sprout`, `wheat_green`, `wheat_ripe`. They are
full cubes with materials that are tinted variants of photos the pack already has (`soil_tilled` of
`dirt_earth`, `crop_sprout` of `moss_thick`, `crop_green` and `crop_ripe` of `straw_woven`; the manifest's
`variant` source), so no texture layer is added and `vox-textures` does not change. The farmers' brains
(the yard's and the villages') now cycle sprout, green, ripe, farmland in place of moss, leaves, straw bale, moss.

They are real blocks, but not drawn as plants: a cube of colour. A cross-shaped or half-height plant needs
new meshing; this keeps the work to data. Burning and walking are as for moss and straw.

**Why it waits.** `data/blocks.json` and `data/materials.json` are named by hash in the official signed pack,
`data/packs/vox.signed` (now version 6). Until a new version is signed, a client that uses the old pack does not
know the four names. The pack also holds every item's files (`data/items/`), which version 6 lacks.
Only the owner's key can sign it. Run, with your key file:

    tools/assets/sign_official.sh --key <key file>

It builds `build/packs/vox` (version 7), signs it, checks it against the official key, writes the pack id into
`bins/vox-client/src/lib.rs`, and prints the upload commands (`vox-pack upload --dry-run`; run those yourself).
Then commit `data/packs/vox.signed` and `bins/vox-client/src/lib.rs`, push, and merge. Deploy as for 0.5.0:
the pack's files go to R2 first, the servers after.
