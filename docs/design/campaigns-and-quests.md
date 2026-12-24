# Raid campaigns and quests (proposed)

Status: proposed, 2026-12-19. Its first slice is built in M1 ([m1-plan.md](m1-plan.md)): the quest runtime, one quest (`data/quests.json`), items, loot and the bag; the rest is not. Related: [ADR 0023](../decisions/0023-engine-realms-and-identity.md)
(progression is per realm), [planet-scale.md](planet-scale.md) (placed and generated content),
[world-generators.md](world-generators.md) (the dungeon generator as built), [combat.md](combat.md).

The engine supports every mix below; each realm and author chooses.

## 1. What exists

- **Dungeon generator:** rooms and corridors from a seed, layouts `Rooms` and `Bsp`, planned whole and
  checked solvable, re-rolled up to `attempts` times; rooms drawn from template pools by tag
  (`crypt_entrance`, `crypt_room`, `crypt_goal`); markers for spawn, goal, loot, mobs and lights
  (`world-generators.md`, step 3).
- **Per-party instances:** a `dungeon:<name>` portal leads to the party's copy, seeded from the
  instance (`DungeonParams::for_instance`); at most three copies an hour today.
- **Raid results:** reaching an objective ends a raid (`/api/world/objective`, `bins/vox-directory/src/game.rs:1342`).
- **Template requests:** rooms the generator drew itself are listed for a person or an AI to author (step 7).
- **Dialogue** (`crates/vox-core/src/dialogue.rs`): up to 64 nodes, conditions `flag`, `not_flag`,
  `hours`, `mood`, `chance`; effects `Remember`, `Forget`, `Emote`, `Gossip`, `Shop`.
- **NPC memory** per account and NPC definition (32 flags); items (`crates/vox-core/src/item.rs`) and a
  per-player bag not yet sent to the client.
- **No quest code** of any kind.

## 2. Campaigns

A campaign is a graph of **stages**, shipped as a signed pack part.

```
campaign "Ashen Descent":
  stage gate     baked     template: pack:<hash>/ashen_gate
  stage warrens  generate  Dungeon(Bsp, pools: [ash_room], seed: party)
  stage forge    baked     template: pack:<hash>/forge_boss
  stage depths   generate  Dungeon(Rooms, pools: [ash_deep], seed: party+attempt)
  stage throne   baked     template: pack:<hash>/throne
  links: gate.exit -> warrens.entrance, warrens.goal -> forge.entrance, ...
  checkpoints: [gate, forge, throne]
```

- **Baked stages:** fixed zone blobs and entities (bosses, scripted events, loot tables, Luau triggers).
- **Generated stages:** a generator spec, template pools and a **seed rule** (per party, per attempt,
  per week, fixed). Generation is constrained by the stage's entrance and exit anchors so it fits
  between its neighbours. Pools may pin rooms ("must use").
- **Links:** a stage's exit to the next stage's entrance, through anchors.
- **Stages are instance worlds;** an exit is a portal with a ticket; the prepared-world crossing hides
  the handover.
- **Checkpoints:** the party's furthest checkpoint is stored in the realm with the characters; resume
  there after a wipe or a logout. A seed rule may pin generated stages already rolled.
- **Prepare during the checkpoint:** the next generated stage is planned and checked solvable in the
  background while the party is in a checkpoint.
- **Bake a generated stage:** the bake tool runs a stage with a chosen seed and saves it as a baked
  stage for editing.
- **Entrances** are placements (the planet manifest) or generated sites.
- **Instance limits** become per-campaign policy.

## 3. Quests

### 3.1 A closed grammar

`vox_core::quest`, shaped like `dialogue.rs`: JSON with caps, checked at load, safe to accept from
any pack.

- **Steps,** each with an objective: reach a place; talk to an NPC; kill N of a kind; collect or
  deliver items; use a block or entity; finish a campaign stage; a flag set by a script.
- **Branches and failure:** fork on a dialogue choice or an outcome; fail on a timer or an NPC's death.
- **Rewards:** items, currency, reputation, flags, a waypoint, an unlocked campaign or area.
- **Scope:** personal, party (one shared counter), world (a shared goal in the world's database).
- **Luau is the escape hatch:** a step may be "done when a script sets this flag".

### 3.2 Sources

| Source | What |
| --- | --- |
| Hand-authored | quest chains in a pack, given by placed NPCs in placed cities |
| Campaign-bound | stages and checkpoints are steps; one record for both |
| Generated | templates ("clear the camp near <village>", "deliver <item> from <A> to <B>", "find <entrance>") filled from sites the generator placed nearby; same seed, same quests on every host |

### 3.3 Givers and dialogue

New dialogue conditions and effects: `quest_step`, `start_quest`, `give_item`, `take_item`,
`give_coins`, `reputation`, `has_item`. Behaviour trees read quest state.

### 3.4 State

- Personal and party progress: **the realm**, with the character, so it follows across the realm's
  worlds, regions, instances and stages.
- Worlds report events (agent killed, place reached, item delivered); **only the realm grants rewards.**
- World-scope quests: the world's database.
- Client: `ToClient::Quests`, a journal, markers on the HUD and minimap.

## 4. Authoring

Editor panels for NPCs, dialogue, quests and campaign graphs; save a workshop world as a city
template, a campaign stage or a quest pack; a validated upload path for behaviour trees, dialogue
and quests; a Luau API for items, quests and per-character storage.

## 5. Build order

1. Quest grammar and checks; realm-side progress and rewards; world-to-realm events.
2. Dialogue conditions and effects; `ToClient::Quests` and the journal.
3. Campaign format; stage instances and handover; checkpoints.
4. Anchored generation; prepare during the checkpoint; per-campaign instance policy.
5. Bake a generated stage; must-use room pins.
6. Generated quests from sites.
7. Authoring panels.

Kill and deliver objectives need combat and items ([combat.md](combat.md)); reach, talk and
campaign objectives do not and can ship first.
