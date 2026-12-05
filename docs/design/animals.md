# Design: animals, the first agents players meet (proposed)

- **Status:** proposed, 2026-12-05. Nothing here is built.
- **Builds on:** [ai-navigation.md](ai-navigation.md) (agents, brains, navigation; N0 to N3),
  [controls-and-hud.md](controls-and-hud.md) ("Inventory and health: who decides", phase 5),
  [health.md](health.md) (damage, later), [biomes.md](biomes.md), [planet.md](planet.md),
  [vehicles.md](vehicles.md) and ADR 0006 (riding), the block catalogue decision (match the
  reference block game by function, under our own names).
- **Epic:** to be created when this is accepted.

## What it is for

The first release of agents is animals, not villagers: the animals of the reference block game,
matched by function, made as our own. Owner decisions, 2026-12-05:

1. **Land first.** The 21 animals that walk (18) or walk and wade (3) ship first. The 3 that fly
   and the 7 that swim wait for their own release, after flight and swimming movement and a 3D
   search exist. Agents only walk today (ai-navigation.md section 3).
2. **Interactions are in.** Feeding, breeding, taming, leads, shearing, milking, eggs and riding
   ship with the animals. They need server-side items and an inventory, which are not built, so
   those come first (phase A2).
3. **Predators chase, nobody is hurt.** Wolves and foxes stalk and chase prey, polar bears warn
   players off; nothing takes damage until health (health.md, ai-navigation.md phase N10).

**Hard constraints** (AGENTS.md, okf `convention/hard-constraints`): real animals only. The
reference game's invented creatures (its mushroom cow, glowing squid, sniffer, strider, hoglin and
allay) are its own characters and are left out. Our models, proportions, colours, animations,
sounds and names are our own: plain animal names, no copied textures or silhouettes. Every animal
sound is a real CC0 recording, credited like the block materials.

## 1. The roster

Sizes are the nav profile's box (half-width x height, metres); a baby is half. "Lives in" names
biomes from `data/biomes.json`.

| Animal | Box (m) | Lives in | Ambient life | Interactions (phase) |
| --- | --- | --- | --- | --- |
| cow | 0.45 x 1.4 | meadow, forest | grazes, keeps with the herd, lies down at night | milk with a bucket; breed with wheat (A3) |
| pig | 0.45 x 0.9 | meadow, forest | roots about, wallows by water | breed with carrots (A3); ride with a saddle (A4) |
| sheep | 0.45 x 1.3 | meadow, mountain | grazes, flocks tightly | shear for wool, regrows after grazing; breed with wheat (A3) |
| chicken | 0.2 x 0.7 | meadow, forest | pecks, flutters down from heights (slow fall) | lays eggs; breed with seeds (A3) |
| goat | 0.45 x 1.3 | mountain, alpine | climbs ledges (higher step), butts players (a push) | milk; breed with wheat (A3) |
| horse | 0.7 x 1.6 | meadow, savanna | grazes in loose herds | tame by riding; ride with a saddle; breed (A4) |
| donkey | 0.7 x 1.5 | meadow, savanna | as the horse | ride; carry a chest (A4) |
| mule | 0.7 x 1.6 | (bred only) | as the horse | ride; carry a chest (A4) |
| llama | 0.45 x 1.9 | savanna, mountain | herds follow a leader in a line | lead as a caravan (A3); carry a chest (A4); spits (harmless) |
| rabbit | 0.2 x 0.5 | meadow, desert, tundra, forest | hops, flees players who come close | breed with carrots (A3) |
| cat | 0.3 x 0.7 | meadow (near buildings) | naps, wanders, keeps its distance | tame with fish; sits and follows (A3) |
| ocelot | 0.3 x 0.7 | jungle | shy: flees, freezes when watched | gains trust with fish (stops fleeing) (A3) |
| wolf | 0.3 x 0.85 | forest, tundra | runs in packs; stalks and chases rabbits, sheep, foxes | tame; sits and follows (A3) |
| fox | 0.3 x 0.7 | forest, tundra | sleeps by day; hunts chickens and rabbits at night (chase) | gains trust when bred (A3) |
| panda | 0.65 x 1.25 | jungle | eats bamboo, rolls, naps; a temperament each (lazy, playful) | breed with bamboo (A3) |
| polar bear | 0.7 x 1.4 | ice cap, tundra | wanders; rears up and roars at a player near its cub | none (A3 adds cubs) |
| camel | 0.85 x 2.4 | desert | sits, strolls | ride, two players (A4); breed with cactus fruit (A3) |
| armadillo | 0.35 x 0.65 | savanna | rolls up when a player runs near | sheds scutes (A3) |
| frog | 0.25 x 0.5 | swamp | hops, wades, sits on lily pads | breed (A3); a colour by the biome's temperature |
| turtle | 0.6 x 0.4 | beach, sea (the shallows) | walks the beach and the shallow bottom | sheds scutes; returns to its home beach (A3) |
| axolotl | 0.375 x 0.4 | swamp (in water) | walks the bottom, "plays dead" when chased | lead in water (A3) |

Fliers (bee, parrot, bat) and swimmers (cod, salmon, pufferfish, tropical fish, squid, dolphin,
tadpole) are the second release. The frog's tadpole waits with them: frogs are born as frogs here.

## 2. Bodies and looks

The animal models today (dog, donkey, rhino, capybara, the cats) stand upright on the shared
avatar rig (`tools/assets/build_animals.py`, docs/avatar/avatar-workflow.md). Animals need a
**four-legged block rig** of their own: body, neck and head, four legs, a tail, and an optional
saddle and chest slot. Two-legged animals (the chicken) and the hopping ones (rabbit, frog) use
the same rig with legs left out or folded. Clips shared by every animal: idle, walk, run, eat,
sit, sleep, and a "special" slot (the goat's butt, the armadillo's roll, the llama's spit). A
baby is the adult's model at half size with a larger head, not a second model.

The models are built like the avatars (a Python builder, `tools/assets/build_fauna.py`, and the
review sheets in `tools/review/`), each reviewed in the avatar pull request format: an original
design, the face readable in every clip.

## 3. Brains: what ambient life needs

The trees are data (ai-navigation.md section 2), one per species, in the official signed pack.
What they need that N1 does not have:

- **Senses of other agents:** `kin_near` (the nearest of the same def within r), `prey_near` and
  `predator_near` (by a `tags` list in each def: `prey`, `predator`), `leader` (a herd's oldest
  member, so a herd follows one animal and a llama line forms), `player_holding(item)` (A2).
- **Intents toward agents:** `Follow` and `Flee` take an agent as well as a player.
- **Night and day:** the time of day is already a sense; sleeping is `wait` with the sleep clip.
- **Chase without damage:** a predator's chase ends when it reaches its prey (`goal_done`), then a
  cooldown; the prey flees on `predator_near`. Nothing else happens until health exists, when the
  catch becomes a bite (N10).
- **A push, not a hit:** the goat's butt and the polar bear's warning push a player with the same
  `push_apart` the bodies already use, harder for a moment. No damage, no knock-back into blocks
  beyond what a push allows.

## 4. Where animals come from

- **Placed** by editors (ai-navigation.md section 1), as now.
- **Spawned by the land:** each biome in `data/biomes.json` gets an `animals` list (def, weight,
  group size). When a planet tile's zone is first made, the generator places a few groups on
  standable ground in its biomes, as placed agents (so they persist and count against the caps:
  64 a zone, 256 a world). They are not made again: a tile keeps the animals it was given, plus
  births. This needs no tick-time spawning and keeps the counts bounded.
- **Born** (A3): two adults of a def, both fed within 30 s of each other and within 4 m, make a
  baby beside them, a placed agent made by the server. At either cap, no baby (the parents still
  eat). A baby grows up after 20 minutes of the agents' clock.

## 5. Items and the inventory (phase A2)

Interactions need items a player holds. This is controls-and-hud.md phase 5 (the block
inventory: 9 hotbar and 27 backpack slots, server-authoritative, `ToClient::Inventory`,
`ToServer::MoveItem`), built with one change: a slot holds a **block or an item**.

- **`data/items.json`**: the items that are not blocks, each with an id, a name, a stack size and
  an icon: wheat, carrot, seeds, bamboo, cactus fruit, fish, bucket, milk bucket, egg, shears,
  lead, saddle, chest, scute. Wool is a block (the block catalogue gains our own wool blocks).
- **World modes:** creative (every block and item in the palette, as controls-and-hud.md says) and
  survival. Items come from somewhere in survival: breaking plants and crops gives their items
  (a `drops` table in `items.json`, read by the server with the edit); animals give theirs
  (wool, milk, eggs, scutes). Crafting is not part of this; a world that wants shears in survival
  places them in a chest (props) or a script gives them.
- **Using an item on an agent:** `ToServer::UseAgent { agent, slot }`, checked on the server: in
  reach, the slot holds what it says, the agent's def lists an interaction for that item. The
  result (an item gained or used up, the agent's state) is applied by the server, as edits are.

## 6. Interactions (phase A3)

Each def's `interactions` list says what an item does to it, from a fixed set of effects in Rust
(data picks among them; no Luau is needed):

| Effect | What happens |
| --- | --- |
| `breed` | the food is used; the animal is "in love" for 30 s; two in love nearby make a baby (section 4) |
| `tame` | the food is used; a chance in N tames it: it records the player's account as its owner, then sits or follows on a use with an empty hand |
| `trust` | as `tame` without an owner: it stops fleeing that player |
| `shear` | wool blocks into the inventory; the sheep is shorn until it has grazed (a `grazed` sense on grass) |
| `milk` | an empty bucket becomes a milk bucket; no cooldown |
| `lead` | the lead is used; the animal follows the player within 4 m (a `Follow` intent the server sets), and is tied to a fence post if used on one |
| `lay` (timer, not an item) | a chicken drops an egg every 5 to 10 minutes; a turtle or armadillo sheds a scute every 20 |

Dropped things (eggs, scutes) are **item entities**: a new `Component::Drop { item, count, at }`
that a player picks up by walking over it, despawned after 5 minutes. They are world entities,
so they are capped (64 a zone, like props) and checked like any entity.

An animal's owner, love timer, shorn state and age are server state kept with the agent's row
(`agent_state`, vox-agt.15), never in `params`, which editors write.

## 7. Riding and pack animals (phase A4)

Horse, donkey, mule, camel, pig and llama: a saddle (and a chest on the donkey, mule and llama).
Riding is a vehicle (ADR 0006: simulated by its driver). The rider's client moves the animal
with the vehicle rules, the server checks the moves as it checks a car's, and the animal's brain
sleeps while ridden. A wild horse is tamed by riding it until it stops throwing the rider. A
chest on an animal is a container with the inventory's rules.

## 8. Budgets

Animals spend the budgets of ai-navigation.md section 8 and add none: 256 placed a world, 64 a
zone, 128 awake. A herd of eight sheep is eight agents. The brain additions (senses of other
agents) look only at the awake agents within the sense's radius, at most 64 m, so their cost is
bounded by the 128 awake.

## Phases

| Phase | What | Acceptance |
| --- | --- | --- |
| **A0** Pilot (after N3) | the four-legged rig and its clips; cow, sheep and chicken; `kin_near`, `Follow`/`Flee` an agent; a herd of each in the yard (replaces vox-agt.22's villager) | `cargo test -p vox-server agents` (a herd keeps together); the screenshot |
| **A1** The 21 | every model; a tree each; `prey_near`, `predator_near`, `leader`; chases without damage; biome spawn lists and the planet generator placing groups | `cargo test -p vox-core biome` (spawns are the same for the same seed); a screenshot per biome |
| **A2** Items and inventory | controls-and-hud phase 5 with items: `items.json`, slots of blocks or items, world modes, drops from plants, `ToServer::UseAgent` | `cargo test -p vox-server inventory` (a modified client cannot give itself items) |
| **A3** Interactions | breed and babies, tame, trust, lead, shear, milk, lay; `Component::Drop` and pick-up | `cargo test -p vox-server animal_` per effect |
| **A4** Riding | saddles, riding as a vehicle, chests on animals | per ADR 0006's acceptance, with a horse |

The second release (fliers and swimmers) needs flight and swimming in `Body`, a 3D search, and
the water and air profiles; it is designed separately.

## Open questions for the owner

1. **Survival item sources.** Are plant drops (section 5) enough for the first release, or must
   crafting (shears, buckets, leads, saddles) come with it?
2. **Riding in the first release.** A4 depends on vehicles (ADR 0006, proposed, nothing built).
   Ship A0 to A3 as the first release and riding as the next, or hold the release for it?
3. **Spawning by the land.** Animals placed once when a planet zone is made (proposed), or also
   respawning over time to replace ones lost (to a lead, a pen, a tamed wolf wandering off)?
