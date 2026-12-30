# Design: animals, the first agents players meet (proposed)

- **Status:** proposed, 2026-12-05. Phase R (the rigs) is being built; nothing else is.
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
2. **Interactions are in.** Feeding, breeding, taming, leads, shearing, milking and eggs ship
   with the animals. They need server-side items and an inventory, which are not built, so
   those come first (phase A2).
3. **Predators chase, nobody is hurt.** Wolves and foxes stalk and chase prey, polar bears warn
   players off; nothing takes damage until health (health.md, ai-navigation.md phase N10).
4. **Riding is the next release, not the first.** Saddles, riding and chests on animals (phase
   A4) wait for vehicles (ADR 0006).
5. **Three rigs, built now.** A four-legged rig, a two-legged rig and a winged rig (section 2),
   built ahead of the brains so the models can start; the winged rig serves the second release's
   fliers.

**Hard constraints** (AGENTS.md, knowledge `constraints/no-real-likenesses`): real animals only. The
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
avatar rig (`tools/assets/build_animals.py`, docs/avatar/avatar-workflow.md). Animals get three
rigs of their own, built by one Python builder, `tools/assets/build_fauna.py`, in the avatar rig's
style (knowledge `formats/avatar-model`, "Rig rule"):

- glTF 2.0, no skins: a tree of named joint nodes, each node's origin at its joint, and each body
  part a rigid mesh child of its joint (blocks bend at joints, never inside a part). Facing +Z,
  Y up, metres; parts are drawn in 5 cm voxels, as the avatars are.
- The root is `Animal`, at the ground under the body's centre, then `Rig`, then the joints. Clips
  animate only joint rotations, plus `Body`'s translation (bob, crouch, lie down); nothing moves
  `Animal` or `Rig` (no root motion: the server moves the agent).
- Each rig is made from **proportions** (body length, leg length, neck, head and tail sizes, in
  metres) with defaults, so one species is its proportions and its voxels, and the clips follow
  the proportions (a longer leg takes a longer stride). Optional parts (ears, jaw, tail segments)
  are left out by giving them no size; their joints stay, so every model of a rig has the same
  joint names and plays the same clips.

| Rig | Joints | For |
| --- | --- | --- |
| `quad` (four legs) | `Body` > `Chest` > `Neck` > `Head` > `Jaw`, `Ear_L`, `Ear_R`; `Body` > `Tail1` > `Tail2`; `Body` > `HindUpper_*` > `HindLower_*` > `HindFoot_*`; `Chest` > `FrontUpper_*` > `FrontLower_*` > `FrontFoot_*` | the 18 four-legged land animals, the hoppers (rabbit, frog) and the waders (turtle, axolotl) |
| `biped` (two legs) | `Body` > `Neck` > `Head` > `Beak`; `Body` > `Tail`; `Body` > `Wing_L`, `Wing_R` (folded); `Body` > `Thigh_*` > `Shin_*` > `Foot_*` | the chicken; later ground birds |
| `flier` (wings) | `Body` > `Neck` > `Head` > `Beak`; `Body` > `Tail`; `Body` > `WingInner_*` > `WingOuter_*`; `Body` > `Leg_*` > `Shin_*` > `Foot_*` | the second release's fliers (parrot, bat, bee: legs or beak left out) |

(`_*` is `_L` and `_R`.)

Clips, in place, each a loop whose first and last keys are equal unless marked once:

| Rig | Clips |
| --- | --- |
| `quad` | `idle`, `walk`, `run`, `hop`, `eat` (head down), `sit`, `lie` (sleep), `shake` (once), `special` (once: a head butt by default; a species may replace it) |
| `biped` | `idle`, `walk`, `run`, `peck`, `sit`, `sleep`, `flap` (the slow fall), `special` (once) |
| `flier` | `perch`, `walk`, `takeoff` (once), `fly`, `glide`, `hover`, `land` (once), `sleep` |

The builder writes a mannequin of each rig (grey boxes at the default proportions:
`assets/models/fauna/rig_quad.glb`, `rig_biped.glb`, `rig_flier.glb`) and `data/fauna_rigs.json`:
per rig, its joints and their parents, its default proportions, and per clip its length in
seconds, whether it loops, and for a moving clip the ground it covers in one cycle at the default
proportions (`stride_m`), so the client plays a walk at the speed the agent moves. A side and
front contact sheet of every clip (`docs/design/fauna-rigs.png`, `--sheet`) is the review.
Species models and their own clips come with phase A0 and A1, each reviewed in the avatar pull
request format: an original design, the face readable in every clip.

**As built (vox-s02, phase R).** `tools/assets/build_fauna.py` with the `fauna/` package:
`core` (joints, clips, forward kinematics, the glb writer, the manifest), `anim` (the looping
helpers and the two-bone leg solve the rigs share), one module per rig, and `sheet`. What the
build settled:

- Every part stays at or above the ground (-5 mm) in every clip, flying ones included: the
  agent's origin is the bottom of its box, so a flying clip lifts the body (`Body@`) rather than
  hanging below the agent's position. Grounded clips also touch the ground.
- `stride_m` is measured, not declared: per foot, its backward travel while it is on the ground,
  averaged over the feet. Reach and lift are fractions of the leg length, so a longer-legged
  species walks a longer stride (tested at 1.3 times the legs).
- The winged rig's leg has a knee (`Leg_*` > `Shin_*` > `Foot_*`): a one-bone leg cannot lift a
  foot clear of the ground while the other stays planted.
- Joints carry no rest rotation: rest angles (the four-legged neck's 45 degrees, the birds'
  lean, folded wings) are in every clip's pose, so the glb's unanimated pose has them at zero.
- Glb floats are rounded to 6 places before packing, so `--check` compares bytes across
  machines. `test_fauna.py` and `test_sheet.py` run in CI.

A baby is the adult's model at half size with a larger head, not a second model. Riding's
saddle and chest slots are added to `quad` with phase A4.

**As built (A0, first slice, 2026-12-13).** `fauna/species.py` makes a species from a rig, its
proportions and a colour for each part, and writes `assets/models/<name>.glb` (an agent def's
`"look": {"character": "<name>"}` finds it there): `cow` and `sheep` on the quad rig, `chicken` on
the biped. A cow and a sheep do not play `sit`, `hop` or `shake` (the sit and the shake need more
leg for the body than they have). The client matches `idle` and `walk` in any case, so the
animals' lower-case clips play with the characters' `Idle` and `Walk`. The yard places two cows,
three sheep and three chickens, each with a nav profile of its roster box and a brain with only
what the nodes of N1 already do: wander, wait, and now and then `eat` or `peck`. **Not yet:**
herding (`kin_near`, `Follow` an agent), fleeing a player, lying down at night, spawning by biome.

**As built (A0, second step, 2026-12-13).** A def may say `"herd": <metres>` (1 to 32): its agents
within that distance of one another wander about their shared middle instead of each about its own
home (`herd_middle` in `vox-server/src/agents/mod.rs`; the leash still holds), so a herd drifts
together; the yard's cows and sheep use 14 m and its chickens 8. No brain node was added:
`kin_near` and `Follow` an agent stay for the species that need them (a llama line, a wolf pack).
Flying flocks are the ambient birds of procgen.md section 5 (client only, seeded, cosmetic): a
bird now flies with 2 to 4 followers in a V on its circle (`wildlife::flock_size` and
`position_member`, every member counted against the 48 drawn). They are not agents: real flight
waits for the second release.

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

### 6a. Taming and tracking, thought through (2026-12-13)

Section 6 lists `tame`, `trust` and `lead` as effects of an item, so they wait for items and the
inventory (A2). Neither needs to. Here is what each could be, and what to build first.

**Taming.** What the server keeps, per animal, with the agent's row (`agent_state`): an `owner`
(an account id, never a name), a `trust` counter (0 to 100) and a `stance` (`wild`, `follow`,
`stay`). Four rules:

1. *Trust is a counter, not a dice roll.* Each feed adds trust (more for a favourite food), a
   player standing still and unhurried within 3 m for 20 s adds a little (the patient way, no item
   needed), anything quick or a hit-less shove takes some away, and it drains slowly while
   unseen. At 100 the animal is tamed by the player with the most trust in it. No luck, so no
   frustration, and one number to test.
2. *Species set the price.* Chickens, sheep and cows have a low bar (feed or patience, they only
   follow); cats, rabbits and foxes need food and time; wolves need food and a long patience;
   horses are tamed by riding (A4). The def lists `tame: { food: [...], patience: bool, bar: N }`.
3. *A tamed animal has one owner and obeys only them.* A use on it with an empty hand toggles
   `follow` and `stay` (the same press that talks to a villager, with the hint "Follow" or "Stay");
   others cannot command, lead or feed it. It follows with the existing `Follow` intent at 3 to 6
   m, never flees its owner, and when the owner is more than 24 m away and out of sight it walks
   after them, or at 64 m it is set down beside them (the owner has crossed a world, say). Owner
   leaves: it stays where it was and waits.
4. *A cap keeps it bounded.* At most 8 tamed animals a player a world, and every one is a placed
   agent, so it counts against the 64 a zone and 256 a world; at the cap, taming is refused with
   a line, never silently.

**Tracking** means three different things; they cost very different amounts.

- *Tracking your own:* a Companions list (a pause-menu page, as Travel is for waypoints): each
  tamed animal with its name, stance, distance and compass bearing, a Call button that sets it to
  `follow` and walks it to you, and a marker over its head in view. The server sends
  `ToClient::Companions` (at most 8 rows, once a second, to the owner only). Cheap, and the
  reason to tame at all.
- *Tracking wild animals:* agents are streamed only within 16 m, so a client cannot see a wolf 100
  m away, and a footprint decal at a past position would need a server to remember positions
  (entities, in the caps). Two ways in, in order of cost. A **field journal**: the first time a
  species comes within 16 m, the account records it (`species_seen`, one row each, never more
  than the roster), with where (a 32 m cell) and when it was last seen; the journal page is the
  collection and the wild animals' "where". And a **listen** pulse (hold a button, a few seconds,
  a cooldown): the server answers with the nearest few awake agents within 96 m as a bearing and
  a distance band, no positions, drawn as faint arcs on the HUD. Footprints as decals on the
  client for agents it can already see are cosmetic and cheap, and can come with the journal.
- *Animals tracking you:* already there. `player_in_sight` and `Follow` make a fox stalk and a
  tame cat follow; what a predator does on reaching you is the senses and N10's business.

**Order.** (1) Taming by patience plus Companions, no items, in the yard with chickens, sheep and
cows: it exercises trust, ownership, follow and stay and the Companions page, and needs none of
A2. (2) The field journal and sightings. (3) Feeding, with A2's items, then breeding and leads on
top of the same trust counter. (4) The listen pulse. What stays outside: a tamed animal fights
nothing (no damage until N10), and nothing here changes the wire for older clients (new messages
appended, sent only to a client that has shown it reads them, as `Talkable` is).

## 7. Riding and pack animals (phase A4, the next release)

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
| **R** Rigs (now) | the three rigs, their mannequins, clips and `data/fauna_rigs.json` (section 2) | `python3 tools/assets/test_fauna.py`; the contact sheet |
| **A0** Pilot (after N3) | cow, sheep and chicken on the rigs; `kin_near`, `Follow`/`Flee` an agent; a herd of each in the yard (replaces vox-agt.22's villager) | `cargo test -p vox-server agents` (a herd keeps together); the screenshot |
| **A1** The 21 | every model; a tree each; `prey_near`, `predator_near`, `leader`; chases without damage; biome spawn lists and the planet generator placing groups | `cargo test -p vox-core biome` (spawns are the same for the same seed); a screenshot per biome |
| **A2** Items and inventory | controls-and-hud phase 5 with items: `items.json`, slots of blocks or items, world modes, drops from plants, `ToServer::UseAgent` | `cargo test -p vox-server inventory` (a modified client cannot give itself items) |
| **A3** Interactions | breed and babies, tame, trust, lead, shear, milk, lay; `Component::Drop` and pick-up | `cargo test -p vox-server animal_` per effect |
| **A4** Riding (the next release) | saddles, riding as a vehicle, chests on animals | per ADR 0006's acceptance, with a horse |

The second release (fliers and swimmers) needs flight and swimming in `Body`, a 3D search, and
the water and air profiles; it is designed separately.

## Open questions for the owner

1. **Survival item sources.** Are plant drops (section 5) enough for the first release, or must
   crafting (shears, buckets, leads, saddles) come with it?
2. ~~Riding in the first release.~~ Decided 2026-12-05: the next release (decision 4).
3. **Spawning by the land.** Animals placed once when a planet zone is made (proposed), or also
   respawning over time to replace ones lost (to a lead, a pen, a tamed wolf wandering off)?
