# Design: server-side Luau scripting (triggers)

- **Status:** built (2026-12-03). Proposed 2026-12-02 and revised after the oracle's three rounds (see "Oracle review" at the end). The text below is the design as reviewed; "As built" lists where the code settles or differs from it. Where they disagree, the code wins.
- **Decides:** [ADR 0003](../decisions/0003-lua-triggers.md) (accepted with this note; the owner's
  decisions 1 to 6 stand and are not reopened here).
- **Builds on:** [content-packs.md](content-packs.md) (packs now carry scripts),
  [world-format.md](world-format.md) (entities, blobs), [world-editor.md](world-editor.md),
  [ADR 0002](../decisions/0002-bsn-scenes-rooms-and-openings.md) (rooms; not built).
- **Beads:** epic `vox-n4k`; the file map at the end is what the beads come from.
- **For authors:** [help/scripting.md](../help/scripting.md).

## As built

The code is in `crates/vox-core/src/trigger.rs` (the component, level and pack trigger JSON, the
action checks), `crates/vox-format/src/script.rs` (script blobs), and in `bins/vox-server/src/`:
`scripting.rs` (the Luau VM), `script_host.rs` (the host API), `triggers.rs` (the event index),
`packs.rs` (pack scripts and bindings) and the script step in `world.rs`. The host API's types are
`data/scripting/vox.d.luau`. The protocol is 17. Where the built code settles or differs from the
design:

- **"Too slow" for a straight-line stretch** (the final security review). Luau reads the clock
  only at interrupt points, so a call without loops (thousands of comparisons of long strings) can
  run far past the tick's 2 ms. The budgets run on the world thread's CPU time
  (`CLOCK_THREAD_CPUTIME_ID`, `scripting::cpu_now`), not the wall clock, so a host stall or a busy
  machine spends none of them. A call that ends more than 100 budgets (200 ms of CPU) past its
  deadline switches its trigger off at once. One that ends more than 10 budgets (20 ms) past is
  dropped (not put back) and gives its owner a strike; three strikes switch the trigger off, and one
  strike is forgiven every 36,000 script ticks (an hour). The owner of a pack binding is its pack
  trigger, so the strikes of its bindings add up. A switch-off clears the owner's strikes, and the
  map holds at most 1,024 owners (`world.rs`, `overran`, `script_too_slow`; `triggers::Strikes`).
  The CPU clock is read at every charge for real work, at every 16th interrupt point (it is a
  system call), and at any point once a millisecond of wall time has passed since the last read, so
  the stride cannot stretch a call by more than about a millisecond of work. Chunks are loaded as text only (`ChunkMode::Text`), never bytecode.
- **What a hostile script can still cost** (the bounds these rules leave). Each owner can hold two
  strikes, so a trigger may stall the world thread for up to about 0.2 s twice, then about once an
  hour: with at most 4 script packs of 64 triggers and 256 world triggers (512 owners), that is a
  burst of about 200 s once per world start (strikes are kept in memory, and an editor who
  re-enables or re-creates a world trigger starts it with none) and under 3% of the thread after it.
  A call far over (more than 200 ms of CPU past its deadline) is switched off at once; it can still
  run one long straight-line stretch, about 0.3 s with 2 MiB strings, before it is. A trigger that overruns by less
  than 20 ms gets no strike; the hog rule (out of budget on 40 of the last 50 ticks) caps that at
  about 39 ticks in 50, so a pack can keep roughly 17% of the thread (39 x 22 ms in 5 s) without
  being switched off. Both are far from the unbounded stalls before these rules.

- **Levels with triggers.** `vox_format::level::from_json_in(text, palette, &Path)` reads each
  script a trigger names from the level's `<stem>.scripts/` folder. It is native only (it has no
  wasm32 build). `Level::from_json` refuses a level with triggers, as does
  `vox_core::level::entities`; `entities_with` takes a resolver that gives each script's hash.
- **The Crypt.** Because of that, the Crypt cannot be seeded from `data/levels/dungeons/crypt.json`
  with `level::entities`. Its world folder (`data/worlds/dungeons/crypt`, made by `vox-convert`)
  is used, and `vox-host` prefers `worlds/dungeons` to `levels/dungeons` when the folder exists.
- **No `pcall` or `xpcall`.** They are not in the allow-list (`GLOBALS` in `scripting.rs`).
- **`string`.** `string.find` takes plain text only (the fourth argument must be true). The pattern
  functions are gone. `string.split` makes at most 4,096 pieces, and its pre-scan stops after
  8 MiB of compares (`SPLIT_WORK`), refusing the split as if it had too many pieces.
- **Known limits of the wrappers.**
  - `table.clone`, `table.maxn` and `table.clear` are charged by the entries a `pairs` walk
    finds (counted up to 4,096), but Luau scans every slot. A script can leave empty slots behind,
    so the work can exceed the charge. The 2 ms deadline bounds it. (`table.find` is charged by
    the sequence length from `init`.)
  - `string.format` is checked after its result is built. The values it formats are already in
    memory, so the memory limit bounds that step.
  - `table.concat` counts each number as 32 bytes against the 64 KiB cap.
- **The tick.** All calls of a tick share a 2 ms deadline (`SCRIPT_TICK_BUDGET` in `world.rs`),
  read at every 16th interrupt point and once a millisecond (see "Too slow" above). At most 32 calls run a tick. A call the deadline refuses goes
  on a carry list and is called first on the next tick (the index adds its own events only while
  the list is under 32). The first-call rule: a call that began the tick (no call before it had
  reached a script) and still overran counts as a failure of its trigger; any other refused call
  is only put back and counts for nothing. When the 2 ms ran out on 40 of the last 50 ticks (a
  window, not a streak), the trigger whose calls took the most time over those ticks is switched off
  as "too slow" (`triggers::Index::hogged`).
- **Owner recheck.** Every 60 seconds the world asks the directory whether the owners of its
  enabled Account triggers (those with an `owner`) are still editors. A no switches their
  triggers off ("owner is no longer an editor"). The check fails closed: an Account trigger runs
  only while its owner's latest answer is yes and under 10 minutes old, so with no answer for
  10 minutes the owner's triggers wait (paused, logged once, not switched off) until an answer
  comes. A world with no directory (local play) runs them all.
- **Pack triggers.** A pack trigger is not an entity. The world gives each (pack, trigger) a
  virtual id from `0x4000_0000` and each binding of a trigger to a placed prop one from
  `0x8000_0000` (`packs.rs`); entity ids are far below both. The index watches the binding ids.
  A pack trigger's off state and failure window are per (pack, trigger), kept in `trigger_state`
  under `p<pack>/<name>`; its state for one prop is the row `p<pack>/<name>/<prop>`. A `/` in a
  pack trigger's name is refused when `triggers.json` is parsed, since it would make two keys
  the same.
- **State rows.** When a binding goes (its prop is removed, or no longer is a prop), its row
  `p<pack>/<name>/<prop>` is deleted with it. `Entities::prune` also deletes the rows of a
  prop that is gone, but only for packs the world requires now: a pack no longer required keeps its
  rows. A row for a pack trigger that no longer exists in the pack is not deleted.
- **Load-time errors.** An error in a script's top level (which runs once when its instance is
  made) switches its trigger off at once as `would not compile (<message>)`, since it would fail
  the same way on every call. Only a compile or top-level error does this. Errors inside a handler
  count as failures (5 in 600 script ticks switch the trigger off).
- **Names and accounts.** An applied block edit is logged under the name `script:<trigger name>`
  with the owner's account (none for World triggers). It never counts toward the player's
  Authority (`net.count` is not touched).
- **The first scripted trigger.** The Crypt's `altar` and the example pack `source/packs/crate-counter`
  are built as designed below (`data/levels/dungeons/crypt.scripts/altar.luau`; tests
  `bins/vox-server/tests/crypt_altar.rs` and `pack_script.rs`).

## What it is for

Worlds should react: an altar lights when the party reaches it, a plate lights a lamp, a
trap, a notice when you walk into a room. Today the only "when this, do that" is a dungeon's
objective (`bins/vox-server/src/world.rs:4441`, `reach` at `:2036`). This note turns that into a
small, checked, server-only scripting system.

The rules the owner fixed:

- Scripts run **only on the world server** (`vox-server`), in **Luau** through `mlua`. Clients get
  trigger entities (the editor will show them later) and never run them. No piccolo, no client VM.
- Scripts come from **levels** (`world.triggers`, scripts beside the level file) and from
  **content packs** (`scripts/*.luau`, `triggers.json`). Content packs stay at schema 1; nothing
  was published, so v1 is amended in place ([content-packs.md](content-packs.md), a, i and k).
- No editor UI now. Writers of triggers today are levels, packs, and a world's owner or editors
  putting ordinary entities in Advanced mode. Plot builders get no scripts.

What exists already (checked in the tree):

- (Before the work.) `mlua = { version = "0.12", features = ["luau", "send"] }` is a workspace dependency
  (`Cargo.toml:43`) and `bins/vox-server/src/scripting.rs` held the spike (bead `vox-n4k.1`): a
  sandboxed `Vm` with an interrupt budget and a memory limit, eight tests, called by nothing.
  `send` is what lets a `Lua` live in `WorldState`, which is built on one thread and moved to the
  world thread (`bins/vox-server/src/lib.rs:551-553`).
- The spike counts **interrupt calls**: Luau calls the interrupt on function calls and loop
  back-edges, not on every instruction (`scripting.rs:7-9`). The budget below is in those units.
- There is **no Room or Opening** in code (ADR 0002 is proposed; `grep` finds neither type), so
  `Watch` has neither variant yet (see Data model).
- There is **no `use` of a prop and no `switch` behaviour** on the server: a prop's `state` changes
  only by an entity `Put` (`docs/design/props.md:117`, behaviours "partly built"). A `use` event
  therefore needs a new message (protocol 17, below).
- The wire protocol was **16** when this was written; it is **17** now (`PROTOCOL`, `crates/vox-core/src/wire.rs:48`).

## Decisions at a glance

| # | Decision |
| --- | --- |
| 1 | Luau on the world thread: one VM for the world's own scripts (level and editor triggers) and one VM per required pack that has scripts. Each has an **allow-list** of globals that is **frozen all the way down**, and each trigger gets its own frozen environment. |
| 2 | A script's actions are **buffered** during a call. They are judged in order against the start state plus the call's own earlier actions, and **all are applied or none** (two phases). Reads see the world as it was at the start of the call. |
| 3 | Every action is judged by one pure function in `vox-core` (`trigger::check_action`) under the trigger's **authority**: World, an editor account, or a restricted Pack authority. |
| 4 | Pack triggers are **virtual**: they bind to props that **only that pack defines**, are not entities, and have the Pack authority (no block edits, no moves, no doorways, no objective). |
| 5 | Script blobs are in the world's blob store (named by hash), in the SQLite `scripts` table, and named by each snapshot manifest. |
| 6 | Protocol **17**: `Component::Trigger`, `ToServer::Use`, `EntityWhy::NoSuchScript`. Hard bump. |
| 7 | A trigger that fails 5 times in 60 s, runs out of memory, or does not compile is switched off, with a reason kept on the entity. |
| 8 | Changing a trigger (other than pausing it) makes the editor who changed it its owner, so rights never outlive the person who last chose them. |

## Data model

### The component

`crates/vox-core/src/trigger.rs` (new, with a `//!` doc), re-exported from `lib.rs`.
`Component::Trigger(Trigger)` is appended **last** in `Component` (index 7: after `BiomePaint`,
`crates/vox-core/src/entity.rs:254`), name `vox::Trigger`, `Trigger::VERSION = 1`.

```rust
pub struct Trigger {
    /// shown in the editor and the log: at most MAX_NAME (32) characters, no control characters
    pub name: String,
    pub watch: Watch,
    /// which events it wants; must be a non-empty, duplicate-free subset of what `watch` allows
    pub on: Vec<On>,
    /// the script: the first 16 bytes of the BLAKE3 of its source (vox_format::Hash, store.rs:38).
    /// In JSON (levels, packs) it is written as the file stem, `altar`, never with `.luau`
    pub script: [u8; 16],
    /// a global function of that script: `[A-Za-z_][A-Za-z0-9_]{0,31}`
    pub func: String,
    /// a JSON object as text, at most MAX_PARAMS (4096) bytes (postcard cannot carry a
    /// serde_json::Value; Settings does the same, entity.rs:117-122)
    pub params: String,
    /// the editor who last changed it (anything but pausing it); None: it came from a level
    /// file and nobody has changed it since (World authority)
    pub owner: Option<u64>,
    /// false: never called. Set false by the runtime on switch-off, by an editor to pause it
    pub enabled: bool,
    /// why the runtime switched it off, at most MAX_OFF (160) characters; None while enabled
    pub off: Option<String>,
}

pub enum Watch {
    /// cells min..=max, each side 1 to MAX_BOX_SIDE (64) cells (min <= max per axis)
    Box { min: [i32; 3], max: [i32; 3] },
    /// one placed prop (the entity must be a Prop when it is placed; if it is later removed the
    /// trigger simply never fires and the editor can show it)
    Prop { prop: EntityId },
    Channel { channel: u16 },
    /// every N seconds, 1 to 3600
    Timer { every_s: u16 },
}

pub enum On { Enter, Leave, Use, State, Signal, Tick }
```

Which events each watch may listen to (checked by `validate`):

| Watch | Allowed `on` | Fires when |
| --- | --- | --- |
| `Box` | `Enter`, `Leave` | a player's checked position moves into or out of the box, or the player leaves the world |
| `Prop` | `Use`, `State` | a player uses the prop (`ToServer::Use`); the prop's `state` changed (any cause) |
| `Channel` | `Signal` | `vox.channel.send` on that channel (and, once the `switch` behaviour exists, a switch) |
| `Timer` | `Tick` | every `every_s` seconds of script ticks |

**Rooms and openings (ADR 0002).** `Watch::Room { room: EntityId }` and `Watch::Opening { .. }`
are reserved. When `Room` exists, a later bead appends it as the **last** variant of `Watch`,
allows `Enter` and `Leave`, and tests "inside" against the room's boxes; `Opening` is the same
once that type exists. Until then a room is written as a `Box` (or several triggers). Appending
last keeps postcard's variant numbers (`entity.rs:2-4`).

**Rules in `Trigger::validate`** (called by `Component::validate`, `entity.rs:~330-420`; `tidy` strips
control characters from `name`, `func`, `off` as it does for other components):

- `name`, `func`, `params` (a JSON **object**, depth at most 8, so it can be a Lua table), `off`
  within the caps above; `enabled` with `off: Some(_)` is `Invalid`.
- `Box` corners within a new `MAX_TRIGGER_COORD` (1,048,576 blocks either way, a proposal; it is
  measured in blocks, unlike `MAX_PAINT_CELL`, `entity.rs:219`, which is in 4 m cells) and
  sides within 1 to 64; `Timer` within 1 to 3600; `on` as the table says.
- A new `EntityWhy::NoSuchScript` (appended **last**, after `NoSupport`, `entity.rs:455`) is
  returned by the server when `script` names no blob the world holds (below).

**Where it lives and its caps.**

- `position()` (`bins/vox-server/src/entities.rs:313`) is the box's `min` corner for `Box`, else
  `None` (the zone is 0,0, as for Settings). So the **caps are**: `MAX_TRIGGERS_PER_ZONE = 64`
  (counted per zone key by `Entities::zone_count`, `entities.rs:171`, so the non-positional ones
  share zone 0,0) and `MAX_TRIGGERS_PER_WORLD = 256`. The world-wide cap and the script-known
  check go in `judge` (`world.rs:4108-4214`, beside the Objective and Settings special case at
  `:4176`). They also count against `MAX_ZONE_ENTITIES` (4,000, `edit.rs:17`).
- `rescale::component` (`crates/vox-core/src/rescale.rs:84-117`) multiplies a `Box`'s corners by
  the block-size factor like `Node.at`, then clamps each side to 64 cells (a scaled side can pass
  it) and each corner to `MAX_TRIGGER_COORD`; the other watches are unchanged.
- `edit::check_put` (`edit.rs:301`): only `Role::Editor` may put or remove a Trigger (a builder
  already falls into `_ => Err(NotYours)`, `edit.rs:397`; `check_remove` has one arm per kind,
  `:489` and after). **Owner rule (decision 8):** a new trigger names the placer as `owner`. A `Put`
  that changes a Trigger in **any way other than setting `enabled` from true to false** sets
  `owner` to the editor making it (the check refuses a `Put` that names someone else). So
  retargeting a trigger, re-enabling a switched-off one, or editing a level's trigger makes it
  that editor's, and it then runs with that editor's rights and ends with them. (This differs from
  `Prop.owner`, which an edit keeps, `edit.rs:335-340`: a prop has no rights of its own, a
  trigger has.) Any editor may pause a trigger. A `Remove` needs an editor.
  The cell checked for reach is `Box.min`; the others have no place and are checked like Settings.

### Authority (whose rights)

```rust
pub enum Authority {
    /// a trigger from the world's own level file, unchanged since (owner None): an editor's
    /// rights, never revoked
    World,
    /// a trigger an editor placed: that account's editor rights, rechecked while it runs
    Account(u64),
    /// a pack's trigger: the restricted rights below
    Pack { pack: String },
}
```

- **World** and **Account** act as `Role::Editor` would: any cell in the world's bounds that is not
  in someone else's plot (the same refusal as a block edit, `claimed`, `world.rs:4493`),
  props, channels, notices, moves, doorways, the objective. **Rule: their block edits are not
  subject to the player-facing `build` switch** (`building_allowed`, `world.rs:6453-6455`): that
  switch stops players building, and a world that turns building off for players still wants its
  own scripts to rebuild it. Palette, bounds, plots and rates still apply. (No level uses this
  yet: the Crypt does not change its `build` setting, see "The Crypt's altar".)
- An **Account** trigger is only placed or changed by an editor (the owner rule), so it can never
  hold more than the editor had. If the editor loses the rights later it must stop, and the check
  **fails closed**: every 60 s the world asks the directory the same question it asks for an edit
  (`GET /api/world/<world>/editor?account=<n>`, `bins/vox-server/src/connection.rs:398`; today
  cached 5 s, `lib.rs:109`) for each distinct owner. An answer of `false` switches that owner's
  triggers off with the reason "owner is no longer an editor". An Account trigger **does not run
  after the world opens until its owner has had a first positive answer**, and is **paused
  (not run, not switched off) after 10 minutes with no answer at all**, until one comes. A world
  with no directory (`cfg.directory` is `None`, local play) does not recheck and is exempt.
  This needs a new `Event` variant that carries no connection (the existing `Event::Editor`
  carries one, `lib.rs:303`, handled at `world.rs:974`).
- **Pack** may only: read within 16 m of the bound prop; `vox.props.set_state`
  on props **of its own pack** (their hash is defined by that pack alone, see "Prop identity"
  below) within 16 m (`in_blocks(16.0)`) of the bound prop; `vox.notice` to players inside
  16 m of the bound prop; `vox.after`; `vox.log`; its own state.
  A World or Account trigger reads anywhere in the world's bounds (a trigger on a prop, channel or
  timer has no "area"). ADR 0003 decision 3 says "blocks in the trigger's area"; this widens it
  for those triggers, and the read caps below bound the cost.
  **Why this and not the world owner's rights:** a pack is a stranger's file that a moderator
  approved for *content*, and an owner requires it for its props. Letting it fill blocks, move
  players, send them through doorways or end a raid would hand a pack author the world. Level
  scripts and editors, who are the world's own, are the way to do those. A pack can be asked to do
  more later by a **new pack schema**, with its own review.
- **Prop identity (a pack's props are its own only).** `PropLibrary.defs` is one map from hash to
  definition with no record of where a hash came from (`props.rs:96-99`, `add_pack` at
  `:125-136`), so a pack that lists the base's Crate, or another pack's prop, would otherwise bind
  its triggers, and its `set_state` rights, to props it does not own. The loader therefore keeps
  an **origin** for every hash (base, or the pack that defined it) and a pack's trigger is bound
  only to hashes whose **only** origin is that pack. A `watch.prop` that is also in the base
  catalogue or in another required pack switches the trigger off at load, with the reason "its
  prop is not only this pack's"; a `set_state` on a prop of any other origin is a refused
  action (a failure).

## Script blobs

- **Source** is UTF-8 text, at most `MAX_SCRIPT = 64 * 1024` bytes, no NUL and no control
  characters except `\n`, `\t`, `\r`. `vox_format::script::hash(&[u8]) -> Hash` is
  `Hash::from_blake3(blake3::hash(bytes))` (`store.rs:41`), the same 16-byte name zones and props
  use. Checking happens before hashing.
- **Where it is kept** (new `crates/vox-format/src/script.rs`):
  - In the world's SQLite: `scripts(hash BLOB PRIMARY KEY, source BLOB NOT NULL)`, created beside
    `create_tables` (`entities.rs:44`), written in the same transaction as the entities in
    `WorldState::flush` (`world.rs:1014`), parameterised like every other statement. At most 64
    scripts per world (`MAX_SCRIPTS_PER_WORLD`).
  - In **snapshots**: `Manifest` gets `scripts: Vec<Hash>` (`#[serde(default,
    skip_serializing_if = "Vec::is_empty")]`, `store.rs:177-199`; an old manifest reads as empty).
    The blobs go in the same `blobs/<2 hex>/<hash>` keys as zones through `put_once`
    (`store.rs:327`), and `Snapshots::prune` names them (`store.rs:411-430`) so a script a kept
    snapshot needs is never deleted. A new `Snapshots::take_with(.., extra: &Extra)` carries
    `packs` and `scripts`; `take` and `take_with_packs` call it. `scripts` is not part of `root`,
    as `packs` is not. Restore reads them back into the table.
  - A **pack's** scripts are not in the world's table or snapshots: the pack is required by hash
    and is loaded from `--packs` at each start, as pack props are (`props.rs:126`). They are
    compiled in the pack's own VM (below) and their hashes join the world's *known* set.
- **How a script gets there.** Three ways:
  - A **level** brings its scripts (below).
  - An **editor** uploads one: `ToServer::PutScript { id, source }` (protocol 17), answered with
    `ToClient::ScriptDone { id, hash }` when kept, or `EntityRefused` (`crates/vox-core/src/wire.rs`).
    Only an editor may send it: a builder is refused `NotYours`, and advanced rights are asked of
    the directory as for any edit. It takes the sender's edit rate (`TooFast`). The world checks the
    source (`vox_format::script::check`: at most `MAX_SCRIPT` bytes, and in practice a little less, since the whole message must fit `wire::MAX_MESSAGE` (64 KiB); UTF-8, no control characters
    but tab, newline and carriage return; else `Invalid`, with no notice), then compiles it once in
    its VM (`Vm::compile`). A script that does not compile is `Invalid` and is not kept; the sender
    also gets a notice with the first line of the error, its paths removed. A kept script is stored
    as a level's is. A world holds at most `MAX_SCRIPTS` (64) scripts: a new one past that is
    `TooMany`, and a script it already holds is answered as kept. The page sends `put_script` and
    hears `script_done` or `script_refused` (`crates/vox-world/src/editor/bridge.rs`). The page's
    Scripts panel offers the upload (see "Editor panel (as built)" below).
  - A Put of a **Trigger** can name a script the world already holds: a level's, an uploaded one, or
    one of a required pack's (the server adds a required pack's scripts to the world's *known* set
    at start). Else the Put is refused with `EntityWhy::NoSuchScript`. **An editor's trigger that
    names a pack's script runs that source in the world's VM with the editor's rights**, not the
    pack's: the pack's code has been reviewed for content only (content-packs.md, h), and the editor
    who chooses it takes it on as their own code. The later editor panel must say so when it offers
    one. This is how a world owner reuses a pack's script outside its props.

## Level files

`world.triggers` in the level JSON, next to `portals` and `objective`
(`crates/vox-core/src/level.rs:56-125`). The scripts are files in a folder beside the level named
`<level file stem>.scripts/`:

```text
data/levels/dungeons/crypt.json
data/levels/dungeons/crypt.scripts/altar.luau
```

```json
"triggers": [
  {
    "name": "altar",
    "script": "altar",
    "fn": "on_enter",
    "watch": { "box": { "from": [-6, 0, -22], "to": [6, 6, -10] } },
    "on": ["enter"],
    "params": { "message": "The altar hums." }
  }
]
```

- `watch` is one of `{ "box": { "from", "to" } }`, `{ "channel": n }`, `{ "timer": { "every_s": n } }`.
  A level cannot watch a prop: levels declare no props, so there is no entity id to name (the
  editor creates those).
- `on` defaults to the only event the watch gives when there is one (`enter` and `leave`:
  both).
- At most 64 triggers per level. `script` is a file stem, `[a-z0-9_]{1,32}`, naming
  `<level>.scripts/<stem>.luau` (a pack's `triggers.json` uses the same form). Unknown keys are
  an error (a typo must not turn a trigger into nothing).
- `vox_core::level::entities` stays engine-free and cannot read files. It gets a sibling
  `entities_with(text, resolve: &dyn Fn(&str) -> Result<[u8; 16], String>)`, given a stem it
  returns the script's hash. `entities(text)` returns an error if `world.triggers` is present ("a
  level with triggers is converted with vox-convert") and removes the `triggers` key from the
  settings JSON as it removes `portals` (`level.rs:~118`). **That error breaks tests that read
  every level through `entities`**, so the bead that gives the Crypt its triggers (B14) also
  changes them: `every_level_file_converts` and `the_crypt_has_its_altar_and_a_doorway`
  (`crates/vox-core/src/level.rs:441-453, 472-482`: it asserts an Objective, which the Crypt
  loses) and the round trip in `crates/vox-format/src/level.rs:707` (it compares with
  `json_level::entities`; it must compare with `entities_with` and the level's own resolver).
  `Component::Settings` validation refuses a `triggers` key the way it refuses `portals` and
  `objective` (`entity.rs:376`).
- **Conversion.** `vox-convert` calls `Level::from_json_in(text, palette, Some(scripts_dir))`
  (`crates/vox-format/src/level.rs:143`; `from_json` stays and passes `None`). It reads each script,
  checks and hashes it, and puts `Trigger { script: hash, owner: None, enabled: true, .. }` in
  `WorldFile.entities` (RON handles the new variant through serde).
  `Level` gets `scripts: BTreeMap<Hash, String>`. `write_dir` writes `scripts/<32 hex>.luau`
  (and removes ones it no longer has, as it does zones, `level.rs:~327`); `read_dir` reads the
  folder with the caps used for zones (at most 64 files, each at most 64 KiB, each re-hashed
  and refused if it is not its name), and `check_file` (`level.rs:506`) validates the triggers.
- **Seeding.** A new world seeded from a folder (`cfg.seed_world`, `world.rs:652-654`) takes the
  folder's `scripts` into the `scripts` table in the same transaction as the entities (the
  `entities_seeded` mark, `world.rs:647`). A seed from JSON text (`cfg.seed`) cannot carry
  scripts and refuses a level that has triggers (above); the production host seeds dungeons from
  world folders first (`bins/vox-host/src/main.rs:145-150`, `read_seed` at `lib.rs:89`).
- **Dungeon instances** are made from the template folder (`bins/vox-host/src/lib.rs:~730`), so
  triggers and scripts are **copied with the template**: an instance has its own entities, its own
  state and nothing from other instances. Trigger state is not in the template.
- A planet place's triggers are **not** moved onto a tile in v1: `place_components`
  (`world.rs:202-233`) already leaves unknown kinds out with a note, and a trigger's box would need
  moving by the place's origin like a portal. A later bead can add `Trigger` there.

## Wire (protocol 17)

`PROTOCOL` goes from 16 to **17** (`wire.rs:47`; add to the history comment at `:40-46`). It is a
hard bump: an older client cannot decode `Component::Trigger`.

| Change | Where | Pin |
| --- | --- | --- |
| `Component::Trigger` appended last (index 7) | `entity.rs` | a round-trip test in `entity.rs` tests and a first-byte test (`encode(&Component::Trigger(..))[0] == 7`) |
| `ToServer::Use { prop: EntityId }` appended last (index 14, after `Respawn` at 13, `wire.rs:292`) | `wire.rs` | add to `old_variants_keep_their_first_byte` (`wire.rs:620-648`) |
| `EntityWhy::NoSuchScript` appended last (after `NoSupport`) and its `Display` line | `entity.rs:455, 474` | the wire tests that number `EntityWhy` |

Nothing else changes: triggers reach clients as ordinary `Entities` (`wire.rs:~374`), a notice is
`ToClient::Notice`, a move is `ToClient::Correct`, a crossing is `ToClient::Travel`.
A later editor message for a trigger's runtime status (last error, failures) is the editor bead's.

**`ToServer::Use`.** The server checks it: the prop exists and is within `edit::REACH` (8 m,
`edit.rs:36`) of the sender's checked position, and the sender's own **use rate** allows it (4 a
second per player, a bucket separate from `p.bucket`, so a player spamming `Use` cannot drain
their building rate or fill the event queue). It then raises a `use` event for each trigger on
that prop. The client sends it when the player uses a prop they aim at (`Action::Place` is
documented "use what you aim at", `crates/vox-world/src/input/mod.rs:46`; the handling is in
`client/controls.rs:329-340`). Which key or button that is stays whatever `Place` is; no new
binding is invented here. Two rules for the client (B13):

- **Edge-triggered.** `Place` repeats while held (`controls.rs:329-337`); `Use` is sent once per
  press, never on repeat.
- **Use wins over placing.** If the nearest thing the aim hits is a prop within 8 m, the press is
  a `Use` and places no block; if it is a block, the press places as before.

## Server runtime

New files in `bins/vox-server/src/`: `scripting.rs` (the VMs, exists as a spike), `triggers.rs`
(index, events, state, switch-off) and `script_host.rs` (the `vox` API and the action list).

### The VMs

There are two kinds of VM, each an `mlua::Lua` (features `luau` and `send`, already set), made
by the same `Vm::new(memory_limit)`:

- **The world VM**, held by `WorldState`, made when the world opens. It runs the scripts of
  **World and Account** triggers (a level's and the editors'). Memory limit **8 MiB**.
- **A pack VM** for each required pack that has scripts, made at pack load. It runs only that
  pack's virtual triggers. Memory limit **4 MiB**. A pack that grows a cache can therefore only
  hurt itself, never the Crypt's altar. A world loads scripts from **at most 4 required packs**
  (`MAX_SCRIPT_PACKS`; a world may require 16 packs, content-packs.md, but a fifth pack that
  carries scripts still loads its props and its triggers are not bound, with a log line). So the
  worst case is 8 + 4 x 4 = **24 MiB** of script VMs per world. (ADR 0003 said "16 MB per world,
  to start"; the numbers are proposals, see Uncertain.)

`Vm::new` builds, in this order (the spike builds the parts marked *spike*, `scripting.rs:29-52`):

1. **An allow-list, not a block-list.** A fresh `base` table is built from:
   `assert error ipairs next pairs select tonumber tostring type typeof rawequal rawget rawlen
   rawset setmetatable getmetatable`, `math` (without `random` and `randomseed`), `table` (with
   `freeze`, `isfrozen`, `clone`), `bit32` and the edited `string` (item 2). There is **no
   VM-level `vox`**: it is made for each call (item 8). Absent: `os`,
   `io`, `debug`, `package`, `require`, `load`, `loadstring`, `dofile`, `getfenv`, `setfenv`,
   `collectgarbage`, `print`, `coroutine`, `buffer`, `utf8`, and **`pcall` and `xpcall`** (item
   5). `pairs` over a table keyed by tables or functions has no fixed order; scripts must not
   rely on it, and the host's own lists are sorted by id.
2. **The `string` library is edited in place, not replaced.** Every string's metatable has
   `__index` set to the original `string` table, so a new "limited" table would limit nothing
   (`("x"):rep(1e8)` and `getmetatable("").__index.rep` still reach the original). The runtime
   changes the original table before anything is frozen: it removes `match`, `gmatch`, `gsub`,
   `pack`, `unpack` and `packsize`, and replaces `rep`, `find`, `split`, `format`, `upper`,
   `lower`, `reverse`, `sub`, `byte` and `char` with Rust wrappers (below); `len` stays.
   Removing patterns is **defence in depth**: Luau 0.748 calls the interrupt on every `match()`
   step (`lstrlib.cpp:432-444`), so a pattern is interruptible, but it is not needed.
3. **Table functions that run in one C call** (`table.create`, `sort`, `concat`, `move`,
   `unpack`, and the O(n) ones `clone`, `find`, `maxn`, `clear`, and `insert` and `remove` at a
   position) are replaced by wrappers too: each refuses a table or range over 4,096 elements and
   charges points by the elements it touches (n/256), like the string wrappers. `insert` at the
   end and `remove` at the end stay O(1) and are charged one point.
4. **Freeze everything reachable.** `lua.sandbox(true)` marks read-only only the tables that sit
   directly in the globals and the string metatable (`luaL_sandbox`, mlua-sys `lauxlib.rs:168-192`
   and Luau `linit.cpp:43-53`). The nested ones (`math`, `table`, `string`, and every table the
   per-call `vox` holds) would stay writable, and one script could replace `vox.blocks.get` with
   a function that calls `vox.players.move`, which then runs inside another script's call with
   that call's authority. So before any script loads, a Rust function `freeze_deep(table)` walks
   every table reachable from the allow-list and the string table and metatable, with a visited
   set, and calls `Table::set_readonly(true)` on each. The per-call `vox` and its sub-tables are
   frozen the same way when they are made (item 8). Then `lua.sandbox(true)`.
5. **No `pcall`, no `xpcall` in v1.** A script's `pcall` catches Luau's out-of-memory error
   (`ldo.cpp:871-897`) and every error the interrupt raises, so the runtime would never see
   them. A call is already all or nothing (decision 2), so a script has no need to catch errors.
   The interrupt (item 7) is still sticky as a backstop: once the budget is passed, every later
   interrupt point returns the error too, and a call that returns `Ok` with the flag set is a
   failure.
6. *Spike:* `set_memory_limit`, as above.
7. *Spike, changed:* `set_interrupt` counts **points** and checks the deadline at **every** point
   (Budgets, below).
8. **One environment per trigger, frozen after its top level has run (finding 10).**
   - Each trigger **instance** gets a fresh table `env` holding a copy of the (already frozen)
     allow-list entries, no `vox`. **`env` is a plain table and is never marked `safeenv`**
     (`Table::set_safeenv`, mlua `table.rs:782`): Luau's fast paths for builtins such as
     `string.sub`, `byte`, `char` and `table.unpack` skip the table lookup, and so skip our
     wrappers, when the environment has that flag (`lvmexecute.cpp:3078, 3193, 3243, 3293, 3344,
     3754`). `set_readonly(true)` does not set it (`table.rs:750-760`). The instance is: one **entity trigger** (World or Account, in
     the world VM); or one **pack trigger** by name (in its pack's VM), shared by every prop it is
     bound to. It is built when the trigger is registered (open, a `Put`, pack load), not per
     call. An edit to the trigger builds a new instance and drops the old one.
   - **Each script is compiled once per (VM, hash)**, so bytecode is paid for once however many
     triggers name it (256 triggers with scripts of 64 KiB each would otherwise not fit the
     world VM's 8 MiB). It is loaded with a plain, non-`safeenv` environment and kept as a
     function. An **instance** is `Function::deep_clone()` of that function (mlua
     `function.rs:624`, `lua_clonefunction`, which shares the bytecode) plus
     `Function::set_environment(env)` (`function.rs:391`). Nested functions follow the new
     environment: Luau's `DUPCLOSURE` clones a closure when its environment differs
     (`lvmexecute.cpp:2946-2948`). The instance's top level runs once under the interrupt
     budget. Its top level runs with `vox` absent, so it can define functions and constants but
     cannot act or read the world. Then **`freeze_deep(env)`** makes `env` and every table the
     top level made read-only, so a global table a script defines is frozen too (scripts keep
     their state in `ctx.state`). A compile error, or an error in the top level, switches the
     trigger off, with the message as the reason.
   - **What `sandbox(true)` does not do.** It installs one globals proxy on the main thread
     (`luaL_sandboxthread`, mlua `state.rs:688-707`), shared by every chunk, so it does **not**
     give each script its own globals (the spike's comment said it did; the isolation here is the
     per-instance environment).
   - **Why not one environment per script hash:** an editor's trigger may name a pack's script
     (Script blobs, above), and one shared environment would let the pack's own calls plant
     globals that later run with the editor's rights. Each instance has its own top-level
     `local`s and functions, so nothing it plants reaches another instance.
   - **Top-level `local`s are hidden state.** A function may change one (a cache, a counter).
     It lives in the VM's memory, is not saved, is lost at a restart or an edit, and counts
     toward the VM's memory. Scripts that need to remember use `ctx.state`.
   - **`vox` is set per call.** Before a call the runtime makes the `vox` table (frozen, with its
     sub-tables) with `Lua::scope`, so its functions can borrow the call's read-only `&dyn Host`
     view of the world and a `RefCell<Vec<Action>>`, freezes it (and its sub-tables) as it makes
     it, sets it into `env` (clearing only `env`'s own read-only flag from Rust and setting it
     again) and removes it after. A script that keeps a
     reference to `vox` in an upvalue finds it dead on the next call (mlua raises an error for a
     scoped value used after its scope), which is a failure, not a hazard.

**Tests (B7a1, B7a2):** a Rust walk asserting that every table reachable from an instance's `env`
(a script that defines a global table included) and from the call's `vox` is read-only
(`Table::is_readonly`); "script A assigns `vox.blocks.get`, it errors, and script B's call is
unaffected"; `getmetatable("").__index.gsub == nil` and `("a"):gsub("a","b")` errors; the names
reachable from `env`, listed by a Rust walk (not by `pairs(_G)`, since `_G` is not in the
allow-list), equal the allow-list exactly; two instances of one hash do not share globals; `env`
is not `safeenv`, so `string.sub(s, 1, 1)` reaches the wrapper and is charged its points.

### The call

```text
call(trigger, event) -> Result<(), Failure>
  budget: 20,000 interrupt points, host and C work charged; the tick's 2 ms (a deadline)
  1. build the ev and ctx tables (below), fresh each call, frozen except ctx.state; set vox
  2. function = env[trigger.func]; call it with (ev, ctx) from Rust (no pcall in the script)
  3. on Ok:  check ctx.state (still under the call's budget), judge every buffered action,
             then apply them all (Host API, "Two phases"); then save ctx.state if it changed.
             A refused action, or a bad state, is a failure
     on Err: drop the actions and the state; count a failure; keep a message of at most 200
             characters, no control characters, no traceback, in trigger_state.last_error and the log
     on a memory error: see "Memory" below
```

The function gets `(ev: Event, ctx: Ctx)`:

- `ev`: `{ kind: "enter"|"leave"|"use"|"state"|"signal"|"tick"|"after", tick: number, player:
  Player?, prop: number?, state: number?, channel: number?, arg: (boolean|number|string)? }`. A
  `Player` is `{ id: number, name: string, x, y, z: number }` (no account id is given to scripts).
- `ctx`: `{ trigger: string, params: table (frozen, nested tables too, from the JSON), state: table }`.
  `ctx.state` is a **flat table** of at most 32 keys (`[A-Za-z_][A-Za-z0-9_]{0,31}`), values
  finite numbers, booleans or strings of at most 256 bytes, **at most 4 KiB as JSON**. After a
  successful call a changed `ctx.state` is checked and saved; a state that breaks the rule is a
  failure of that call (nothing is saved).

**Rust reads script tables raw.** A script may `setmetatable(ctx.state, {__index = ..., __len =
...})`, and a Rust read through `Table::get` or `len` would run that script code, possibly after
the budget is disarmed. So Rust reads `ctx.state`, a host function's table arguments (`Cell`,
`f`, `Vec3`) and every other script table with `raw_get` and `pairs` (`lua_next`) only, refuses a
state or argument table that has a metatable (a failure), and runs the state check and the
argument reads while the call's budget is still armed.

**Reads see the world as it was when the call began**, because actions wait (decision 2). A script
that sets a block and reads it back in the same call sees the old block. This is documented in the
definition file.

### Budgets and caps

Luau calls the interrupt only at `CALL`, `RETURN`, loop back-edges and `FASTPCALL`
(`lvmexecute.cpp:1060, 1162, 1277, 2556, 2712, 3024, 3049, 3737`), so one **point** can stand for a
lot of work (a host read of 65,536 cells, one `table.sort`, a 4 MiB string copy). Two rules make
points mean work: **host functions and the C wrappers add to the point counter** (a `count` of
N cells adds N/256; `find` and `near` add the entities scanned divided by 16; a string or table
wrapper adds its input length divided by 256), and **the deadline is read at every point**
(`Instant::now()`, tens of nanoseconds; `vox-server` is native only). The same script then fails
at the same point whatever the machine, apart from the deadline, which only defers.

| Limit | Value | Over it |
| --- | --- | --- |
| Interrupt points per call (host and C work charged) | 20,000 | the call fails (an overrun) |
| CPU time per tick, all scripts and VMs (the world thread's own) | 2 ms, read at **every** point | the running call is dropped **without** counting a failure unless it began with the whole 2 ms to itself; the event is put back at the front of the next tick |
| Calls per tick | 32 | the rest wait in the queue |
| Cells read per call (`count`, all calls added) | 65,536 | the call fails |
| `table.create` / `move` / `unpack` / `sort` / `clone` / `find` / `maxn` / `clear` / `insert` and `remove` at a position | 4,096 elements | the call fails |
| `table.concat` result; `string.rep` result; a string argument to a wrapped string function | 64 KiB | the call fails |
| Event chain depth | 4 | the event is dropped and counts as a failure of the trigger that raised it |
| Events pending | 8 per trigger, 256 in the world (`enter`/`leave` are exempt, below) | new events are dropped and counted; one log line a minute |
| `Use` | 4 a second per player (its own bucket) | the `Use` is dropped |
| Actions per call | 32 (notice 4, move 4, doorway 4, block cells 512) | the call fails |
| Notices | 2 a second to any one player, all scripts together | the call fails (`Denied::Rate`) |
| VM memory | world VM 8 MiB; each pack VM 4 MiB; at most 24 MiB a world | a memory error: see "Memory" |
| `after` pending | 8 per trigger, 256 per world | `vox.after` raises an error |
| Timers | at least 1 s each; 64 timer triggers per world | refused at `Put` / load |
| Triggers | 64 per zone, 256 per world | `EntityWhy::TooMany` |
| Pack bindings | 64 bound props per pack trigger, 512 per world | extra props are not bound (logged) |
| `trigger_state` rows | 2,048 per world | a trigger past it is not bound (logged); orphans are pruned (Persistence) |
| Scripts | 64 per world, 64 KiB each | refused |
| Packs with scripts | 4 per world | a fifth's triggers are not bound (logged) |
| `params` / `state` | 4 KiB each | refused / a failed call |
| Log lines | 8 a call, 64 a second a world | extra lines are dropped |

The time per tick is a CPU-time read of the world thread, so it is the one budget that is not deterministic. It
only decides *when* an event is called (and the "too slow" rule), never what a call does: calls
fail only at interrupt points, which are deterministic once host and C work is charged.

**Memory.** A memory error reaches the runtime as the call's `Err`. The runtime then runs a full
GC and blames the trigger instance **whose retained memory grew most**, not whoever was running:

- While a VM's `used_memory()` is over half its limit, the runtime runs a full GC, **at most
  once per VM per tick**, after the call that took it over (later calls that tick wait for the
  next one). It charges the instances called since the last GC, from that one reading: the
  growth of `used_memory()` is split among them by what each added in its own call (the
  difference of `used_memory()` before and after the call). Below half it does nothing, so the
  cost is paid only by a big VM.
- **GC time counts.** GC runs from Rust between calls, outside the interrupt, so the runtime
  times it and adds it to the tick's 2 ms and to the "hogging" tally (Failure and switch-off). A
  pack that keeps its VM just over half full therefore costs one GC a tick, charged to the tick
  budget, and not one per call. GC time is split among the instances that GC charged, as the
  growth is.
- On a memory error: full GC; the instance with the largest charge is switched off (`out of
  memory`) and its environment is dropped; the running call fails and counts one failure. With no
  charges (a single huge allocation), the running instance is blamed.
- A pack VM is separate, so its error only ever switches off that pack's triggers.

### How events are found

The world thread already receives `Event::Tick` every 100 ms (`lib.rs:556-560`; handled at
`world.rs:893`). A new counter `script_tick` (kept in the `meta` row `script_tick`, as `sim_tick`
is at `world.rs:1079`) advances once per `Event::Tick`; the fire and weather ticks keep their own
(`sim_tick` stops only when fire, snow and wet are all off, `world.rs:2196-2199`, so it is not a
clock for scripts). `WorldState` calls `self.script_step()` after `sim_step()`, in this order each
tick:

1. **After and timers:** `vox.after` calls whose time has come, then `Timer` triggers whose
   `every_s` has passed (first fire one period after the world opens or the trigger is enabled).
2. **Boxes:** for every enabled `Box` trigger and every joined player with a checked position
   (`Player.at`, `lib.rs:650`): inside is `min <= floor(at) <= max`. The set of (trigger, player)
   pairs inside is kept, with what each pair was last **told**: a pair that is inside and was not
   told `enter` raises `enter`; a pair that was told `enter` and is no longer inside raises
   `leave`. A player in `players` with no position yet counts as outside. Cost is triggers (at
   most 256) times players (tens), so under a few thousand comparisons a tick.
   `WorldState::leave` (`world.rs:2071`) raises `leave` for the player's pairs; a player sent
   through a doorway leaves the same way.
   **`enter` and `leave` are never dropped and need no queue slot:** the inside-set is the queue,
   one entry per pair, so a pair that flips twice between calls delivers nothing and the
   inside-set cannot go wrong.
3. **Use, state, signal:** queued as they happen, each with an enqueue **sequence number** and a
   **depth**.
   - `use`: the arm of `ToServer::Use` (depth 0).
   - `state`: the five places that call `props.index_change` after an entity change
     (`world.rs:1156-1157, 1174-1175, 3417-3422, 3435-3439, 3576-3577`) compare the old and new
     `Prop.state`; they also keep the trigger index current (a trigger added, removed or edited).
     `refresh_from_entities` (`:1193`, which a restore calls) rebuilds the whole index.
   - `signal`: `vox.channel.send` (applied actions queue a `signal` after they are applied).
   - **Loop protection.** An event raised by an applied action (`set_state` raising `state`,
     `channel.send` raising `signal`, `vox.after`) has the depth of the call that raised it plus
     one, and is delivered **no earlier than the next tick**. Past depth 4 it is dropped and
     counts as a failure of the trigger that raised it, so a trigger that sends on its own
     channel is switched off after five ticks instead of running 32 calls a tick for ever.
   - **Fairness.** At most 8 events are pending per trigger (and 256 in all, beside the
     inside-set), so one busy trigger cannot crowd out the others.

An event holds the trigger's entity id and its `seq`; if the trigger was edited or removed before
the call, the event is dropped.

### Determinism

`vox.random.float()` and `vox.random.int(lo, hi)` come from a xorshift64* seeded per call by
folding the world's `sim_seed` (u32), a hash of the trigger key, `script_tick` and the event's
enqueue sequence number through `sim::mix`, one after another, as `sim::roll` folds its inputs
(`sim.rs:51-66`; `vox-server` has no `blake3` dependency, and `mix` becomes `pub(crate)`). The
sequence number belongs to the event, so deferring a call (the tick budget) does not change what
it rolls. `sim_seed` is the same value fire and snow roll with
(`lib.rs:875`). `math.random` is removed. There is no clock, `os.time` or `os.clock`. Events are
called in a fixed order (above; players by id). The same inputs give the same calls, except where
the 2 ms tick budget defers one.

### Persistence

- `trigger_state(key TEXT PRIMARY KEY, data TEXT NOT NULL, last_error TEXT, off TEXT)`: `key` is
  `e<entity id>` for an entity trigger and `p<pack id>/<trigger name>/<prop entity id>` for a
  pack's.
  `data` is the state as JSON (at most 4 KiB), `last_error` at most 200 characters. Written in the
  same transaction as the entities in `flush`, from a dirty set; deleted when the entity or the
  bound prop goes. **Orphans are pruned** at open and at each flush: a row whose entity, bound
  prop, or pack trigger no longer exists is deleted (rows of a pack the world no longer requires
  are left alone, as content-packs.md, l, says, so re-adding it picks them up). At most 2,048
  rows. Statements are
  parameterised.
- An **entity** trigger's `enabled` and `off` are on the **entity** (they are what a later editor
  shows, and clients get them in `Entities` for free). The runtime changes them only at a
  switch-off, so there is no stream of entity changes: it is `Entities::put` with the player name
  `"script"` (as `"directory"` is used at `world.rs:1174`), logged, snapshotted and broadcast like
  any change. Per-call failures and the last error stay in `trigger_state`.
- A **pack** trigger's off state is per **(pack, trigger)**, not per bound prop: when it is
  switched off it is off for every prop it is bound to. It is kept in `trigger_state` under the
  key `p<pack id>/<trigger name>`, and its failure window is also per (pack, trigger).
- **Not persisted:** `vox.after` calls (a restart drops them; a script that must survive keeps the
  due time in `ctx.state` and uses a `Timer`), the inside-set (rebuilt from positions), the event
  queue, hidden top-level state.

### Failure and switch-off

- A **failure** is: a Lua error, an overrun, a state that breaks its rule, an action that the
  checks refuse (including a rate limit), a missing function, a `vox.after` to a function that is
  not there, or an event chain past depth 4.
- **Switch-off** happens when a trigger has 5 failures in 600 script ticks (60 s), on the memory
  rule above, on a compile error, when its owner is no longer an editor, on three "too slow"
  strikes (see "As built", above), or when the world's 2 ms budget ran out on 40 of the last 50 ticks
  and this trigger used the most time in them (`hogging`).
- The runtime sets `enabled = false` and `off = Some(reason)` through `Entities::put` (a pack's
  virtual trigger has the same fields in `trigger_state.off`), writes one log line
  (`eprintln!`, as the rest of `vox-server` does) with the world, trigger, script hash and reason,
  and sends a `ToClient::Notice` ("Trigger 'altar' was switched off: ...") to players whose account
  is the owner. An editor re-enables it by a `Put` with `enabled: true, off: None`; **that makes
  the editor its owner** (decision 8), so it cannot be restarted under a revoked owner's rights,
  and it also resets the failure window.
- The **reason** is one of: `too many errors (<last error>)`, `out of memory`, `would not compile
  (<message>)`, `too slow`, `owner is no longer an editor`, `its script is missing`, `its prop is
  not only this pack's`. The composed reason is **truncated to `MAX_OFF` (160) characters** (the
  last error inside it is cut first) so `validate` never refuses the runtime's own `Put`.

## Host API

All names are fields of the global `vox`. Types are Luau. `Cell` is `{ x: number, y: number, z:
number }` of whole numbers (blocks); `Vec3` is the same with any finite numbers. Reads cost nothing
beyond the points they are charged (Budgets). Actions are **buffered**, in two phases:

1. **Judge.** When the call returns `Ok`, every buffered action is judged **in order** against the
   start state **plus the call's own earlier actions** (a block set by action 1 is there for
   action 2; a prop's state set by action 1 is the one action 3 sees). `check_batch` in
   `vox-core` keeps that overlay. A refusal at any action fails the call. **A cell that already
   holds the block is not a refusal:** `World::check` returns `Why::NoChange` for it
   (`crates/vox-core/src/world.rs:461-463`), so `check_batch` skips those cells (a `fill` that
   touches some unchanged cells would otherwise fail whole). A `set` or `fill` with nothing left
   to change is a no-op that succeeds.
2. **Apply.** Only if all were judged ok, all are applied, in order. Nothing is applied one by
   one while judging, so a refusal at the 5th action leaves actions 1 to 4 unapplied.
   Test: the 3rd of 4 actions is refused and the world is unchanged.

The host functions reach the world through one read-only `&dyn Host` view and a
`RefCell<Vec<Action>>`, both lent to `Lua::scope` for the length of the call (The VMs, item 8).

| Function | Returns | Kind | Judged by | Caps |
| --- | --- | --- | --- | --- |
| `vox.blocks.get(x, y, z)` | `string?` (name; `nil` outside the world) | read | bounds `World::get` / `Bounds::contains` | |
| `vox.blocks.count(min: Cell, max: Cell, name: string)` | `number` | read | `edit::fill_box` (`edit.rs:528`) | at most 65,536 cells a call in all (charged cells/256 points) |
| `vox.players.inside()` | `{Player}` | read | box triggers: the inside-set; others: `{}` | at most 64 |
| `vox.players.near(x, y, z, r)` | `{Player}` | read | positions as checked; a Pack: within 16 m of the bound prop | `r` in blocks, at most 128 (`in_blocks(32.0)`, 32 m); 64 results; sorted by id |
| `vox.props.get(id: number)` | `PropInfo?` | read | | `PropInfo = { id, state, variant, channel: number?, x, y, z }` |
| `vox.props.find(f: { channel: number?, near: Vec3?, radius: number? })` | `{PropInfo}` | read | a Pack: within 16 m of the bound prop | `radius` in blocks, at most 128 (`in_blocks(32.0)`, 32 m); 64 results; sorted by id; charged entities scanned/16 points |
| `vox.world.tick()` | `number` | read | `script_tick` | |
| `vox.world.time_of_day()` | `number` (hours 0 to 24) | read | the world's settings `time` (default 15.0, the default `sun_for` uses; `sun_for` itself returns a brightness, `world.rs:6141-6146`) | the same on a planet tile, whose sky runs on a wall clock (`world.rs:6343-6352`) that v1 ignores; see Uncertain |
| `vox.random.float()` / `vox.random.int(lo, hi)` | `number` | read | the seeded generator | `hi - lo` at most 2^31 |
| `vox.log(text: string)` | | effect | the server log | 200 chars, 8 lines a call |
| `vox.after(seconds: number, fn: string, arg: (boolean\|number\|string)?)` | | action | `fn` must be a global of this script when due | `seconds` 0.1 to 3600; `arg` at most 64 bytes |
| `vox.blocks.set(x, y, z, name: string)` | | action | `World::check` (`crates/vox-core/src/world.rs:453`: bounds, palette), defined for the world's packs (`merged.is_defined`, `bins/vox-server/src/world.rs:4495`), the plot rule (`PlotArea::holds`, `edit.rs:63`, with the owner's account), the rate (below). **Not `building_allowed`**: see Authority | World, Account |
| `vox.blocks.fill(min: Cell, max: Cell, name: string)` | | action | as `set` per cell; `edit::fill_box` / `fill_cells` (`edit.rs:528, 611`) for the box; the rate (below) | at most 512 cells a call |
| `vox.props.set_state(id: number, state: number)` | | action | `trigger::check_action`: the prop exists, `state` 0 to `MAX_PROP_CODE` (7, `entity.rs:130`); Pack: also a prop whose hash only the pack defines, within 16 m of the bound prop | World, Account, Pack |
| `vox.channel.send(channel: number, state: number)` | | action | `check_action`: sets the `state` of every prop whose `channel` is that (the `switch` rule, `props.md:117`), then queues `signal` events | World, Account |
| `vox.notice(text: string, player: number?)` | | action | `check_action`: text at most 140 characters (`MAX_PROP_TEXT`), control characters stripped; with no player it goes to the players inside a box trigger (a non-box trigger must name a player); at most 2 a second to any one player, all scripts together | all; 4 a call |
| `vox.players.move(player: number, x, y, z)` | | action | `check_action`: finite, in bounds, standing room (`edit::standing_room(ground, at)`, split out of `check_standing`, `edit.rs:245`, which then calls it), at most 128 m (`MAX_MOVE`) from where the player is. Then the server does what `Respawn` does without a Limbo: `p.moves.start(at, now)`, `p.at = Some(at)`, `ToClient::Correct` (the Respawn arm's bucket is at `world.rs:4265`, its `Correct` block at `:4278-4281`) | World, Account; 4 a call |
| `vox.players.send_through(player: number, portal: string)` | | action | the portal entity by name whose `travel()` is `Some` (`entity.rs:62`); then `Door::carry` and `send_on` (`world.rs:1409`) exactly as walking through | World, Account; 4 a call |
| `vox.players.damage(player: number, half_hearts: number)` | | action | `check_action`: the player is in the world, `half_hearts` a whole number 1 to 20 (`health.rs`, `SCRIPT_MIN`/`SCRIPT_MAX`); a Pack's call is refused; applied as a hurt (`health.md` section e); ignored in a world with damage off | World, Account; 4 a call |
| `vox.players.heal(player: number, half_hearts: number)` | | action | as `damage`; applied as a heal, given back up to the player's maximum | World, Account; 4 a call |
| `vox.objective.complete(name: string?)` | | action | `WorldState::reach` (`world.rs:2036`), given the name (at most 32 characters), once until reset | World, Account |
| `vox.objective.reset()` | | action | clears `reached` (as a changed objective does, `world.rs:1198-1202`) | World, Account |

`vox.after(seconds, fn, arg)` calls `fn(ev, ctx)` of the same script with `ev.kind == "after"` and
`ev.arg == arg`, for the same trigger (so the same state and params). It is an event of depth one
more than the call's.

**Block edits: rate, accounting and the log.** A `Bucket` per trigger would let 256 triggers each
spend `FILL_CELLS_PER_MINUTE` (262,144, `lib.rs:104`), about 67 million cells a minute. So the
buckets are **one per authority** (each editor account's Account triggers share one; all World
triggers share one; a Pack has none, it edits no blocks) and **one world-wide script bucket** over
all of them, built from the same `cfg.edit_rate` and `FILL_CELLS_PER_MINUTE` as a player's
(`Bucket` is `crates/vox-core/src/world.rs:525`). A script's edits are **logged** in the edit log
as the player name `script:<trigger name>` with the owner's account (the World's: no account),
so moderation and restore see them. They **never call `net.count`**, the player edit path's
Authority accounting (`world.rs:4517-4519`): copying that path would let a script farm Authority
(bug #50).

**One pure function judges actions.** `vox_core::trigger::check_action(auth: &Authority, a:
&Action, w: &ActionCtx) -> Result<(), Denied>` with `Action` the enum of the action rows
(`SetBlock`, `Fill`, `SetPropState`, `ChannelSend`, `Notice`, `Move`, `Through`, `Objective`) and
`ActionCtx` holding what the caller gathers (bounds, plots, a closure for "prop exists and its hash
is only the pack's", a closure for standing room), as `edit::Ctx` does (`edit.rs:69`): no I/O, no
clocks, wasm-safe, tested in `vox-core`. `check_batch(auth, &[Action], ctx)` runs it over a
call's actions with the overlay of the earlier ones (two phases, above). The server applies what
passes.

### Editor panel (as built)

The editor's Scripts panel (Advanced, editors only) holds a script's source; Check and keep sends it, and the world compiles and keeps it under its hash (the page hears the hash, or the refusal's reason). That is the only check: the script is not run, and a dry run is not in this version. The Add trigger form makes a box or timer trigger from typed corners (or the pointer's picked block), its events, a kept script's hash, a function and JSON parameters, checked with the caps of `Trigger::validate`. A selected trigger opens its inspector, where the author can pause, resume or remove it (pausing is allowed to any editor, as the world's rules say), and its box is drawn in edit mode (`vox-world::editor::trigger`).

### The definition file

`data/scripting/vox.d.luau` declares `vox`, `Cell`, `Vec3`, `Player`, `PropInfo`, `Event`, `Ctx`
and the handler type, for luau-lsp and for a later editor panel. A Rust test in `script_host.rs`
reads the file and checks that every function it registers appears in the file and the reverse, so
the two cannot drift.

## Security

| Threat | What stops it |
| --- | --- |
| Infinite loop | the 20,000-point interrupt, the sticky abort flag, the 2 ms deadline read at every point, switch-off after 5 failures. `pcall` does not exist, so nothing catches the abort. Test: `while true do end`, and a script that calls `pcall` fails to run |
| Memory bomb | `set_memory_limit` (world VM 8 MiB, each pack VM 4 MiB, at most 4 script packs: 24 MiB a world); bytecode is held once per (VM, hash); a memory error is seen by the runtime (no `pcall`), which runs a full GC and switches off the instance that retained the most; GC is at most once per VM per tick and its time counts in the 2 ms; a pack's VM is its own, so it cannot starve the world's scripts. Tests: the spike's; a pack that grows a cache switches off only itself |
| Action flood | actions are buffered and capped per call (32; block cells 512); one bucket per authority and one world-wide script bucket for blocks; notices 2 a second per player; 32 calls a tick; every action is judged before any is applied |
| String bomb (`string.rep`, concatenation in a loop) | the edited `string` library: `rep` and every other wrapped function refuse a result or an input over 64 KiB and charge points by length; `s..s` is bounded by the memory limit, and every loop turn is a point with the deadline read. Test: `getmetatable("").__index.rep` is the wrapper, `local s = string.rep("a", 65536); for i = 1, 6 do s = s..s end` then `s:upper()` fails or is cut by the deadline |
| Table bomb | the memory limit; `table.create`, `move`, `unpack`, `sort` capped at 4,096 elements, `concat` at 64 KiB |
| Slow C functions the interrupt cannot enter | `match`, `gmatch`, `gsub` removed (defence in depth: Luau's patterns are interruptible); the string functions and the table functions that are O(n) (`create`, `sort`, `concat`, `move`, `unpack`, `clone`, `find`, `maxn`, `clear`, positional `insert` and `remove`) are wrappers with a cap and a point charge; the rest do work bounded by the memory limit |
| Host calls that stand for much work | `blocks.count` and `find`/`near` charge points by cells and entities scanned, and a call may read at most 65,536 cells |
| Sandbox escape, `getfenv`/`setfenv`, `loadstring`, `debug`, `require` | the allow-list (nothing else exists); `freeze_deep` makes every reachable table read-only, then `sandbox(true)`; a Rust walk compares the names reachable from an instance's environment with the list |
| One script rewriting another's API (`vox.blocks.get = ...`) | every table reachable from the allow-list is read-only; each trigger has its own environment frozen after its top level runs. Tests: the Rust walk; "A assigns `vox.blocks.get`, it errors, B is unaffected" |
| Metatables | scripts may set their own tables' metatables; the builtin ones are read-only (`setmetatable` on a frozen table errors); `__index` chains are bounded by Luau's own loop limit; each `__index` function call is an interrupt point; Rust reads script tables with `raw_get` and `pairs` only and refuses a state or argument table that has a metatable, so no script code runs from a Rust read |
| Recursion depth | Luau's call and C-stack limits raise a Lua error ("stack overflow"); it counts as a failure. Test: `local function f() return f() + 1 end f()` |
| Error message size, log spam | messages cut to 200 characters, control characters stripped, no traceback; `vox.log` capped (8 a call, 64 a second) |
| Coroutine abuse | `coroutine` is not in the allow-list; delayed work is `vox.after` |
| State written by a script | flat table, 32 keys, 4 KiB as JSON, checked on save; a bad state is a failed call |
| Event loops, queue flooding | events raised by actions have a depth (past 4, dropped and a failure) and wait a tick; 8 pending per trigger; `enter`/`leave` come from the inside-set and are never dropped; `Use` has its own per-player rate |
| A pack's script doing what only the owner may | the Pack authority (no blocks, moves, doorways, objective); a pack trigger binds only to props that only its pack defines; a pack runs in its own VM |
| A revoked editor's triggers, or a trigger kept alive under a revoked owner | the 60 s owner recheck, failing closed; any change to a trigger, re-enabling included, makes the changer its owner |
| Block edits farming Authority or flooding the world | no `net.count`; one bucket per authority plus a world-wide one; edits are logged as `script:<name>` with the owner's account |
| Reading what a script should not | no account ids in events; no entity text but props' `PropInfo`; no file, network or clock; a pack reads only within 16 m of its prop |
| Hostile `triggers.json` or `.luau` in a pack | checked on upload and on load (content-packs.md, i); a compile error in a pack script never stops the world, it switches that pack trigger off |
| A script blob that is not its name | `read_dir` and the pack loader re-hash (`level.rs:~430`, `PackManifest` pins) |

Each row has a test in the bead that builds it (the file map says which).

## The Crypt's altar

**What existed (before B14; the Crypt has no `Objective` entity now):** `data/levels/dungeons/crypt.json:42-50` had `world.objective { "name": "the altar",
"at": [0, 0, -16], "radius": 6 }`; the first player within it makes the server call `reach`
(`world.rs:4441`). The Crypt has **no door** and the prop catalogue has no door prop
(`data/props/catalogue.json`: Barrel, Crate, Fastback, Fastback wheel, Stool).

The first scripted trigger does what the special case does and lights the altar. **The Crypt's
play does not change.** (The lead's ruling: there is no seal, and `crypt.json` gets no `build`
setting.)

1. `crypt.json` drops `world.objective` and gains one trigger, `altar`. Nothing else changes.
2. **The trigger** `altar`: a `Box` from `[-6, 0, -22]` to `[6, 6, -10]` (the old circle's square,
   around the altar at `-20..-17`), `on: ["enter"]`, `fn: "on_enter"`, `params: { "message":
   "The altar hums." }`.
3. `crypt.scripts/altar.luau`, in `on_enter(ev, ctx)`:
   - If `ctx.state.done` is set, return. Otherwise set it.
   - `vox.objective.complete("the altar")`.
   - `vox.notice(ctx.params.message)`, so the text comes from the level's `params` (above).
   - `vox.blocks.fill({x=-4,y=3,z=-18}, {x=3,y=3,z=-17}, "crystal")`: 16 cells, the front top
     layer of the altar's obsidian box (`crypt.json`, `"block": "obsidian"`, `[-4,0,-20]` to
     `[3,3,-17]`). `crystal` is a block (`data/blocks.json:25`, glow 3.5), so the altar lights
     up. These cells are solid, so no player can be standing inside them.
   - A second entry does nothing.
4. **The party notice.** `reach` broadcasts to everyone in the instance (`world.rs:2042`,
   `ToClient::Notice "<Name>: reached"`). The name is the one the script passes, because the
   Crypt no longer has an `Objective` entity for `reach` to read its name from (`world.rs:2038`).
   The script's own `vox.notice` with no player reaches only the players inside the box (Host
   API, `vox.notice`).
5. The `Objective` special case **stays in the server** (`world.rs:4441`): the planet, editors and
   any world's `Objective` entity still use it, and removing it is not needed for the Crypt. After
   this bead the Crypt has no `Objective` entity, so its win comes only from the script. A later
   bead may delete the special case when no level uses it.
6. A test in `bins/vox-server/tests/` (as `objective.rs` does) walks a player into the box and
   checks the broadcast, `reach`'s directory report, that the 16 cells are now `crystal`, and
   that a second entry changes nothing. The level tests that this breaks are named under "Level
   files".

## Example content pack

The example content pack is
`source/packs/crate-counter/` (source files and a README) and tests that build it:

```text
source/packs/crate-counter/triggers.json
source/packs/crate-counter/scripts/count.luau
source/packs/crate-counter/props/counter.json   (a recipe for a prop only this pack has)
source/packs/crate-counter/props/palette.json   (the build's palette: a copy of source/props/palette.json)
```

The prop must be **pack-only** (Authority, "Prop identity"): the base's Crate hash
(`241fdaa00ada20a4caa7f179bcd42612`, `data/props/catalogue.json`) is in the base library, so a
trigger watching it would be refused. `counter.json` is a new recipe (not the Crate's), built with
`vox_props::build(source, out)` (the `vox-props` library; the program takes `--source <folder>
--out <folder>`), and the test asserts that its hash is in neither the base catalogue nor another
pack.

```json
{ "triggers": [
  { "name": "count-uses", "script": "count", "fn": "on_use", "on": ["use"],
    "watch": { "prop": "<the counter's 32-hex hash, written by the test>" } } ] }
```

`count.luau` keeps `ctx.state.uses`, adds one per use and does `vox.notice("Opened " ..
ctx.state.uses .. " times.", ev.player.id)`. The test
(`bins/vox-server/tests/pack_script.rs`) builds the prop into a temp folder, writes
`triggers.json` with its real hash, adds `scripts/count.luau`, computes the SHA-256 pins and
`pack.json` with `vox_dist::pack::pack_hash`, puts a counter in a world that requires the pack,
sends `Use` and checks the notice and the saved state. A second test makes a pack whose trigger
watches the base Crate and checks that the trigger is switched off with "its prop is not only
this pack's". No committed binary and no committed hash.

## What this does not do

- No editor panel, trigger tool or script upload message (`vox-n4k.5`).
- No scripts for plot builders (a later decision with tighter caps, ADR 0003 decision 5).
- **No copying of a single script between worlds through use and copy rights** (ADR 0003 decision
  5, "through use and copy rights"). Lead's ruling: **content packs are the sharing path for
  scripts** in this work: a pack is a reusable, hashed script library that any world owner may
  require, and an editor's trigger may name a required pack's script (it then runs with the
  editor's rights, see Script blobs). Entitlement-based copying of one script between worlds
  needs the script upload message, so it is **deferred with the editor bead `vox-n4k.5`**.
- No client scripting, no `piccolo`. (The client does fetch a pack's scripts and checks them
  with the rest of its files, so its store matches `pack.json`; it never runs them.)
- No `Room` or `Opening` watch until ADR 0002's types exist.
- No change to `Objective` handling for worlds that do not use scripts.
- No scripts on planet tiles' places (above); `time_of_day` ignores a planet tile's wall clock.

## Open questions settled (ADR 0003, "Open")

| Question | Answer |
| --- | --- |
| API names and types | the Host API table and `data/scripting/vox.d.luau` |
| Triggers on dungeon instances | copied with the template; each instance has its own state |
| How scripts report errors and prints | the server log (`eprintln!`), a per-trigger `last_error` in `trigger_state`, and `enabled`/`off` on the entity at a switch-off; a later editor message shows the rest. `print` does not exist; `vox.log` does |
| Do builders ever get scripts | no, not in this design |

## Uncertain: for the oracle

Rounds 1 and 2's answers are applied (see "Oracle review"). What is still open:

1. **Memory limits.** ADR 0003 said 16 MB per world to start. The design now has 8 MiB for the
   world VM and 4 MiB for each pack VM, with at most 4 script packs a world (24 MiB at worst).
   The numbers are proposals, to tune after measuring.
2. **A `near` watch for packs.** A field added to `triggers.json` later needs a schema bump. If
   proximity triggers matter for packs, a `near` watch (enter and leave within at most 8 m of the
   bound prop, no world coordinates) should be added now. Not in this design; say if it should be.
3. **`time_of_day` on planet tiles** is the settings `time`; the wall clock is ignored. A later
   bead can add it as a second, non-deterministic input.
4. **`MAX_MOVE` 128 m, 20,000 points a call, 5 failures in 60 s, `MAX_TRIGGER_COORD`, the use
   rate and the notice rate** are proposals, to tune after measuring.
5. **Reads anywhere.** ADR 0003 says "blocks in the trigger's area"; World and Account triggers
   without an area read anywhere in bounds (capped). Narrow it if the owner wants the ADR's
   words.

## File map (beads)

Each bead: read at most about eight files or ranges, change a few, one acceptance command. The
**Needs** column is the dependency list for `bd create --deps`. `B1a`, `B1b` and `B1c` land
together (the workspace does not compile between them; `cargo test -p vox-core trigger` does
after B1a, because B1a adds the two plain `edit.rs` arms that the new `Component` variant needs). Line ranges are from the tree on 2026-12-02 (before the beads), so many have moved: find the code by name, and read "As built" for what the beads settled.

| Bead | Needs | Do | Read | Change | Acceptance |
| --- | --- | --- | --- | --- | --- |
| **B1a** Trigger type (vox-core) | | `Trigger`, `Watch`, `On`, constants (`MAX_TRIGGER_COORD`), `validate`, `tidy`; `Component::Trigger` last; `EntityWhy::NoSuchScript` last and its `Display`; `rescale` arm with the side clamp; Settings refuses a `triggers` key; the two exhaustive matches in `edit.rs` get plain arms so vox-core compiles (`check_put`'s `cell` match: `Trigger` gives the `Box.min` cell, else `None`; `check_remove`'s `(ctx.role, old)` match: `(Role::Editor, Trigger)` likewise) | `entity.rs:1-60, 117-122, 215-300, 330-420, 450-480`; `rescale.rs:84-117`; `edit.rs:405-420, 470-500` | new `crates/vox-core/src/trigger.rs`; `lib.rs`; `entity.rs`; `rescale.rs`; `edit.rs` | `cargo test -p vox-core trigger` (round trip, caps, the watch/on matrix, first byte 7, rescale and clamp) |
| **B1b** Edit rules and protocol 17 (vox-core) | B1a | the owner rule on top of B1a's plain arms (editor only; any change but pausing re-owns); `PROTOCOL` 17 and the history comment; `ToServer::Use` (index 14) and its pin test | `edit.rs:301-500`; `wire.rs:30-50, 280-300, 615-650` | `edit.rs`; `wire.rs` | `cargo test -p vox-core trigger` and `cargo test -p vox-core wire` (builder refused; owner rule: edit, re-enable and level trigger edit re-own; pause keeps owner) |
| **B1c** The other matches | B1a, B1b | `position()` for a Trigger; the editor's fly-to; a stub `ToServer::Use` arm in `world.rs` that ignores it (B10b2 fills it); any other exhaustive match `cargo check` finds (stop and report if it is outside these files) | `bins/vox-server/src/entities.rs:313-327`; `crates/vox-world/src/editor/camera.rs:36-62`; the `ToServer` match in `world.rs` (grep `ToServer::Respawn`) | those three files | `cargo check --workspace` |
| **B2a** Action types and state rules (vox-core) | B1a | `Authority`, `Action`, `ActionCtx`, `Denied` (with `Rate`), `check_state_json` (flat table rule), `check_params`; split `edit::standing_room(ground, at)` out of `check_standing` (`edit.rs:245`) | `edit.rs:187-260`; `trigger.rs` | `trigger.rs`; `edit.rs` | `cargo test -p vox-core trigger` (state and params rules; `standing_room` keeps the old tests green) |
| **B2b** `check_action` and `check_batch` | B2a | each action under each authority (blocks, props, channels, notice, move, through, objective); the Pack limits (16 m, pack-only hash, no blocks); the two-phase overlay; `check_batch` skips `Why::NoChange` cells; the build switch is not consulted | `edit.rs:507-640`; `trigger.rs` | `trigger.rs` | `cargo test -p vox-core trigger` (each action, each authority, Pack limits, the 3rd of 4 refused leaves nothing; a `fill` over some unchanged cells passes) |
| **B3a** Level triggers (vox-core) | B1a | `entities_with`, `world.triggers` parse and errors, `entities()` error and settings strip | `level.rs:44-160`; `trigger.rs` | `trigger.rs`; `crates/vox-core/src/level.rs` | `cargo test -p vox-core level` and `cargo test -p vox-core trigger` |
| **B3b** Pack JSON (vox-core) | B1a | `PackTriggers::parse` for `triggers.json` (shape in content-packs.md, l: stems, `watch.prop` only, caps, names) | `docs/design/content-packs.md` section l; `trigger.rs` | `trigger.rs` | `cargo test -p vox-core trigger` |
| **B4** Script blobs (vox-format) | | `script.rs`: `check`, `hash`; `Manifest.scripts`; `Snapshots::take_with`; `prune` names scripts; `lib.rs` exports | `store.rs:30-60, 165-340, 405-445`; `prop.rs:1-60` | new `crates/vox-format/src/script.rs`; `store.rs`; `lib.rs` | `cargo test -p vox-format script` and `cargo test -p vox-format store` (old manifest reads; prune keeps a named script) |
| **B5** World folders with scripts | B3a, B4 | `Level.scripts`; `from_json_in`; `write_dir` / `read_dir` / `check_file` for `scripts/<hash>.luau`; `vox-convert` finds `<stem>.scripts/` | `crates/vox-format/src/level.rs:60-150, 280-340, 425-545`; `bins/vox-convert/src/main.rs:186-215, 290-335` | `crates/vox-format/src/level.rs`; `bins/vox-convert/src/main.rs` | `cargo test -p vox-format level` and `cargo test -p vox-convert` |
| **B6** Pack files (vox-format, client loader) | B3b, B4 | allow `scripts/<stem>.luau` (64 KiB, at most 32) and `triggers.json` (64 KiB) in `cap_of`; `protocol.min >= 17` when either is listed; `triggers.json` parsed by `PackTriggers`; the client's `content_path_ok` accepts them and **fetches and verifies them** like every file (it never runs them). `vox-dist` is **unchanged** (it checks only resource paths, `pack.rs:208-213`, and the test `content_pack_takes_any_checked_path`, `:476`, passes) but its tests run | `vox-format/src/pack.rs:28-62, 290-330, 360-440`; `vox-world/src/packs.rs:410-450, 515-545`; `vox-dist/src/pack.rs:200-215, 470-480` | `crates/vox-format/src/pack.rs`; `crates/vox-world/src/packs.rs` | `cargo test -p vox-format pack`; `cargo test -p vox-dist`; `cargo test -p vox-world pack`; `cd bins/vox-launcher && cargo test` (it uses vox-dist and vox-format by path) |
| **B7a1** VM: allow-list, freezing and instances | | `Vm::new` with the allow-list (no VM-level `vox`), `freeze_deep`, `sandbox(true)`, no `pcall`; the script loaded once per (VM, hash) with a plain non-`safeenv` environment; `Instance::load` (`deep_clone`, `set_environment`, top level, `freeze_deep(env)`) with a fake host | `scripting.rs` (all); `Cargo.toml:43` | `bins/vox-server/src/scripting.rs` | `cargo test -p vox-server scripting` (the Rust reachability walk over `env` and `vox`, a script that defines a global table, `vox.blocks.get` tampering, two instances of one hash share no globals, `env` is not `safeenv`, the spike's tests) |
| **B7a2** VM: the edited `string` and wrapped table functions | B7a1 | the in-place `string` edit (patterns removed; `rep`, `find`, `split`, `format`, `upper`, `lower`, `reverse`, `sub`, `byte`, `char` wrapped) and the wrapped table functions (`create`, `sort`, `concat`, `move`, `unpack`, `clone`, `find`, `maxn`, `clear`, positional `insert` and `remove`) with their caps and a point counter they charge | `scripting.rs` | `scripting.rs` | `cargo test -p vox-server scripting` (`getmetatable("").__index.gsub == nil`, `("a"):gsub("a","b")` errors, `string.sub(s,1,1)` is charged, each cap and charge) |
| **B7b** VM: budgets and memory | B7a2 | points with host and C charges, the deadline at every point, sticky abort, `call(...) -> Result<Outcome, Failure>`, the memory rule (GC and blame), per-VM limits | `scripting.rs` | `scripting.rs` | `cargo test -p vox-server scripting` (loop, recursion, string and table bombs, a cache-growing instance switched off alone, deadline defers) |
| **B8a** Host reads | B2b, B7b | `script_host.rs`: the `Host` trait, `Lua::scope` and the `vox` table, `ev`/`ctx` building, state check, the seeded RNG (`sim::mix`), reads of script tables with `raw_get`/`pairs` only (a metatable is refused), reads and their charges | `scripting.rs`; `trigger.rs`; `sim.rs:48-66` | new `bins/vox-server/src/script_host.rs`; `lib.rs` (`mod`); `sim.rs` (`mix` becomes `pub(crate)`; the seeded RNG folds its inputs with it, as `roll` does, because `vox-server` has no `blake3` dependency) | `cargo test -p vox-server script_host` |
| **B8b** Host actions | B8a | the action buffer, `after` queue, `vox.notice`, the two-phase `judge` then `apply` through a `Host` trait | `script_host.rs`; `trigger.rs` | `script_host.rs` | `cargo test -p vox-server script_host` (buffered, none applied on a refusal) |
| **B8c** Definition file | B8b | `data/scripting/vox.d.luau` and the names test | `script_host.rs` | new `data/scripting/vox.d.luau`; `script_host.rs` (test) | `cargo test -p vox-server script_host` |
| **B9a** Persistence | B1a, B7b | `scripts` and `trigger_state` tables (caps, orphan pruning), `script_tick` in `meta`, load at open, write in `flush` | `world.rs:484-530, 640-680, 1014-1100`; `entities.rs:44-110, 255-310` | `world.rs`; `entities.rs`; `lib.rs` (fields) | `cargo test -p vox-server persist` (reopen keeps state; orphans pruned) |
| **B9b** Seeding and snapshots | B4, B5, B9a | seed scripts from `Level.scripts`; snapshot and restore of scripts | `world.rs:640-680`; `snapshot.rs:90-130, 290-300`; `store.rs` (B4) | `world.rs`; `snapshot.rs` | `cargo test -p vox-server persist` and `cargo test -p vox-server snapshot` (restore keeps scripts) |
| **B10a** Event index | B1a | `triggers.rs`: the index (boxes, props, channels, timers), the inside-set with told-state, queue, depth, caps, order; pure, no world | `entities.rs`; `trigger.rs` | new `bins/vox-server/src/triggers.rs`; `lib.rs` (`mod`) | `cargo test -p vox-server triggers` |
| **B10b1** Index wiring | B1c, B7b, B8a, B9a, B10a | `script_step` in the `Event::Tick` arm; `leave`; the five `index_change` places; `refresh_from_entities`; `judge` caps and `NoSuchScript` | `world.rs:893-945, 1150-1210, 2071-2100, 3402-3445, 3576-3580, 4108-4215` | `world.rs` | `cargo test -p vox-server` |
| **B10b2** `ToServer::Use` | B10b1 | the arm (replacing B1c's stub): reach from the checked position, the per-player use rate, raise `use` events; its test | `world.rs:4252-4285`; `edit.rs:30-40` | `world.rs`; new `bins/vox-server/tests/use_event.rs` | `cargo test -p vox-server --test use_event` |
| **B10b3** Extract `apply_block_edit` | | the Edit arm's block step moved to a function, no behaviour change | `world.rs:4483-4560` | `world.rs` | `cargo test -p vox-server` (existing tests, unchanged) |
| **B10b4** Block, prop, channel, notice actions | B2b, B8b, B10b1, B10b3 | apply a judged batch: blocks through `apply_block_edit` (logged as `script:<name>`, no `net.count`, per-authority and world buckets), `set_state`, `channel.send` and its `signal`, notices (rate) | `world.rs:4108-4215, 4483-4560`; `script_host.rs` | `world.rs`; `script_host.rs` | `cargo test -p vox-server` and the new `cargo test -p vox-server --test script_actions` |
| **B10b5** Move, doorway, objective actions | B10b4 | `players.move` (as Respawn without Limbo), `send_through` (`Door::carry`, `send_on`), `objective.complete` and `reset` (`reach` takes `Option<&str>`, the script's name winning over the entity's) | `world.rs:1409-1430, 2036-2060, 4265-4285` | `world.rs` | `cargo test -p vox-server --test script_actions` |
| **B11a** Switch-off | B10b1 | the failure window, the reasons (truncated to 160), `Entities::put` as `"script"`, notice to the owner, re-enable re-owns | `world.rs:3149-3172`; `triggers.rs` | `triggers.rs`; `world.rs` | `cargo test -p vox-server switch_off` (5 errors; memory blame; re-enable) |
| **B11b** Owner recheck | B11a | the new `Event` variant, the 60 s recheck against the editor endpoint (`connection.rs:398`), fail closed (first answer, 10 minute pause), local-play exemption | `connection.rs:380-420`; `world.rs:988-995`; `lib.rs:100-112` | `world.rs`; `connection.rs`; `lib.rs` | `cargo test -p vox-server owner_recheck` (revoked owner; no answer pauses; no directory runs) |
| **B12a** Prop origin | B6 | `PropLibrary` records each hash's origin (base or pack); `pack_only(hash) -> Option<pack>` | `bins/vox-server/src/props.rs:90-160`; `bins/vox-server/src/packs.rs:128-200` | `bins/vox-server/src/props.rs`; `bins/vox-server/src/packs.rs` | `cargo test -p vox-server props` |
| **B12b1** Pack VMs and loading | B6, B7b, B11a, B12a | a pack VM per pack that has scripts (at most 4 script packs a world, the rest not bound and logged); load `scripts/` and `triggers.json` in `bins/vox-server/src/packs.rs` (write the loading there in full: B6's `crates/vox-world/src/packs.rs` is the client's); compile errors switch the pack's trigger off; the known-script set for `Put` | `bins/vox-server/src/packs.rs:161-200, 268-330`; `scripting.rs` | `bins/vox-server/src/packs.rs`; `bins/vox-server/src/triggers.rs` | `cargo test -p vox-server pack_vm` (a script pack loads; a bad script switches off only its trigger; a fifth script pack is not bound) |
| **B12b2** Pack bindings and dispatch | B10b4, B12b1 | virtual bindings per placed prop (pack-only hashes, 64 and 512 caps); the Pack authority; calls in the pack's VM; off state per (pack, trigger) in `trigger_state` (the switch-off from B11a) | `bins/vox-server/src/packs.rs`; `bins/vox-server/src/entities.rs`; `bins/vox-server/src/triggers.rs` | `bins/vox-server/src/packs.rs`; `bins/vox-server/src/triggers.rs`; `bins/vox-server/src/world.rs` | `cargo test -p vox-server pack_script` |
| **B13** Client | B1c | send `ToServer::Use` once per press for an aimed prop within 8 m (Use wins over placing); a received `Trigger` entity is stored and not drawn | `client/controls.rs:320-420`; `crates/vox-world/src/editor/pick.rs:110-150` (`pick()` is pure and already does block-vs-prop-box nearest-wins, which "Use wins over placing" needs); `client/mod.rs:848-860`; `entities.rs` (vox-world) | `crates/vox-world/src/client/controls.rs`; `client/mod.rs`; `crates/vox-world/src/entities.rs` | `cargo check -p vox-client --target wasm32-unknown-unknown` and `cargo test -p vox-world` |
| **B14** The Crypt | B5, B9b, B10b2, B10b4, B10b5, B11a | edit the level (trigger, no objective; no seal and no `build` change), the script (`altar.luau`: complete the objective, notice from `params`, 16 cells of `crystal`), regenerate `data/worlds/dungeons/crypt` with `vox-convert`; update the three level tests the triggers break; the integration test | `crypt.json`; `crates/vox-core/src/level.rs:436-486`; `crates/vox-format/src/level.rs:695-720`; `tests/objective.rs` | `data/levels/dungeons/crypt.json`; new `data/levels/dungeons/crypt.scripts/altar.luau`; generated `data/worlds/dungeons/crypt/`; `crates/vox-core/src/level.rs`; `crates/vox-format/src/level.rs`; new `bins/vox-server/tests/crypt_altar.rs` | `cargo test -p vox-core level`, `cargo test -p vox-format level`, `cargo test -p vox-convert`, `cargo test -p vox-server --test crypt_altar`, `cargo test -p vox-host` |
| **B15** Example pack | B12b2 | the files and tests above (pack-only prop built with `vox-props`) | `data/props/README.md`; `bins/vox-props/src/lib.rs`; `bins/vox-server/src/props.rs:120-140`; `bins/vox-server/Cargo.toml:24-31` | new `source/packs/crate-counter/*`; new `bins/vox-server/tests/pack_script.rs`; `bins/vox-server/Cargo.toml` (a `vox-props` dev-dependency: there is none today) | `cargo test -p vox-server --test pack_script` |
| **B16** Stress, container and review | B10b5, B11b, B12b2 | the hostile-script tests that need a running world (flood, hogging, recursion, event loop, queue flood, pack cache growth); run `tools/dev/container_probe.sh` and record Luau's build time and size here (`vox-n4k.1` asked); then the security review bead (`vox-n4k.4`) | the whole of B7a1 to B12b2 | new `bins/vox-server/tests/script_limits.rs` | `cargo test -p vox-server --test script_limits` and `tools/dev/container_probe.sh` |
| **B17** Docs and memory | B14, B15, B16 | an "As built" section here; the content-packs.md steps; AGENTS.md layout, design list and the Conventions line "The wire protocol is version 16" (now 17); the lead records the decision in okf | this note | this note; `docs/design/content-packs.md`; `AGENTS.md` (lead) | `tools/dev/check_links.sh` |

## Oracle review

Round 1: **FAIL**; fixes applied (by finding number).

- 1: `freeze_deep` over every reachable table, and two tests.
- 2: `string` edited in place; patterns removed as defence in depth, with the right rationale.
- 3: host and C work charged to the points, the deadline read at every point, caps on table and
  string functions and on cells read.
- 4: no `pcall`/`xpcall`, a VM per pack, a full GC and blame by retained memory.
- 5: any change but pausing re-owns a trigger.
- 6: event depth, per-trigger caps, `enter`/`leave` from the inside-set, a `Use` rate.
- 7: two phases, `check_batch`.
- 8: a bucket per authority and a world-wide one, edits logged as `script:<name>`, no `net.count`.
- 9: pack-only prop hashes with an origin record, a new example.
- 10: an environment per trigger instance, frozen after its top level; an editor naming a pack's
  script is documented.
- 11: script edits skip the `build` switch (a general rule); the Crypt has no seal and no `build`
  change (the lead's ruling, round 2, finding 1).
- 12: B14 changes both `level.rs` files.
- 13: B10b split into five beads (B10b1 to B10b5).
- 14: the lead's ruling, in "What this does not do" and ADR 0003 (not a fix).
- 15: the facts and line numbers (`sim_tick`, `time_of_day`, `MAX_TRIGGER_COORD`, where
  `World::check` and `Bucket` are, `Portal::travel`, `refresh_from_entities`, the Respawn lines, the
  allow-list's real place).
- 16: the VMs section says what is true: one shared proxy is not per-script isolation, and
  isolation is per trigger instance.
- 17: reason truncation, rescale clamp, RNG seed by event sequence, a Rust-side name walk, notice
  rate, one script-name form, per-(pack, trigger) switch-off and `trigger_state` caps,
  edge-triggered `Use` and its precedence, scoped host access, `Opening` reserved, the reads note,
  `pairs` order.
- 18: the client fetches and verifies scripts, B6 runs the launcher tests, B16 owns the container
  probe, `Use` lands in the protocol bead, B14's dependencies, B17 names the AGENTS.md line.

Round 2: **PASS WITH FIXES**; fixes applied (by finding number).

- 1: the lead's Crypt ruling: no seal and no `build` setting; the `altar` trigger completes the
  objective, sends its notice from `params` and lights the altar with 16 cells of `crystal`;
  `reach`'s broadcast and the script's own notice are told apart; the "owner to confirm" item is
  gone; B14 and the test follow; ADR 0003 gets a "Settled" bullet.
- 2: B1a changes `edit.rs` (two plain arms) so vox-core compiles after it; B1b keeps the owner rule.
- 3: each script is compiled once per (VM, hash); an instance is `deep_clone` plus
  `set_environment`; a test that two instances share no globals.
- 4: GC time counts in the tick's 2 ms and toward hogging; at most one full GC per VM per tick;
  growth is charged from that one reading.
- 5: `env` is never `safeenv`; a test that `string.sub` reaches its wrapper.
- 6: `clone`, `find`, `maxn`, `clear` and positional `insert` and `remove` are wrapped and capped;
  the Security row says what is wrapped.
- 7: Rust reads script tables with `raw_get` and `pairs` only, refuses a metatable on state or
  argument tables, and checks state while the budget is armed.
- 8: `check_batch` skips `NoChange` cells; tested in B2b.
- 9: at most 4 script packs a world, so at worst 24 MiB of script VMs; content-packs.md says so.
- 10: no VM-level `vox`; `freeze_deep(env)` after the top level runs, and the B7a test walks `env`
  and `vox`.
- 11: file map: B12b waits for B11a; B17 for B14 and B15; B15 adds a `vox-props` dev-dependency;
  B8a seeds with `sim::mix`; B12a and B12b name `bins/vox-server/src/packs.rs`; B13 reads
  `pick.rs`; B7a is split into B7a1 and B7a2, B12b into B12b1 and B12b2.
- 12: eight spike tests; `crypt.json:42-50`; `r` and `radius` in blocks (128); the
  `trigger_state` key uses the trigger name.

Round 3 is for the oracle (findings 1 to 4 only).

Round 3: **PASS** (opus oracle). Its two optional notes are applied: GC time is split among the
instances charged, and B10b5 changes `reach` to take the script's name.
