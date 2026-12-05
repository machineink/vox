# Char decay, regrowth and state in far tiles (0.4.3)

Status: approved, building (0.4.3). Bead `vox-5b3.10`, 2026-12. It takes up two things
[block-state.md](block-state.md) cut from 0.2 ("char decay and regrowth, state in far tiles",
section 6) and [the 0.2.0 notes](../releases/0.2.0.md) list as known gaps. It uses the reaction
table of [block-catalogue.md](block-catalogue.md) section 9 and the far tiles of
[far-field-octree.md](far-field-octree.md). The owner took every **recommendation** below; the
answers are in "Decisions taken for 0.4.3", and the work is split into the beads under "Beads".

## Decisions taken for 0.4.3

The owner said: build as this page specifies, and take the recommendation for each question (see
"Questions for the owner" at the end).

1. **Charred wood does not fade.** A log or plank keeps its `Char`; only `PlantChar` counts down.
2. **A tree pops back whole.** No young stage in 0.4.3; a client-only look may follow later.
3. **The timings are the page's.** `PERIOD` 256 ticks, `REGROW_CHANCE` 128 of 256, `STEP` 16 and the
   green row's `chance` 1: about 2 minutes next to grass, about 68 minutes (34 after rain) on sand or
   bare dirt.
4. **Fire scorches grass to dirt**, outside claimed plots, and not when rain put the fire out.
5. **Far tile version 2 rides under protocol 18.** No bump and no change to `wire.rs`: the witness
   already took 18 (`crates/vox-core/src/wire.rs:40-56`), and a changed payload needs no number of its own.
6. **A far wet look is not built now (the lead's call, not the owner's).** Question 6 had no
   recommendation, and section 4's table says the wet line "is better fixed by the client from the
   weather, a separate bead". The lead left that bead out of 0.4.3 when splitting the work, so far ground
   looks dry after rain. The owner has not confirmed this: if they want the bead, it is a new bead, not
   part of C1 to C12.

Also not in 0.4.3: fading wood, a young plant stage, and any change to the far rings' snow (bead C11
only looks and records).

## Checked against the code (before the beads)

Each claim below was checked by reading the code it rests on. Nothing was run. Where the text further
down differs from this list, this list and the beads win.

- **The scorch removes a plant at once in biomes whose top has no dirt.** A plant stands only on natural
  ground (`vox_core::plants::natural_root`, `crates/vox-core/src/plants.rs:108-135`: the block's name
  must be in the biome's `ground.top`). `data/biomes.json` lists no dirt for `meadow` (line 7) and
  `savanna` (line 163); `forest`, `swamp` and `jungle` list it. A scorched meadow anchor is dirt, so its
  plant is gone (the server drops it in `Flora::invalidate_column`, `bins/vox-server/src/flora.rs:146`,
  and the client places plants with the same function) and returns when the grass does. The charred
  stub shows only in forest, swamp and jungle. Accepted for 0.4.3; bead C4 does not change it.
- **Rain would have made a scorch permanent.** Rain saturates a dirt top (`Wet` 10), and
  `dirt_turns_to_mud` (chance 16) beats the green row (chance 1) about sixteen to one. The block change
  then clears `Char`, mud dries to plain dirt, and nothing greens it. Bead C5 limits
  `dirt_turns_to_mud` to dirt with no `Char`, so a scorched cell waits for grass.
- **The sweep does not read "only chunks that list states".** `ChunkRotation` walks every chunk that
  holds blocks, four a tick (`bins/vox-server/src/snow.rs:120-176`). The rates stay right (a read counts
  the beats in its gap), but a plant's value changes only when its chunk is read, up to `n / 4` ticks
  late in a world of `n` chunks. The cells of a read must be sorted: `snow::states_at` returns a
  `HashSet`, whose order is not fixed.
- **Lowering a state is never refused.** `ChunkStates::set` refuses only a *new* state past 4,096
  (`crates/vox-core/src/state.rs:101-120`); lowering or removing one that exists always works.
- **Stored edits (the open question in decision 3).** Regrown ground stays an edited chunk. A chunk is
  edited when it is dirty or has a row (`bins/vox-server/src/snapshot.rs:126-134`); nothing compares it
  with the generated ground, and only a restore drops such a row (`snapshot.rs:285-333`). That is
  harmless: one row per chunk touched.
- **The far layer cannot be built in `ensure`.** `Tile::build` and `FarField::ensure` see blocks only
  (`crates/vox-core/src/octree.rs:251`, `bins/vox-server/src/far.rs:469`), and a planet's neighbour tiles
  are built on a thread from scratch chunks that hold no states (`bins/vox-server/src/world.rs:713`). The
  layer is filled after `ensure`, from the world, for held tiles only (beads C7 and C8). Every block edit
  already reaches `FarField::edit` (six call sites in `world.rs`), so that is the one place that notes a
  patch may have changed.
- **The client's `far.rs` needs no change.** The layer rides on the decoded `Tile`, which `FarStore`
  keeps whole. The work is in `client/rings.rs` (`RingGrid`, which the page did not name) and
  `client/far_rings.rs`.
- **The official signed pack names `data/reactions.json` by hash** (`data/packs/vox.signed`). Changing
  the file leaves the pack's manifest out of date until the owner builds and signs it again
  (docs/design/signed-packs.md, R6.2). The servers read `data/reactions.json` directly
  (`bins/vox-server/src/main.rs:78-81`), so the rules work without it; bead C12 puts the re-sign in
  its report to the lead.
- **A worst-case layer is 48 KiB** (16,384 entries of up to 3 bytes) against `MAX_MESSAGE`, 64 KiB
  (`crates/vox-core/src/wire.rs:228`). `fit` (`far.rs:1069`) only lowers the depth, so a tile that could
  not fit even at depth 1 is not sent. A real scorch is far smaller; nothing more is done.
- **Line numbers in the text below have drifted.** For example `world.rs:672`, `:1333`, `:243` and `:262`
  do not hold what is said of them: the sim tick is read at `world.rs:800` and saved at `:1497`, and the
  catch-up limit is `SIM_CATCH_UP` at `:340`. The beads carry checked ones.
- **Protocol.** There is no first shell bead and no bump: the number is 18 already.

## What is true today

- **Char never goes down.** A log or plank that burns out keeps `Char` 255 (`sim.rs`, burnout,
  `Leaves::Char`). A grown plant that burns out gets `PlantChar` 255 on its anchor, the ground block
  under its root (`bins/vox-server/src/sim.rs:603`). The client draws a plant as charred while that
  state is above 0 (`crates/vox-world/src/plants.rs:141-148`). Nothing lowers either value.
- **Nothing turns grass into dirt.** Fire never changes the ground block, and the only rows that
  make dirt are the mud pair (`data/reactions.json`: `dirt_turns_to_mud`, `mud_dries_to_dirt`). So
  "grass regrows" has nothing to repair until something scorches it (see decision 3).
- **A plant is not a block.** Grown plants come from the biome's placement hash and `vox_art::grow`
  (block-state.md section 1). The state sits on the ground block. When `PlantChar` goes to 0, the
  client draws the whole plant again, full size.
- **A row cannot count down.** `set_state` takes a fixed value, 1 to 255
  (`crates/vox-core/src/reaction.rs:307-310`). There is no "minus one" outcome.
- **A row's slowest roll is 1 in 256 a tick.** `chance` is a byte out of 256 and a tick is 500 ms
  (block-catalogue.md section 9; block-state.md section 3). The mean wait at `chance 1` is 128 s.
- **A cell whose conditions hold stays awake and is examined every tick**, until the roll passes
  or the conditions stop (`bins/vox-server/src/reactions.rs:228` sets `held`, `:248` drops a cell
  that held for no row). A burnt forest would sit in the awake set for as long as it takes to
  regrow.
- **Far tiles hold blocks only.** `Tile::build` reads chunks' block ids and nothing else
  (`crates/vox-core/src/octree.rs:1-13`, `bins/vox-server/src/far.rs:280`). Their wire form is
  version 1 and `decode` refuses any other version and any trailing byte
  (`octree.rs:605-608`, `:719-721`). The far rings are meshed with no mood at all
  (`crates/vox-world/src/client/far_rings.rs:263`: the mood closure is `|_| 0`).
- **Far tops can still be white.** The mesher sets the sky-exposed bit on a top face from the
  cells above it (`crates/vox-world/src/blocks.rs:1155-1161`), ring cells included. Ground snow is a
  per-column weather field (block-state.md section 4). I did not check that the field covers
  columns that far out, so far ground snow is **unverified** here.

## Decisions

### 1. Fades are a sweep, not rows and not a timer state (recommendation)

Three ways to lower a value over time:

| way | needs | problem |
| --- | --- | --- |
| rows on the awake set | a ladder of bands, one row each (`min 192 max 255` sets 191, and so on) | a step every 2 minutes at best (the 1/256 floor); every charred cell stays awake and is examined each tick; six or more salts (100 to 255) used up |
| a deadline state (a new `Kind`, like `Burning`'s end tick mod 2^16) | a timer queue in the server, a wake at the deadline, a new kind in the blob and the wire | more state per cell (the chunk cap is 4096 states, `state.rs`); a second clock to keep in step with `sim_tick` |
| **a sweep** (as `snow.rs` and `wet.rs`) | a new `bins/vox-server/src/decay.rs` | none worth the cost: it reads a few chunks a tick, and the value itself is the clock |

The sweep wins because the stored value already is the timer, so nothing new is saved, nothing needs
waking, and a restart continues from the saved value and `sim_tick` (read at `world.rs:800`, saved at `:1497`).

**What the sweep does.** Each tick it reads four chunks, on the same rotation and catch-up as the snow
and wet sweeps (`snow::ChunkRotation`, `bins/vox-server/src/snow.rs:120-176`; it walks every chunk
with blocks, so a chunk is read once in `n / 4` ticks). For each `PlantChar` it finds, once every `PERIOD`
ticks it rolls, and on a pass it lowers the value by `STEP` (to 0 at the floor). A value of 0
removes the state (`ChunkStates::set`, `crates/vox-core/src/state.rs`), and the plant is drawn whole again.

**Deterministic rolls.** The rolls are `sim::roll(seed, tick, cell, salt)` (`sim.rs:69-77`): no
clock, no RNG, no float. The result is exact for a fixed read schedule: the same seed, the same start
and the same chunk reads give the same values. It is **not** exact across a reopen. The rotation
keeps each chunk's last-read tick in memory only (`ChunkRotation::last_read`, `snow.rs:132-146`),
and a chunk's first read covers one tick (`snow.rs:156-158`). So after a reopen the beats between a
chunk's last read and its first new read are not counted, and the skip rules below (`Burning`,
`Char`) are tested when a chunk is read, not at each beat. Regrowth after a restart is a little
slower, never wrong. If the owner wants it exact, the sweep must save the last-read tick with the
states; this note does not. One difficulty: `snow::successes` can only go as slow as 1 in 256 a tick
(`snow.rs:72-76`), which is too fast here. So a cell rolls only on its own beat:

- `phase = roll(seed, 0, cell, SALT_PHASE)`, a byte, so `PERIOD = 256` ticks (128 s) and each cell
  has a fixed place in it.
- A read that covers ticks `(tick - gap, tick]` counts the ticks `t` there with `t % 256 == phase`.
  That is exact integer arithmetic and at most `gap / 256 + 1` rolls, so a long gap costs the same
  as a short one.
- Each of those ticks rolls `roll(seed, t, cell, SALT_REGROW) < REGROW_CHANCE`.

Numbers (all constants in `decay.rs`, tunable by the owner): `PERIOD` 256 ticks, `REGROW_CHANCE`
128 of 256, `STEP` 16. A pass comes about every 256 s, 255 / 16 rounds up to 16 passes, so the sweep
takes a burnt-out plant (255) down in about 68 minutes. One that rain put out (128) takes about half
that, which keeps the meaning of block-state.md section 4: rain saves some of it.

**Two timings, by anchor.** Which number a player sees depends on the plant's anchor (decisions 1 to 3
of the next section):

- **A plant on grass that burns out** is scorched: the anchor becomes dirt with `Char` 255, so the
  sweep skips it, and the green row brings the plant back when the ground greens. A cell with a grass
  neighbour takes about 2 minutes (128 s); a patch greens from its edge in, so one 10 blocks across
  takes about 20 minutes.
- **A plant on a non-grass anchor** (sand, bare dirt) is not scorched, so the sweep is the only
  regrowth: about 68 minutes burnt out, about 34 when rain put it out.
- **A plant on grass that rain put out** is not scorched either: about 34 minutes.

The 68 minutes is therefore the slow case, not the usual one.

**Salts.** The sweep takes 60 (the beat) and 61 (the roll). Salts under 100 are the sweeps' and fire's;
`MIN_SALT` is 100 so no table row can collide (`reaction.rs:21-24`). The comments that list the
used salts (`reaction.rs:21-24`, block-catalogue.md section 9) then name 60 and 61.

**Skipped anchors.** The sweep does not touch an anchor that is `Burning` (its plant is burning
again), and an anchor whose `Char` is above 0 (see decision 3). A block change at the anchor clears
all its states already (`World::set`, block-state.md section 2), so a player who builds there ends it.

**Flag.** `--decay off|on`, default on, as `--wet` and `--snow` (`bins/vox-server/src/flags.rs`).

**Wood stays charred (recommendation).** A burnt log or plank keeps its `Char` and does not fade: a
burnt house stays a ruin until someone clears it, as the 0.2 rules say ("charred blocks do not catch
again", block-state.md section 4). Only the plant's value counts down. This is owner question 1.

### 2. Plant regrowth is the state going to 0, with no new client code at first

The client already draws a plant from the ground's state (`plants.rs:141-148`). Clearing `PlantChar`
brings the plant back whole in one frame. **Traffic:** every sweep step changes `PlantChar`, and a
state change goes to clients as a `State` message, but the client reads only whether the value is
above 0 (`plants.rs:144`). A plant on the sweep path costs about 16 such messages over its hour.
That is small and accepted here; bead C2 counts the state changes in a test, and if a burnt forest
makes it matter, a later bead can send one `State` message for the last step only. That is simple and correct, if abrupt. A young stage (the
plant drawn small for the last third of the countdown) is possible later: the value is already a
countdown, so the client could read it (`value <= 85` is the last third, as `char_mood`
reads thirds, `chunks.rs:238`). It needs a scaled plant look in `plants.rs` and is **not** in these
beads (decision 2 of "Decisions taken for 0.4.3").

### 3. Grass regrows by rows, from the edge in, after a scorch (recommendation)

Spreading grass over dirt everywhere is wrong: the biomes put dirt in their tops on purpose (for
example `"top": ["grass", "dirt", "dirt"]`, `data/biomes.json:55`), and every block the rule changed
would be a stored edit on a planet that stores edits only. So grass regrows only where fire took it.
(The scorch and the re-green below are themselves stored block edits, grass to dirt and back. Whether
the store drops an edit that equals the generated ground is **not verified**; if it does not, a
regrown cell keeps a stored edit that changes nothing. This was checked: a regrown chunk stays an edited chunk, which is harmless; see "Checked against the code".)

1. **Scorch.** When a plant's burnout lands on an anchor that is `grass`, fire also turns the anchor
   to `dirt` and sets `Char` 255 on it, with `PlantChar` 255 after, in that order, because a block
   change clears the cell's states. This is one more change next to `sim.rs:603`; fire already
   checks the plot at the anchor (`may_burn`), so a claimed plot's ground is not touched. A fire
   that rain put out (`PlantChar` 128, `sim.rs:653`) does not scorch.
2. **Green.** A new row in `data/reactions.json`, salt 111, chance 1 of 256:

   ```json
   { "id": "scorched_dirt_greens", "salt": 111, "chance": 1,
     "when": { "block": "dirt", "state": "char", "min": 1 },
     "near": { "where": "ten", "block": "grass", "count": 1 },
     "then": [ { "set_block": "grass" } ] }
   ```
   `ten` is fire's ten cells, so a grass bank one step up counts (`reaction.rs`, `Where::Ten`).
   The scorched patch greens from its edge in: a cell with no grass beside it is not awake, because its
   conditions do not hold (`reactions.rs:248`), and it wakes when its neighbour turns (`Reactions::wake`).
   At `chance 1` a cell takes about 128 s once it has a grass neighbour, so a patch 10 blocks across
   greens in about 20 minutes. The set_block clears the cell's states, `PlantChar` included, so
   the plant comes back at the moment its ground greens. The plot rule already refuses a reaction's
   block change in a claimed plot (block-catalogue.md section 9, `gate.change`).
3. **The sweep waits.** Decision 1 skips an anchor with `Char` above 0, so a plant on scorched dirt
   waits for the grass (about 2 minutes once a grass neighbour exists, as the timings above say).
   On an anchor that was never grass (sand, a dirt patch), no scorch happens, and the sweep's
   hour is the only regrowth.

No schema change is needed: the row has one `when` block with one state and one `near`. If the owner
wants the green to need rain-wet dirt too, that is a second `near`, which the schema cannot test
(block-catalogue.md section 9, "As built"), so it is left out.

### 4. Far tiles carry a char layer only (recommendation)

What would far tiles need to carry, kind by kind:

| kind | in a far tile? | why |
| --- | --- | --- |
| `Char` (on a block) | **yes** | burnt builds and scorched ground are blocks, and they are in far tiles |
| `PlantChar`, leaf and plant `Snow` | no | grown plants are not in far tiles at all (blocks only, `octree.rs:1-13`), so there is nothing to tint |
| ground snow | no new data | it is a per-column field drawn from the sky bit (above); bead C11 checks its reach |
| `Wet` | no | it changes every few seconds, so a tile would be re-sent each time; a hard line between wet near ground and dry far ground is better fixed by the client from the weather, a separate bead (not in 0.4.3; decision 6) |
| `Burning`, `Charged` | no | short-lived; the client draws them near only |

**A per-cell flag in the tree is wrong** (the other choice). A node is pruned into its parent only
when its eight children are full and alike (far-field-octree.md, "Full nodes"). Adding a flag to that
test splits every charred patch into small nodes and grows the tile; the encoding would also
change for every tile. **A tile-level layer is right:** a sparse list beside the tree.

**Format, version 2.** A tile with no char is written exactly as today (version 1), so every existing
tile and test is byte-identical. A tile with char is written as version 2: the version 1 bytes with
`1` replaced by `2`, then:

```
varint  count                 patches listed, 1 to 16384
count x ( varint step, u8 mood )
```

A **patch** is an 8 x 8 block column of the tile (128 x 128 patches). The first `step` is the patch
index `z * 128 + x`; each later one is the gap to the one before, minus one, so the list rises and
repeats nothing. `mood` is 1 to 3, the char level the mesher already takes (thirds of 1 to 255,
`chunks.rs:238`, bits 0 and 1 of `with_mood`, `blocks.rs:842-851`). A patch's level is the largest `Char` among the
highest solid blocks of its 64 columns. A scorched patch of 40 x 40 blocks is 25 entries, about 50
bytes, against a 16 KiB grid.

`decode` accepts versions 1 and 2, refuses version 2 with a count of 0, a count past 16384, a step
that runs the index past 16383, a mood of 0 or above 3, and any byte after the last entry. It is
untrusted input (AGENTS.md, Conventions). The tile's depth does not matter: a coarse tile still carries
patches, and the client takes the largest level of the patches a ring cell covers.

**Protocol.** An old client refuses the whole version 2 tile (`octree.rs:605-608`) and logs it
(`receive.rs:764-776`), so it would see no far ground for that tile at all, not just the scorch. The
release ships server and clients together (block-catalogue.md section 9, "Protocol 15"). A changed
payload under the same number needs no bump of its own, and none is made: the witness already took
protocol 18, and the far version 2 tile rides under it. This note adds no message variant, so no bead
of it touches `wire.rs`.

**Server.** After `FarField::ensure` has built a tile from the blocks (`far.rs:469`), the layer is made from
the chunks' states (bead C7). A `Char` change, or a block edit, at a cell notes its patch; the next far tick
recomputes the patch and, if the level changed, bumps the tile's version as an edit does (`FarField::edit`,
`far.rs:733`; bead C8), so the tile is re-sent after the usual delay
(`REBUILD_EVERY`, 3 s). Char changes are rare, so the traffic is small. A remote tile (a neighbour's
ground, `far.rs:46-52`) has no states and no layer; a char change in its 32 m margin goes
over the neighbour link and shows once the rebuild brings it in (this is the same path as a block edit there).

**Client.** `ingest` keeps the layer with the tile (`crates/vox-world/src/client/far.rs:81`). Each ring
chunk's grid carries a table of char levels by column, made from the layer when it is filled
(`rings::fill`), and ring meshing passes a mood closure in place of `|_| 0` (`far_rings.rs:263`) that reads
it (bead C9). Mood is part of the mesher's merge key, so charred ring cells
do not merge with clean ones and only the charred cells cost extra faces. The ring's mesh
fingerprint (`cells_hash`, `far_rings.rs:159`) must include the mood, or a ring would not
remesh when only the char changed. The tile's version bump already marks the ring dirty through the far log
(`LOG_REACH`, `far_rings.rs:24`).

## Tests

Beads C1 to C9 each write their share of these; the bead names the tests.

- **Decay** (server, in `decay.rs`): the same seed, the same start and the same read schedule give
  identical `ChunkStates` after 2,000 ticks (the pattern of `reactions_600_ticks_...`,
  `reactions.rs`). A save and reopen in the middle is **not** claimed identical, unlike
  `reactions_restart_in_the_middle_...` (see the deterministic rolls above): that test asserts only
  that the sweep carries on, that every value falls or stays, and that none rises or goes below 0; a read after a
  gap of 1,000 ticks gives the same value as 1,000 reads of one tick; the beat count over
  any range equals a brute-force count; a burning anchor and an anchor with `Char` are skipped; a
  value reaches 0 and the state is gone, and a plant takes at most 16 state changes to do it; a block
  change at the anchor stops it; `--decay off` changes nothing.
- **Scorch and green** (server, in `sim.rs` and `reactions.rs`): a plant on grass that burns out leaves
  dirt with `Char` 255 and `PlantChar` 255; one put out by rain leaves the grass; a claimed plot's
  ground is not changed; a scorched cell with no grass beside it never turns, and one with grass beside it
  turns and loses its states; the patch greens from the edge; a dirt cell with no `Char` never turns;
  scorched dirt that rain saturates does not turn to mud (the guard on `dirt_turns_to_mud`);
  600 ticks with one seed are identical.
- **Table** (`reaction.rs`, `reactions.rs`): the shipped `data/reactions.json` parses with the new row;
  the salt is unique and at least 100.
- **Far format** (`octree.rs`): a tile with no char encodes byte for byte as before; a layer round
  trips; every refusal listed above is refused; random bytes never panic (the fuzz test there); a
  version 2 tile at every depth decodes.
- **Far server** (`far.rs`): a `Char` set on a block in a held tile changes the tile's version and
  its bytes; clearing it restores the version 1 bytes; a patch's level is the largest of its columns.
- **Client** (`far_rings.rs`): the mood closure returns the level for a ring cell at each level; a mood
  change alone changes the fingerprint; ring faces of charred and clean cells do not merge.
- **Pictures** (bead C10): `tools/dev/state_shots.sh` gets a scorched patch, near and seen from the far
  rings; they are judged by looking, as the 0.2 screenshots were. Greening takes minutes and is not shot.

## Beads

Each bead is one run of one writer (haiku), under 100k tokens of context, in the files it names. Line
ranges were read and checked against the code on the day this was written; a writer who finds one off
by a few lines uses `grep -n`, and one that is far off stops and says so. A bead ends with its
acceptance command, and no bead is closed before its review passes. `CHUNK` is 32 blocks
(`crates/vox-core/src/world.rs:8`), so an 8 x 8 patch of a far tile lies inside one chunk column.

**Order.** Within this page, three lanes can run at once, because no two of them change the same file:

```
lane A  C1 -> C2 -> C3 -> C5          (C5 only needs C1, but runs after it: both change reaction.rs)
lane B  C4
lane C  C6 -> C7 -> C8 (after C3: both change world.rs)    and    C6 -> C9
then    C4, C5, C8, C9 -> C10 -> C11 ;  C1 to C11 -> C12
```

**Order across the other 0.4.3 pages** ([health.md](health.md), [copy-paste.md](copy-paste.md),
[planet-edges.md](planet-edges.md)). The review of those pages found files that more than one page
changes. This page adds no wire variant, so it is not in the wire queue (health H3, then copy-paste P2,
then planet-edges E2a). The shared files, and what each bead here does about them:

- `bins/vox-server/src/sim.rs`: health H4 and C4 both change `Rules` and its struct literal. **H4 lands
  first, then C4.**
- `bins/vox-server/src/world.rs` and `lib.rs`: all the servers' pages queue here, one bead at a time.
  The review's order is: **C3, then copy-paste P3r and P3a to P3c, then health H5 to H9, H11 and H14, then C8,
  then planet-edges** (E1b to E6). Find each line by function name before a run, as the line numbers
  move.
- `docs/help/worlds.md`: health H16 lands first, then C12.
- Far tiles and `octree.rs`: only this page changes them (C6 to C9), so nothing waits on another page.

**Witness.** No witness script can burn a block or set a state: a witness may only move, look, cross
and take pictures (docs/design/witness.md section 5). So no bead has a script of its own. After C9 the
lead runs `tools/dev/witness.sh tools/witness/smoke.witness` (needs a display and a GPU; it prints
`exit 0` when the far rings and the portal walk still work). The pictures are bead C10's.

### C1. Decay rules (pure functions)

Depends on: nothing.
- Read: `bins/vox-server/src/sim.rs:58-77` (`mix`, `roll`); `bins/vox-server/src/snow.rs:66-76`
  (`successes`, why a per-tick roll cannot be slower than 1 in 256); `bins/vox-server/src/wet.rs:1-20`
  (the module doc's style); `bins/vox-server/src/lib.rs:44-56` (the `mod` list);
  `crates/vox-core/src/reaction.rs:20-25` (the comment above `MIN_SALT`).
- Change: new `bins/vox-server/src/decay.rs`; `bins/vox-server/src/lib.rs` (add `mod decay;` after
  `mod wet;`); `crates/vox-core/src/reaction.rs` (the comment only).
- Do:
  1. `decay.rs` starts with a `//!` doc: what the sweep is for (a burnt plant's `PlantChar` counts down
     to 0, and the value itself is the clock) and that every roll is `sim::roll`, so no clock, no RNG,
     no float.
  2. Constants, each with a comment saying why: `PERIOD: u64 = 256`, `REGROW_CHANCE: u8 = 128`,
     `STEP: u16 = 16`, `SALT_PHASE: u8 = 60`, `SALT_REGROW: u8 = 61`.
  3. `pub fn phase(seed: u32, cell: Cell) -> u64`: `roll(seed, 0, cell, SALT_PHASE)` as a `u64`.
  4. `pub fn passes(seed: u32, cell: Cell, tick: u64, gap: u64) -> u64`: the number of ticks `t` in
     `(tick - gap, tick]` with `t % PERIOD == phase(seed, cell)` and
     `roll(seed, t, cell, SALT_REGROW) < REGROW_CHANCE`, counting at most 16. Find the first beat with
     integer arithmetic (`start = tick.saturating_sub(gap) + 1`, then
     `start + (phase + PERIOD - start % PERIOD) % PERIOD`) and step by `PERIOD`: at most
     `gap / 256 + 1` rolls, so a long gap costs what a short one does.
  5. `pub fn next_value(seed, cell, tick, gap, value: u16) -> u16`:
     `value.saturating_sub(STEP * passes(..) as u16)`. At most 16 passes, so the product is at most 256
     and fits a `u16`.
  6. In `reaction.rs` add "`decay.rs` with 60 and 61" to the list of salts under 100 in the comment
     above `MIN_SALT`.
  7. Tests (`decay_` prefix): every counted beat has `t % 256 == phase`, and `passes` equals a
     tick-by-tick count (capped at 16) over 5,000 ticks for a few cells and gaps; `next_value` over a
     gap of 1,000 ticks equals 1,000 reads of one tick each, from 255; `next_value` never gives more than
     it was given; 16 passes take 255 to 0; 0 stays 0.
- Do not: touch the sweep, the world or the flags (C2 and C3).
- Acceptance: `cargo test -p vox-server decay` -> the tests pass; `cargo check -p vox-core -p vox-server`
  -> clean.

### C2. The decay sweep

Depends on: C1.
- Read: `bins/vox-server/src/snow.rs:120-176` (`ChunkRotation::reads`) and `:286-300` (`states_at`);
  `bins/vox-server/src/wet.rs:66-110` (`WetSweep`, the shape to copy); `bins/vox-server/src/decay.rs`
  (C1); `crates/vox-core/src/state.rs:10-30` (`Kind`) and `:85-130` (`ChunkStates::set`, 0 removes);
  `crates/vox-core/src/world.rs:380-470` (`World::get`, `state`, `set_state`, `states`).
- Change: `bins/vox-server/src/decay.rs`.
- Do:
  1. `#[derive(Debug, Default)] pub struct DecaySweep { rot: ChunkRotation }`, with `new()`.
  2. `pub fn step(&mut self, world: &World, tick: u64, seed: u32) -> Vec<(Cell, u16)>`. For each
     `(key, gap)` of `self.rot.reads(world, tick)`: `let mut cells: Vec<Cell> = states_at(world, key,
     Kind::PlantChar).into_iter().collect(); cells.sort();` (a `HashSet` has no fixed order, and the output
     must not depend on it). Skip a cell whose block is air, whose `Kind::Burning` is above 0 (its plant is
     burning again) or whose `Kind::Char` is above 0 (scorched ground waits for grass, decision 3). Else
     `new = next_value(seed, cell, tick, gap, stored)`, and push `(cell, new)` when it differs. A new value
     of 0 means "remove the state".
  3. Comments say why for each skip, and that a block change at the anchor already cleared its states
     (`World::set`), so the sweep has nothing to stop.
  4. Tests (`decay_` prefix), on a `World::new(Bounds::default(), 10)` with a stone anchor and
     `PlantChar` 255, applying each tick's changes with `World::set_state`:
     the same seed, start and read schedule give identical `ChunkStates::encode` bytes after 2,000 ticks
     (20 anchors in two chunks); a sweep replaced by `DecaySweep::new()` at tick 1,000 carries on: no value
     ever rises or goes below 0 and some fall after the swap (this is **not** claimed identical to the
     straight run); a burning anchor and an anchor with `Char` are left alone; a value reaches 0, the
     state is gone from `world.states(key)`, and it took at most 16 state changes; `world.set(anchor, other)`
     clears the states and the sweep then returns no change for it.
- Do not: wire it into the world (C3).
- Acceptance: `cargo test -p vox-server decay` -> pass; `cargo clippy -p vox-server` -> no new warning.

### C3. The `--decay` flag and the world's tick

Depends on: C2. Also in the `world.rs` and `lib.rs` queue shared with the other 0.4.3 pages (see
"Order across the other 0.4.3 pages"): run it alone, not beside another bead that changes them.
- Read: `bins/vox-server/src/lib.rs:245-250` (the `wet` field), `:328-332` (its default) and `:1055-1062`
  (the sweep's fields); `bins/vox-server/src/flags.rs:17-21`, `:158-166` and `:336-347` (docs, the `--wet`
  arm, its test); `bins/vox-server/src/main.rs:3-8` and `:28-33`; `bins/vox-server/src/world.rs:1172-1184`
  (the fields' start values), `:2790-2802` (`set_cell_state`), `:2808-2860` (`sim_step`, `sim_run`) and
  `:3068-3100` (`wet_one`, the pattern); `bins/vox-server/src/reactions.rs:370-410` (a test's `db` and
  `open`).
- Change: `bins/vox-server/src/lib.rs`, `flags.rs`, `main.rs`, `world.rs`, `decay.rs` (one test).
- Do:
  1. `lib.rs`: `pub decay: bool` in `Config` after `wet` (a doc comment saying what off does: a burnt
     plant stays charred), `decay: true` in `Config::new`, and a `decay: decay::DecaySweep` field with a
     comment after the wet fields.
  2. `flags.rs`: a `--decay off|on` arm like `--wet`'s, an error text `--decay takes off or on, not ...`, the
     module doc's list, and the test (default on, `off`, `on`, and `x --decay maybe` among the bad ones).
     `vox-host` takes the flag through `vox_server::flags` and needs no change.
  3. `main.rs`: `[--decay off|on]` in the usage line and one sentence beside the `--wet` one.
  4. `world.rs`: start the field with `decay::DecaySweep::new()`; add `&& !self.cfg.decay` to the guard in
     `sim_step`; in `sim_run` call `self.decay_one(tick)` after `wet_one` when `self.cfg.decay`; add
     `fn decay_one(&mut self, tick: u64)`: `self.decay.step(&self.world, tick, self.sim_seed)`, then
     `self.set_cell_state(cell, Kind::PlantChar, value)` for each change (it queues the `State` message and
     the save, and a value of 0 removes the state). Say in `sim_step`'s doc that decay runs on every tick,
     with or without weather.
  5. One test in `decay.rs` (`decay_` prefix; copy `db` and `open` from `reactions.rs`): a world with a
     stone anchor and `PlantChar` 32 (two passes) loses the state within `sim_run(20_000)`; the same with
     `cfg.decay = false` keeps 32.
- Do not: change fire, snow or wet.
- Acceptance: `cargo test -p vox-server decay` and `cargo test -p vox-server flags` -> pass;
  `cargo check -p vox-host` -> clean.

### C4. The scorch

Depends on: nothing on this page. Health H4 also changes `Rules` and its struct literal in `sim.rs`, so
C4 runs **after H4**; re-read `Rules` and the literal at the end of `from_palette_with` before editing.
- Read: `bins/vox-server/src/sim.rs:140-165` (`Rules`), `:178-241` (`from_palette_with`, where
  `fire_block` is set), `:346-362` (`Change`), `:515-545` (`Fire::step`'s doc and signature), `:590-606`
  (burnouts) and `:640-660` (rain); `:915-945` (`apply`, the tests' copy of what the world does) and
  `:1708-1770` (`Fake`, `tick_plants`, `ground`), `:1820-1870` (the burnout and rain tests);
  `bins/vox-server/src/world.rs:2995-3045` (how `sim_one` applies `Block`, `Char` and `PlantChar`, in
  order).
- Change: `bins/vox-server/src/sim.rs`.
- Do:
  1. `Rules` gets `pub grass_block: u16` and `pub dirt_block: u16` beside `fire_block` (0 when the palette
     has none), set in `from_palette_with` by name (`"grass"`, `"dirt"`) as `fire_block` is, and in the
     struct literal at its end.
  2. In `Fire::step`, burnouts of plants (the loop that pushes `Clear` and `PlantChar` 255): when
     `scorches(world, rules, may_burn, anchor, account)`, push `Clear`, then `Block { cell: anchor, block:
     rules.dirt_block }`, then `Char { cell: anchor, value: 255 }`, then `PlantChar { cell: anchor, value:
     255 }`; else the two changes as today. The order matters: a block change clears the cell's states.
     `scorches` is true when both ids are non-zero, `world.get(anchor) == rules.grass_block` and
     `may_burn(anchor, account)`; the account is `self.plants.get(&anchor).copied().flatten()`, as the
     spread code below takes it. A plant that rain put out (`PlantChar` 128) is not scorched.
  3. Update the doc comments of `Fire::step` and `Change::PlantChar` (one sentence each).
  4. Tests (`scorch_` prefix; `ground` puts stone at the anchor, so these set `id("grass")` themselves):
     a plant on grass that burns out leaves `dirt`, `Char` 255, `PlantChar` 255 and no `Burning`; one that
     rain puts out keeps the grass and has `PlantChar` 128; a `may_burn` that refuses the anchor (a claimed
     plot, after the plant was lit with `allow`) leaves the grass and still sets `PlantChar` 255; a plant on
     `sand` or `stone` is not scorched; the existing tests still pass.
- Do not: change `data/reactions.json` (C5), the world's apply code or the plants' flora (known effect in
  "Checked against the code": meadow plants vanish when their ground is scorched).
- Acceptance: `cargo test -p vox-server scorch` and `cargo test -p vox-server sim` -> pass;
  `cargo clippy -p vox-server` -> no new warning.

### C5. The green row and the mud guard

Depends on: C1 (same file, `reaction.rs`).
- Read: `data/reactions.json` (all, 50 lines); `crates/vox-core/src/reaction.rs:20-25`, `:130-170` (`Row`
  and its file form) and `:415-440`, `:548-562` (the tests' `names`, `tags`, `parse`, and the
  `min 0` test); `bins/vox-server/src/reactions.rs:370-425` (`db`, `open`, `id`, `place`), `:450-465` (`wet`,
  `rain`), `:560-575` (a claimed-plot test) and `:735-760` (the 600-tick test).
- Change: `data/reactions.json`, `crates/vox-core/src/reaction.rs` (tests only), `bins/vox-server/src/reactions.rs`
  (tests only).
- Do:
  1. In `data/reactions.json`, `dirt_turns_to_mud`'s `when` becomes
     `{ "block": "dirt", "state": "char", "min": 0, "max": 0 }` (dirt with no char; `min 0, max 0` reads a
     missing state as 0, and `Table::parse` allows it because the `when` also names a block).
  2. Append the row of decision 3 as written there, salt 111, `chance` 1: `scorched_dirt_greens`, `when`
     dirt with `char` at least 1, `near` `ten` `grass` count 1, `then` `set_block` `grass`.
  3. `reaction.rs` test `reaction_charred_dirt_is_not_dry_dirt`: a `when` of dirt with `char` 0 to 0
     matches dirt with no `Char`, and does not match dirt with `Char` 1 or 255.
  4. `reactions.rs` tests (`reactions_` prefix), each on the real table: scorched dirt (`Char` 255 and
     `PlantChar` 255) with grass beside it becomes `grass` and loses both states within 4,000 ticks; with no
     grass beside it, and for dirt with no `Char` beside grass, nothing turns in 4,000 ticks; a row of three
     scorched cells with grass at one end turns in order, nearest first (note the tick each first reads as
     grass, up to 12,000 ticks); scorched dirt saturated by rain (`wet` 10, `rain()`, as
     `reactions_saturated_dirt_top_turns_to_mud_and_keeps_its_wet`) stays dirt after 400 ticks; a claimed
     plot (`s.plots`) keeps its scorched dirt; two worlds of one seed hold identical blocks and states after
     600 ticks (as `reactions_600_ticks_same_seed_give_the_same_states_and_blocks`).
  5. The shipped table is parsed by every `open` in these tests, and `Table::parse` refuses a repeated salt
     or one under 100, so a bad new row fails them all.
- Do not: touch `sim.rs`, or the other rows.
- Acceptance: `cargo test -p vox-core reaction` and `cargo test -p vox-server reactions` -> pass;
  `python3 -c "import json; json.load(open('data/reactions.json'))"` -> no output.

### C6. The far layer's type and wire form 2

Depends on: nothing.
- Read: `crates/vox-core/src/octree.rs:1-30` (consts), `:160-175` (`Tile`), `:232-250` (`Tile::new`),
  `:530-612` (`encode`, the start of `decode`), `:715-730` (the end of `decode`), `:840-870` and
  `:1181-1230` (the tests' `classes`, `world`, `hill_world`, `check_round_trip`, the round-trip tests),
  `:1265-1410` (`chain`, `refused`, the refusal and fuzz tests); `crates/vox-core/src/world.rs` for
  `read_varint` and `varint` (`grep -n "fn read_varint\|fn varint"`); `docs/design/far-field-octree.md:82-110`;
  this page, "Decisions", section 4.
- Change: `crates/vox-core/src/octree.rs`, `docs/design/far-field-octree.md` (a "Mood layer" section after
  "Wire form").
- Do:
  1. Constants `PATCH_BLOCKS: i32 = 8`, `PATCHES_PER_SIDE: i32 = 128`, `MAX_PATCHES: usize = 16_384`.
  2. `#[derive(Clone, Debug, Default, PartialEq, Eq)] pub struct MoodLayer { patches: Vec<(u16, u8)> }`:
     entries sorted by patch index, each level 1 to 3. Methods: `is_empty`, `len`, `get(patch) -> u8` (0
     when absent), `set(patch, level) -> bool` (0 removes; true when it changed anything; a level above 3 is
     3), `iter()`, `patch_of(local_x, local_z) -> u16` for block offsets in the tile
     (`(z / 8) * 128 + x / 8`), and `level_of_char(value: u16) -> u8`: thirds of 1 to 255, as
     `crates/vox-world/src/client/chunks.rs:236` (`char_mood`) reads them (0 for 0, 1 to 85 is 1, 86 to 170
     is 2, above is 3).
  3. `Tile` gets a `mood: MoodLayer` field (empty in `new` and in both returns of `decode`), `mood()` and
     `mood_mut()`.
  4. `encode`: a tile with an empty layer, or no root, is written exactly as today. Otherwise the first byte
     is 2, and after the last level come `varint count` and, per entry, `varint step` (the first is the
     patch index, each later one the gap to the one before minus 1) and `u8 level`.
  5. `decode` accepts versions 1 and 2. For version 2 it reads the layer after the last level and refuses:
     a tile with no nodes, a count of 0 or above `MAX_PATCHES`, an index past 16,383, a level of 0 or above
     3, and any byte after the last entry (version 1 keeps refusing trailing bytes too). Checked
     arithmetic throughout; allocate only after the count is checked.
  6. Tests: a tile with no layer encodes byte for byte as before (the old tests stay unchanged, and one new
     test pins the first byte at 1); a layer round-trips through `encode` and `decode` at every depth 1 to 9
     on `hill_world`; each refusal above is refused (build the bytes by hand from a good version 2 tile);
     every prefix of a version 2 tile is refused; random bytes and mutated version 2 tiles never panic (copy
     the loops of the two fuzz tests); `level_of_char` at 0, 1, 85, 86, 170, 171, 255 and 300.
  7. The doc section: the layer's bytes, the patch, the refusals, and that a tile with no char is version 1.
- Do not: touch `wire.rs` (no new message, no bump), `tree64.rs` or the server and client.
- Acceptance: `cargo test -p vox-core octree` -> pass, the old tests unchanged; `cargo check --workspace`
  -> clean; `tools/dev/check_links.sh` -> all links ok.

### C7. The server builds the layer for a tile

Depends on: C6.
- Read: `bins/vox-server/src/far.rs:375-430` (`Held`, `FarField`), `:464-520` (`ensure`, `insert`),
  `:700-760` (`drop_held`, `edit`), `:1069-1076` (`fit`) and the tests' helpers (`grep -n "fn ys\|fn flat_world\|fn build"`,
  near `:1085-1140`); `bins/vox-server/src/sim.rs:826-850` (a column scan that skips empty chunks);
  `bins/vox-server/src/snow.rs:286-300` (how a state's index becomes a cell: x fastest, then z, then y);
  `crates/vox-core/src/octree.rs` (`MoodLayer`, from C6).
- Change: `bins/vox-server/src/far.rs`.
- Do:
  1. `pub fn patch_level(world: &World, key: TileKey, patch: u16, chunk_y: RangeInclusive<i32>, classes:
     &Classes) -> u8`. Its 64 columns are the patch's block columns in the tile. Return 0 at once unless
     some chunk of the patch's chunk column (inside the tile and `chunk_y`) lists a `Kind::Char` state in the
     patch's columns. Else for each column scan down from the top of the tile for the highest solid block
     (`classes.is_solid`; skip a chunk that is absent or empty, as `sim.rs:840-843` does), and take the
     largest `MoodLayer::level_of_char(world.state(cell, Kind::Char))`. Only the highest solid block of a
     column counts: a charred wall under a roof does not.
  2. `FarField::ensure` returns `bool`: true when it built the tile, false when it was held. The tests'
     calls ignore it.
  3. `pub fn build_mood(&mut self, key: TileKey, world: &World, chunk_y: RangeInclusive<i32>, classes:
     &Classes)`: for a held tree tile (not remote), make the layer from `world.state_chunks()` (the chunks
     inside the tile and `chunk_y`; each `Kind::Char` state gives its patch; each patch once, through
     `patch_level`) and store it. It does not bump the version: it is called on a tile nobody has been sent
     yet.
  4. Tests (`far_mood_` prefix; a world from the tests' helpers): a tile with a `Char` 200 on a top block
     is sent as version 2 (`bytes[0] == 2`) and decodes with level 3 at that patch; with a block built
     above the char the layer is empty and the bytes are version 1; two charred columns of one patch
     (`Char` 50 and 100) give level 2, the largest; a tile with no char gives exactly the bytes it gave
     before this bead.
- Do not: wire it into the world (C8), or build layers for remote tiles (`insert_remote`, `insert_built`).
- Acceptance: `cargo test -p vox-server far` -> pass; `cargo check -p vox-server` -> clean.

### C8. The server keeps the layer up to date

Depends on: C7, and C3 (both change `world.rs`: run one after the other). It is also in the `world.rs`
queue shared with the other 0.4.3 pages (see "Order across the other 0.4.3 pages"): run it alone.
- Read: `bins/vox-server/src/far.rs:375-430`, `:700-760` (`drop_held`, `edit`, `clear`) and `:931-945`
  (`needs`, to see that `changed_at` paces a re-send); `bins/vox-server/src/world.rs:2790-2802`
  (`set_cell_state`), `:3738-3790` (`stream_far`, the `ensure` call at 3782) and the six `self.far.edit(`
  lines (`grep -n "far.edit" bins/vox-server/src/world.rs`).
- Change: `bins/vox-server/src/far.rs`, `bins/vox-server/src/world.rs`.
- Do:
  1. `FarField` gets `mood_dirty: HashSet<(TileKey, u16)>` (tile and patch). `pub fn note_mood(&mut self,
     cell: Cell)` inserts the cell's tile and patch when the tile is held and not remote. `edit` calls it
     (after its remote check): every block edit can clear a `Char`, or cover or uncover a charred top.
     `drop_held` and `clear` forget the notes of the tile or of all.
  2. `pub fn flush_mood(&mut self, world: &World, chunk_y: RangeInclusive<i32>, classes: &Classes,
     now_secs: f64)`: take the notes; for each, `patch_level`; `MoodLayer::set` on the tile's layer; for
     each tile whose layer changed, bump the version, set `changed_at` and clear `wire`, exactly as `edit`
     does for a block, so the tile is sent again after `REBUILD_EVERY`.
  3. `world.rs`: in `set_cell_state`, after the state is set, `if kind == Kind::Char { self.far.note_mood(c); }`;
     in `stream_far`, after `chunk_y` is taken, `self.far.flush_mood(&self.world, chunk_y.clone(),
     &self.cfg.far_classes, now)` (check that `now` is the clock `take_paced` and `edit`'s `now_secs` use, and
     say what you found); and at the `ensure` call, `if self.far.ensure(..) { self.far.build_mood(key,
     &self.world, chunk_y.clone(), &self.cfg.far_classes); }`.
  4. Tests in `far.rs` (`far_mood_` prefix): a `Char` set on a block in a held tile, then `note_mood` and
     `flush_mood`, changes the tile's version and its bytes; clearing it (and flushing) restores the version
     1 bytes of before; a block edit that removes the char block (through `edit`) drops the level; a note
     for a tile that is not held is ignored; no note means `flush_mood` changes nothing.
- Do not: send anything new on the wire, or add a message.
- Acceptance: `cargo test -p vox-server far` -> pass; `cargo check --workspace` -> clean;
  `cargo clippy -p vox-server` -> no new warning.

### C9. The client draws the layer's mood on the far rings

Depends on: C6.
- Read: `crates/vox-world/src/client/rings.rs:190-275` (`RingGrid`, `fill`) and `:360-385` (`any_tile`);
  `crates/vox-world/src/client/far_rings.rs:8-30`, `:155-166` (`cells_hash`), `:245-270` (`spawn_ring`),
  `:545-560` (`grid_with`) and `:748-810` (the fingerprint test and `far_a_ring_stone_is_one_scaled_cell_in_metres`);
  `crates/vox-world/src/blocks.rs:1285-1300` (what the mesher does with the mood) and `:1360-1366` (the merge key);
  `crates/vox-world/src/client/far.rs:126-140` (`FarStore::tiles`, `get`); `crates/vox-core/src/octree.rs`
  (`MoodLayer`, from C6).
- Change: `crates/vox-world/src/client/rings.rs`, `crates/vox-world/src/client/far_rings.rs`.
- Do:
  1. `RingGrid` gets `pub mood: Vec<u8>`: the char level (0 to 3) of each ring-cell column of the chunk,
     index `z * 32 + x` (the cell's place in the chunk), or empty when no layer entry touches the chunk.
     Both places that build a `RingGrid` set it (`fill`, and `grid_with` in the tests).
  2. `rings::fill` ends with `grid.mood = mood_columns(key, store)`. `mood_columns` walks the tiles the
     chunk overlaps (`any_tile`), and for each `(patch, level)` of a tile's `mood().iter()` finds the patch's
     8 x 8 block box (tile origin plus `(patch % 128) * 8` and `(patch / 128) * 8`), skips it unless it
     overlaps the chunk's box, and raises the level of every ring cell column (cells are `1 << level` blocks)
     it covers to the larger. The work is the layer's entries, not the grid's cells.
  3. `cells_hash` hashes `grid.mood` as well as `grid.cells`: without it a ring would not remesh when only
     the char changed (the tile's version bump already marks the ring dirty).
  4. `spawn_ring` passes a mood closure in place of `|_| 0` (`far_rings.rs:263`): a small `pub fn
     mood_at(grid: &RingGrid, key: RingKey, p: IVec3) -> u8` that turns the absolute ring cell `p` into
     the chunk's column (as `grid_block` does) and returns 0 outside it or when `grid.mood` is empty.
     The level is by column, but section 4 says a patch's level comes from the highest solid blocks only,
     so `mood_at` returns it only for a cell that is solid and has no solid cell above it in the grid (the
     test the mesher uses for the sky-exposed bit, `blocks.rs:1155-1161`; find the grid lookup it uses and
     say which in the report). A cliff side or a lower cell in the column stays clean. At the top row of
     the grid the cell above lies in another chunk and is read as empty, which can tint a covered cell: say
     so in a comment.
  5. Tests (`far_` prefix): `mood_at` returns each of 1, 2 and 3 for a cell in a charred column and 0 beside
     it; two grids that differ only in `mood` have different `cells_hash`; a `fill` over a `FarStore` holding
     a version 2 tile (encode a `Tile` with `mood_mut().set(..)`, `ingest` the bytes) gives the level for the
     cells over the patch and an empty `mood` elsewhere, at level 1 and at level 3; with `mesh_cells`
     (as `far_a_ring_stone_is_one_scaled_cell_in_metres`), two neighbouring stone cells of different mood
     draw two top faces and of equal mood one; in a column with a charred patch level 3, the top solid
     cell gets 3 and a solid cell below it, with another solid cell above, gets 0.
- Do not: change `far.rs` (the store keeps the layer with the tile), the shaders, or the near chunks.
- Acceptance: `cargo test -p vox-world far` -> pass; `cargo check -p vox-client --target wasm32-unknown-unknown`
  -> clean. Then the lead runs `tools/dev/witness.sh tools/witness/smoke.witness` -> `exit 0`.

### C10. The pictures

Depends on: C3, C4, C5, C8, C9.
- Read: `tools/dev/state_shots.sh:1-125` (the scenes' list and the shot specs), `:195-250` (the states each
  scene writes), `:253-300` (the level copy), `:306-366` (`run_scene`); `docs/design/block-state.md` section
  5 for the look of char.
- Change: `tools/dev/state_shots.sh`.
- Do:
  1. A scene `scorched`: a 5 x 5 patch of dirt (laid into the scene's level copy, as `icicles` lays its
     shelf) with `Char` 255 beside the grass at x 6 to 10, z -5 to -1, looked at from the burnt scene's
     camera.
  2. A scene `far_burnt`: the same patch, with the camera far enough off that the patch lies in the far
     rings (level 1 draws outside the full-detail sphere, `rings.rs`, `drawn_by`). Find the view radius the
     client uses in the script and choose the camera from it; if the radius cannot be made small enough in
     the yard, say so in the report instead of guessing.
  3. Update the header comment's list of scenes.
- Do not: add pictures to `docs/screenshots/` (`tools/dev/screenshots.sh` makes those).
- Acceptance: `bash -n tools/dev/state_shots.sh` -> no output. The lead then runs
  `tools/dev/state_shots.sh ~/.cache/voxtmp/shots scorched far_burnt` (a GPU) and looks at the two pictures.

### C11. Ground snow on the far rings (a check, no code)

Depends on: C9 and C10. Run by the lead or the owner on a machine with a GPU.
- Read: `tools/dev/state_shots.sh` (the `snow` scene); this page, section 4's table.
- Change: this page only.
- Do: take the `snow` scene with a camera whose far rings show the ground, look, and write here whether
  ground snow shows on the far rings (the sky-exposed bit, `blocks.rs:1292-1298`, and the per-column
  weather field decide it), and where.
- Acceptance: `tools/dev/check_links.sh` -> all links ok.
- Result (checked on DISPLAY :0, AMD Radeon 890M, RADV; binaries from the current tree, cargo found them up to date):
  - Took the `snow` scene's weather, seed and time, with the camera moved to `goto:-30:9:-8`, `look:-90:-20`
    (the scene itself looks at a close patch, so it shows no far ground). Both were run through the
    `SHOTS` override (`tools/dev/state_shots.sh` has no `snow_far` or `snow_full` scene; the override
    replaces the list, one `name|seed|weather|prestep|after|commands` line per shot):
    `SHOTS='snow_far|none|snow|1800|8|time:12;fly;goto:-30:9:-8;camera:first;look:-90:-20' VOX_FAR_VIEW_M=16 tools/dev/state_shots.sh ~/.cache/voxtmp/shots snow_far`
    and the same with `snow_full|...` and no `VOX_FAR_VIEW_M` (the script sets that variable itself only for
    `far_burnt`, so for `snow_far` it must come from the environment, as shown). `snow_far` ran with
    `VOX_FAR_VIEW_M=16`, so the ground outside the 16 m full-detail sphere is drawn by the rings. `snow_full`
    is the control: the same view with the desktop's 128 m radius, so the same ground is full detail. The
    pictures went to `~/.cache/voxtmp/shots`, not `/tmp`. Both pictures show the same white snow on the ground
    and on the tops of the blocks, the same tint; the sides of blocks stay dark.
  - **Ground snow shows on the far rings.** The top faces of the ring cells go white like the near ones.
    Where: on every ring top open to the sky (`block.wesl:396`, the blue sky bit from `blocks.rs:1297`), at
    any distance, whenever the camera's column has snow cover.
  - **The cover is one number for the whole view, not a per-column field, on the client.** The shader's
    `snow` uniform is set from `w.air()` at the camera (`outdoors.rs:2099`; `WorldClient::air` at
    `crates/vox-world/src/client/mod.rs:1560`; its `snow` field is `crates/vox-core/src/weather.rs:569`, the
    column nearest the camera). The far rings use the same material (`blocks.world_solid`, `outdoors.rs:2101-2111`).
    So a far top gets the camera's cover, not the cover of its own column. The server's per-column field
    is not sent to the client, and far tiles carry no snow (section 4). This is the same for the near
    chunks; it is not new.
  - **Reach limit, from reading the code (not seen in a picture):** a ring's sky test sees only its own
    chunk. `rings.rs:204-206` (the doc of `fill`): the grid holds the chunk's own drawn cells and a border that
    is 0, and `far_rings.rs:181-190` (`grid_block`) reads 0 outside the grid. A top under a roof in the chunk above is therefore read as open to
    the sky and goes white on the ring, where the near mesher (which reads neighbour chunks) would leave
    it dark. No picture or test covers this case; a fix would need the chunk above's solids in the grid.
  - Notes: the client's first "Can't reach the world" is its retry; it connects after that.

### C12. Docs and the release step

Depends on: C1 to C11, and health H16 (both change `docs/help/worlds.md`: H16 first).
- Read: `docs/design/block-state.md:255-275` (section 6) and sections 2 and 4 (`grep -n "^## " docs/design/block-state.md`);
  `docs/releases/0.2.0.md:110-120`; `docs/vox/README.md:20-30`; `docs/help/worlds.md:80-92`; `README.md:44-52`;
  this page's "Decisions taken for 0.4.3".
- Change: `docs/design/block-state.md` (replace the "Cut or deferred from 0.2" line, and add the rules for
  decay, the scorch, the green row and the far layer to sections 4 and 6), `docs/vox/README.md` (the
  `--decay off|on` flag beside `--wet`), `docs/help/worlds.md` (what a player sees: burnt plants come back,
  scorched ground greens from its edge in; wood stays charred), `README.md` (the fire sentence only).
- Do:
  1. Every number and name comes from the beads' code, not from memory: `PERIOD`, `REGROW_CHANCE`, `STEP`,
     the green row's `chance`, the flag.
  2. Say in `docs/help/worlds.md` that in a meadow or savanna a burnt plant disappears with its ground and
     returns with the grass, and that in a forest, swamp or jungle its charred stub stays until then.
  3. Do not edit `docs/releases/0.2.0.md` (history). Do not write the 0.4.3 release notes (the lead does).
  4. End the report with the owner's step: `data/reactions.json` changed, so the official `vox` signed pack
     (`data/packs/vox.signed`) needs building and signing again (signed-packs.md, R6.2).
- Acceptance: `tools/dev/check_links.sh` -> all links ok.

## Questions for the owner

Questions 1 to 5 are answered, by taking each recommendation, in "Decisions taken for 0.4.3".
Question 6 had no recommendation: the lead's answer (not built now) is decision 6, and it waits for
the owner to confirm. They are kept as asked.

1. Should charred **wood** fade too? Recommendation: no, ruins stay. If yes, the sweep takes
   `Char` as it takes `PlantChar`, and a log would look fresh again with no block change.
2. Is a tree that **pops back whole** acceptable, or should it grow in stages? Recommendation: pop
   first; stages later, as a client-only look.
3. How long should a burnt plant take? There are two timings: a plant on grass that burns out is
   scorched and comes back with its ground, about 2 minutes once a grass neighbour exists (about
   20 for a patch 10 blocks across); a plant on sand or bare dirt, or one rain put out, takes the
   sweep's 68 minutes (34 when rain put it out). The sweep's pace is three constants, and the green
   row's is its `chance`. Note that a world that sleeps (`--idle-stop` in `vox-host`) or lags past 4
   ticks does not count that time (`world.rs:243`, `:262`), so regrowth runs on time the world is awake.
4. Does fire **scorch grass to dirt**? Recommendation: yes, because it gives regrowth something to
   repair. If no, grass regrowth is only the plant coming back and phase 2 shrinks to nothing.
5. Is the shared 0.5 protocol bump (to 18) the place for the far version 2 tile? Recommendation: yes,
   as a payload change under that number. The lead decides.
6. Does a **far wet** look need its own bead (client-side, from the weather)? It is the likelier
   visible seam after rain than char is.

