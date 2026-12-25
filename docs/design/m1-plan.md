# M1: the first playable slice (plan)

Status: proposed, 2026-12-19; revised the same day after the opus plan review (decisions L1 to L14 in section 3) and again after its re-review (decisions RR1 to RR9, also in section 3). Built by 2026-12-24, and its last gate, the real-client walk, passes most runs since 2026-12-25 (not every one): `--authoritative-moves` is on by default (section 9, risk 2). Epic: `vox-1eg.16`. Plan review: `vox-1eg.16.90`.
Related: [ADR 0023](../decisions/0023-engine-realms-and-identity.md) (realms and rulesets),
[ADR 0024](../decisions/0024-planet-scale.md) (planet scale), [combat.md](combat.md),
[campaigns-and-quests.md](campaigns-and-quests.md), [audit-2026-12-19-engine-rendering.md](audit-2026-12-19-engine-rendering.md).

## 1. What M1 is

M1 is the first playable vertical slice. A player spawns on Home's landing tile and meets a quest
giver, the Warden (def `warden`), by the yard. The Warden sends them to the Crypt, a generated dungeon
with an open top. Inside, they fight encounters and the Crypt Lord (def `crypt_lord`, shown as "Crypt
Lord") in real time, from the Diablo camera, with a warrior or ranger kit. They loot, leave, hand the
quest in and get the reward.

M1 runs on today's stack. There is no realm split: the directory stays the one account store. The
planet is today's cylinder from the generator; the cube-sphere is M2. One host runs the worlds. The
owner's wording of the milestone is in [realms-and-identity.md](realms-and-identity.md) section 9,
answer 11.

## 2. Done means

`tools/dev/m1_accept.sh tools/witness/m1.witness` runs to completion and exits 0; `cargo test
--workspace` passes; no bead labelled `m1` is open other than the epic `vox-1eg.16` itself (`bd list --label m1
--status open` shows only `vox-1eg.16`). That set is larger than the epic's children: it includes the
existing `vox-p2k.*` beads. A writer bead closes after its own review passes (section 6).

What `m1.witness` proves, and what it does not. It plays the quest as a player, with loot (at least 40
more coins in the bag after the boss than at the start) and the hand-in. It does not exercise
authoritative movement: the rig runs `--trust-moves` (the script's `world:goto` needs it, `commands.rs:20-25`) so no player in it
is owned by the server. Authoritative movement has A11 to A13's own tests, A16's load table
for its cost, and its gate with a real client (`tools/dev/walk_gate.sh`,
docs/design/load-test-2026-12-20.md, `vox-1eg.22`), passes 13 runs of 16 since 2026-12-25; it is on by default
(section 9, risk 2).

## 3. Decisions the plan makes

Where the sizing files disagreed, the lead's rules settle it. The first table is the plan's own
choices; the second is the lead's decisions after the opus plan review (L1 to L14); the third is
the lead's decisions after the re-review (RR1 to RR9).

| Decision | Choice | Beads |
| --- | --- | --- |
| Protocol | One bump, 21 to 22. Wire chain B10 -> C3 -> D6 -> A10; only A10 sets `PROTOCOL` (`wire.rs:75`). The sizing files said "append, no bump"; the lead chose one bump. | B10, C3, D6, A10 |
| Player bag | `<data>/bags.db`, one per host, shared by every world on it. A dungeon instance keeps nothing on disk (`cfg.db = ":memory:"`), so its loot cannot live in its own db. | C4 |
| Quest rewards | Paid into `bags.db` through the bag module, not the planet db. | D5 (after C4) |
| Quest progress | A directory table, `quest_progress`: one row per account and quest, with a version for compare-and-set. The world server applies the rules and saves each change as it happens; the flush on leave is a backstop. | D3, D4 |
| Quest items | Counters in the quest record, not bag items. The kill step grants the boss's quest item. | D1, D5 |
| Damage | Half-hearts, 1 to 20 per hit (`health.rs`, `MAX_HP`). Agents use the same unit, with `max_hp` up to 255. | B1, B2, B11 |
| Where combat is on | Only where `damage_here()` is true. No PvP: `pvp_allowed` returns false. | B12 |
| Class | Not in the token. The class is the equipped weapon's `class` field. | C2 |
| Movement | Authoritative movement behind `--authoritative-moves`, built default off; on by default since 2026-12-25 (vox-1eg.22). | A13 |
| Acceptance | Played as a player, not a witness. The witness allow-list stays as it is; a `--play-login` player mode runs the script. | D13, D15 |
| Solo dungeons | `--solo-dungeons`, default off. The M1 rig turns it on. The solo party has no raid target, so reaching the Objective finishes no raid and pays no raid reward. | D14 |
| Instance cap | `--instances-per-hour`, default 3 (today's `INSTANCES_PER_HOUR`). The M1 rig passes 30. | C14, D15 |
| Fast tick | 25 Hz by default (`--fast-hz`, 10 to 60). The 100 ms tick stays. | A4 |
| Roof | No roof cut (vox-p2k.20 is deferred). The generated dungeon is open at the top. | D10 |
| Kits | Warrior and ranger are data in `data/abilities.json`. Every player may use both; the server checks only that an ability exists. The client picks a kit with `--kit` (default warrior). | B4 |
| Item text | M1 draws items as text and group colour. Icons wait for the owner to re-sign the official pack. | C12, C13 |

The lead's decisions after the plan review:

| # | Decision | Beads |
| --- | --- | --- |
| L1 | **Loot has one owner.** C6 owns the loot module (`crates/vox-core/src/loot.rs`) and the only `data/loot.json`. C11 is the only bead that rolls loot, and it drops it on the ground through C7. B6 is closed ("superseded by C6"). B14 is the death hook: on an agent's `Down` it builds `AgentDied { agent, def, at, killer, nearby_conns }` and calls one dispatcher, `on_agent_died`, which calls C11's drop function and D5's `quest_killed(&def, &credited)` (credited = the killer's account plus the party's accounts in this world). B14 rolls nothing and credits no bag. B14 depends on D5 (not the reverse); C11 depends on B14. B5 has no `loot` field. | C6, C11, B14, D5, B5 |
| L2 | **The boss is `crypt_lord`, shown as "Crypt Lord"**, in every bead. (The warden is the quest giver; there is no "Crypt Warden".) | C6, C8, C9, C10, C11, D1, D9, D10, D16 |
| L3 | **The crypt mobs fight.** C9 gives every crypt def a `combat` block (hp, abilities from B4's kits: cleave for melee, shoot for the archer, aggro, no respawn) and switches their brains to B8's `ability` node. | C9 (deps B4, B5, B8) |
| L4 | **Review gate without deadlock.** Every writer bead is reviewed on its own before it closes: when its acceptance passes, an opus reviewer reviews that bead's diff and the verdict goes in the bead's notes; the bead closes on PASS. The group review beads (RA*, RB*, RC*, RD*) are a final whole-group pass after all their writer beads close; they gate the epic, not the writers. | all reviews |
| L5 | **Models: the owner's request, 2026-12-19, an M1 exception to AGENTS.md "Models and subagents"** (which says haiku writes and sonnet reviews). Code writers `sonnet-5-5:high` (agent [`vox-writer-sonnet`](../../.pi/agents/vox-writer-sonnet.md)); data, prose and runs `haiku-5-5:high` (agent [`vox-writer`](../../.pi/agents/vox-writer.md)); reviews `opus-5-5:high`, read-only, verdict PASS / PASS WITH FIXES / FAIL (agent [`vox-reviewer-opus`](../../.pi/agents/vox-reviewer-opus.md)). The roles are pinned in `.pi/agents/`, not given as prompt overrides, and the exception ends with M1. | all |
| L6 | **`bins/vox-server/src/lib.rs` is at its listed budget** (1384, `tools/ci/file_budget.txt`). A0 (sonnet, S) moves `Config` and its `impl` verbatim to `bins/vox-server/src/config.rs` (`pub use config::Config;`) and lowers lib.rs's budget entry. Every bead that adds lines to lib.rs depends on A0 and says that files listed in `file_budget.txt` may not grow past their listed size and other files stay at 1,200 lines or fewer; its acceptance ends with `bash tools/ci/file_budget.sh`. | A0, then A4, A11, A13, A14, C4, C7, C10, C11, D4, p2k.14 |
| L7 | **Part B's seams are wired.** A18 (sonnet, S; deps A4, A13, A14, B12, B13) implements `BodyView::bodies(at_time)` with A14's history, feeds `apply_impulse_to_player` into the server walk when authoritative, and moves `combat_step` and projectiles to the fast tick. A14 uses `vox_core::combat::Who` (dep B1). Rewind is wired in M1 and asked only for the current time. | A18, A14 |
| L8 | Acceptance commands: several test filters go after `--` (`cargo test -p <crate> -- a b c`), and every new test is named with its bead's filter prefix so the filter selects it. | all |
| L9 | **Shared files are serialised by dependencies** (one writer per file at a time). `input/mod.rs` and `bindings.rs`: B15 -> C13 -> D8 (`Action::ALL` grows by one from its current length; append last). `controls.rs`: B15 makes room (it moves the file's test module verbatim to `client/controls/tests.rs`), then D11, then C13. `world/message.rs` (RR4): B10 -> C3 -> C5 -> C7 -> B12 -> D5 -> C10 -> A6 -> A10 -> A11 -> A14 -> A13; C3 and B10 add one placeholder arm each so the exhaustive matches compile, C7 adds one line to the `Use` arm calling a `prop_used` stub in `drops.rs`, and C10 fills the stub in its own files, so C10 no longer edits `message.rs` (its place in the order is kept). `world/combat.rs` (RR4): B12 -> B13 -> B14 -> C11 -> A18. The vox-world `combat.rs`: B16 -> B17 -> B18, each adding its `pub mod` line to `crates/vox-world/src/lib.rs`. `client/receive.rs` (1,172 of 1,200): each new arm is one line calling a helper elsewhere. The dungeon generator files: C8 -> C9 -> D10 -> C10. | see list |
| L10 | **Owner merge.** D3, D4, D13, D14, D15 and A10 carry the label `owner-merge` and the line "Merge: the owner reviews and merges (AGENTS.md, Merging pull requests)": D3 and D4 handle the world secret (how it is checked and sent), D13 adds a player sign-in path, D15 handles the password and the secret, D14 changes who the directory admits to dungeons, and A10 is the release-gating protocol bump. The writer opens the pull request, marks it ready for review and stops. | D3, D4, D13, D14, D15, A10 |
| L11 | D6's `QuestView` carries `step_id: String` (checked by `is_name`, at most 32 characters), so the client and the witness compare step names (`until quest crypt_heart step boss`). It lands before A10. | D6 |
| L12 | **The acceptance checks loot.** D12 adds the `bag <item> <n>` condition (D13 evaluates it against C12's client inventory). A new account starts with 100 coins in the purse, so round 2 (RR9) made the check relative: `bag gained <item> <n>`. `m1.witness` waits for `until bag gained coin_copper 40 10` after the boss (40 is the minimum of `crypt_boss`'s always-drop, C6). | D12, D13, D16 |
| L13 | Docs bead B19 (haiku, S; deps every B writer bead): combat.md "As built", a health.md cross-link, AGENTS.md layout rows for the new modules. RB7 depends on it. | B19, RB7 |
| L14 | The existing beads `vox-p2k.3`, `.14` and `.28` (A2, A6, A15) carry the M1 acceptance as their acceptance, at priority 1. `vox-p2k.1` and `.2` are reviewed in RD5. | A2, A6, A15, RD5 |

The lead's decisions after the re-review (round 2). The lead's notes number them M1 to M9; they are
RR1 to RR9 here so they do not clash with the milestone's name. They override the reviews where the
two differ.

| # | Decision | Beads |
| --- | --- | --- |
| RR1 | **One clock for rewind.** History entries (A14) and `at_time` (B12, A18) are in world seconds: `WorldState::clock_s()` is the seconds since the world started, read from one monotonic source the world thread already has (A4 adds it if missing, beside the fast tick). Agent time converts to it at the tick (`aw.tick as f64 * DT` is not used for rewind). A14's `rewound(at_s: f64)` takes world seconds; `tick_of` is dropped. | A4, A14, B12, A18 |
| RR2 | **The divergence gate is read in shadow mode.** A11's shadow mode (the server simulates, the client is still authoritative) measures `walk_diverge_max_m`; A2b's bots (signed in with a directory key, so A13 does not treat them as guests) and A16's run report it with `--authoritative-moves off` and `--shadow-walk on`. A13's owner gate needs that number from a real client (`tools/dev/walk_gate.sh`), not from the bots, which model the server with its own step; it passed on 2026-12-25 (section 9, risk 2). A2b names the walk (trees and stairs) as a fixed bot route. | A2b, A11, A13, A16 |
| RR3 | **Push is shared pure code.** A8 moves `push_from_others` and its constants (`controls.rs:133` and the consts it uses) into `vox_core::movement` as pure functions; A9a makes vox-world call them; A11 calls the same function on the server with server positions. | A8, A9a, A11 |
| RR4 | **Order of the two busiest server files.** `world/message.rs`: B10 -> C3 -> C5 -> C7 -> B12 -> D5 -> C10 -> A6 -> A10 -> A11 -> A14 -> A13. `world/combat.rs`: B12 -> B13 -> B14 -> C11 -> A18. Every dependency these chains imply is in `bd`; `bd dep cycles` found none, so none was removed. | all in the chains |
| RR5 | **Other shared files.** D4 starts after A4 (the `Event` enum in `lib.rs`); A6 (`vox-p2k.14`) already comes after D4 through C10 -> D5 -> D4, so a D4 -> A6 edge would be a cycle and is not added. A4 starts after C4 (`config.rs`). D12 starts after A0 (`tools/ci/file_budget.txt`). `vox-p2k.28` starts after C7 (`world/sim_tick.rs`). C13 starts after B18, and D7 after C12 and C13 (vox-world `lib.rs`, `hud.rs`, `client/mod.rs`, `receive.rs`). | A4, C4, D4, D7, D12, C7, C13 |
| RR6 | **B14's credit.** `party_of` is keyed by account (`world.rs:236-239`), not by connection; B14 credits the killer's account and the party's accounts in this world. | B14 |
| RR7 | **Room in `controls.rs`.** B15 moves the file's test module (`#[cfg(test)] mod tests`, about `:925` to the end) verbatim to `client/controls/tests.rs` (or `client/controls_tests.rs` with `#[path]`), not a slice of `fn controls()`. D11 and C13 then have room. | B15, D11, C13 |
| RR8 | **Planet tiles get the shared bag.** C4 sets `bag_db` and `bag_import` on the planet tiles' `hosted_config(...)` base (`vox-host/src/main.rs:275`) as well as in `configure`, through one helper, and a vox-host test checks every base the host builds. | C4 |
| RR9 | **The M1 acceptance path.** (a) Loot: D12 and D13 add `until bag gained <item> <n>` (relative to the count when the script started); `m1.witness` waits for `bag gained coin_copper 40` (C6's `crypt_boss` minimum). (b) The boss: D1's sample and D9's data give the `boss` step `"marker":{"objective":{}}`; D12 and D13 add `goto_marker <quest>` (teleport to `QuestView.marker`); D16 does `goto_marker crypt_heart`, `until agent Crypt Lord within 80 30`, then `goto_agent`. (c) Winnable solo: C10 adds the server test `encounter_solo_winnable` (a solo warrior with B4's kit beats the goal room with the shipped data, with hp left); C8 gives a party of 1 no minions with the boss and nothing on the goal room's other Mob markers; C9's boss hp and the brain waits of its mobs and boss start low and C10 tunes them until the test passes; the test follows the script's fight (a wait at the spawn, the move to the Objective, slot 1 only at its ready rate). (d) Pickup: D12 and D13 add a `pickup` play step: it walks onto the hero's drops that lie out of reach, sends `ToServer::Pickup` for those in reach, and passes when none is left (C7 usually took them already); D16 uses it before the bag wait, and the `bag gained` wait is the check. Because `WorldClient::send` is `pub(crate)`, D13 adds the verbs `world:talk`, `world:choose`, `world:pickup` and `world:ability` to vox-world's `client/commands.rs`, and C12 makes `items` and its fields `pub`. D16 waits for the Warden's hand-in line before `choose 1`, and D13's Choose fails clearly when no dialogue is open. (e) D6 adds the one-line placeholder arm `ToClient::Quests(_) => {}` in `receive.rs` and `cargo check --workspace` to its acceptance; the same rule gave C3 its placeholder arms (`consts.rs`, `connection.rs`, `message.rs`, `receive.rs`). | C6, C8, C9, C10, D1, D6, D9, D12, D13, D16, C3 |

Corrections to line numbers and facts from the review (for example `witness.rs` is 1605 lines, not
1789) are in the bead texts.

## 4. Tracks

Roles: `S` is `sonnet-5-5:high` (code; agent `vox-writer-sonnet`); `H` is `haiku-5-5:high` (data, prose,
runs; agent `vox-writer`); reviews are `opus-5-5:high` (agent `vox-reviewer-opus`). Bead ids are the
real ones from `bd`; local ids (A0 to D16) are the sizing files' names. Three A beads and ten
`vox-p2k` beads already existed and are reused, not duplicated. Three beads were added after the
plan review: A0, A18 and B19; the load tester's A2b came with the review fixes. B6 is closed
(superseded by C6).

### 4.1 A: server for action (fast tick, interest, shared walk, authority, rewind)

| Local | Bead | Title | Role |
| --- | --- | --- | --- |
| A0 | vox-1eg.16.91 | Move `Config` out of vox-server `lib.rs` (make room, L6) | S |
| A1 | vox-1eg.16.1 | Stats window: sim_ms average, max and tick counts | S |
| A2 | vox-p2k.3 | Bot load tester: `bins/vox-bots`, `tools/dev/loadtest.sh` (existing) | S |
| A2b | vox-1eg.16.93 | Load tester drives authoritative movement | S |
| A3 | vox-1eg.16.2 | Baseline load table, before any change | H |
| A4 | vox-1eg.16.3 | The fast tick: `Event::Fast`, coalescing, `--fast-hz` | S |
| A5 | vox-1eg.16.4 | Replication grid and `pose_audience` (pure) | S |
| A6 | vox-p2k.14 | Pose interest: latest-wins slots flushed on the fast tick (existing) | S |
| A7 | vox-1eg.16.5 | Client: hide a remote avatar that stops getting poses | S |
| A8 | vox-1eg.16.6 | `vox-core::movement`: the walk step, pure and shared | S |
| A9a | vox-1eg.16.7 | Client walk uses `movement::step` (no behaviour change) | S |
| A9b | vox-1eg.16.8 | Client fixed 60 Hz step, command log, render smoothing | S |
| A10 | vox-1eg.16.9 | Protocol 22: `ToServer::Input`, `ToClient::Moved` (the bump; owner-merge) | S |
| A11 | vox-1eg.16.10 | Server: simulate the walk from `Input` in shadow mode | S |
| A12 | vox-1eg.16.11 | Client: send `Input`, reconcile on `Moved` | S |
| A13 | vox-1eg.16.12 | `--authoritative-moves` | S |
| A14 | vox-1eg.16.13 | Position history and rewind (uses `vox_core::combat::Who`) | S |
| A15 | vox-p2k.28 | Tick governor, per-step timings, subsystem switches (existing) | S |
| A16 | vox-1eg.16.14 | Final load table, after interest, authority and governor | H |
| A17 | vox-1eg.16.15 | Close-out docs | H |
| A18 | vox-1eg.16.92 | Wire Part B's seams: `BodyView::bodies(at_time)` with A14's history, impulses into the walk, `combat_step` and projectiles on the fast tick (L7) | S |

### 4.2 B: combat core (real-time melee and ranged)

| Local | Bead | Title | Role |
| --- | --- | --- | --- |
| B1 | vox-1eg.16.16 | Combat core types: `Who`, `Pool`, `Cooldowns`, `Status` | S |
| B2 | vox-1eg.16.17 | Ability data format and parser | S |
| B3 | vox-1eg.16.18 | Geometry and the resolver | S |
| B4 | vox-1eg.16.19 | Sample kits (data) | H |
| B5 | vox-1eg.16.20 | `AgentDef` `combat` block (no `loot` field) | S |
| B6 | vox-1eg.16.21 | (closed: superseded by C6, the one loot module) | |
| B7 | vox-1eg.16.22 | Make room in `brain.rs` (verbatim move) | S |
| B8 | vox-1eg.16.23 | Brain node `ability` and agent health sense | S |
| B9 | vox-1eg.16.24 | Projectile as a pure server entity | S |
| B10 | vox-1eg.16.25 | Wire messages: `Ability`, `Combat`, `Shots` (wire) | S |
| B11 | vox-1eg.16.26 | Server: agent combat runtime | S |
| B12 | vox-1eg.16.27 | Server: `Ability` handling and damage resolution | S |
| B13 | vox-1eg.16.28 | Server: projectiles on the tick | S |
| B14 | vox-1eg.16.29 | The death hook: `AgentDied`, `on_agent_died` (calls C11's drop and D5's `quest_killed`) | S |
| B15 | vox-1eg.16.30 | Client combat state, input and mode toggle | S |
| B16 | vox-1eg.16.31 | Client: ability bar, resource bars, target frame | S |
| B17 | vox-1eg.16.32 | Client: damage numbers, hit reactions, projectiles | S |
| B18 | vox-1eg.16.33 | Client: telegraph decals (ground-projected) | S |
| B19 | vox-1eg.16.94 | Docs for Part B: combat.md "As built", health.md link, AGENTS.md rows (L13) | H |

### 4.3 C: items, inventory, loot, dungeon encounters

| Local | Bead | Title | Role |
| --- | --- | --- | --- |
| C1 | vox-1eg.16.34 | Item catalogue: weapon, ammo, consumable groups, four items | H |
| C2 | vox-1eg.16.35 | Gear data and inventory rules (pure) | S |
| C3 | vox-1eg.16.36 | Wire: inventory, item actions, drops (appended, no bump) | S |
| C4 | vox-1eg.16.37 | Server bag store: shared `bags.db`, equipment, inventory on join | S |
| C5 | vox-1eg.16.38 | Server: equip, unequip, use items | S |
| C6 | vox-1eg.16.39 | Loot tables: the one loot module and `data/loot.json`, deterministic rolling | S |
| C7 | vox-1eg.16.40 | Server: ground drops, pickup, dropping items | S |
| C8 | vox-1eg.16.41 | Encounter plan: markers reach the server, pure room plans | S |
| C9 | vox-1eg.16.42 | Crypt agent files, `combat` blocks and dungeon settings (data) | H |
| C10 | vox-1eg.16.43 | Server: encounters by room, boss (`crypt_lord`) in the goal room, chests | S |
| C11 | vox-1eg.16.44 | Server: loot from dead agents (the only roller) | S |
| C12 | vox-1eg.16.45 | Client: inventory state and the Bag screen | S |
| C13 | vox-1eg.16.46 | Client: HUD strip, loot toasts, ground drops | S |
| C14 | vox-1eg.16.47 | Directory: instances-per-hour setting for M1 testing | S |

### 4.4 D: quests, the M1 chain, the open dungeon, talk, the acceptance

| Local | Bead | Title | Role |
| --- | --- | --- | --- |
| D1 | vox-1eg.16.48 | `vox_core::quest`: grammar, checks, state, events | S |
| D2 | vox-1eg.16.49 | Dialogue: quest and item conditions and effects | S |
| D3 | vox-1eg.16.50 | Directory: quest progress store and routes (owner-merge) | S |
| D4 | vox-1eg.16.51 | World server: quest office and runtime, saved on each change (owner-merge) | S |
| D5 | vox-1eg.16.52 | World server: quest effects, facts, reach, `quest_killed`, rewards | S |
| D6 | vox-1eg.16.53 | `ToClient::Quests` (with `step_id`) appended last, sent with markers (wire) | S |
| D7 | vox-1eg.16.54 | Client: quest store, corner tracker, minimap markers | S |
| D8 | vox-1eg.16.55 | Client: journal panel and `Action::Journal` | S |
| D9 | vox-1eg.16.56 | The M1 chain as data: quest, giver, dialogue (exact lines) | H |
| D10 | vox-1eg.16.57 | Generated dungeon: open top and an exit doorway behind the spawn | S |
| D11 | vox-1eg.16.58 | Diablo camera: click a person to walk up and talk (needs vox-p2k.5) | S |
| D12 | vox-1eg.16.59 | Witness: move its tests out, add the play vocabulary (`bag`, `bag gained`, `goto_marker`, `pickup`) and parser | S |
| D13 | vox-1eg.16.60 | Witness runner: play commands and a player mode for scripts (owner-merge) | S |
| D14 | vox-1eg.16.61 | Directory: solo party for a lone player entering a dungeon (owner-merge) | S |
| D15 | vox-1eg.16.62 | The M1 rig: `tools/dev/m1_accept.sh` (owner-merge) | S |
| D16 | vox-1eg.16.63 | `m1.witness`, its parse test, the checklist entry | H |

### 4.5 Render: the top-down profile (existing beads, label m1)

| Local | Bead | Title | Role |
| --- | --- | --- | --- |
| P1 | vox-p2k.1 | Frame log: every pass, entity counts, render scale | S (existing) |
| P2 | vox-p2k.2 | Commit the top-down bench (also a view of the generated dungeon, run after D10) | S (existing) |
| P3 | vox-p2k.5 | Diablo as the default camera (a `--witness` or `--script` run keeps first person) | S (existing) |
| P4 | vox-p2k.4 | Far plane fitted to zoom | S (existing) |
| P5 | vox-p2k.6 | Top-down render profile, sky re-anchored | S (existing) |
| P6 | vox-p2k.7 | Cascades and casters fitted | S (existing) |
| P7 | vox-p2k.9 | Post stack by camera and tier | S (existing) |

The render beads have no new beads (they are named P1 to P7 so they do not collide with the review
titles RD1 to RD6). Their order is set by these edges, which the lead added once: `vox-p2k.4`
depends on `vox-p2k.2` and `vox-p2k.5`; `vox-p2k.6` on `.4`; `vox-p2k.7` on `.6`; `vox-p2k.9` on
`.7`. The chain starts at `vox-p2k.1` (`.2` depends on it). The edges are real: `detail.rs` is
touched by `.6` and `.9`, `bins/vox-client/src/lib.rs` by `.4`, `.6` and `.9`, and `outdoors.rs` by
`.6` and `.7`. `vox-p2k.5` is also needed by D11. Each render bead says that listed files may not
grow and ends with `bash tools/ci/file_budget.sh`.

`vox-p2k.4` (far plane fitted to the zoom) is parked on branch `m1/P4`; its speed-up target moved
to `vox-p2k.6`, which no longer waits for it in practice.

Results of the top-down beads, from the bench (`tools/dev/topdown_bench.sh`). Each number is a
single run on an AMD Radeon 890M laptop, so read them as a direction, not a measurement with an
error bar.

| Bead | View | Before | After |
| --- | --- | --- | --- |
| `vox-p2k.6` | home `diablo13_default`, frame median | 28.1 ms (the audit's `home.diablo13_high`; the desktop default is High) | 9.65 ms (first run), 12.77 ms (after its fix round) |
| `vox-p2k.6` | GPU main opaque | 11.6 ms | 2.73 ms (first run), 4.94 ms (after its fix round) |
| `vox-p2k.6` | `far_rings` | about 11,500 (the audit); about 10,000 in the p2k.4 runs | 0 |
| `vox-p2k.7` | zoom 13, frame median (idle machine, against `m1/integration`) | 10.20 ms | 9.34 ms |
| `vox-p2k.7` | zoom 13, GPU main opaque | 2.59 ms | 2.20 ms |
| `vox-p2k.7` | zoom 45, frame median | 7.77 ms | 10.00 ms (worse; noted, not fixed here) |

### The M1 performance gate, measured 2026-12-23 and 24

**Passed, against the proposed target** (median frame 16.7 ms or less at zoom 13, default tier, and
no far rings, on the Home tile and the generated dungeon; the owner sets the real target).

`tools/dev/topdown_bench.sh`, 600 frames a run after an 8 s warm-up (45 s in runs 4 and 5), vsync
off, on the same AMD Radeon 890M laptop with nothing else building. The code is `m1/integration`
with bead `vox-1eg.16.138`; what merged after it changes nothing Home draws. `diablo13_default`:

| Run | Home: median / p95 ms | `far_rings` max |
| --- | --- | --- |
| 1 | 15.88 / 23.14 | 0 |
| 2 | 15.01 / 18.93 | 0 |
| 3 | 8.61 / 10.76 | 0 |
| 4 (45 s warm-up) | 8.94 / 10.91 | 0 |
| 5 (45 s warm-up) | 9.08 / 11.36 | 0 |

The generated dungeon, measured on 2026-12-24 with `vox-1eg.16.141` (its new light and lower rock),
standing in the boss room:

| Run | Dungeon: median / p95 ms | `far_rings` max |
| --- | --- | --- |
| 1 | 5.35 / 6.07 | 0 |
| 2 | 5.74 / 6.44 | 0 |
| 3 | 5.58 / 6.14 | 0 |

**The dungeon's figures before 2026-12-24 (3.8 to 4.4 ms here, and any earlier `dungeon` row) are not
valid:** the bench stood at the crypt's outer corner, where a plain world starts a player, looking at
little but sky. It now goes to the boss room. No monster is in view: they come only in a party's own copy.


**After merging `main` (0.8.6, with its new foliage), 2026-12-25,** the code this milestone ships, 20 s
warm-up. Another program was building on the machine that evening, so a run counts only if no compiler
ran during it (three of six; the others are not listed):

| Run | Home, zoom 13: median / p95 ms | Home, zoom 45 | Dungeon, zoom 13 | Dungeon, zoom 45 | `far_rings` max |
| --- | --- | --- | --- | --- | --- |
| 1 | 10.14 / 92.58 | 10.84 / 54.86 | 5.52 / 5.89 | 4.59 / 5.13 | 0 |
| 2 | 8.99 / 10.81 | 9.39 / 12.26 | 5.39 / 5.92 | 4.59 / 5.07 | 0 |
| 3 | 9.41 / 11.31 | 9.88 / 12.49 | 5.32 / 5.87 | 4.64 / 5.12 | 0 |

Run 1's Home medians pass, but 138 and 222 of its 600 frames took over 16.7 ms: something stalled it, and
what is not known. The notes below are on the runs before the merge.

- **Home is about 9 ms, with slow runs near 16 ms.** In run 1 only `diablo13_default` was slow; its
  variants took 5.8 to 8.9 ms. In run 2 `diablo13_farOff` (16.60 ms) and `diablo13_noCloudSh`
  (12.64 ms) were slow too. A slow run also turned up once in
  `home.diablo45_default` (run 4, 16.63 ms). The cause
  is not known. Two guesses: the desktop pacing the window near the display's 60 Hz, or the host
  still making the tile's ground (Home's default is the first view a fresh host serves, and it was
  not slow after the 45 s warm-up). In the slow default runs 255 and 171 of the 600 frames took
  over 16.7 ms.
- **Zoom 45 on Home** is 8.64 to 9.39 ms in four runs and 16.63 ms in one.
- The generated dungeon is about 5.5 ms at zoom 13 and 4.9 ms at zoom 45, well inside the target.

## 5. Order

Waves are the earliest start by dependency, as `bd` has them after the review fixes, with as many
writers as you like. `bd ready` is the truth. Review beads are left out.

- **Wave 1:** A0, A1, A7, A8, B1, B5, B7, C1, C14, D1, D2, D3, `vox-p2k.1`, `vox-p2k.5`.
- **Wave 2:** B2 (B1), B8 (B7), B10 (B1), C2 (C1), D9 (D1, D2), D12 (A0), D14 (C14), `vox-p2k.2` (`.1`),
  `vox-p2k.3` (A1; A2).
- **Wave 3:** A3, B3, B4, C3 (C2, B10), C6, `vox-p2k.4` (`.2`, `.5`).
- **Wave 4:** B9, B11, B15, C4, C8, `vox-p2k.6` (`.4`).
- **Wave 5:** A4 (after C4: `config.rs`), A9a (A8, B15), B16, C5, C9, `vox-p2k.7` (`.6`).
- **Wave 6:** A9b, B17, C7, D4 (D1, D3, D9, A0, A4: the `Event` enum), D10 (C9), `vox-p2k.9` (`.7`).
- **Wave 7:** B12, B18, C12 (after B18: vox-world `lib.rs`), D11 (B15, `vox-p2k.5` and A9b: `controls.rs`), `vox-p2k.28` (A15; after C7: `sim_tick.rs`).
- **Wave 8:** A5 (after `vox-p2k.28`), B13, C13 (after B18), D5 (after B12 and C7: message.rs).
- **Wave 9:** B14 (after D5), C10 (after D5, B12 and D10), D6.
- **Wave 10:** C11 (after B14 and C10), D7 (after C12, C13 and D6), `vox-p2k.14` (A6).
- **Wave 11:** A10, D8 (after C13), D13 (after D7: the client quest store).
- **Wave 12:** A11, D15.
- **Wave 13:** D16.
- **After that:** A12, A14, A13, then A18 and A2b, A16, A17, B19 (the docs last), and the reviews.

D14 is not in wave 1: it waits for C14, because both edit `game.rs` near `INSTANCES_PER_HOUR`
(`game.rs:1646`). The render beads `.4`, `.6`, `.7` and `.9` come in waves 3 to 6.

**Critical path to `m1.witness`:** C1 -> C2 -> C3 -> C4 -> C5 -> C7 -> B12 -> D5 -> D6 -> D7 -> D13 -> D15
-> D16 (thirteen beads; D13 reads D7's client quest store, and D7 also waits for C12 and C13, which follow B18 and D11). B12 sits on it because D5 edits `world/message.rs` after B12 (L9). D15 also
needs D14, D9, D10, C10 and B11; D16 also needs D7 and D8, which come close behind the path
(D8 after C13). The `m1.witness` run itself needs B14 (the death hook that calls `quest_killed`) and
C11 (the loot) closed: no step of the script passes without the kill credit and the coins, though
neither bead is a dependency of D15 or D16, which only write the rig and the script (RR9). C10 is
after D5 in the `message.rs` order (RR4) although it no longer edits that file.

**The A tail** (A10 -> A11, then A12 and A14, then A13, then A18, A2b, A16, A17) starts after D6 and B12; A12 also follows A9b.
It does not gate `m1.witness`, but A10 is the one protocol bump, so it gates the M1 release. B19
(docs) comes last.

## 6. Reviews

Review gate (L4): every writer bead is reviewed on its own before it closes. When its acceptance
passes, an `opus-5-5:high` reviewer (agent [`vox-reviewer-opus`](../../.pi/agents/vox-reviewer-opus.md))
reviews that bead's diff, and the verdict goes in the bead's notes. A `blocker` or `major` finding
sends the writer back and the review runs again; the bead closes on `PASS`. The group beads below
are a final whole-group pass, run after all their writer beads close. They gate the epic, not the
writers. The reviews are child beads of `vox-1eg.16`.

Owner merge (L10): D3, D4, D13, D14, D15 and A10 (label `owner-merge`) are opened as pull
requests, marked ready for review, and left for the owner to review and merge, whatever their
review verdict (AGENTS.md, Merging pull requests).

| Review | Covers | Focus |
| --- | --- | --- |
| RA1 `.64` | A1, A2, A3 | Does the tool measure what it claims (A16 is in RA7: it depends on A13) |
| RA2 `.65` | A0, A4, A15 | Verbatim `Config` move; coalescing; mandatory steps never shed |
| RA3 `.66` | A5, A6, A7 | Filtering rules, latest-wins, no freeze on the client |
| RA4 `.67` | A8, A9a, A9b | Same walk as before; fixed-step accumulator |
| RA5 `.68` | A10 to A13, A2b | One bump; caps; the time bank; `--trust-moves` and witness paths unchanged; no `Moved` in shadow mode, and a `world:goto` under `--trust-moves` is not undone |
| RA6 `.69` | A14, A18 | Clamp; no interpolation across a teleport; `Who` is B1's; seams wired |
| RA7 `.70` | A16, A17 | The final table is honest; docs against the code |
| RB1 `.71` | B1 to B4 | Arc maths; resource edge cases; caps; NaN; wasm |
| RB2 `.72` | B9 | Tunnelling; self-hit; no loot code in Part B |
| RB3 `.73` | B5, B7, B8, B11 | B7 is a pure move; entity kept on death; no `loot` field |
| RB4 `.74` | B10 | Variant order; `sane_*`; droppable choice |
| RB5 `.75` | B12 to B14 | Security: server decides every hit; `pvp_allowed` false; `on_agent_died` fires once |
| RB6 `.76` | B15 to B18 | Line budgets; walk and build unchanged with combat off |
| RB7 `.77` | all B (after B19) | Whole-feature pass, run by the lead |
| RC1 `.78` | C1, C2, C6 | Untrusted data; overflow in stack maths; C6 is the one loot module |
| RC2 `.79` | C3 | Variants appended last; caps on both sides |
| RC3 `.80` | C4, C5, C7 | No duplicated items; the `:memory:` hazard; every base the host builds (planet tiles too, RR8) has `bag_db`; the import runs once; shop unchanged |
| RC4 `.81` | C8 to C11 | Determinism; no double spawn; chest used once (C10 fills C7's `prop_used` stub, no `message.rs` edit); C11 the only roller, for the killer's party; `encounter_solo_winnable` passes |
| RC5 `.82` | C12, C13 | Pure functions tested; `Action` order; wasm check |
| RC6 `.83` | C14 | Default unchanged |
| RD1 `.84` | D1, D2 | Caps; refusal tests; no panic on hostile JSON; `crypt_lord` |
| RD2 `.85` | D3 to D5 | CAS and 409; each change saved, flush on leave a backstop; D5 does not depend on B14; budgets; secrets not logged |
| RD3 `.86` | D6 to D8 | Append-only; `sane_quests` and `step_id`; one-line `receive.rs` arm that replaces D6's placeholder; `Action` order |
| RD4 `.87` | D9, D10 | Quest text and exact dialogue lines against code; boss name agrees; the boss step has an objective marker; exit is behind the spawn and arrives where the hand-built crypt's does |
| RD5 `.88` | D11, `vox-p2k.1`, `.2`, `.4`, `.5`, `.6`, `.7`, `.9` | No camera regression (witness runs keep first person); new frame-log columns filled; bench numbers recorded; D11 after B15 and A9b |
| RD6 `.89` | D12 to D16 | Witness allow-list untouched; no secret on a command line; owner-merge lines; the `bag`, `bag gained`, `goto_marker` and `pickup` steps |
| Plan `.90` | the bead set and this file | P0. Checks the beads against the sizing files |

## 7. Owner decisions and their defaults

Each default is what the bead implements. The owner can change it before the bead lands.

| Question | Default | Bead | Source |
| --- | --- | --- | --- |
| Models | Sonnet writes code, haiku data, opus reviews; an M1 exception to AGENTS.md | all | The owner's request, 2026-12-19 |
| Authoritative movement | `--authoritative-moves` off (on since 2026-12-25) | A13 | Shadow mode first (A11) |
| Pose interest | Full rate to 32 m; 10 Hz out to the receiver's view radius; nothing beyond. Raid party: 5 Hz at any distance. Watchers: 10 Hz. Joined and Left stay global. | A5, A6 | Sizing A, decision 4 |
| Fast tick | 25 Hz (`--fast-hz`) | A4 | Sizing A |
| Governor budget | 60 ms, per world (`"tick_budget_ms"`) | A15 | Sizing A |
| Solo dungeons | `--solo-dungeons` off; the M1 rig turns it on | D14 | Sizing D, owner decision 6.1 |
| Instance cap | `--instances-per-hour` 3; the M1 rig passes 30 | C14, D15 | Sizing C |
| Warden | Yard files (`data/levels/yard.agents/`). A fresh tile gets him. The live tile (39,154) does not gain him from a place that is already marked: an editor places him or the tile is reseeded | D9 | Sizing D, risk 2 |
| Bag | `bags.db`, one per host; per account, not per character | C4 | Sizing C, decisions 1 and 3 |
| Perf gate | Median frame 16.7 ms at zoom 13 on the Home tile and the generated dungeon, default tier. A proposal, met on 2026-12-23 and again after merging main on 2026-12-25 (section 4, the M1 performance gate); the owner confirms the target | P2 | Sizing D, section 3.3 |
| Planet shape | Cylinder in M1. Owner answer 6 (cube-sphere) is the target for M2 | (M2) | [realms-and-identity.md](realms-and-identity.md) section 9 |
| PvP | Off; the hook exists | B12 | Owner answer 2 |
| Combat default | Real time in the M1 dungeon; turn-based deferred | B1 to B18 | Owner answer 1 |

## 8. Deferred

- The cube-sphere planet (M2; [planet-scale.md](planet-scale.md)). The OIDC and realm split
  (`vox-1eg.3`). Quest progress moves with the characters then.
- Turn-based combat, magic, stealth, interrupt, block and parry (`Swing` keeps a slot for interrupts).
- PvP (the `pvp_allowed` hook; opt-in zones when it comes). Cities, city-states, federation.
- Campaigns beyond one quest chain, the bake tool, regions as a server unit, client-side ground.
- The roof cut (vox-p2k.20). Drops as entities, drag-to-arrange bag slots, icons.
- Batching many poses in one frame (`vox-6iq.5.6`, a wire change).
- `quest_gained` is built (D5) but nothing calls it in M1: the chain has no collect step.

Not deferred, though it was in the first draft: rewind. A14 keeps the position history and A18 wires
it into `BodyView::bodies(at_time)`, so the rewind is wired in M1. It is asked only for the current time (`Ability` carries no client time), so M1 makes no lag-compensation claim: that needs a client time on the wire.

## 9. Risks

1. **Walk divergence.** The client walk reads state the server does not have: biome speed, crown
   and cover slowdown, plant trunks, push from others. With the flag on, reconciliation will show visible corrections
   until A11's divergence numbers are near zero (with it off, the server sends no `Moved`). A11 and A13 are the riskiest beads. A cheaper first
   step: ship A1 to A6, A14 and A15 first. They carry the scaling gain and change no wire.
2. **The acceptance does not test authority.** The M1 rig runs `--trust-moves`, so `m1.witness` never
   exercises authoritative movement: A11 to A13's own tests cover it, A16's load table gives its cost,
   and the real-client gate (`walk_diverge_max_m` below 0.05 m) passed 13 runs of 16 on 2026-12-25 (the
   others read 0.054 m), after a failed reading on 2026-12-23 (`vox-1eg.22`). The flag is on by default. Still open: a modified client can
   walk unseen by sending junk poses (`vox-1eg.17`), and two client moves the server does not learn of
   pull the player back (`vox-1eg.20`).
3. **Decals on `BlockMaterial` are unverified.** B18 starts with a 30-minute spike. The fallback is a
   ground-draped mesh, which may look noisy on uneven terrain.
4. **Quest and reward races.** D4 saves each book change as it happens (a step change is rare) and
   flushes on leave as a backstop, so an instance's read at join finds the planet's write. A world
   that crashes before a write lands, or a crossing faster than the write's retry, can still lose
   the last quest event. Reward payment is at most once: the `paid` row is saved and confirmed
   first, and the bag is written after. A crash between the two loses that reward. So does a world
   whose own paid write was stored but whose answer was lost: it drops the claim with a warning
   naming the account and quest. If two worlds claim at once, only the one whose write was stored
   pays. It never pays twice.
5. **Size budgets are tight.** `lib.rs` is at 1384 of 1384 until A0 moves `Config` out. `controls.rs`
   is 1189 of 1200 until B15 moves the file's test module (about `:925` to the end) to `client/controls/tests.rs` (RR7). `receive.rs` is 1171 of
   1200, so each new arm is one line calling a helper. `witness.rs` is 1605 lines (its listed 1789
   is stale); D12 moves its test module (lines 1014 to 1602) to `witness/tests.rs`, keeps
   `mod runner_tests;` and takes the entry off the list. Each bead names its allowed growth and ends
   with `bash tools/ci/file_budget.sh`; a writer who needs more stops and asks.
6. **Items and pack signing.** New item models are not in the signed official pack (version 6). Until
   the owner re-signs, M1 draws items as text. Bags are per host and per account, so a sharded host
   splits them, and a second character shares the bag.
7. **Owner-merge pull requests wait for the owner.** D3, D4, D13, D14, D15 and A10 (L10) are on or
   near the critical path (D3 and D4 feed D5 to D6; D13 and D15 feed D16). Open them early and ask.
8. **One writer per file.** The shared-file chains in L9 serialise work that looks parallel (for
   example D5 after B12 and C7). If a chain stalls, the cheaper fix is to split the file, as A0 and
   B15 do, not to run two writers on it.
