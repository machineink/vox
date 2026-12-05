# Design: agents, brains and navigation (NPCs and automata)

- **Status:** proposed, 2026-12-05. Nothing here is built. A first draft for the owner to push on;
  the "Open questions for the owner" at the end are not settled.
- **Builds on:** [scripting.md](scripting.md) and [ADR 0003](../decisions/0003-lua-triggers.md)
  (Luau on the world server, budgets, two-phase checked actions, authorities),
  [content-packs.md](content-packs.md) section l (scripts in packs),
  [signed-packs.md](signed-packs.md) (data-only packs, versions, pins),
  [props.md](props.md) (props, `use`), [health.md](health.md) (damage, proposed for 0.5),
  [bevy-ecosystem.md](bevy-ecosystem.md) ("Cameras, physics, large worlds, navigation": A\* on
  cells first, rerecast later; "Navigation" under the pack's contents).
- **Beads:** none yet. The phases at the end are sized to become them.

## What it is for

Worlds have no one in them but players. The owner wants **mobiles**: things that move about a
world on their own. Two kinds, one machine:

- **NPCs**: characters with a model, a name, things to say and things to do with players (talk,
  follow, guard, trade later, fight once health exists).
- **Automata**: subsystems that move and act without a face: a mining drone, a cart on a route,
  a patrol light, a lift, a crop picker. Often driven mostly by Luau.

The goal that shapes everything below: **a new decision tree, a tuned path cost or a new line of
dialogue ships in a pack, with no recompile and no client release.** The Rust code is an
interpreter and a solver; what an agent *does* is data and Luau.

What exists already (checked in the tree, 2026-12-05):

- **Walking physics without Bevy**: `vox_core::body::Body::travel` moves a box through blocks and
  props with step-up (`STEP_UP`, 0.525 m), and `body::push_apart` keeps two bodies apart without
  either pinning the other (`crates/vox-core/src/body.rs:40-46`, `:393`). The server already uses
  these rules for players; an agent can use the same ones.
- **Move limits**: `vox_core::moves` (`MAX_SPEED` 11, `GRAVITY` 22, falls), checked for players.
- **Luau on the world thread**, with points, a 2 ms CPU budget a tick, 32 calls a tick, memory
  limits per VM, buffered actions judged by `trigger::check_action` under an `Authority`, and the
  switch-off rules (`scripting.md`, "Budgets and caps", "Failure and switch-off").
- **A 100 ms world tick** (`Event::Tick`, `bins/vox-server/src/lib.rs:634`); scripts run after
  `sim_step` on it.
- **Two kinds of pack.** Content packs (zips) may carry Luau scripts and `triggers.json`, run only
  on the world server under a restricted Pack authority. Signed packs are **data only**: never a
  script (signed-packs.md, owner decision 2), with a closed list of kinds that includes `data`
  ("other JSON data") and `model`.
- **Characters and models**: `data/characters.json` and `assets/models/*.glb`; the client plays
  animation clips through one graph builder (`vox-world::clips`).
- **`ToServer::Use { prop }`** (`crates/vox-core/src/wire.rs:317`), rate-limited, raising the
  trigger event `use`.
- **No navigation, no agents, no server-made poses.** Player poses are blobs the server relays
  (`ToClient::Pose`); the server has no rig and no Bevy.

## Decisions at a glance (proposed)

| # | Decision | Why |
| --- | --- | --- |
| 1 | An **agent** is a body the world server owns and moves with the players' own rules (`Body::travel`). NPCs and automata are the same thing with different data. | One code path; an agent can never walk through a wall a player can't, however wrong its brain is. |
| 2 | A **brain** is a **behaviour tree written as JSON**, interpreted by Rust in `vox-core`. The node kinds are a closed list. | Data ships in any pack, signed or content, and is checked before it runs. Rust does the hot loop; a tree is cheap to evaluate at 10 Hz for hundreds of agents. |
| 3 | **Luau only at the leaves**: a `script` node calls one Luau function, under the scripting budgets. A brain may also be a single Luau function (`brain.script`) for automata that are mostly code. | The fast path stays in Rust; the flexible path reuses a sandbox that is built, reviewed and budgeted. |
| 4 | **Pathfinding is Rust; its tuning is data.** A nav **profile** (size, step, drop, swim, costs per block flag and per block name, search caps, heuristic weight) is JSON. **No Luau callback per node.** | A search expands thousands of cells; one Luau call each would blow the 2 ms budget by itself. Every knob a designer turns is in the profile. |
| 5 | The search runs on **standable cells** at block resolution (0.25 m), cached **per chunk** and dropped when the chunk's version changes. A\* within a radius first, hierarchical (chunk portals) later. | Exact with our collision (bevy-ecosystem.md's advice); chunks already carry versions. |
| 6 | **Nav links** are an entity component a level or an editor places (jump, ladder, lift, door, portal), so a bad spot is fixed in data, not code. | The level designer's escape hatch. |
| 7 | **Dialogue is data**: a graph of lines, choices, conditions and effects, run by the server, shown by the client as plain text. No synthetic voices. | Hard constraint (AGENTS.md: no synthetic voices); text from packs is untrusted and stays text. |
| 8 | Agents reach clients as a **compact state** (position, yaw, model, animation state), not a pose blob; the client animates with its own clips. | The server has no rig; ten bytes a move instead of a skeleton. |
| 9 | **Live reload of agent data** (brains, profiles, dialogue) between ticks when a pack's version changes, without a restart; ids and models still need a restart. | The goal: ship a tree change and see it in a running world. |
| 10 | Every agent acts under an **authority**, exactly like a trigger: World, an editor account, or Pack (restricted further). | Same checks, same `check_action`, no second rule set. |

## 1. The agent

### What one is

```rust
// crates/vox-core/src/agent.rs (new)
pub struct AgentDef {
    pub id: String,           // "<pack>:<name>", or a plain name for a level's own
    pub name: String,         // shown over the head; at most 32 characters, no control characters
    pub look: Look,           // a character model or a prop
    pub profile: String,      // a nav profile id
    pub brain: BrainRef,      // a tree id, or a Luau script and function
    pub dialogue: Option<String>, // a dialogue graph id
    pub speed: f32,           // metres a second walking; at most moves::MAX_SPEED in blocks
    pub blackboard: String,   // a JSON object, its starting values, at most 4 KiB
}

pub enum Look {
    Character { model: String },   // a character id, as data/characters.json names them
    Prop { prop: [u8; 16] },       // a prop hash: carts, drones, lights
    None,                          // invisible automata (a timer that walks a route)
}
```

An agent in a world is one of two:

- **Placed**: a new entity component, `Component::Agent(Agent)`, appended **last** in `Component`
  (after `Trigger`, `crates/vox-core/src/entity.rs:262`). It names a def, a **home** point, a
  **leash** radius (at most 64 m) and its own `params`. It is saved, versioned and sent like any
  entity, so the editor can show and move it. Its passing state (where it is, its blackboard, the
  node it is in) is a row in a new `agent_state` table, like `trigger_state`, so a guard is still
  on its route after a restart.
- **Spawned**: made by a script (`vox.agents.spawn`) or a spawner node. Not saved; gone when the
  world stops. Capped hard (below).

### How it moves

Each world tick (100 ms) an awake agent:

1. Ticks its brain (section 2), which may set a **goal** (a cell, a player to follow, a point to
   flee from) or an **intent** (stop, face, say, animate).
2. Asks for a path if its goal changed or its path is stale (section 3). The answer may come a
   few ticks later; it waits or keeps its old path meanwhile.
3. Steers along the path: the next waypoint gives a walk direction; `push_apart` from nearby
   players and agents is added; the result goes through `Body::travel` with the profile's step-up.
   Gravity and falls as `moves` has them. An agent is never moved by anything that skips
   `travel`, except a script's checked `move` (a teleport, like `vox.players.move`).
4. If it made no progress for 2 s along a path it marks that edge costly for itself and asks
   again (stuck recovery), and after three tries it gives up the goal (the brain sees `failure`).

**Asleep.** An agent with no player within 64 m (the browser's draw distance) sleeps: no brain,
no moves. It wakes when one comes near. A world with no players runs no agents at all. This is
the same idea as the reaction table's awake set, and it is what makes 256 placed agents
affordable.

## 2. Brains

### Behaviour trees as data

A brain is a tree of nodes, each returning `success`, `failure` or `running`. Trees live in a
pack's `agents/brains/<id>.json` (or beside a level, like its scripts). The kinds are a closed list
in version 1; a new kind needs code, a new tree does not.

| Group | Kinds |
| --- | --- |
| Composites | `sequence`, `selector`, `parallel` (at most 4 children, succeeds on N), `random` (weighted), `utility` (scores each child by curves over blackboard values and senses; picks the best, with hysteresis) |
| Decorators | `invert`, `succeed`, `repeat` (n, or until failure), `cooldown` (seconds), `timeout` (seconds), `guard` (a condition checked every tick; aborts the child when it turns false) |
| Senses (conditions) | `player_near` (r), `player_in_sight` (r, a `vox_core::ray` cast), `at` (cell, r), `time_of_day` (from, to), `blackboard` (key, op, value), `chance` (p), `prop_state` (prop, state), `health_below` (once health exists), `stuck` |
| Actions | `move_to` (cell, a blackboard key, or a named place), `wander` (r, around home), `patrol` (a list of cells or a named route), `follow` (target, distance), `flee` (from, distance), `return_home`, `face` (target), `wait` (seconds), `animate` (a state name), `emote`, `say` (a line id; a bubble over the head to players within 16 m), `talk` (open dialogue with the player who used it), `set` (blackboard key, value), `use_prop` (a door or a switch, under the agent's authority), `subtree` (another tree's id) |
| Escape hatch | `script` (a Luau function: section 4) |

A tree, for a market guard:

```json
{ "brain": "guard", "version": 1,
  "root": { "selector": [
    { "guard": { "player_near": 6, "blackboard": ["hostile", "==", true] },
      "do": { "sequence": [ { "say": "halt" }, { "follow": "nearest_player", "distance": 2 } ] } },
    { "sequence": [ { "time_of_day": [20, 6] }, { "move_to": "@post" }, { "wait": 30 } ] },
    { "patrol": "market_round" } ] } }
```

- **Blackboard**: a flat table per agent of booleans, numbers and short strings (the same rule as
  a trigger's `state`, `trigger::check_state_json`), at most 4 KiB. `@post` reads a key.
- **Determinism**: `chance`, `random` and `wander` draw from a generator seeded by the world, the
  agent and the tick, as scripts' `vox.random` is. A replay of the same inputs makes the same
  choices; ties in `utility` break by child order.
- **Checked at load**: depth at most 16, at most 256 nodes a tree, 64 trees a pack; every
  `subtree` and line id resolves; `subtree` cycles are refused; every number is finite and in
  range. One pure function in `vox-core`, `brain::validate`, used by the server, by `vox-pack`
  and by the directory's pack checks alike.
- **Cost**: a tree tick is a walk from the root to the running leaf, a few dozen node visits. It
  is charged in **nodes visited** (deterministic), like scripting's points; 64 nodes a tick an
  agent, 4,096 a world.

### Why a behaviour tree, and not a decision tree or a state machine

A decision tree (the owner's word) is a behaviour tree with only `selector`, conditions and
actions, so authors can write that subset and nothing is lost. A state machine is what the
client's animation already is, and it grows edges as the square of its states. A tree's
`running` and `guard` give "keep doing this until that changes" without writing the edges, and a
`utility` node gives the scored choice the ecosystem note's "creature defs ... score curves"
asked for, without a planner. GOAP and HTN planners are rejected for version 1: their search is
harder to budget and to explain in an editor.

## 3. Navigation

### The grid

The search space is **standable cells**: a cell (block resolution, 0.25 m) where the profile's
box fits standing with its feet on something solid, worked out with the same test the body uses
(`Body::blocked` over blocks and prop occupancy, `body::with_props`). A player-sized profile
(0.6 m by 1.8 m, `PLAYER_HALF`, `PLAYER_HEIGHT`) needs a 3 by 3 column of air 8 cells high.

Moves between standable cells:

| Move | When | Cost |
| --- | --- | --- |
| walk | to one of 8 neighbours at the same height, the diagonal only if both sides are clear | 1, or 1.41 |
| step up | up to the profile's `step` (default `STEP_UP`, 2 cells) | walk + `step_cost` |
| drop | down at most the profile's `drop` (default 3 m) | walk + `drop_cost` per metre |
| swim | through `liquid` cells, if the profile swims | `swim_cost` |
| link | a nav link entity (below) | the link's cost |

Each move's cost is then multiplied by the **cost of the cell entered**, from the profile:

```json
{ "profile": "walker", "version": 1,
  "half_width_m": 0.3, "height_m": 1.8, "step_m": 0.525, "drop_m": 3.0,
  "swims": false, "opens_doors": true,
  "flags": { "flame": "never", "liquid": "never", "burning": "never", "slow": 2.0 },
  "tags": { "burnable": 1.2 },
  "blocks": { "cobblestone": 0.6, "mud": 4.0, "acme-castle:carpet": 0.8 },
  "search": { "radius_m": 64, "max_nodes": 8192, "heuristic_weight": 1.2 },
  "smooth": true }
```

- `flags` key off what `data/blocks.json` already says about a block (`liquid`, `flame`, `burn`,
  and so on), off cells that slow a body (`slow`, what `Body::slow` reads), and off block
  **state** (`burning`, `wet`, `snow`); `tags` off a block's `tags` (`burnable`). A pack's new
  blocks so get sensible costs without being listed. `blocks` overrides by name, a pack's own
  with its prefix; the most specific rule wins (name, then tag, then flag).
  `"never"` makes the cell impassable for this profile.
- `heuristic_weight` above 1 trades the shortest path for a faster search; it is the knob to turn
  when a world's agents spend their budget searching.
- `smooth` pulls waypoints straight where a ray of the profile's width is clear, so agents do not
  walk a staircase across an open field.

These are the "pathfinding changes without a recompile": costs, sizes, flags, caps and weights.
The search, the move set and the grid are Rust. A new move kind (climbing, say) is code; until
then a nav link covers the place.

### The cache

Working out standable cells is the expensive part, and blocks change rarely. Each chunk keeps a
**nav layer** per profile size class (not per profile: costs are applied during the search):
the standable cells and their heights, packed as bits. It is built the first time a search
touches the chunk, dropped when the chunk's version changes (an edit, a fill, a fire), and capped
(256 chunks a world, least recently used). Size classes, not profiles, so ten profiles of the
player's size share one layer.

### The search

- **A\*** from the agent's cell to the goal, within `search.radius_m` of the agent, at most
  `search.max_nodes` expanded. If it runs out it returns the path to the expanded cell nearest the
  goal (a **partial path**), and the agent walks that and asks again; that is how a goal beyond
  the radius is reached.
- **Sliced**: a search may stop and resume on the next tick. The world has a **budget of node
  expansions a tick** (16,384 to start) shared by all agents' searches, first come, first served,
  so a hundred agents asking at once spread over a few ticks instead of stalling one.
- **Off the world thread later**: the search reads a snapshot of nav layers, so it can move to a
  task pool, as far tiles did, when one thread is not enough. Not in version 1.
- **Hierarchical later** (phase N4): chunks as clusters, their shared edges as portals, A\* over
  portals first and cells only near the ends (HPA\*). Needed for routes over a kilometre; not
  for a village or a dungeon.
- **Dynamic obstacles** (players, other agents, a cart) are not in the grid. Steering
  (`push_apart`) and stuck recovery deal with them. Two agents in a corridor can still meet head
  on; a `yield` rule (the lower id waits a second) settles it, deterministically.
- **Navmeshes** (rerecast) stay "Watch" as bevy-ecosystem.md says: worth it for big open
  ground, and a nav layer per chunk can become a navmesh tile per zone without the brains
  noticing, since they ask for a path, not a grid.

### Nav links

`Component::NavLink`, appended after `Agent`: a `from` cell, a `to` cell, a kind (`jump`,
`ladder`, `door`, `lift`, `portal`), a cost, and for a door or lift the prop it waits on (open, or
at this floor). Placed by a level or by an editor in Advanced mode. A link is the fix for a spot
the move set can't cross, for a door the agent must open (with `opens_doors` and an authority that
may set that prop's state), and for a lift scripted in Luau. At most 256 a world.

Agents do not cross portals to other worlds or planet tile edges in version 1. A `portal` link
stays inside a world. Crossing is ADR 0004 and 0005 territory and an owner question.

## 4. Luau: automata and leaves

Luau reaches agents two ways, both inside the scripting runtime as built (its VMs, its points,
its 2 ms tick budget, its switch-off rules):

1. **A `script` node** in a tree: `{ "script": "drone", "fn": "pick_vein" }` calls
   `pick_vein(agent, ctx)`; it returns `"success"`, `"failure"` or `"running"` (anything else is
   a failure). `agent` is a read-only view (id, def, position, goal, blackboard); `ctx` carries
   `params` and `state` as a trigger's does.
2. **A Luau brain**: `"brain": { "script": "drone", "fn": "think" }` calls `think` at most twice a
   second, and it sets goals and intents through the host API. For automata that are mostly code:
   a miner that reads blocks and picks the next vein, a cart that keeps a timetable.

Either way the call's actions are **buffered and judged** by `check_action` under the agent's
authority, all or none, as a trigger's are. New host calls (they join `data/scripting/vox.d.luau`
and its test, `script_host_definition_file_matches`):

| Call | Does | Charge |
| --- | --- | --- |
| `vox.agents.get(id)` / `find{near, radius, def}` | read agents | as `props.find` |
| `vox.agents.goal(id, cell)` / `follow(id, player)` / `stop(id)` | set a goal; the path is searched by Rust later | 1 action |
| `vox.agents.say(id, line_or_text)` | a bubble to players within 16 m | as a notice |
| `vox.agents.set(id, key, value)` | a blackboard write | 1 action |
| `vox.agents.spawn(def, cell)` / `despawn(id)` | a transient agent | 1 action; caps below |
| `vox.nav.path(from, to, profile)` | a path now, at most 1,024 nodes, charged one point per 16 nodes expanded | points |
| `vox.nav.reachable(from, to, profile)` | the same search, a boolean | points |

Events: a trigger may watch an agent (`Watch::Agent { agent }`, appended last) for `use`,
`arrive`, `stuck` and a new `signal` from the brain (`emit` node), so a world's own scripts react
to its agents without being their brains.

**Why not a Luau path-cost callback.** The obvious "change pathfinding without a recompile" is a
`cost(cell)` function in Luau. A search of 8,192 nodes would call it 8,192 times, about 8,192
interrupt points with the host reads, half of a call's 20,000 and far past the 2 ms tick for
a handful of agents. Profiles say the same things as data and cost nothing to evaluate. A script
that needs a special route sets goals one leg at a time, or places nav links.

## 5. Talking to NPCs

### Dialogue as data

A pack's `agents/dialogue/<id>.json`: nodes, each a **line** (at most 280 characters), up to 4
**choices**, **conditions** (blackboard and per-player flags, time of day, `chance`) on lines and
choices, and **effects** (set a blackboard key, set a per-player flag, emit a brain signal, call a
Luau function under the agent's authority, end). The same closed-kinds rule and the same
`validate` in `vox-core` as brains.

The flow on the wire:

1. A player uses the agent (`ToServer::Use` widened to take an agent, or a new `Talk { agent }`),
   rate-limited like `Use`.
2. The server runs the graph from its start for that player and sends `Dialogue { agent, line,
   choices }` **to that player only**. The NPC's brain sees `talking` and its `talk` node stays
   `running` (it faces the player and stops walking).
3. The player answers `Choose { agent, choice }`, or walks away (more than 6 m) and it ends.

Per-player flags ("has met the smith") need somewhere to live. Proposed: a `agent_memory` table
in the world's database keyed by (agent def, account), at most 32 flags each, nothing for guests.
That is an owner question, since it is the first per-player saved state in a world (health.md
deliberately saves none).

**Text is untrusted.** Lines come from packs; the client draws them as plain text in the HUD's
font, no markup, control characters stripped on load. A world's language is the pack's; no
translation in version 1.

**No synthetic voices.** NPCs speak in text bubbles and dialogue panels. A pack may give a line a
`sound` that is a real recording in the pack (a `sound` entry in a signed pack); nothing is
synthesised, by the server or by the client.

**No language model.** Lines are authored. A model writing lines as players talk is a server
network call per line, a moderation problem and a cost, and it is out of this design (an owner
question below, not a plan).

## 6. On the wire (one protocol bump)

Light's part 2 claims protocol 18 (light.md). Agents take whichever number is next when they land.

| Message | Contents | Rule |
| --- | --- | --- |
| `ToClient::Agents(Vec<AgentChange>)` | `Appear { id, look, name, at, yaw }`, `Move { id, at, yaw, anim, tick }`, `Gone { id }` | only agents within the player's view (the same rule as streaming by view, not every pose to everyone); a `Move` at most every 100 ms and only when something changed; `at` quantised to 1/16 block |
| `ToClient::Say { agent, text }` | a bubble | players within 16 m |
| `ToClient::Dialogue { agent, line, choices }` / `DialogueEnd { agent }` | the panel | one player |
| `ToServer::Talk { agent }` / `Choose { agent, choice }` | | rate-limited; checked on the server: in range, the agent has dialogue, the choice exists |
| `ToClient::AgentDebug { id, path, node }` | the path and the running node | editors only, when they turn the overlay on |

`anim` is a small enum (`idle`, `walk`, `run`, `talk`, `emote(n)`, `use`, `fall`) that the
client maps to clips of the model's rig (`vox-world::clips`), so the server never builds a pose.
Every `sane_*` helper caps the counts and lengths, as the other variants have.

The client side is a new `vox-world::agents`: it spawns the character or prop, interpolates
`Move`s with the same delay players have (`pose::DELAY`, 0.1 s), draws name tags and bubbles, and
opens the dialogue panel in the menu system with controller navigation.

## 7. Packs, and shipping without a recompile

### What goes where

| File | Content pack | Signed pack | Level folder |
| --- | --- | --- | --- |
| `agents/defs.json` | yes | yes (kind `data`) | yes |
| `agents/brains/*.json` | yes | yes (kind `data`) | yes |
| `agents/profiles/*.json` | yes | yes (kind `data`) | yes |
| `agents/dialogue/*.json` | yes | yes (kind `data`) | yes |
| `scripts/*.luau` used by `script` nodes and Luau brains | yes | **no**: data only | yes (`<stem>.scripts/`) |
| models, sounds | as today | `model`, `sound` | no |

So a pure-data brain (trees, profiles, dialogue) ships in either pack. A brain with Luau leaves
ships in a content pack, or splits: the data in a signed pack and the scripts in a content pack
the same world requires. A tree whose `script` node names a script the world does not have is
refused at load with a clear log line, and that agent runs a fallback (`idle`).

Whether a signed pack's `data` kind is enough, or agents get a kind of their own appended to the
closed list (as `circuits` was), is a small call for the lead: a kind of its own lets an older
build refuse the manifest cleanly instead of loading a pack whose agents it cannot run.

### Authority

| Source | Authority | May |
| --- | --- | --- |
| A level's own agents | World | everything a World trigger may, within the leash |
| An editor's placed agent | that editor's account | what the editor may (plots, edit rate) |
| A pack's agents | **Pack**, extended | walk, talk, say, set its own blackboard, set the state of its own pack's props within 16 m; open doors only through nav links the world placed. No block edits, no player moves, no objectives, no damage |

The Pack authority today forbids moving players and setting blocks (content-packs.md, l). An agent
that walks is not a player move, so the extension is only "move my own agents within their
leash", reviewed with the pack like its scripts. A miner that breaks blocks is therefore a
**world's** agent, not a pack's, unless the owner decides otherwise.

### Live reload

Today a world resolves its packs at start and "does not re-resolve while running; a restart
does" (signed-packs.md, section 6). For agent data that is too slow for the goal.

- When the world sees a newer allowed version of a pack (proposed: it asks once a minute, like the
  owner recheck, and on an editor's request), it fetches and checks it as at start.
- If only `agents/**` files and scripts changed, it swaps them **between ticks**: each agent of
  that pack keeps its position and blackboard and restarts its tree at the root; open dialogues
  end; cached paths are kept (profiles that changed drop theirs). Scripts recompile in a fresh VM,
  as a switched-off trigger's re-enable does.
- If blocks, props, models or ids changed, nothing is swapped: it waits for a restart, as now.
- Clients are told the new pack list (`ToClient::Packs`) only if a file they fetch changed;
  brains and profiles are server-only, so most reloads need nothing from clients at all.

### The authoring loop

- `vox-pack check` runs `brain::validate`, the profile and dialogue checks, and resolves every
  reference, before a pack is signed or uploaded.
- **Local**: `vox-server --agents-dev <folder>` watches a folder of agent files and reloads on
  save. Native only, refused when the world has a directory key (it is a development switch).
- **A headless run**: `vox-server --agent-sim <level> --agent <def> --ticks N` runs a world with
  no clients and one awake agent, and prints a trace (tick, node, goal, cell). Brains get tests
  the way the Crypt's altar has them (`bins/vox-server/tests/crypt_altar.rs`).
- **In the world**: editors see the debug overlay (path, running node, blackboard) through
  `AgentDebug`.

## 8. Budgets and caps (proposed starting numbers)

| Limit | Value | Over it |
| --- | --- | --- |
| Placed agents | 256 a world, 64 a zone | `EntityWhy::TooMany` |
| Spawned agents | 64 a world; 16 per script trigger or pack | `spawn` raises an error |
| Awake agents | 128 | the farthest from any player sleep first |
| Brain nodes visited | 64 an agent a tick, 4,096 a world a tick | the agent's tick ends `running`; the rest wait |
| Path node expansions | 16,384 a world a tick; `max_nodes` per search, at most 32,768 | the search resumes next tick |
| Searches pending | 4 an agent, 256 a world | oldest of the agent's dropped |
| Nav layer cache | 256 chunks per size class | least recently used dropped |
| Luau brains | called at most every 5 ticks; shares the scripting tick's 2 ms and 32 calls | as triggers |
| Leash | at most 64 m from home | goal refused, `return_home` |
| Agent speed | at most `moves::MAX_SPEED` | clamped at load |
| Blackboard, `params` | 4 KiB each | refused / a failed action |
| Trees, profiles, dialogues | 64 each a pack; 256 nodes a tree or a graph; depth 16 | the pack is refused |
| Lines, names | 280 and 32 characters | refused at load |
| `Talk` / `Choose` | 4 a second a player | dropped |

The world thread's time for agents (brains and searches, Luau excluded) gets a budget of its own,
1 ms a tick to start, timed with the same thread CPU clock scripts use (`scripting::cpu_now`); an
agent that keeps the world over it is switched off as "too slow", with the same strikes and hog
rules triggers have. Node counts decide *what* happens; the clock only decides *when*.

## 9. Security and the hard constraints

- **Everything in a pack is untrusted**: every JSON file goes through `validate` with checked
  arithmetic and finite numbers before it is used, on the server, in `vox-pack` and in the
  directory's checks. Nothing an agent does skips `check_action`.
- **No denial of service by design**: every loop is bounded by a cap above, every search by
  nodes, every tick by a clock.
- **Griefing**: an agent pushes players only through `push_apart`, which cannot pin a body
  (`body.rs:387-392`); it cannot trap a player in a corridor. Agents never block a portal's
  doorway cells (refused as a goal).
- **Hard constraints** (AGENTS.md): NPC models follow the same rules as characters: no real-person
  likenesses (Pub excepted), no trademarked characters; no synthetic voices; no poses of
  assaulting police, which holds for agent animations and for any `emote` a pack adds; a medic
  NPC's cross is green.

## 10. Where the code goes

| Crate | New | Holds |
| --- | --- | --- |
| `vox-core` | `agent`, `brain`, `nav`, `dialogue` | defs, the tree types, `validate`, the interpreter over a `Senses` trait (pure, deterministic, tested with a fake world); the grid, the move set, profiles, A\* and partial paths over a `NavWorld` trait; dialogue types and checks. No Bevy, wasm-safe (the editor may preview a path in the browser) |
| `vox-server` | `agents.rs`, `nav_cache.rs` | spawning, waking, the tick, steering, persistence (`agent_state`, `agent_memory`), the search budget, live reload, the host calls in `script_host.rs` |
| `vox-world` | `agents.rs` | drawing agents, interpolation, name tags, bubbles, the dialogue panel, the debug overlay |
| `vox-pack`, `vox-format` | | the new paths in packs and their checks |

Rules in `vox-core`, rendering in `vox-world`, as AGENTS.md asks.

## 11. Phases

Each is a group of beads for `vox-writer`, with its acceptance command.

| Phase | What | Acceptance |
| --- | --- | --- |
| **N0** Grid and A\* | `vox_core::nav`: standable cells, the move set, profiles (parse, caps), A\* with partial paths and a node budget, smoothing | `cargo test -p vox-core nav` (paths in fixed rooms; caps; same answer twice) |
| **N1** Brains | `vox_core::brain`: the node kinds, `validate`, the interpreter over `Senses`, the seeded RNG | `cargo test -p vox-core brain` |
| **N2** Agents on the server | `Component::Agent`, `agent_state`, the tick, steering with `Body::travel`, sleep, the nav cache, the budgets | `cargo test -p vox-server agents` (a guard walks its patrol in a test world; a wall is never crossed) |
| **N3** Agents on clients | the wire variants and `sane_*`, `vox-world::agents` | `cargo test -p vox-core wire`; a screenshot of an NPC walking in the yard (`tools/dev/screenshots.sh`) |
| **N4** Luau | `script` nodes, Luau brains, the host calls, `Watch::Agent` | `cargo test -p vox-server script_host` and the definition file test |
| **N5** Dialogue | `vox_core::dialogue`, `Talk`/`Choose`, the panel | `cargo test -p vox-core dialogue`; a test world NPC answering |
| **N6** Packs and reload | the files in both pack kinds, `vox-pack check`, live reload, `--agents-dev`, `--agent-sim` | `cargo test -p vox-server pack_agents` (a version bump swaps a tree without a restart) |
| **N7** Nav links and the editor | `Component::NavLink`, placing agents and links in Advanced mode, the overlay | `tools/test/editor_e2e.py` with a placed agent |
| **N8** Long routes | HPA\* over chunk portals; searches off the world thread | `tools/dev/far_bench.sh`-style timing of 100 agents across a 1 km tile |

A first playable slice is N0 to N3 with one hand-written tree: a villager wandering the yard.

## Open questions for the owner

1. **Luau in signed packs.** Signed packs are data only by your decision. This design keeps that:
   Luau leaves ship in content packs. Is that the line you want, or should signed packs gain a
   reviewed script kind?
2. **Per-player NPC memory.** Save "has met", quest flags and the like per account in the world
   (the first per-player saved state), in the directory, or not at all?
3. **Language models for conversation.** Out of this design. Do you want it considered at all,
   later?
4. **Agents and damage.** Once health (0.5) exists, may agents hurt players, and under which
   authorities? (health.md leaves the same question open for scripts.)
5. **Crossing worlds.** Do agents ever follow a player through a portal or across a planet tile
   edge, or are they always of one world?
6. **Pack agents' rights.** Is "walk within a leash, talk, set own props' state" the right Pack
   authority, and may a pack agent ever edit blocks?
7. **Plot builders.** May a plot builder place agents in a plot (with tighter caps), or are they
   for owners and editors only, as triggers are?
8. **Live reload in production.** Is a running world picking up a newer pack version (within
   its `min_version` or pin rules) acceptable, or should reload be an editor's button only?
