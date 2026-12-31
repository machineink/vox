# Wearable outfits and one Character page

- **Status:** approved by the owner (2026-12-19), being built (epic `vox-ybi`). Inventory: B and C as a loadout (section 6). Defaults taken at approval: the cats' outfit emotes stay with the coats; saved looks are kept locally first; the bag cannot be rearranged from the page while you play in a world. Prototype in `apps/launcher/src/prototype/`.
- **Asked for:** outfits any character can wear (the cats' outfits first), the wardrobe folded into
  a redesigned Character page in the launcher and on vox.fail, an inventory on that page, and
  Collections folded into the launcher's Installations tab.
- **Builds on:** [ADR 0022](../decisions/0022-one-pack-format-world-and-look-parts.md) (worn ids,
  six slots, look parts in packs), knowledge `decisions/cat-family`.

## 1. Survey: what there is today

### The rig and the body shapes

> Since 2026-12-31 characters have fifteen joints ([humanoids.md](humanoids.md)). An outfit has a scene for each, in the order
> of `ORDER` in `tools/assets/humanoid/carry.py`: the ten below first, then `Chest`, `Hand_L`, `Hand_R`, `Foot_L`, `Foot_R`.
> A held thing hangs on `Hand_R`. The rest of this survey describes the rig as it was.

Every player character is rigid voxel parts on one rig (`tools/assets/build_animals.py`,
`JOINTS`): `Character > Rig > Hips > Head, UpperArm_L/R > LowerArm_L/R, UpperLeg_L/R >
LowerLeg_L/R`, with 5 cm voxels (`V = 0.05`). Each joint carries one mesh (no skinning: `skins` is
empty in the GLBs), plus hidden extras (`vest`, `paint`, `horns`, hand shapes) and props.

Measured from the bounds of each joint's mesh in `assets/models/*.glb` (in voxels):

| Body shape | Torso (Hips) box | Arm | Leg | Characters |
| --- | --- | --- | --- | --- |
| standard | x -5..5, y 0..11, z -3..4 (±1 in z) | 3 × 6 × 3 | 4 × 5 × 4 | every cast member, Blue, dog, donkey, brain, pub, and the 25 cats' bodies (`standard_body`) |
| wide | x -6..6, y 0..11, z -3..5 | 3 × 6 × 3 | 4 × 5 × 4 | capybara, rhino, officer |
| peanut | x -6..6, y -1..11, z -5..5 | 2 × 6 × 2 | 2 × 5 × 2 | peanut and the six roasted peanuts |

(Cats whose torso box is bigger, such as `cat_ballerina` or `cat_royal`, are bigger only because
their outfit adds a tutu or a cape: the bare `cat_body` is standard.) `chicken`, `cow` and `sheep`
are the ambient animals' rigs (`data/fauna_rigs.json`), not player characters: out of scope.

### Outfits today

- 65 characters in `data/characters.json`; a `family` groups variants and `outfit` names each one.
  The cat family is 25 whole models (`cat`, `cat_<outfit>`), built by
  `tools/assets/build_cats.py`: `cat_body(coat)` then `outfit_<name>(p)`. An outfit is mostly
  **paint** on the body's voxels (`shirt`, `pants`, `shoes`, `gloves`, `front`, `back`,
  `collar`), plus added boxes (a toque on `Head`, a cape on `Hips`), plus two outfit emotes with
  their props. So an outfit cannot come off, and no other character can wear it.
- Other families (agent, rally, representative, senator, riot, roasted peanut) are also whole
  models per variant; their "outfits" are hair, ties and suits baked in.

### The wardrobe today (ADR 0022, built)

- `data/wardrobe.json`: 37 built-in items, 16 `hat`, 4 `face`, 17 `hand`, GLBs in
  `assets/props/wardrobe/` and `assets/props/cats/`, placed by `crates/vox-world/src/wardrobe.rs`
  from each model's head fit (`data/head_fit.json`, `data/bare_heads.json`).
- Six slots: `hat`, `face`, `hand`, `body`, `back`, `neck` (`vox_dist::look::WEAR_MAX` = 6, one
  per slot). Built-in items fill only the first three; packs may fill all six, each item with its
  own `parent` joint, `offset` and `scale` (`vox_dist::look::WardrobeItem`).
- An account stores `Character { model, wear }` (`vox-core::auth`); the directory checks it
  (`bins/vox-directory/src/lib.rs`, `Catalogue::check`); the server sends `Look { model, wear }`
  in `Joined` (protocol 21); clients draw it with `vox-world::looks::plan` and `dress_remotes`.
  **So a new body item needs no protocol change**: it is one more worn id.

### The pages today

- Launcher (`apps/launcher/src/VoxPage.tsx`) tabs: Play, Character (`Character.tsx`: a wizard of
  who, outfit (the family's variants), wear (hat, face, hand), review; three.js turntable in
  `preview/`), Wardrobe (`Wardrobe.tsx`: model and six slot dropdowns, built-in and collections),
  Installations (`Profiles.tsx`), Collections (`Collections.tsx`), Patch notes.
- Site: `vox.fail/create` (`apps/site/src/features/character/CharacterPage.tsx`: character grid,
  family outfit chips, three slots, turntable) and `vox.fail/inventory`
  (`features/inventory/`: coins, deeds, portal keys, banners, trophies, and a Wardrobe tab of
  `wear` items everyone has).
- `data/items.json`: crop and goods items for the villager trade (stack sizes, values), held by
  the world server; not wearable.

## 2. The idea in one paragraph

An outfit becomes a **wearable in the `body` slot** (ADR 0022 already reserves it), drawn as
voxel layers that sit just outside each body part, one layer per joint (`Hips`, both arms, both
legs). Every character is one of three body shapes, so each outfit is built three times, once
per shape, from the same recipe. The cats' 24 outfit functions in `build_cats.py` are that recipe:
run on a bare body of each shape, the voxels they paint or add are the outfit. What they put on
the head becomes a separate hat (or face piece), so a cat's look is now a coat plus an outfit set
anyone can wear. The wire, the token and the server's checks need no new message: a body item is
one more worn id. The launcher's Character page takes in the Wardrobe tab and gains an inventory;
the site's Character page becomes the same page; Collections moves under Installations.

## 3. Mock-ups

The clickable prototype is `apps/launcher/src/prototype/` (fake data, no calls). Build and open:

```bash
cd apps/launcher && bun run prototype      # writes dist-prototype/
cd dist-prototype && python3 -m http.server 8765   # then http://localhost:8765/
```

The corner switch shows the page in the launcher's frame or vox.fail's. The figures are flat
drawings, not the game's models; they show that one outfit is cut to each body shape.

| | |
| --- | --- |
| ![The Wardrobe tab on an orange tabby in chef's whites](wearable-outfits/1-wardrobe-cat.png) | ![Who: everyone shown in the wizard's robe](wearable-outfits/2-who-everyone-in-wizard.png) |
| 1. Character · Wardrobe: preview, six places, saved looks, "wear the set" | 2. Character · Who: every character in what you wear now; the cats as one family with coats |
| ![Blue in the spacesuit](wearable-outfits/3-dog-astronaut.png) | ![The senator from the back, in a cape](wearable-outfits/4-human-back-cape.png) |
| 3. A dog in the astronaut set; hats tried on in the grid | 4. A human from the back: the cape in the Back place |
| ![The peanut in chef's whites](wearable-outfits/5-peanut-chef.png) | ![The Inventory tab in the launcher](wearable-outfits/6-inventory-loadout.png) |
| 5. The peanut body: the same outfit, cut narrower in the limbs | 6. Inventory: holdings, you with the six places round the body, the hand and the belt, the bag |
| ![The Inventory tab on vox.fail](wearable-outfits/7-site-inventory.png) | |
| 7. The same Inventory tab on vox.fail | |
| ![Installations with Collections](wearable-outfits/9-installations-collections.png) | ![The vox.fail page, a capybara trying on a locked robe](wearable-outfits/10-site-capybara-trying-on.png) |
| 9. Vox · Installations: the installation's collections in order, then every collection | 10. vox.fail: the same page; trying on something you don't have blocks Save |

## 4. Outfits on any body

### 4.1 Data

`data/wardrobe.json` items gain the `body` slot, and items that are fitted per shape list a file
per shape:

```json
{ "id": "chef", "label": "chef's whites", "slot": "body",
  "files": { "standard": "props/outfits/chef/standard.glb",
             "wide": "props/outfits/chef/wide.glb",
             "peanut": "props/outfits/chef/peanut.glb" },
  "set": ["chef_toque", "neckerchief_red"] }
```

- **One GLB per outfit and shape, one scene per joint**, in the fixed order of
  `build_animals.JOINTS` (`Hips`, `Head`, `UpperArm_L`, ... `LowerLeg_R`); a joint the outfit does
  not cover has an empty scene. The game spawns `GltfAssetLabel::Scene(i)` under the bone named
  `JOINTS[i]` with no offset; the launcher's and site's three.js previews do the same with
  `gltf.scenes[i]`.
- **`data/body_fit.json`** (new, written by the builder): model file → `standard`, `wide` or
  `peanut`, measured from each model's joint bounds (section 1). A model it does not list is
  `standard`. A pack character may say `"shape"` in `look/characters/characters.json`
  (`vox_dist::look::PackCharacter`, optional field, default `standard`).
- `set` is display-only: the page's "Wear the set" fills the other places. The directory does not
  check it.
- `owned` is not in the file: who has what is the inventory's question (section 6).

### 4.2 Building them (`tools/assets/build_outfits.py`, new)

1. For each shape, a **bare body**: `standard_body` with a flat marker colour, its boxes widened
   to the wide and peanut sizes (the sizes from `body_fit.json`).
2. Run the cat's `outfit_<name>(parts)` from `build_cats.py` on a copy. The **outfit layer** of a
   joint is every voxel that is new or changed colour. Props and clips the function returns are
   dropped here (they stay with the cat models, section 7).
3. The `Head` layer is split off: voxels at or above the head's top become a hat item
   (`<outfit>_hat`, origin at the bottom centre, made for a 12-voxel head, as
   `build_wardrobe.py`'s hats are); the rest a face item if it has any (the ninja's mask, the
   pirate's eyepatch). Hats and face pieces are then placed by head fit like every built-in one.
4. Mesh each joint's layer with the existing `mesh_vox`, **grown by 0.6 voxel outwards** from the
   part's centre (scale per axis, `(size + 1.2) / size`), so it covers the body without z-fighting
   and stays a voxel look. Write `assets/props/outfits/<id>/<shape>.glb` and the `.vox` sources to
   `source/vox/props/outfits/`.
5. Append the items to `data/wardrobe.json` (stable order, the 37 existing items untouched).

`build_cats.py` is changed to build **bare coats** (step 1 of the cat body, no outfit call) but to
keep each cat's eight clips and props: the coat models keep their ids (section 7). The cats' shared
helpers (`shirt`, `pants`, ...) move to a small module both scripts import.

Checks: `tools/assets/test_outfits.py` asserts every outfit has a layer on `Hips`, every layer
sits outside its part's box, and every file has ten scenes; `build_outfits.py --sheet` renders a
contact sheet (outfit × shape × front/back) with `vox-art`'s GPU-free renderer for the avatar
review (`docs/avatar/outfits-sheet.png`).

### 4.3 In the game (`vox-world`)

- `vox_world::looks::plan` gets the model's shape and returns, for a `body` item, one `Planned`
  per covered joint with a new `scene: usize` field (0 for every other item); `dress` in
  `vox-client` and `dress_remotes` spawn `GltfAssetLabel::Scene(p.scene)`. Pack body items keep
  ADR 0022's single `parent` (packs can say `"fitted": true` with per-shape files later; not now).
- `vox_world::wardrobe` reads `data/body_fit.json` beside `head_fit.json` (`load_shapes`).
- Bevel: the layers are marked bevellable like other worn things.
- Hidden parts: none. A character's own clothes stay under the layer; a skirt or cape is part of
  the layer and moves with its joint.
- wasm: nothing new (no threads, files read through `files`).
- Vox Stream keeps its own chat dress-up (hat, face, hand); it skips body items. Out of scope.

### 4.4 Server and directory

- `Catalogue::check` already allows one item per slot over six; `body` ids come from
  `wardrobe.json` like the others. Nothing else changes; protocol stays 21.
- `GET /api/catalogue` already returns the wardrobe; it gains `files`, `set` and the shapes table
  (`body_fit`), so the pages can draw fitted outfits.
- **Migration** (one SQL migration in the directory, run once at start): an account whose
  character's model is `models/cat_<outfit>.glb` and who wears nothing in `body` gets `<outfit>`
  added, and `<outfit>_hat` if its `hat` place is empty. Nobody loses their look; tokens issued
  before carry the old wear until they expire (a day), which shows the bare coat meanwhile.

## 5. The pages

### 5.1 One Character page

The page has three tabs across the top, as the Vox page has (Who, Wardrobe, Inventory); Who and Wardrobe share a preview column (mock-ups 1 to 7):

- **Preview**: the turntable (the launcher's and site's existing three.js `Preview`, now
  attaching body layers), front/back, the body shape, the six places with what is worn
  (click to open that place, × to take off), saved looks.
- **Who**: every character in what you wear now; families once, with their variants (the cats'
  coats) below. Pack characters from installed collections in the launcher.
- **Wardrobe**: one place at a time; items as thumbnails on *your* character; filter by source
  (Vox, a collection, earned) and "things you don't have"; trying on is allowed, saving is not
  until you have it; "Wear the set".
- **Inventory**: section 6.

Saved looks are kept in the browser's or the launcher's local storage first (no server change);
putting them on the account is a later step.

### 5.2 Launcher

- `Character.tsx` is rewritten around the page above, taking in `Wardrobe.tsx`'s collections
  logic (`dress.ts`: `wearables`, `beings`, `worn`, `body`, `visibilityNote`), and the new-character
  wizard becomes the first run of the same page (who → outfit → done).
- `Wardrobe.tsx` is deleted; `VoxPage.tsx` loses the Wardrobe, Character and Collections tabs
  (they duplicate the rail's pages): Play, Installations, Patch notes.
- The rail loses Collections; `Collections.tsx` becomes a section of the Installations tab
  (`Profiles.tsx`), with each installation's collections listed in order with on/off (mock-up 9).
- Controller navigation (`gamepad.ts`) covers the new grids.

### 5.3 Website

- `apps/site/src/features/character/CharacterPage.tsx` becomes the same page (built-in items only,
  as today; collection items kept on save). `/create` stays its address; `/character` is added as
  another.
- `features/inventory/` becomes the Inventory tab if option B is picked; `/inventory` then
  redirects to `/create#inventory`.

## 6. The inventory: three options

| | A. What you can wear | B. Everything you hold | C. Your bag in the game |
| --- | --- | --- | --- |
| Shows | wearables by source: Vox's own, each collection, earned; worn, new, locked and how to get it | today's `/api/inventory`: coins, deeds, keys, banners, trophies, and the wardrobe | the items of `data/items.json` you carry in worlds, in slots with stacks |
| Server work | small: an `owned` answer per item (everyone owns Vox's own; installed approved collections; earned items through ADR 0013 entitlements, none shipped yet) | none: the API exists | large: a per-account item store on the world servers, saved and synced; not built |
| Page work | small | moves the inventory page into the tab | medium |
| Risk | low | low | high; outside this goal's size |

**Chosen (the owner, 2026-12-19): B and C together, as a loadout screen** in the manner of Arc
Raiders, on its own tab, the third across the top (mock-ups 6 and 7):

- **Holdings** on the left: option B, today's `/api/inventory` (coins, deeds, portal keys,
  banners, trophies), filtered by kind.
- **You** in the middle: the character in what it wears, with the six places laid round the body
  (each opens that place under Look · Wardrobe), an **In hand** place that takes a tool from the
  bag, and a **belt** of four quick-use slots (keys 1 to 4 in the game).
- **Bag** on the right: option C, the server's `player_bag` table (`bins/vox-server/src/inventory.rs`,
  built for the villagers' shop: items of `data/items.json`, coins as `coin_copper`), in slots
  with stacks, the purse, slots used and what it is worth. Drag between bag, hand and belt, or
  pick a thing and use its buttons.

**How C is built (bead vox-ybi.21, the lead's decisions):**

- **Which bag.** One per account on a host: `<data>/bags.db`, which every world of that host uses
  (the planet's tiles, Limbo, the dungeons' copies). A bag kept in the planet's `atlas-<id>.db`
  before that is copied in, with its arrangement, the first time the account is touched, by a world
  or by the page; an account with none starts with 100 coins. A weapon worn in the game has left the
  bag: the page lists it apart and cannot move it.
- **Who reads it.** The host that runs the worlds answers `GET` and `PUT /api/host/bag/{account}`
  with the world secret (like `/api/host/instance`); the directory asks it at `--instances-at` and
  adds the bag to `GET /api/inventory`, and `PUT /api/inventory/bag` passes an arrangement on. The
  edge refuses `/api/host/` from outside, as it does now.
- **What is stored.** Counts stay in `player_bag` (kept by `inventory.rs`). A new table
  `player_bag_layout(account, layout)`, beside it in `bags.db`, keeps the arrangement as JSON: 24 bag slots, the hand and
  4 belt slots, each an item id or empty. One slot holds all of an item (the count is the
  `player_bag` count, capped by `MAX_HELD`). An item held but not placed goes in the first free
  slot when read; a placed item no longer held is dropped. The hand takes only `tool` items.
- **One writer.** The directory refuses `PUT` while the account was reported in a world in the
  last two minutes (`whereabouts`), and the host checks every id against `data/items.json` and the
  account's counts.
- **Not in this build (follow-up bead):** the belt and the held tool in the game itself (a wire
  message, the HUD's belt and keys 1 to 4, a tool drawn in the hand). The page
  arranges them now; the game uses them when that bead lands.

## 7. Migration of what exists

- **The 25 cats**: models keep their ids and files (`cat`, `cat_chef`, ...), rebuilt as bare
  coats; names become the coat (`Chef cat` → `Orange tabby cat`) with `family: cat` and a `coat`
  field instead of `outfit`. Each keeps its eight clips and their props, so the chef's emotes stay
  with the orange tabby (a known oddity, noted for a later move of outfit emotes to the outfits).
- **Saved characters**: section 4.4's migration.
- **Other families** (agents, rally-goers, representatives, senators, riot officers, roasted
  peanuts): their variants are hair, faces and uniforms modelled into the body. They stay whole
  models and can wear outfits over them. Splitting the roasted peanuts' outfits is a follow-up.
- **Vox Stream**: unchanged; it reads `wardrobe.json` and must skip `body` items (one check).
- **Collections**: a pack's `body` item keeps ADR 0022's single-joint attachment.

## 8. Risks and open points

- Cat outfits were designed on the cat's body; on a human head with hair, a toque sits on the head
  fit as other hats do (and on the bare head where a model has one).
- A 0.6-voxel growth may show gaps at elbows and knees in extreme poses; the contact sheet and the
  in-game sheet (`tools/review/ingame.py`) are the check.
- Asset size: 24 outfits × 3 shapes of small layer GLBs (no clips), estimated under 3 MB in all.
- The roasted peanuts' bodies are measured `peanut` but their outfits are still baked in: an
  outfit worn over them overlaps their own (acceptable for now).

## 9. Build plan (beads)

Epic `vox-ybi` (`bd list --parent vox-ybi`: 14 writer beads, 5 review beads, 1 docs bead). Each writer bead names its files and its
acceptance command; a review bead follows each group.

1. **Data and fitting** — `vox-dist`/`vox-world` types for `files`, `set`, shapes; `body_fit.json`
   loader; `plan` with `scene`; tests.
2. **Asset pipeline** — `build_outfits.py`, the shared clothing helpers module, `build_cats.py` as
   bare coats, `test_outfits.py`, the contact sheet; regenerate `assets/props/outfits/`,
   `assets/models/cat*.glb`, `data/wardrobe.json`, `data/body_fit.json`, `data/characters.json`.
3. **Game** — `vox-client` `dress` and `vox-world::looks::dress_remotes` spawn per-joint scenes;
   Vox Stream skips body items; an in-game sheet of a cat, a dog and a human in one outfit.
4. **Directory** — catalogue fields, the saved-character migration, tests.
5. **Launcher** — the new Character page (and its tests), Wardrobe removed, VoxPage tabs,
   Collections into Installations, rail; preview attaches body layers.
6. **Site** — the new Character page and the Inventory tab (the option picked), `/inventory`
   redirect, preview attaches body layers.
7. **Docs and memory** — `docs/help/` character page, this doc's "As built", okf decision
   `decisions/wearable-outfits`, `knowledge` updates for the cat family.

## As built (2026-12-19)

- `tools/assets/build_outfits.py` writes 24 outfits × 3 shapes (`assets/props/outfits/<id>/<shape>.glb`,
  ten scenes each; an empty joint's scene has `"nodes": []`, which Bevy's loader needs), their hats
  and face pieces (the pirate's and the ninja's heads split into a hat and a face piece), 49 wardrobe
  items appended after the 37 old ones, and `data/body_fit.json` (3 wide, 7 peanut). The wide body
  is wider, not deeper, so the outfits' front and back paint still lands on its faces.
  `tools/assets/test_outfits.py` checks them; `--sheet` writes `docs/avatar/outfits-sheet.png`.
- In the game: `vox_world::looks::plan` gives a body item one entry per joint with its scene index;
  the browser fetches `data/body_fit.json` at start. Seen on a cat, a dog, a person and the capybara:
  `wearable-outfits/ingame-chef-cat-dog-human-capybara.png`.
- The directory serves `body_fit` with the catalogue and dressed former `cat_<outfit>` accounts once
  (`outfits.rs`). `GET /api/inventory` carries `bag`; `PUT /api/inventory/bag` arranges it. Both are
  on the launcher's device-credential allow-list.
- The bag: `vox-server::bag` (`player_bag_layout`), served by `vox-host` at `/api/host/bag/{account}`
  from the host's `<data>/bags.db`.
- Launcher: `Character.tsx` (tabs), `Loadout.tsx` and `bag.ts`; `Wardrobe.tsx` is gone; Collections
  is a section of `Profiles.tsx`. Site: `features/character/` the same, `/inventory` sends you to
  `/create#inventory`.

Screenshots of the built pages (the real pages against a local directory and host):

| | |
| --- | --- |
| ![Launcher: a black cat in the wizard's robe](wearable-outfits/built-launcher-cat.png) | ![Launcher: Blue in turnout gear](wearable-outfits/built-launcher-dog.png) |
| ![Launcher: the reporter in a sailor suit](wearable-outfits/built-launcher-human.png) | ![Launcher: the Inventory tab with a real bag](wearable-outfits/built-launcher-inventory.png) |
| ![Launcher: Vox · Installations with Collections](wearable-outfits/built-launcher-installations.png) | ![vox.fail: the Inventory tab](wearable-outfits/built-site-inventory.png) |
| ![vox.fail: a cat in chef's whites](wearable-outfits/built-site-cat.png) | ![vox.fail: the senator in a super suit](wearable-outfits/built-site-human.png) |

Not built: the belt and the held tool in the game itself (bead `vox-ybi.23`).

The official vox pack was rebuilt and signed (`data/packs/vox.signed`, its id in
`OFFICIAL_VOX_PACK` in `vox-client`) so the browser takes the changed data files by
hash. Its files still have to be uploaded to R2 with the commands `vox-pack upload --dry-run` prints.
