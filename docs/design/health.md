# Design: health and damage (0.5.0)

See also: [combat.md](combat.md) for abilities, hits and agents' health.

- **Status:** built (0.5.0). The owner's answers are under "Decisions taken for 0.5.0"; the work
  was split into the beads below.
- **Builds on:** [controls-and-hud.md](controls-and-hud.md) ("Inventory and health: who decides",
  phase 5), [block-state.md](block-state.md) (fire),
  [ADR 0008](../decisions/0008-the-planet-and-limbo.md) (Limbo and respawning),
  [planet.md](planet.md) ("Limbo"), [scripting.md](scripting.md) (script actions)
- **Bead:** vox-5b3.9

## What it is for

Today nobody can be hurt. `controls-and-hud.md:25` says there is no health and no damage, and
`planet.md:315` and ADR 0008 (line 102) say "no damage to players until health exists". ADR 0008
decision 14 already names death as a way to Limbo "once health exists"
(`docs/decisions/0008-the-planet-and-limbo.md:126-127`). This note settles where health lives, what
hurts you, what death does, what you see, and what goes on the wire. It does not add inventories,
respawn points or damage between players.

## a. Where health lives

**Decision:** health is a number of half-hearts, held by the world server for each connected
player, and kept nowhere else.

- The unit and the size come from `controls-and-hud.md:171` and `:192`: ten hearts in half-heart
  steps, so a player has 0 to 20.
- It sits on the server's per-player record (`struct Player`, `bins/vox-server/src/lib.rs:743`),
  next to `moves` and `fell`, which already exist for the same kind of reason. It is not in the
  world's SQLite database, not in a snapshot and not in the zone format. The world's blocks are
  saved; a player's passing state is not.
- You join, and arrive through a doorway, at full health, unless you left that world alive less
  than a minute ago (**Leaving and coming back**, below).

**Why not saved:** `controls-and-hud.md:197-198` saves *inventories* with the world, but health
that survived a restart would leave players stuck at one half-heart with nothing to heal them but
time. Full health on arrival is also the cheap rule. The price is that a portal hop heals you.
That is an owner question (below).

**Leaving and coming back.** Since there is combat, a full join must not be a heal. When a
signed-in player leaves a world with damage on while alive (the link drops, a newer connection
replaces it, or they go through a doorway), the world keeps what they had for 60 s
(`KEPT_VITALS_S`): long enough for a dropped link, a restarted client or a step out and back.
A join by the same account in that time, a promoted watcher's too, gets it back and is told:

- health as it was. The time away is not made up (at most the one half-heart that was due);
- breath as it was;
- stamina and cooldowns as if they had stayed: they run on the world's clock, so stamina comes back
  while away and cooldowns run down ([combat.md](combat.md)). The swing's lock too, though the client
  is not told of that one.

Later, a join is full as before. The dead keep nothing: they come back the way a death sends
them, and a death makes their older resume tokens stale, so a dropped link is no way back to the
place they died. Guests (no account) and witnesses (no damage) are as before. It is in memory
only (at most 4,096 accounts), so a world that restarts has forgotten. A fall in progress is not
kept.

**Rejected:** storing health in the directory. It would make every hit a network call, and
`controls-and-hud.md:181-182` already says the server of the world decides.

## b. Worlds with no damage

**Decision:** a world setting turns damage on. It is **off by default**, so every existing world
stays as it is.

- The key is `"damage": true` in the world's Settings. A missing key, `false` or any other value
  means off. This copies how `"build": false` is read: a small function over the applied settings
  (`building_allowed`, `bins/vox-server/src/world.rs:8137`).
- A Limbo never takes damage, whatever its settings say. `is_limbo` is `world.rs:8157`.
- With damage off the server keeps no health for the player and sends no health message, so
  the client draws no hearts.

`controls-and-hud.md:184-187` plans a `creative` / `survival` mode that also gates the block
inventory, and says new worlds default to creative. This note does not build modes. When modes
land, `survival` can imply `"damage": true`; the setting stays readable by itself so health does
not wait on inventories.

## c. What hurts you

All damage is computed on the server from what it already knows: the poses it receives and the
blocks it holds. The numbers below are starting values, kept in one table in `vox-core` so a test
and a tuning change touch one place. Each is a proposal, not something measured.

| Source | Rule | Starting value |
| --- | --- | --- |
| Fire and heat | You stand on or beside a `Burning` block or plant anchor, or in the flame cell above one (state kind `Burning`, `block-state.md:74`); or you are in a block tagged `heat` (`fire` and `magma`, `data/blocks.json:23,26`), or stand on `magma`. | 1 half-heart each second you are in it |
| Falls | The drop from your highest point since you last stood on something to the place you land. | none up to 4 m, then 1 half-heart per metre |
| Scripts | A Luau action (section e). | what the script asks, 1 to 20 |
| Drowning | Breath runs out under water. **Optional, last phase.** | 1 half-heart each second at zero breath |

Notes on each:

- **Fire.** A state exists only on a non-air block (`block-state.md:90`), so a burning cell is
  never air. Fire on a grown plant is a `Burning` state on the plant's anchor, the ground
  block under its root (`sim.rs:772-783`; `block-state.md:88-89`), and the flames are drawn in the
  cell above. So the test is not "your
  feet are in a `Burning` cell". It is: you stand on a `Burning` block, or a `Burning` block is
  beside your feet or head, or your body box overlaps the flame cell above one. The box is the one
  of the player's size (`CHARACTER_HEIGHT`). `fire` blocks are inert hearths and only the
  `Burning` state spreads (`block-state.md:39-40`). A hearth still counts: it carries the `heat` tag. A cell in a `liquid`
  block (water, `data/blocks.json:20`) puts you out, so a burning cell under water does not hurt.
- **Lava.** There is no lava block. `magma` is a solid, glowing block tagged `heat`
  (`data/blocks.json:23`), so "lava" here means standing on or in magma. A real fluid lava would
  need its own bead.
- **Falls.** The server does not track a fall today. `moves::Moves` keeps a banked budget of
  distance, not a height (`crates/vox-core/src/moves.rs:72-79`). The new piece is a `fall_from`
  height on the player: it rises to the highest y seen while you are not supported, and is spent
  when a pose lands. "Supported" is its own floor test, not `edit::standing_room`
  (`crates/vox-core/src/edit.rs:247-262`): that function is a spawn check, and it also wants the
  character's height clear above the feet, so it would misjudge a player under a low ceiling or
  at a y such as 2.9999. The floor test asks only: is the cell under the feet (the cell of
  `y - epsilon`, with epsilon about a centimetre) a non-air, non-`liquid` block, with the feet no
  higher above that cell's floor than the block's shape allows? A partial shape (slab, stair,
  carpet, snow layer; `vox-core::shape`) counts as a floor at its own top, and where in doubt the
  test says "supported", because a false "not supported" is false damage and a false "supported"
  only forgives a fall. The server does not test solidity of grown plants either
  (`block-state.md:48-49`), and trunks are not blocks; the server already derives the plant
  cells for burning (`block-state.md:52-53`), so a trunk cell (`Part::Trunk`) also counts as a
  floor. Landing in a `liquid` cell costs nothing. I use *height*, not landing *speed*, because a world sets its own gravity and
  terminal speed (`moves::Falling`, `moves.rs:31-61`; the orbit world has gravity 9.81 and
  terminal 120, `data/worlds/orbit/world.ron:178-181`), and a height does not change with them.
- **Flight.** The controls have fly on and off (`controls-and-hud.md:54-55,67`) and the server
  cannot tell a flight from a fall: a flier who lands from 30 m would take fall damage by the
  rule above. **Decision:** flight is **off in a damage world** (edit mode keeps its flight: a lead decision, below). The client's body reads that
  from the world's settings, from the same `"damage"` key the server reads, as it already reads
  `"falling"` (`moves::Falling::from_settings`, `moves.rs:52`). A client that flies anyway is
  not hurt less: the height counts from the server's blocks and the poses, so a landing from the
  air still costs the drop. Worlds with damage off keep flight as today.
- **Falling out of the world is not damage.** A pose 64 blocks under the floor already sends you to
  Limbo, once per fall (`world.rs:5464-5474`). That stays.
- **Drowning** needs a breath value and a way to tell that your head is in water. The HUD plan
  already names a breath row (`controls-and-hud.md:173`). It is a separate step so it can be
  dropped.
- **Regeneration.** `controls-and-hud.md:171-172` says you regenerate slowly when not hurt
  recently. Starting value: 1 half-heart every 4 s, after 10 s with no damage.
- **Players do not hurt players.** Nothing here adds it.

## d. Death and respawn

**Decision:** at 0 you die once, and the server sends you the same way ADR 0008 already sends you
for a fall.

1. The server marks the player dead (a `dead` flag beside `fell`, so a second hit in the same
   tick cannot send you twice) and sends the health message with 0. The `Player` struct literal
   that builds a record on join (`world.rs:1860`) gets the new fields (`hp`, `fall_from`, `dead`)
   and every path that sends you on or back to the spawn clears `dead`.
2. Where the world has a Limbo (`self.cfg.limbo`), it calls `to_limbo`
   (`world.rs:1915`), the call the out-of-world fall uses (`world.rs:5474`). ADR 0008
   decisions 14 to 16 then apply unchanged: Limbo's Respawn button turns on after its wait (5 s by
   default) and you are sent on automatically after a longer one (60 s by default)
   (`respawn_of`, `world.rs:8164`).
3. Where the world has no Limbo, it does what `ToServer::Respawn` does there: starts the moves check
   at the spawn, sets `p.at` and sends `ToClient::Correct` (`world.rs:5376-5382`), and health goes
   back to full. That path also clears `dead`: today it does not know the flag, so without this
   a respawned player would stay dead and the next death would be ignored.
4. You come out of Limbo, and into any other world, at full health (a world you left alive less
   than a minute ago gives you back what you had: section a).

There is no penalty beyond the trip. There is no backpack to drop yet
(`controls-and-hud.md:195-196` plans one for survival inventories). Respawn points are still a
stub ([planet.md](planet.md) "Limbo", `planet.md:383-385`); this note does not change that.

**Moves and fall tracking restart together.** Every place that calls `moves.start` (a doorway, a
`Respawn`, a script's `vox.players.move`: `world.rs:1849`, `:5379`, `:11586`) must also clear
`fall_from`. A teleport is not a fall.

## e. Scripts

A script may hurt or heal a player. This adds two actions beside the existing ones
(`crates/vox-core/src/trigger.rs:264-283`):

- `Action::Damage { player: u32, half_hearts: u8 }`, host call `vox.players.damage(player, n)`.
- `Action::Heal { player: u32, half_hearts: u8 }`, host call `vox.players.heal(player, n)`.

They go through `check_action` like every other action (`trigger.rs:401`): the amount must be 1 to
20, there is a rate limit per call like `vox.players.move`'s "4 a call"
(`scripting.md:774`), and the player must be in the world. A world with `"damage"` off ignores both
(a script written for a damage world must not break a creative one). Only World and Account scripts
may use them, as for `vox.blocks.set`; a Pack's call is refused (decision 3 below). `scripting.md` and `data/scripting/vox.d.luau` need a line each when this lands.

## f. What you see

The hearts go in the pixel HUD, `crates/vox-world/src/hud.rs`. That file draws the hotbar at the
bottom centre (`HotbarRoot`, `hud.rs:50`, spawned in `spawn`, `hud.rs:157`, with the layout at
`:196-208`). The plan in `controls-and-hud.md:171-172` puts health above the hotbar on the left, ten
hearts in half-heart steps, flashing and shaking a little on damage.

- Drawn only when the world has sent a health message (section g). No message, no hearts.
- Two Material Symbols icons are in `crates/vox-world/src/icons.rs`: `health_cross` (`:91`) and
  `cardio_load` (`:92`). Proposal: a row of ten `health_cross` icons, each full, half or empty;
  `cardio_load` marks low health. **The cross is drawn green**: the medic's cross is green, a
  hard constraint (`AGENTS.md`, "Hard constraints"), and a red cross is not allowed. An empty
  slot is a dim outline of the same green. I have not checked how `cardio_load` looks, so the
  owner should confirm it before this is built. If neither reads well, a plain bar drawn in
  pixels is the fallback. The only heart-like symbol in the table is `monitor_heart` (`icons.rs:83`).
- A number ("14 / 20") is drawn as a visible label beside the hearts, because nothing may rely on
  colour alone (`controls-and-hud.md:219`). The repository has no accessibility tree to put it in (a
  lead decision, below).
- The flash and shake run when the number drops. A client that never sees a drop shows nothing; it
  cannot decide it was hurt.
- At 0 the screen goes to Limbo's white through the normal travel. No death screen.

## g. On the wire

One new message, sent only to the player it is about:

```rust
ToClient::Health { hp: u8, max: u8 }   // half-hearts; appended last
```

- Sent after the welcome when the world has damage on, then each time `hp` changes. It is not
  sent when damage is off, and a world that turns it on at a restart sends it on the next join.
- A change is one small message. At most one per player per tick (regeneration and fire are
  batched to the tick), so a burning crowd costs a few bytes each, not a stream.
- New `ToClient` variants are appended last so older messages keep their numbers (the "Added
  last" comments on the variants, last of all `Ghost` at `crates/vox-core/src/wire.rs:469-471`). The
  byte-pin test `old_variants_keep_their_first_byte` (`wire.rs:680-714`) gets one line.
- **No protocol bump.** `PROTOCOL` is already 18 (`wire.rs:56`, asserted at `wire.rs:841`): the
  witness took 18 when it added `ToClient::Ghost`, whose first byte is 26 (`wire.rs:714`), and
  its history comment (`wire.rs:53-55`) says the other 0.5 designs append to 18. So `Health` is
  appended after whatever variant is last when its bead runs (27 if it is the first to follow
  `Ghost`; the bead reads the pin list and takes the next free number) and nothing touches
  `PROTOCOL`. A server still refuses a client of another protocol (`world.rs:1808-1810`).
- **No client-to-server health message.** The client never says how hurt it is.

## h. Cheating

The server computes everything and the client only displays it.

- A modified client has no message to send that sets health. Its own copy of `hp` only changes
  what it draws.
- It cannot dodge a fall by landing slowly: the damage depends on the drop in height, not the
  time taken, and the moves check already limits how fast it may rise (`MAX_RISE`, `moves.rs:16`).
- It cannot fake a landing: "supported" is read from the server's blocks, not from a flag in the
  pose.
- It cannot fall *to* a landing with one pose in the sky and the next on the ground to hide the
  drop: the height is counted from the highest point to the landing, and the moves check pays for
  the fall out of its budget (`Moves::check`, `moves.rs:102`).
- Worlds started with `--trust-moves` (`bins/vox-server/src/flags.rs:67`) skip the moves check.
  Falls and fire still count there, because they read the pose's height and the blocks, not the
  check's result.
- Damage is not trusted from scripts beyond `check_action`'s limits (section e).

## i. Tests

- `vox-core` unit tests for the damage table: zero damage under 4 m, one half-heart a metre above,
  none into water, clamped at 0 and at 20, regeneration only after the quiet time, drowning's breath
  (if built).
- `vox-server` tests: a pose that drops 10 m into a floor hurts by the table; the same drop into
  water does not; a doorway or `vox.players.move` teleport does not count as a fall; standing in
  `magma` hurts and leaving stops it; a burning cell hurts; zero sends the player to Limbo once and
  `dead` stops a second send; a world with `"damage"` off sends no `Health` and ignores `Damage`;
  a script's `Damage` is refused above 20; a player on a slab or a trunk who steps down takes no
  fall damage; a respawn without Limbo clears `dead`.
- `vox-core` wire tests: `Health` round-trips, its first byte is pinned (its next free slot), and
  the older variants keep theirs. The shell bead owns the `PROTOCOL` assertion.
- `vox-world` test: the HUD row has the right full, half and empty icons for a given `hp`.

## Open questions for the owner (answered)

Answered for 0.5.0 in "Decisions taken for 0.5.0" below; the questions stay as they were asked.

1. **Does a portal hop heal you?** This note says yes (full health on arrival), which is simple
   but lets a player step through a doorway to heal. The alternative is to carry `hp` in the
   ticket the directory signs for a crossing (`vox-core::auth::Ticket`), which touches the
   directory and the ticket format.
2. **Fall numbers.** Is "none up to 4 m, then 1 half-heart per metre" right? At that rate 24 m
   kills a player at full health. Should low-gravity worlds (orbit: 9.81) be gentler, which
   needs a gravity factor, not just a height?
3. **Who may use `vox.players.damage`?** Every authority, or only World and Account, as for
   `vox.blocks.set`? A pack script that can hurt players is a different trust level from one that
   places blocks.
4. **Lava.** Is "magma hurts" enough for 0.5, or is a flowing lava fluid wanted (a separate bead
   in `vox-world::fluid` and the server)?
5. **The icon.** `health_cross` for hearts, or pixel hearts drawn like the hotbar? Confirm what
   `cardio_load` looks like.
6. **The setting.** Keep a stand-alone `"damage": true`, or wait for the `creative` / `survival`
   mode in `controls-and-hud.md:184` and read health from that alone?
7. **Penalty for dying** (an open question in `controls-and-hud.md:268`): none beyond the trip to
   Limbo, as written here, or a longer Limbo wait?

## Decisions taken for 0.5.0

The owner said to build every design as written and, for each open question, to take the position
this note proposes. In the order of the questions above:

1. **A portal hop heals.** Health is not carried in the ticket; you arrive at full health.
   (Changed since: a hop out and back within a minute does not heal, section a.)
2. **Falls:** none up to 4 m, then 1 half-heart per whole metre beyond (24 m kills at full health).
   No gravity factor: orbit's 9.81 takes the same height rule.
3. **`vox.players.damage` and `heal`:** World and Account authorities only. A Pack's call is
   `Denied::NotAllowed`, as its `vox.players.move` is. This follows the existing rule for blocks
   (`vox.blocks.set` is World and Account only). The note did not state a position of its own; this is
   the lead's choice, taken from that rule.
4. **Lava:** `magma` hurts. There is no lava fluid in 0.5.0.
5. **The icon:** a row of ten `health_cross` icons drawn green, `cardio_load` for low health. If the
   H13 screenshot shows they read badly, the fallback is a plain pixel bar (section f). Nobody has
   looked at `cardio_load` yet.
6. **The setting:** a stand-alone `"damage": true`; modes wait.
7. **Dying:** no penalty beyond the trip to Limbo.

Settled while planning, from the code as it is now:

- **No protocol bump and no shell bead.** `PROTOCOL` is 18 already (section g). H3 appends
  `ToClient::Health` and pins its first byte; it does not touch the number.
- **Lead decisions (not in the original note).** These three are not the note's own proposal; the lead
  took them while planning, from the code as it is now:
  - **The editor's flight stays.** Section c says flight is off in a damage world, with no exception.
    Edit mode forces flight on (`client/controls.rs:364-368`, "nothing turns the edit flight off"), so
    the toggle is off for players and edit mode keeps its flight. The server's fall rule counts for
    editors too.
  - **The number "14 / 20" is a visible label by the hearts, not an AccessKit node.** Section f said the
    number would be "available to the accessibility tree". The repository uses no AccessKit anywhere yet
    (`grep -rn AccessibilityNode crates/vox-world/src` finds nothing), so there is no tree to put it in.
    A visible number also satisfies "nothing relies on colour alone".
  - **Health is not sent to or kept for a witness.** A witness takes no damage (witness.md section 3:
    it is a test presence), and it joins with `Player::witness` set (`lib.rs:743-809`).
- **Low health** (which `cardio_load` marks) is 6 half-hearts or fewer. The note gives no number; this
  is a starting value, kept in one constant.
- **Drowning** is built last (H14) on the server only. Section g's wire has no breath field, so the
  breath row on the HUD is left out of 0.5.0. Starting values (the note gives none): 15 s of breath,
  refilled in 2 s above water.
- **The try-out world is the Dark Sea** (`sea`): it is not on any fall path (orbit's way down leads
  to the planet, and a damage world on it would kill every descent from 2 km). The lead may pick
  another level; H15 is the only bead that names it.

## Beads

Each bead is one writer run. The numbers are `H1`, `H2`, ... (the bead ids come from the lead).
Line numbers are the code on 2026-12-05 (`bins/vox-server/src/world.rs` is about 13,700 lines, so it
is read by ranges only; so are `lib.rs`, `trigger.rs`, `wire.rs` and the client files). A bead runs
only when everything it depends on has been reviewed. **Beads that change `bins/vox-server/src/world.rs`
(H5, H6, H7, H8, H9, H10, H11, H14) run one at a time, in that order**; the others may run in parallel
with them. Every server test name starts with `health_`, so `cargo test -p vox-server health` runs them
all. The server tests of H5 to H9, H11 and H14 go in the `net_tests` module of `world.rs` (`mod net_tests`,
about `:6674`): the helpers `open_with_settings`, `join`, `received` and `trips_in` are private to it
(about `:6721-6776`). Other work is editing `client/mod.rs`, `client/receive.rs` and `world.rs` at the same time, so a range
can have moved by a few dozen lines: find the function by name first (`grep -n`), then read the range.
Server tests call `health_flush()` (H5) after the action they test, since `hurt` sends nothing itself.
Every bead ends with `cargo check --workspace` clean as well as its own check.

| Bead | What | Depends on |
| --- | --- | --- |
| H1 | The rules, pure (`vox-core::health`) | none |
| H2 | A block shape's top (`vox-core::shape`) | none |
| H3 | `ToClient::Health` on the wire | none |
| H4 | The server's floor table (`sim::Rules::floor_top`) | H2 |
| H5 | Server: the setting, health on `Player`, `Health` sent, regeneration | H1, H3 |
| H6 | Server: death and respawn | H5 |
| H7 | Server: falls | H1, H4, H6 |
| H8 | Server: grown trunks as floor | H7 |
| H9 | Server: fire and heat | H8 |
| H10 | Scripts: the actions, their judge, and placeholder arms | H1, H9 (its place in the `world.rs` queue) |
| H11 | Scripts: the host calls, applying them, the definitions | H5, H10 |
| H12 | Client: keep health, no flight in a damage world | H1, H3 |
| H13 | Client: the hearts | H12 |
| H14 | Server: drowning (last, optional in the note, built here) | H9 |
| H15 | A damage world and a witness script | H9, H11 |
| H16 | Player help | H13, H15 |
| H17 | Design docs and ADR | H11, H15 |

### H1. The rules, pure

- **Goal:** the damage table, half-heart arithmetic, regeneration, the floor test and the fall
  tracker, with no engine.
- **Read:** this note (sections c, d, i); `crates/vox-core/src/moves.rs:1-125` (the style, and
  `Falling::from_settings` for reading a setting); `crates/vox-core/src/lib.rs:28-72` (the module
  list, `BLOCK_M`, `in_blocks`); `crates/vox-core/src/edit.rs:240-262` (`standing_room`, which the
  floor test is *not*).
- **Change:** new `crates/vox-core/src/health.rs` (starts with a `//!` doc); `crates/vox-core/src/lib.rs`
  (`pub mod health;` after `pub mod entity;`, line 37).
- **Do:**
  1. Constants, in one table at the top, each with a comment saying it is a starting value:
     `MAX_HP: u8 = 20`, `FALL_FREE_M = 4.0`, `FALL_PER_M = 1` (half-hearts), `HEAT_PER_SECOND: u8 = 1`,
     `REGEN_AFTER_S: f64 = 10.0`, `REGEN_EVERY_S: f64 = 4.0`, `SCRIPT_MIN: u8 = 1`,
     `SCRIPT_MAX: u8 = 20`, `LOW_HP: u8 = 6`, `SUPPORT_EPS = in_blocks(0.01)`.
  2. `pub fn damage_on(settings: &serde_json::Value) -> bool`: true only for `"damage": true`
     (a missing key, `false`, a string or a number is off), as `building_allowed` reads `"build"`
     (`bins/vox-server/src/world.rs:8137`).
  3. `pub struct Health` (`hp: u8`, when last hurt, when last regenerated): `Health::full(now: f64)`,
     `hp()`, `hurt(n: u8, now: f64) -> bool` and `heal(n: u8) -> bool` (clamped to 0 and `MAX_HP`; return
     whether `hp` changed), `regen(now: f64) -> bool` (one half-heart, only when `hp` is under
     `MAX_HP`, `REGEN_AFTER_S` after the last hurt and `REGEN_EVERY_S` after the last regeneration).
  4. `pub fn fall_damage(drop_blocks: f32, block_size: f32) -> u8`: metres = drop times
     `block_size`; 0 up to `FALL_FREE_M`; then whole metres beyond it (rounded down), capped at
     `MAX_HP`. A NaN or negative drop is 0.
  5. `pub enum Under { Open, Liquid, Solid { top16: u8 } }`; `pub fn floor_cell(feet_y: f32) -> i32`
     (the cell of `feet_y - SUPPORT_EPS`); `pub fn supported(feet_y: f32, under: Under) -> bool`:
     `Solid` when `feet_y` is no higher than the cell's bottom plus `top16 / 16` plus `SUPPORT_EPS`;
     `Open` and `Liquid` are not support. When in doubt it answers true (section c).
  6. `pub enum Ground { Air, Water, Floor }` and `pub struct Fall` with `step(&mut self, y: f32,
     ground: Ground, block_size: f32) -> u8` and `reset(&mut self)`: while `Air` it keeps the highest
     `y`; on `Floor` it returns `fall_damage(highest - y)` and forgets; on `Water` it returns 0 and
     forgets. A non-finite `y` changes nothing.
  7. Tests (all in `health::tests`): zero damage at 4 m and under, 1 at 5 m, 6 at 10 m, 20 at 24 m and
     20 at 100 m; hurt clamps at 0, heal at 20; regeneration waits 10 s and then gives one half-heart
     each 4 s and stops at 20; `damage_on` for `true`, `false`, missing, `"true"`, `1`; `supported`
     for a full block, a slab (`top16: 8`) with the feet on its top, feet 1 block above a slab, `Open`
     and `Liquid`; `Fall` for a 10 m drop to a floor, the same into water, a drop that is stepped
     (up and down) counting from the highest point, and `reset`.
- **Do not:** touch the server or the client.
- **Acceptance:** `cargo test -p vox-core health` -> all pass.

### H2. A block shape's top

- **Goal:** the server can ask how high a shaped block's floor is.
- **Read:** `crates/vox-core/src/shape.rs:20-70` (`Box16`, `min()`, `max()`), `:215-262` (`Shape`),
  `:606-700` (`Variant`, `variant_in`, `base_of_any`, `shape_of_variant`), and `:1101-1130` (the tests'
  style).
- **Change:** `crates/vox-core/src/shape.rs`.
- **Do:**
  1. `impl Shape`: `pub fn top16(&self) -> u8`, the largest `max()[1]` of its boxes (a stair counts as
     its full height: a forgiving answer, section c); 0 for no boxes.
  2. `pub fn shape_of_name(name: &str, base_names: &[String]) -> Option<Shape>`: `variant_in(name,
     base_names, |_, _| true)` as `base_of_any` calls it, then `shape_of_variant(v.family, &v.key)`.
     `None` for a base block's own name.
  3. Tests named `shape_top16_*`: a slab bottom is 8, a slab top is 16, `Shape::full()` is 16, a carpet
     is under 8, `shape_of_name("planks_slab_bottom", &["planks".into()])` is a slab (find the real
     variant name with `variant_name` as the existing tests do), a base name gives `None`.
- **Acceptance:** `cargo test -p vox-core shape_top16` -> all pass.

### H3. `ToClient::Health` on the wire

- **Goal:** the message of section g, appended last.
- **Read:** `crates/vox-core/src/wire.rs:28-58` (the history comment), `:455-494` (the end of `ToClient`
  and `droppable`), `:505-570` (the round-trip list), `:680-715` (`old_variants_keep_their_first_byte`),
  `:836-845` (the `PROTOCOL` test), `:970-982` (the never-dropped test);
  `crates/vox-world/src/client/receive.rs:896-910` (the end of the `match`).
- **Change:** `crates/vox-core/src/wire.rs`, `crates/vox-world/src/client/receive.rs` (one arm: its
  `match` over `ToClient` has no wildcard, `receive.rs:515-905`, so a new variant does not compile without one).
- **Do:**
  1. After `Ghost { player }` add `Health { hp: u8, max: u8 }` with a doc comment saying what it is, that
     it is sent only to the player it is about, and "Added last, so older messages keep their numbers".
  2. Add `ToClient::Health { hp: 7, max: 20 }` to the round-trip list.
  3. Add its pin to `old_variants_keep_their_first_byte` at the next free number (27 after `Ghost`'s 26,
     unless another 0.5 design has appended since: read the list).
  4. Add `assert!(!ToClient::Health { hp: 0, max: 20 }.droppable())` to the never-dropped test (nothing
     re-sends a health that did not change), and extend that comment.
  5. Add `ToClient::Health` to the history comment's 18 entry (`wire.rs:53-55`), in the same words the
     others use. Do not change `PROTOCOL`.
  6. In `receive.rs`, at the end of the `match` (after the `Packs` arm, `receive.rs:900-906`), add
     `ToClient::Health { .. } => {}` with a comment that the client keeps it from H12 on.
- **Wire landing order (with the other 0.5 designs).** `ToClient::Ghost` is 26 (`wire.rs:714`) and the next
  slots go to whoever lands first, so H3, P2 and E2a must land **one at a time, in this order: H3, then P2,
  then E2a** (the slots in [copy-paste.md](copy-paste.md) and [planet-edges.md](planet-edges.md) follow).
  `ToServer::Copy` is 17 and `ToServer::Paste` 18 (`PutScript` is 16; copy-paste P2); `ToClient::Health` is
  **27** (this bead), `ToClient::CopyDone` 28 (P2) and `ToClient::Elsewhere` 29 (E2a). All three beads also
  add an arm to the `receive.rs` match, which has no wildcard. If another bead has already taken 27, read the
  pin list and take the next free number, and say so in your report; never run H3 in parallel with P2 or E2a.
- **Do not:** touch `PROTOCOL` or its test, or `AGENTS.md`.
- **Acceptance:** `cargo test -p vox-core wire` -> all pass; then `cargo check --workspace` -> no errors. A
  `match` over `ToClient` anywhere else that fails to compile: list its file in your report and stop.

### H4. The server's floor table

- **Goal:** `sim::Rules` knows each block's floor height, so the server can tell what you stand on.
- **Read:** `bins/vox-server/src/sim.rs:140-310` (`Rules`, `from_palette_with`, `is_water`, `tags`,
  `root_skips`) and `:870-910` (the tests that read the real `data/blocks.json` and `shapes.json`);
  H2's `shape_of_name`.
- **Change:** `bins/vox-server/src/sim.rs`.
- **Do:**
  1. A field `floor: Vec<u8>` ("index = block id: the top of the block in sixteenths, 0 for none"),
     filled in the loop of `from_palette_with` (`sim.rs:199-243`): 0 for a liquid (`water[id]`) or a
     `flame` block (`skip_root[id]`); otherwise `vox_core::shape::shape_of_name(name, &bases)` mapped to
     `top16()`, and 16 when the name has no shape.
  2. `pub fn floor_top(&self, block: u16) -> Option<u8>`: `None` for air, an unknown id and a 0 entry.
  3. Tests `health_floor_*`: `stone` gives `Some(16)`, a slab variant of `planks` gives `Some(8)` (use
     `palette_names_with(BLOCKS, SHAPES)` as `sim.rs:877` does), `water` and `fire` give `None`, 0 gives `None`.
- **Acceptance:** `cargo test -p vox-server health_floor` -> all pass.

### H5. Server: the setting, health on `Player`, `Health` sent, regeneration

- **Goal:** a world with `"damage": true` keeps half-hearts for each player and tells them.
- **Read:** `bins/vox-server/src/lib.rs:743-809` (`Player`) and `:935-950` (`WorldState` next to
  `limbo_at`); `bins/vox-server/src/world.rs:1148-1156` (where `limbo_at` is set), `:1305-1330` (the tick:
  add the call after `self.limbo_step()`), `:1804-1872` (`join_as`, the `Player` literal at `:1860`),
  `:1915-1950` (`to_limbo`, `limbo_step`: the once-a-second pattern), `:8123-8185` (`settings_of`,
  `building_allowed`, `is_limbo`), `:6676-6776` (the test helpers `open_with_settings`, `join`, `received`);
  `crates/vox-core/src/health.rs` (H1).
- **Change:** `bins/vox-server/src/lib.rs`, `bins/vox-server/src/world.rs`.
- **Do:**
  1. `Player` gets `health: Option<vox_core::health::Health>`, `health_told: u8` (the hp last sent),
     `fall: vox_core::health::Fall`, `dead: bool` (doc comments; H6 and H7 use the last two); `WorldState`
     gets `health_at: Instant`, set at open beside `limbo_at`.
  2. `fn damage_here(&self) -> bool`: `damage_on(&self.applied) && !is_limbo(&self.applied)`.
  3. In `join_as`, after the `Player` is inserted: a player who is not a witness, in a world where
     `damage_here()` holds, gets `Some(Health::full(now))` and `ToClient::Health { hp, max }` straight
     after the welcome (the rights are sent at the same place, `world.rs:1863-1869`), with `health_told`
     set. A witness, and any player where damage is off, gets `None` and no message.
  4. `fn hurt(&mut self, conn: u64, n: u8)` and `fn heal(&mut self, conn: u64, n: u8)`: do nothing when
     `damage_here()` is false or the player has no `health`; otherwise change it and send nothing yet.
     `hurt` is what H6 to H9, H11 and H14 call.
  5. `fn health_flush(&mut self)`: for each player whose `hp` differs from `health_told`, send one
     `ToClient::Health` and update `health_told` (a failed `send_to` removes the player as the other
     sends do). That is the batching of section g: at most one message a player a tick. Call it every
     tick, after `self.limbo_step()`.
  6. `fn health_step(&mut self)`: once a second (as `limbo_step`, with `health_at`), regenerates each player
     with health. Call it from the tick just before `health_flush`.
  7. Tests: a player joining a `{"damage": true}` world is sent `Health { hp: 20, max: 20 }` after the
     welcome; a world without the key, with `"damage": false`, and a Limbo (`{"limbo": true, "damage":
     true}`) send none; a witness is sent none; `hurt(conn, 5)` then `health_flush()` sends `Health { hp: 15 }`;
     two `hurt` calls before one flush send one message; a second flush sends none; after moving
     `s.started` back 100 s and `health_at` back 2 s, `health_step` then `health_flush` send one half-heart
     more.
- **Do not:** add a damage source here; touch the client.
- **Acceptance:** `cargo test -p vox-server health` -> all pass.

### H6. Server: death and respawn

- **Goal:** at 0 you die once and go the way ADR 0008 sends you.
- **Read:** this note (section d); `bins/vox-server/src/world.rs:1895-1950` (`send_on`, `to_limbo`),
  `:5363-5383` (the `Respawn` arm), `:5458-5480` (the fall to Limbo and `p.fell`), `:11580-11590`
  (`script_move`); H5's `hurt`.
- **Change:** `bins/vox-server/src/world.rs`.
- **Do:**
  1. In `hurt`, when `hp` reaches 0 and `dead` is false: set `dead`, call `health_flush` (so the
     `Health { hp: 0 }` goes first), then call `to_limbo` where `self.cfg.limbo` is set. Where there is no Limbo, do what the
     `Respawn` arm does (`moves.start(self.spawn, now)`, `p.at`, `ToClient::Correct`), then
     `health.heal(MAX_HP)`, send `Health { hp: 20 }`, reset `fall` and clear `dead`.
  2. `hurt` does nothing to a player who is `dead`.
  3. The `Respawn` arm's no-Limbo branch (`world.rs:5376-5382`) and `script_move` also reset `fall` and
     clear `dead`; the arm's no-Limbo branch heals to full and sends `Health`.
  4. Tests: damage 20 in a world with a Limbo sends one trip to Limbo (`trips_in`) and a second `hurt`
     sends none; damage 20 with no Limbo sends `Correct` to the spawn and `Health { hp: 20 }` and a
     later death is not ignored; `ToServer::Respawn` without a Limbo in a damage world heals.
- **Acceptance:** `cargo test -p vox-server health` -> all pass.

### H7. Server: falls

- **Goal:** a drop onto a floor hurts by the table; a drop into water, a teleport, a slab does not.
- **Read:** this note (sections c, h); `crates/vox-core/src/health.rs` (H1); `bins/vox-server/src/world.rs:5458-5560`
  (the `Pose` arm); `:8123-8140` (free functions beside which `ground_under` goes); `:1844-1852`
  (`moves.start` on join); `crates/vox-core/src/world.rs:419-421` (`World::state`; `World::get` is the
  block); `bins/vox-server/src/sim.rs` (`Rules::floor_top`, `is_water`, H4).
- **Change:** `bins/vox-server/src/world.rs`.
- **Do:**
  1. A free function `fn ground_under(world: &World, rules: &sim::Rules, at: [f32; 3]) ->
     vox_core::health::Ground` (free, not a method: in `message` the player `p` borrows
     `self.players` while the pose is handled, so the world and rules are passed as fields). The cell
     under the feet is `[floor(x), health::floor_cell(y), floor(z)]`; outside the bounds it is `Air`.
     `Water` when that cell or the feet's own cell is a liquid (`rules.is_water`); `Floor` when
     `rules.floor_top` gives `Some(top16)` and `health::supported(y, Under::Solid { top16 })`; else `Air`.
  2. In the `Pose` arm's `Ok(())` branch, after `p.at = Some(at)`: for a player with `health` and not a
     witness, `let dmg = p.fall.step(at[1], ground_under(&self.world, &self.rules, at),
     self.cfg.block_size)`; after the `broadcast`, when `dmg > 0`, `self.hurt(conn, dmg)`. This runs with
     `--trust-moves` too (section h): the branch is the same.
  3. `p.fall.reset()` wherever the `Player` is placed, not fallen: the `moves.start` calls in `join_as`
     (new record: already fresh) and the `Respawn` arm and `script_move` (H6 already resets them; check).
  4. Tests (`s.cfg.trust_moves = true`; a floor made with `s.world.set`): a pose 10 m (40 blocks) above a
     stone floor and then on it costs 6 half-hearts; the same into a column of water costs none; a
     `script_move` teleport from high up to the ground costs none; a player on a slab (use a real slab
     name from `palette_names_with`) who steps down 1 block loses none; a 3 m drop loses none; a world
     with damage off loses none and sends no `Health`.
- **Acceptance:** `cargo test -p vox-server health` -> all pass.

### H8. Server: grown trunks as floor

- **Goal:** standing on a grown plant's trunk counts as standing.
- **Read:** `bins/vox-server/src/flora.rs:20-70, 95-150` (`Plant`, `at_cell`, `plants_touching`);
  `crates/vox-core/src/plants.rs:140-160` (`Part`) and `:205-245` (`cells`, which gives each cell its
  `Part`; `flora::Plant::cells` does not); H7's `ground_under`; `bins/vox-server/src/world.rs:3365-3385`
  (how fire gets a plant's anchors and species from `self.flora`, with `self.rules.root_skips()`).
- **Change:** `bins/vox-server/src/world.rs`.
- **Do:**
  1. When `ground_under` finds `Air` and the cell under the feet is within a plant's box
     (`flora.plants_touching(cell, ...)` returns an anchor), build that plant's `Part` map
     (`vox_core::plants::cells(&p.placed, &vox_core::plants::grow(&p.placed))`) and answer `Floor` if the cell
     is `Part::Trunk`. Only then; a crown or cover cell is not a floor. `ground_under` becomes a method on
     a small struct holding `&World`, `&Rules` and `&mut Flora`, or takes `&mut Flora` too (the `Pose` arm
     can borrow the field: it borrows no other part of `self`).
  2. Cost: a plant is about 2,000 cells (`flora.rs:25-29`); this runs only on a pose that the blocks
     call `Air` and that is inside a plant's box. Write that in the comment. Do not cache.
  3. Test: grow a plant in a test world as the fire tests do (`world.rs:8780-8830`) and put a pose on
     the top of a trunk cell after a pose above it: no damage; the same height above bare air: damage.
- **Acceptance:** `cargo test -p vox-server health` -> all pass.

### H9. Server: fire and heat

- **Goal:** burning blocks and heat blocks hurt, once a second.
- **Read:** this note (section c, "Fire" and "Lava"); `bins/vox-server/src/sim.rs:268-310` (`tags`,
  `is_water`); `crates/vox-core/src/state.rs` (`Kind::Burning`); `bins/vox-server/src/world.rs:1915-1950`
  (`health_step`'s place), `:3365-3385` (a plant's anchors); `crates/vox-core/src/body.rs:40-41`
  (`PLAYER_HEIGHT`, `PLAYER_HALF`); H5's `hurt`; the fire tests at `world.rs:8780-8830`.
- **Change:** `bins/vox-server/src/world.rs`.
- **Do:**
  1. In `health_step`, for each player with health and `at`: a player is *in heat* when any of these hold,
     and is hurt `HEAT_PER_SECOND` once: the feet cell or the head cell (feet plus `PLAYER_HEIGHT`) is a
     block with the tag `heat` (`rules.tags`: `magma` and `fire`); the cell under the feet has the tag
     `heat`; the block under the feet, or beside the feet or head (the four cells), has state
     `Kind::Burning`; or the cell above a `Burning` plant anchor that overlaps the body box is a flame
     (use `self.flora.plants_touching(feet_cell, ...)` and `self.world.state(anchor,
     Kind::Burning)`; there is nothing else to read from fire's own table).
  2. A player whose feet or head cell is a liquid (`rules.is_water`) is not in heat: water puts it out.
  3. Tests: standing in `magma` for two `health_step`s costs 2; stepping off stops it; a `Burning` block
     beside the feet hurts; the same under water does not; a player in a damage-off world is not hurt.
     (Backdate `s.health_at` as the Limbo test does `limbo_at`.)
- **Acceptance:** `cargo test -p vox-server health` -> all pass.

### H10. Scripts: the actions and their judge

- **Goal:** `Action::Damage` and `Action::Heal` exist and are judged, and the workspace still compiles.
- **Read:** `crates/vox-core/src/trigger.rs:255-295` (`Action`), `:330-420` (`Denied`, `MAX_PER_CALL`,
  `check_action`'s head), `:482-505` (the `Move` arm), `:530-560` (`check_batch`'s per-call counts),
  `:904-1000` and `:1285-1300` (the tests' helpers and `mv`); `docs/design/scripting.md:774-775`;
  `bins/vox-server/src/script_host.rs:405-421` (`describe`) and `bins/vox-server/src/world.rs`'s `script_apply`
  (about `:11526-11573`): both match `Action` with no wildcard.
- **Change:** `crates/vox-core/src/trigger.rs`, `bins/vox-server/src/script_host.rs`, `bins/vox-server/src/world.rs`.
- **Do:**
  1. `Action::Damage { player: u32, half_hearts: u8 }` and `Action::Heal { player: u32, half_hearts: u8 }`
     (doc comments name `vox.players.damage` and `heal`).
  2. A new `Denied::Amount` ("amount out of range", in the `Display` match).
  3. `check_action`: a Pack is `NotAllowed`; `(w.player)(player)` must be `Some` else `NoPlayer`; the
     amount must be `SCRIPT_MIN..=SCRIPT_MAX` (`vox_core::health`, H1) else `Amount`.
  4. `check_batch`: Damage and Heal each get their own per-call count, as every other kind has
     (`trigger.rs:538-556`); over `MAX_PER_CALL` of one kind is `TooBig`. They are not counted together.
  5. Placeholders so `cargo check --workspace` stays clean: `describe` gets `Action::Damage { .. } =>
     "vox.players.damage"` and `Action::Heal { .. } => "vox.players.heal"`; `script_apply` gets
     `Action::Damage { .. } | Action::Heal { .. } => {}` with a comment that H11 applies them. H11 replaces
     the second.
  6. Tests (named `trigger_*`): add Damage and Heal rows to the authority test (World and Account pass,
     Pack is `NotAllowed`); 0 and 21 are `Amount`; an unknown player is `NoPlayer`; five Damage in a batch is `TooBig`, and four Damage with four Heal is not.
- **Do not:** make the judge read the world's `"damage"` setting: it is pure; the server ignores the
  actions in a world with damage off (H11).
- **Depends on:** H1 for the two constants; H9 only for its place in the `world.rs` queue.
- **Acceptance:** `cargo test -p vox-core trigger` -> all pass; then `cargo check --workspace` -> no errors.

### H11. Scripts: the host calls, applying them, the definitions

- **Goal:** a script can call `vox.players.damage(player, n)` and `vox.players.heal(player, n)`.
- **Read:** `bins/vox-server/src/script_host.rs:405-445` (`describe`, `buffer`), `:800-845` (`players_table`,
  `move`), `:1930-1980` (the tests' calls), `:2395-2437` (the test that checks `vox.d.luau`);
  `bins/vox-server/src/world.rs:11470-11500` (`script_check_apply`), `:11540-11570` (`script_apply`);
  `data/scripting/vox.d.luau:58-72`; `bins/vox-server/tests/script_actions.rs:1-60`.
- **Change:** `bins/vox-server/src/script_host.rs`, `bins/vox-server/src/world.rs`,
  `data/scripting/vox.d.luau`.
- **Do:**
  1. `players_table`: `damage` and `heal`, each `(player, n)`, through `id_arg` and a whole-number check
     (a non-integer, or outside 1 to 20, is `refused(what, ...)`), then `buffer(call, what,
     Action::Damage { .. })`. `describe` already names them (H10); `buffer`'s "4 a call" cap
     (`script_host.rs:437`) counts per kind, as it does for every action, so four `damage` and four `heal` in one
     call are allowed. The judge's `check_batch` (H10) counts the same way.
  2. `script_apply`: replace H10's placeholder arm. `Action::Damage` calls `self.hurt(conn_of(player), half_hearts)` and `Action::Heal`
     `self.heal(..)` (H5: they do nothing when damage is off or the player is a witness). A player who left is skipped.
  3. `vox.d.luau`: the two functions in `players`, one comment line each ("Hurts a player by n half-hearts,
     1 to 20. Does nothing in a world with damage off."). The test at `script_host.rs:2395` compares the
     file to the host's table, so both must agree.
  4. Tests: a script's `damage(id, 5)` in a damage world sends `Health { hp: 15 }` to that player; in a
     world with damage off it sends none and the call is not an error; `damage(id, 21)` is refused (the call
     fails with the host's message); a Pack's call is refused.
- **Acceptance:** `cargo test -p vox-server health` and `cargo test -p vox-server script_host_definition_file_matches` and
  `cargo test -p vox-server --test script_actions` -> all pass.

### H12. Client: keep health, no flight in a damage world

- **Goal:** the client knows its hp and does not fly where the world has damage.
- **Read:** `crates/vox-world/src/client/mod.rs:595-610, 655-668` (fields), `:770-806` (`new`'s fields),
  `:945-965` (`apply_settings`), `:1905-1930` (`welcome`); `client/receive.rs:838-885` (the `Notice`,
  `Correct`, `Ghost` arms) and `:1273-1300` (the `ghost_tests` pattern); `client/controls.rs:360-376`
  (the fly toggle); `crates/vox-core/src/health.rs`.
- **Change:** `crates/vox-world/src/client/mod.rs`, `crates/vox-world/src/client/receive.rs`,
  `crates/vox-world/src/client/controls.rs`.
- **Do:**
  1. `WorldClient` gets `pub health: Option<(u8, u8)>` (the last `Health`, reset to `None` in `welcome`,
     like `rights`) and `pub damage: bool` (set in `apply_settings` from `vox_core::health::damage_on(set)`).
  2. `receive.rs`: the empty `ToClient::Health { .. } => {}` arm H3 added (`receive.rs:900-906`) becomes
     `ToClient::Health { hp, max }`, which sets `w.health = Some((hp.min(max), max))`; a `max` of 0 or over
     `vox_core::health::MAX_HP` is dropped (network input is untrusted).
  3. `controls.rs`: in the fly toggle (`:365-373`), a damage world (`w.damage`) and not `edit`: the toggle does
     nothing and `w.fly` is set false. Edit mode keeps its flight (Decisions). Worlds with damage off are as today.
  4. Tests in `receive.rs` (as `ghost_tests`): a `Health` sets the field; a bad `max` is ignored; `welcome`
     clears it. A controls test if the file has a harness for the toggle; if not, a unit test of a small
     `fn fly_allowed(damage: bool, edit: bool) -> bool` the toggle calls.
- **Acceptance:** `cargo test -p vox-world client` -> all pass; then `cargo check -p vox-client --target wasm32-unknown-unknown` -> no errors.

### H13. Client: the hearts

- **Goal:** the row of section f.
- **Read:** `crates/vox-world/src/hud.rs:1-60, 150-260` (`spawn`, the layout), `:270-300` (`update`),
  `:490-560` (the voice corner as a second small row, and `HudPlugin`), `:561-640` (the tests);
  `crates/vox-world/src/icons.rs:80-100, 100-115` (`Icon::HealthCross`, `CardioLoad`, `glyph()`);
  `crates/vox-world/src/input/hints.rs:38-62` (`HintStyle::icons`); H12's `WorldClient::health`.
- **Change:** `crates/vox-world/src/hud.rs`.
- **Do:**
  1. A pure `pub fn hearts(hp: u8, max: u8) -> [Heart; 10]` with `pub enum Heart { Full, Half, Empty }` (two
     half-hearts to an icon; `max` 20 is ten icons) and `pub fn health_text(hp: u8, max: u8) -> String`
     ("14 / 20"), and `pub fn is_low(hp) -> bool` (`hp <= vox_core::health::LOW_HP`).
  2. A row above the hotbar on the left (section f), spawned hidden; ten `Text` nodes in `style.icons`
     drawing `Icon::HealthCross.glyph()`, full in a green, half in the same green dimmed (or half-width),
     empty a dim outline of it (never red: AGENTS.md hard constraints). The number label beside it. A
     `cardio_load` glyph shows while `is_low`.
  3. A system `health_row`: shows the row only when `w.health` is `Some`; when `hp` drops from the last
     value it saw (a `Local<Option<u8>>`), runs a flash and a shake of about 0.4 s on the row's `Node`
     offset (the client never decides it was hurt: only a lower number from the server does).
  4. Add the system to `HudPlugin` (`hud.rs:549-558`).
  5. Tests: `hearts(14, 20)` is seven `Full` and three `Empty`; `hearts(15, 20)` has a `Half` after seven
     `Full`; `hearts(0, 20)` is all `Empty`; `hearts(20, 20)` all `Full`; `health_text(14, 20) == "14 / 20"`;
     `is_low(6)` and not `is_low(7)`.
  6. Run the client with a damage world (H15's, once built) and look at the row; if `cardio_load` reads
     badly, say so in the report (decision 5).
- **Acceptance:** `cargo test -p vox-world hud` -> all pass; then `cargo check -p vox-client --target wasm32-unknown-unknown` -> no errors.

### H14. Server: drowning

- **Goal:** breath runs out under water; zero breath hurts once a second.
- **Read:** this note (section c, "Drowning"); `crates/vox-core/src/health.rs` (H1); `bins/vox-server/src/world.rs:1915-1950`
  (`health_step`) and H9's heat check; `bins/vox-server/src/lib.rs:743-809` (`Player`); `crates/vox-core/src/body.rs:40-41`.
- **Change:** `crates/vox-core/src/health.rs`, `bins/vox-server/src/lib.rs`, `bins/vox-server/src/world.rs`.
- **Do:**
  1. `health.rs`: `BREATH_S: f32 = 15.0` and `BREATH_REFILL_S: f32 = 2.0` (starting values, the note gives none)
     and `pub struct Breath` with `step(&mut self, head_in_water: bool, dt: f32) -> bool` (true when
     breath is at zero and the player should be hurt). Tests: lasts 15 s, then hurts each step, refills in
     2 s above water, a short dip does not hurt.
  2. `Player` gets `breath: vox_core::health::Breath`; `health_step` steps it once a second with the head
     cell (feet plus `PLAYER_HEIGHT` times 0.9) a liquid by `rules.is_water`, and `hurt(conn, HEAT_PER_SECOND)` when it says so.
  3. Server test: a player with the head in water for 16 `health_step`s loses a half-heart; one that
     surfaces does not.
- **Do not:** add a breath message or a HUD row: section g's wire has none (Decisions).
- **Acceptance:** `cargo test -p vox-core health` and `cargo test -p vox-server health` -> all pass.

### H15. A damage world and a witness script

- **Goal:** one level to try it in, and a script that shows a witness is not hurt.
- **Read:** `tools/assets/build_sea.py:215-240` (the settings dictionary, `"world"`); `data/levels/sea.json`
  (one 510 KB line: never read it; use `head -c 700`); `bins/vox-convert/src/main.rs:1-40`;
  `tools/witness/portal-walk.witness`, `docs/design/witness.md:322-400` (the commands), `tools/dev/witness.sh:1-60`;
  `data/worlds/orbit/world.ron:208-222` (the portal named `sea`).
- **Change:** `tools/assets/build_sea.py`, `data/levels/sea.json`, `data/worlds/sea/world.ron` (made by
  `vox-convert`), new `tools/witness/health.witness`.
- **Do:**
  1. In `build_sea.py`'s `"world"` dictionary (line 222) add `"damage": True,` as its first key, above
     `"biome"`. `data/levels/sea.json` is one 510 KB line with no spaces (`json.dumps(level,
     separators=(",", ":"))`, `build_sea.py:245`), so edit it with `sed -i 's/"world":{"biome"/"world":{"damage":true,"biome"/'
     data/levels/sea.json` (the same bytes the generator would write) and check it with `python3 -c
     'import json; print(json.load(open("data/levels/sea.json"))["world"]["damage"])'` -> `True`. Do not run the generator.
  2. `cargo run -q -p vox-convert -- --all`; `git status --short data/worlds` must show `data/worlds/sea/world.ron`
     only (if other folders change, stop and report).
  3. `tools/witness/health.witness`: from orbit go through the `sea` portal, `until ready`, `expect world sea`,
     `goto` a point 40 blocks (10 m) above the Landing (take the arrival's x and z from
     `data/worlds/sea/world.ron`; the floor's y from its first box), `wait 6`, `expect not travelling`,
     `expect world sea`, `expect status In`, `shot after-the-drop`. A witness takes no damage, so it is not sent
     to Limbo; the script's `expect world sea` after the drop is the proof.
- **Acceptance:** `tools/dev/witness.sh tools/witness/health.witness` -> exit code 0 (needs a display and a GPU;
  if none, say so and run `cargo test -p vox-server health` instead). `git status --short -- tools/assets/build_sea.py data/levels/sea.json data/worlds/sea/world.ron tools/witness/health.witness`
  lists exactly those four paths (other sessions may have other changes in the tree; ignore them).

### H16. Player help

- **Goal:** players can read what hurts them.
- **Read:** this note (sections b, c, d, f); `docs/help/worlds.md:82-100` (the section on fire, to sit beside),
  `docs/help/controls.md:1-30` (the Fly row), `docs/help/faq.md`; the Dark Sea's `about` in `tools/assets/build_sea.py:218-222`.
- **Change:** `docs/help/worlds.md`, `docs/help/controls.md`, `docs/help/faq.md`.
- **Do:**
  1. `worlds.md`: a section "Health" after "Fire, snow and icicles": the Dark Sea has health and the others do
     not; ten hearts in half-heart steps, green; what hurts (falls past 4 m at a half-heart a metre, fire and
     magma, a script's call, and drowning); you heal slowly (a half-heart every 4 s after 10 s unhurt); at
     zero you go to Limbo and come back at full health; a doorway also gives you full health; no flying there;
     nobody hurts anyone else.
  2. `controls.md`: under the Fly row, one line: flight is off in a world with health.
  3. `faq.md`: one question, "Why can't I fly here?".
  Plain, short sentences, second person, no marketing words. Every number from this note.
- **Acceptance:** `tools/dev/check_links.sh` -> all links ok.

### H17. Design docs and ADR

- **Goal:** the docs stop saying "no damage".
- **Read:** this note; `docs/design/controls-and-hud.md:25, 171-173, 262-270`; `docs/design/planet.md:313-317`;
  `docs/decisions/0008-the-planet-and-limbo.md:100-103, 124-128`; `docs/design/scripting.md:770-776`;
  `docs/design/witness.md:545-570` (for how the wire is described).
- **Change:** `docs/design/controls-and-hud.md`, `docs/design/planet.md`, `docs/decisions/0008-the-planet-and-limbo.md`,
  `docs/design/scripting.md`, `docs/design/health.md` (the status line only).
- **Do:**
  1. `controls-and-hud.md`: line 25 says there is no health or damage in worlds with `"damage"` off; mark phase 5
     built for health ("see health.md") and answer the dying-penalty open question (line 268) as decision 7.
  2. `planet.md:315` and ADR 0008 `:102`: "No damage to players until health exists" becomes "Players take damage
     only in worlds whose settings say `\"damage\": true` (docs/design/health.md)"; ADR `:126-127` gains "(health.md)".
  3. `scripting.md`: two rows after `send_through` (`:775`) for `vox.players.damage` and `vox.players.heal`
     (judge: player in the world, 1 to 20; apply: `hurt`, `heal`; World and Account; counted with the 4 a call;
     ignored in a world with damage off).
  4. This note: Status `built (0.5.0)`.
- **Do not:** touch `AGENTS.md` (the lead updates its "Design documents" line and the release notes).
- **Acceptance:** `tools/dev/check_links.sh` -> all links ok.
