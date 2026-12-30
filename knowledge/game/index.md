Directory: `game/`

# Game System

* [Agents (people, animals and monsters)](agents.md) - NPCs, animals and monsters run on the world server: behaviour trees as data, grid pathfinding, needs, dialogue, shops, taming and combat. Ambient wildlife is separate and client-drawn.
* [Authority, currencies and the ledger](economy-and-authority.md) - The directory's money: Authority, earned by playing and spent on feats, cannot be sent; a world's owner may issue one coin that can. Every movement is a ledger row. No payments exist.
* [Bag and items](bag-and-items.md) - One bag per account on a host: copper coins in a purse, 24 stacks of items and equipped slots. Drops lie in memory for five minutes and are picked up by walking.
* [Biomes](biomes.md) - Eighteen biomes in data/biomes.json set ground, height shape, climate, air, plants, animals, sound, walking speed and gravity. Owners and editors can paint them over a world.
* [Building](building.md) - Placing and breaking blocks, drag rows and planes, box fills, copy and paste and stock blueprints. The server checks reach, plots and rate, and keeps recent builds for undo.
* [Circuits and reactions](circuits-and-reactions.md) - Charge flows from levers, buttons, plates, sensors and generators through wire to lamps and doors; a data table of reactions turns magma, snow, ice, mud and fire.
* [Combat](combat.md) - Real-time melee and ranged fighting. The world server decides every hit; stamina, cooldowns, a swing lock, wind-ups and projectiles limit it.
* [Dungeons and instances](dungeons-and-instances.md) - A dungeon portal (dungeon:name) sends a party to its own in-memory copy of a level or generated world. Copies last an hour, die when empty for five minutes, and are limited per party.
* [Encounters](encounters.md) - A party's copy of a generated dungeon fills each room with mobs and chests when a player comes near, and puts a boss in the goal room. Numbers are in data/encounters.json.
* [Fire, snow and block state](fire-snow-and-block-state.md) - Blocks carry small state beside their id: burning, char, snow, wetness, plant char, charge. A 500 ms deterministic tick spreads fire, gathers and melts snow and regrows burnt ground.
* [Friends, groups and raid parties](friends-groups-and-raids.md) - Mutual friends, friend groups of up to 24 who build together, raid parties of up to 8, and presence shown to friends only if a player switches it on.
* [Gear and wardrobe](gear-and-wardrobe.md) - A sword, a bow and arrows can be equipped but change nothing in a fight; a healing potion is used, not equipped. The wardrobe is separate: hats, face pieces, held things and outfits fitted to three body shapes.
* [Health and damage](health-and-damage.md) - Players have 20 half-hearts in worlds that turn damage on. Falls, heat, drowning, agents and scripts take them; death sends the player to Limbo.
* [Kits and abilities](kits-and-abilities.md) - The warrior and ranger kits and their six abilities, with stamina costs, times, shapes and damage from data/abilities.json.
* [Loot](loot.md) - Weighted loot tables in data/loot.json decide what dead crypt agents and crypt chests drop. The server rolls them; loot lands as drops, never straight into a bag.
* [Movement feel](movement-feel.md) - Current walk, run, fly, jump and acceleration numbers, shared by client and server, with what slows you and the server's speed limits.
* [Plots and laws of a place](plots-and-land-rights.md) - Plots are 16 x 16 m claims bought with Authority where only the owner and a shared group may build. Separately, a world's laws and zones say what anyone may do in a place.
* [Props](props.md) - Small authored objects placed in worlds from a catalogue of accepted blobs. They collide; light and motion work, but no built-in prop has them. Using one only fires scripts and opens chests.
* [Quests](quests.md) - Quests are data checked at load. Each player's book is stored in the directory; the world server applies events and pays rewards. One quest exists, The Crypt's Heart.
* [Scripting (Luau triggers)](scripting.md) - Luau triggers run only on the world server, sandboxed, with point, time and memory budgets. Actions are checked against the trigger owner's rights before any applies.
* [Settlements](settlements.md) - Home's ground carries generated farmsteads, wells, cabins, ruins, and on newer tiles villages and towns, all computed from the seed and tile. Other planets have none.
* [Vehicles](vehicles.md) - Not built. A drivable Fastback car is designed, with physics run by the driver and checked by the server. Only its body and wheel prop recipes exist.
* [Voice chat in worlds](world-voice.md) - Voice in a world is relayed by the world server: nearby voice within 16 m by default, party voice to raid party members in that world. Desktop only, off until turned on.
* [Water](water.md) - Water holds eight levels per cell and flows on the server, down then sideways, never up. Seas, rivers and lakes are endless sources; water players place is finite.
* [Waypoints](waypoints.md) - Named places you find by walking within 4 m, then travel between from the pause menu, on one world or across a planet's tiles. One free trip is allowed just after arriving.
* [Weather](weather.md) - The server simulates a small grid of air and sends keyframes; on planet tiles it follows the planet's sky. It drives fog, rain, snow, wind, puddles and lightning fires.
* [World editor](world-editor.md) - vox.fail/edit: the browser game in edit mode, changing the live world. Basic mode works in your own plots; Advanced is for owners and editors. Workshops are not built.
