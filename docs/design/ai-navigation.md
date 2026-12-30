# Design: agents, brains and navigation (NPCs and automata)

- **Status:** proposed, 2026-12-05; stress-tested the same day (results at the end). Phases N0
  to N3 are built (2026-12-06, release 0.5.0; "As built: N0 to N3", after section 11); N4 on are
  not. The owner's decisions are in "Owner decisions"; three questions remain open.
- **Builds on:** [scripting.md](scripting.md) and [ADR 0003](../decisions/0003-lua-triggers.md)
  (Luau on the world server, budgets, two-phase checked actions, authorities),
  [content-packs.md](content-packs.md) section l (scripts in packs),
  [signed-packs.md](signed-packs.md) (signed packs, versions, pins; its owner decision 2 is
  amended by this note, section 7), [props.md](props.md) (props, `use`),
  [health.md](health.md) (damage, proposed for 0.5),
  [bevy-ecosystem.md](bevy-ecosystem.md) ("Cameras, physics, large worlds, navigation": A\* on
  cells first, rerecast later; "Navigation" under the pack's contents).
- **Decides:** [ADR 0018](../decisions/0018-agent-brains-as-data.md) (brains as data, Luau at the leaves, Luau in signed packs).
- **Beads:** stress test `vox-11j`; epic `vox-agt` holds phases N0 to N3 (`vox-agt.1` to `.22`: writer beads, a review after each phase, and two lead beads: setting the budgets from N0's measurement, and the villager in a world). Later phases get beads when N3 closes.

## What it is for

Worlds have no one in them but players. The owner wants **mobiles**: things that move about a
world on their own. Two kinds, one machine:

- **NPCs**: characters with a model, a name, things to say and things to do with players (talk,
  follow, guard, fight once health exists, trade later).
- **Automata**: subsystems that move and act without a face: a mining drone, a cart on a route,
  a patrol light, a crop picker. Often driven mostly by Luau.

The goal that shapes everything below: **a new decision tree, a tuned path cost or a new line of
dialogue ships in a pack, with no recompile and no client release.** The Rust code is an
interpreter and a solver; what an agent *does* is data and Luau.

What exists already (checked in the tree, 2026-12-05):

- **Walking physics without Bevy**: `vox_core::body::Body::travel` moves a box through blocks and
  props with step-up (`STEP_UP`, 0.525 m), and `body::push_apart` keeps two bodies apart without
  either pinning the other (`crates/vox-core/src/body.rs:40-46`, `:393`). An agent can use the
  same rules as players.
- **Pushing is the client's**: each client pushes its own body off the remote players it sees
  (`crates/vox-world/src/client/controls.rs:127`); the server never pushes a player.
- **Move limits**: `vox_core::moves` (`MAX_SPEED` 11, `GRAVITY` 22, falls), checked for players.
- **Luau on the world thread**, with points, a 2 ms CPU budget a tick, 32 calls a tick, memory
  limits per VM, buffered actions judged by `trigger::check_action` under an `Authority`, and the
  switch-off rules (`scripting.md`, "Budgets and caps", "Failure and switch-off").
- **A 100 ms world tick** (`Event::Tick`, `bins/vox-server/src/lib.rs:634`); scripts run after
  `sim_step` on it. A chunk is 32 blocks (8 m) a side (`vox_core::world::CHUNK`).
- **Two kinds of pack.** Content packs (zips) may carry Luau scripts and `triggers.json`, run only
  on the world server under a restricted Pack authority. Signed packs were **data only**
  (signed-packs.md, owner decision 2, amended here), with a closed list of kinds that includes
  `data` ("other JSON data") and `model`; a client fetches only the entries it uses.
- **Characters and models**: `data/characters.json` and `assets/models/*.glb`; the client plays
  animation clips through one graph builder (`vox-world::clips`).
- **`ToServer::Use { prop }`** (`crates/vox-core/src/wire.rs:317`), rate-limited, raising the
  trigger event `use`.
- **No navigation, no agents, no server-made poses.** Player poses are blobs the server relays
  (`ToClient::Pose`, stamped at 120 Hz, played 0.1 s late); the server has no rig and no Bevy.

## Owner decisions (2026-12-05)

1. **Luau may ship in signed packs.** It still runs only on world servers (section 7).
2. **Per-player NPC memory lives with each world server**, in its own database (section 5).
3. **Agents may hurt players** (section 7, "Damage").
4. **Agents never cross portals.** Read with ADR 0008's tiles: an agent never leaves its world,
   by a portal or a planet tile's edge.
5. **A running world picks up a new pack version only when configured to** (section 7, "Live
   reload").

## Decisions at a glance

| # | Decision | Why |
| --- | --- | --- |
| 1 | An **agent** is a body the world server owns and moves with the players' own rules (`Body::travel`). NPCs and automata are the same thing with different data. | One code path; an agent can never walk through a wall a player can't, however wrong its brain is. |
| 2 | A **brain** is a **behaviour tree written as JSON**, interpreted by Rust in `vox-core`. The node kinds are a closed list, grown only on evidence. | Data ships in any pack and is checked before it runs. Rust does the hot loop: 128 awake agents at 10 Hz is 1,280 brain ticks a second, four times what the scripting runtime's 32 calls a tick allow. |
| 3 | **Luau only at the leaves**: a `script` node calls one Luau function, at most every 5 ticks while it runs. A brain may also be a single Luau function for automata that are mostly code. | The fast path stays in Rust; the flexible path reuses a sandbox that is built, reviewed and budgeted. |
| 4 | **Pathfinding is Rust; its tuning is data.** A nav **profile** (size, step, drop, swim, costs per block flag, tag and name, search caps, heuristic weight) is JSON. **No Luau callback per node.** | A search expands thousands of cells; one Luau call each would spend the 2 ms tick by itself. |
| 5 | **Two-level search from the first long-range version**: chunk portals first, then block-level A\* in the corridor of chunks the coarse path chose. Block-only A\* within 16 m. | Block-level A\* floods: 8,192 nodes is a 22 m square, so one building in the way exhausts it. |
| 6 | The nav cache holds **geometry only**, rebuilt lazily (at most 8 chunks a tick); costs that depend on block state are read live. | Fire, snow and fills change chunks constantly; a stale layer for a tick is safe because the body is exact. |
| 7 | Agents are **soft**, like players: clients push their own bodies off agents, the server pushes agents off players. Nothing is solid, nothing is rideable in version 1. | No rubber-banding against 100 ms-old positions; no agent can wall off a doorway. |
| 8 | **Nav links** are an entity component a level or an editor places (jump, ladder, door, lift), so a bad spot is fixed in data, not code. | The level designer's escape hatch. |
| 9 | **Dialogue is data**: a graph of lines, choices, conditions and effects, run by the server, shown by the client as plain text. No synthetic voices. | Hard constraint (AGENTS.md); pack text is untrusted and stays text. |
| 10 | Agents reach clients as a **compact state** (position, yaw, model, animation state) at 10 Hz near and 2 Hz far, played 0.2 s late; the client animates with its own clips. | The server has no rig; two updates of slack keep motion smooth through a late message. |
| 11 | **Live reload is opt-in per pack** (`"live": true`), never with a pin, fetched by the checked path, and never swaps in a version that fails its checks. | Owner decision 5; the fast loop where an owner wants it, and no surprise anywhere else. |
| 12 | Every agent acts under an **authority**, exactly like a trigger: World, an editor account, or Pack (restricted). Damage and signed-pack scripts each need a per-pack opt-in by the world. | Same checks, same `check_action`; a pack never gains a power the owner did not name. |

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
  **leash** radius (at most 256 m, a planet tile's width) and its own `params`. It is saved, versioned and sent like any
  entity, so the editor can show and move it. Its passing state (where it is, its blackboard, the
  node it is in) is a row in a new `agent_state` table, like `trigger_state`, so a guard is still
  on its route after a restart. As built (`vox-agt.15`, `bins/vox-server/src/agents/persist.rs`):
  the flush writes the row of each live agent that changed (at most 256, by id) with its def, a
  hash of the brain files, its feet and its mind (`Mind::to_json`); the agents' clock is the meta
  row `agent_tick`, so the ticks in a mind keep their meaning. At open the rows are read as
  untrusted input. A row is used only by an agent of the same def; its position only within the
  leash (plus a metre) and outside the ground, else the agent starts at home; a mind that does not
  read starts fresh, and one saved under other brain files keeps its blackboard but starts its
  tree over. A goal that was out, and a patrol's leg, are issued again (the path is not saved).
  A mind that would not read back (a blackboard over the trigger state rule's 4,096 bytes) is
  saved as none. The next flush deletes the rows whose entity is gone or is no longer an agent;
  the row of an agent whose def the files do not hold now is kept, unused.
- **Spawned**: made by a script (`vox.agents.spawn`). Not saved; gone when the world stops.
  Capped hard (section 8).

An agent never leaves its world (owner decision 4): no portal, no planet tile edge. Its goals are
clamped to the world's own bounds, and a planet tile's borrowed chunks beyond them are never
searched.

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

**Soft bodies.** Agents are pushed, never solid. The server pushes agents off players (step 3);
each client adds the agents it sees to the bodies its own player is pushed off
(`controls.rs:127`), as it does for remote players. `push_apart` cannot pin a body, so no agent
can trap a player or hold a doorway. Things a player stands on and rides (a cart, a lift as an
agent) are the vehicle problem (ADR 0006) and out of version 1; a lift stays a prop with nav
links.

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
| Composites | `sequence`, `selector`, `parallel` (at most 4 children; succeeds when `need` of them do), `random` (weighted), `utility` (scores each child by curves over blackboard values and senses; picks the best, with hysteresis) |
| Decorators | `invert`, `succeed`, `repeat` (`times`, 1 to 1000; left out, until failure), `cooldown` (seconds), `timeout` (seconds), `guard` (a condition checked every tick; aborts the child when it turns false) |
| Senses (conditions) | `player_near` (r), `player_in_sight` (r, a `vox_core::ray` cast), `at` (cell, r), `time_of_day` (from, to), `blackboard` (key, op, value), `memory` (a per-player flag of the player in focus), `chance` (p), `prop_state` (prop, state), `health_below` (once health exists), `stuck` |
| Actions | `move_to` (cell, a blackboard key, or a named place), `wander` (r, around home), `patrol` (a list of cells or a named route), `follow` (target, distance), `flee` (from, distance), `return_home`, `face` (target), `wait` (seconds), `animate` (a state name), `emote`, `say` (a line id; a bubble over the head to players within 16 m), `talk` (open dialogue with the player who used it), `set` (blackboard key, value), `remember` (a per-player flag), `use_prop` (a door or a switch, under the agent's authority), `attack` (section 7, "Damage"), `emit` (a signal to the world's triggers), `subtree` (another tree's id) |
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
  agent and the tick, as scripts' `vox.random` is. The same inputs make the same choices; ties in
  `utility` break by child order.
- **Checked at load**: depth at most 16, at most 256 nodes a tree, 64 trees a pack, and at most
  64 levels counted through inlined subtrees (the interpreter's walk recurses); every
  `subtree` and line id resolves; `subtree` cycles are refused; every number is finite and in
  range. One pure function in `vox-core`, `brain::validate`, used by the server, by `vox-pack`
  and by the directory's pack checks alike.
- **Cost**: a tree tick is a walk from the root to the running leaf, a few dozen node visits. It
  is charged in **nodes visited** (deterministic), like scripting's points; 64 nodes a tick an
  agent, 4,096 a world.
- **Growing the list**: a node kind is added when two packs are found faking it with `script`
  nodes, not on speculation. That keeps the tree format from becoming a second language.

### Why a behaviour tree, and not a decision tree, a state machine or Luau alone

A decision tree (the owner's word) is a behaviour tree with only `selector`, conditions and
actions, so authors can write that subset and nothing is lost. A state machine is what the
client's animation already is, and it grows edges as the square of its states. A tree's
`running` and `guard` give "keep doing this until that changes" without writing the edges, and a
`utility` node gives the scored choice the ecosystem note's "creature defs ... score curves"
asked for, without a planner. GOAP and HTN planners are rejected for version 1: their search is
harder to budget and to explain in an editor. **Luau alone** was rejected on numbers: 128 awake
agents at 10 Hz need 1,280 calls a second, and the scripting runtime allows 32 a tick (320 a
second) for a reason.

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

Working out standable cells is the expensive part. Each chunk keeps a **nav layer** per profile
size class (not per profile: costs are applied during the search): the standable cells and their
heights, packed as bits (a 32-block chunk is 4 KiB a size class), and its **portals** (below).

- **Geometry only.** The layer says where a body fits, nothing else. Costs that depend on block
  state (`burning`, `wet`, `snow`) and on block names are read live while the search runs, so a
  fire spreading or snow settling never invalidates a layer.
- **Stale, then rebuilt lazily.** A chunk whose blocks change (an edit, a fill, a block burning
  away) or whose prop occupancy changes (a prop placed, removed or moved) marks its layer
  **stale**. Block changes are found by the chunks' versions, which every block change bumps,
  compared after each tick's rebuilds (so no edit path can forget to mark); prop changes by the
  cells the props took or left. A stale layer is still used. Stale layers are rebuilt in order of demand (the world's
  tick decides how many, `vox-agt.14`): one a tick whenever any is waiting, then more while the agents' time lasts, **at most 8 a tick**. A layer
  takes about 1 ms to build (one read of the blocks round the chunk and a summed-volume table,
  `nav::standable_box`; [nav-bench-2026-12.md](nav-bench-2026-12.md#layer-builds)). Until a
  chunk's layer is built, a search asks `nav::standable` cell by cell there, at the uncached
  cost. How many layers a tick rebuilds past the first depends on the CPU time
  left, so on the machine's load; that changes how soon a path sees an edit, never what a body
  can walk through. The endless floor is a setting, not a block: changing it rebuilds every
  layer. A path a tick or two out of date is safe: the body underneath is exact, and stuck
  recovery handles the rest. Doors opening and closing do not mark anything: doors are nav links.
- **Capped**: 256 chunks a size class, least recently used dropped. Size classes, not profiles,
  so ten profiles of the player's size share one layer. A size class is one exact size (the
  same `half_width` and `height`), so a layer always gives exactly what `nav::standable` gives
  for it.

### The search

- **Short trips** (goal within 16 m): A\* over standable cells, at most `search.max_nodes`
  expanded.
- **Long trips**: two levels. Each chunk's layer records its **portals**: the stretches of its
  edges a body of the size class can cross, and which of them connect inside the chunk. A\* runs
  first over portals (a small graph, a few nodes a chunk), then at block level only inside the
  **corridor** of chunks the coarse path chose, with the node cap applied there. Block-only A\*
  is not enough at range: behind a wall it floods, and 8,192 nodes is a 22 m square, so one
  building in the way would exhaust it.
- **Partial paths**: a search that runs out returns the path to the expanded cell nearest the
  goal, and the agent walks that and asks again.
- **Sliced**: a search may stop and resume on the next tick. The world has a **budget of node
  expansions a tick** (16,384 to start, to be set from measurement, phase N0) shared by all
  agents' searches, first come, first served.
- **Off the world thread later**: the search reads layers only, so it can move to a task pool, as
  far tiles did, when one thread is not enough (phase N9).
- **Dynamic obstacles** (players, other agents) are not in the grid. Steering (`push_apart`) and
  stuck recovery deal with them. Two agents in a corridor can still meet head on; a `yield` rule
  (the lower id waits a second) settles it, deterministically.
- **Navmeshes** (rerecast) stay "Watch" as bevy-ecosystem.md says: worth it for big open
  ground, and a layer per chunk can become a navmesh tile per zone without the brains noticing,
  since they ask for a path, not a grid.

### Nav links

`Component::NavLink`, appended after `Agent`: a `from` cell, a `to` cell, a kind (`jump`,
`ladder`, `door`, `lift`), a cost, and for a door or lift the prop it waits on (open, or at this
floor). Placed by a level or by an editor in Advanced mode. A link is the fix for a spot the move
set can't cross, for a door the agent must open (with `opens_doors` and an authority that may
set that prop's state), and for a lift scripted in Luau. At most 256 a world. There is no
`portal` kind: agents never leave their world.

## 4. Luau: automata and leaves

Luau reaches agents two ways, both inside the scripting runtime as built (its VMs, its points,
its 2 ms tick budget, its 32 calls a tick, its switch-off rules):

1. **A `script` node** in a tree: `{ "script": "drone", "fn": "pick_vein" }` calls
   `pick_vein(agent, ctx)`; it returns `"success"`, `"failure"` or `"running"` (anything else is
   a failure). It is called when the node starts, then **at most every 5 ticks** while it stays
   `running`, so one agent parked in a script node cannot use up the tick's calls. `agent` is a
   read-only view (id, def, position, goal, blackboard); `ctx` carries `params` and `state` as a
   trigger's does.
2. **A Luau brain**: `"brain": { "script": "drone", "fn": "think" }` calls `think` at most every
   5 ticks, and it sets goals and intents through the host API. For automata that are mostly code:
   a miner that reads blocks and picks the next vein, a cart that keeps a timetable.

Scripts come from a level's `<stem>.scripts/` folder, a content pack's `scripts/`, or a signed
pack's `script` entries (section 7). Either way the call's actions are **buffered and judged** by
`check_action` under the agent's authority, all or none, as a trigger's are. New host calls (they
join `data/scripting/vox.d.luau` and its test, `script_host_definition_file_matches`):

| Call | Does | Charge |
| --- | --- | --- |
| `vox.agents.get(id)` / `find{near, radius, def}` | read agents | as `props.find` |
| `vox.agents.goal(id, cell)` / `follow(id, player)` / `stop(id)` | set a goal; the path is searched by Rust later | 1 action |
| `vox.agents.say(id, line_or_text)` | a bubble to players within 16 m | as a notice |
| `vox.agents.set(id, key, value)` | a blackboard write | 1 action |
| `vox.agents.memory(id, player)` / `remember(id, player, key, value)` | per-player flags (section 5) | 1 action a write |
| `vox.agents.attack(id, player, half_hearts)` | damage, under section 7's rules | 1 action |
| `vox.agents.spawn(def, cell)` / `despawn(id)` | a transient agent | 1 action; caps in section 8 |
| `vox.nav.path(from, to, profile)` | a path now, at most 1,024 nodes, charged one point per 16 nodes expanded | points |
| `vox.nav.reachable(from, to, profile)` | the same search, a boolean | points |

Events: a trigger may watch an agent (`Watch::Agent { agent }`, appended last) for `use`,
`arrive`, `stuck` and the brain's `emit` signals, so a world's own scripts react to its agents
without being their brains.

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

1. A player uses the agent (`ToServer::Talk { agent }`), rate-limited like `Use`.
2. The server runs the graph from its start for that player and sends `Dialogue { agent, line,
   choices }` **to that player only**. The NPC's brain sees `talking` and its `talk` node stays
   `running` (it faces the player and stops walking).
3. The player answers `Choose { agent, choice }`, or walks away (more than 6 m) and it ends.

**Text is untrusted.** Lines come from packs; the client draws them as plain text in the HUD's
font, no markup, control characters stripped on load. A world's language is the pack's; no
translation in version 1.

**No synthetic voices.** NPCs speak in text bubbles and dialogue panels. A pack may give a line a
`sound` that is a real recording in the pack (a `sound` entry in a signed pack); nothing is
synthesised, by the server or by the client.

**No language model.** Lines are authored. A model writing lines as players talk is a server
network call per line, a moderation problem and a cost; it is out of this design.

### Memory (owner decision 2)

What an NPC remembers about a player ("has met the smith", a quest step) is kept by the **world
server**, in its own database:

- A table `agent_memory`, keyed by (agent def id, account id). At most 32 flags and 4 KiB a row.
  **Guests** get nothing saved: their flags live in memory for the visit only.
- **Growth**: a row unused for 180 days is deleted; at most 65,536 rows a world, the oldest
  dropped first.
- **Not in snapshots.** `--restore-at` takes the blocks back, not what NPCs remember: an owner
  undoing a grief should not undo players' quests.
- **Dungeon instances keep none**: they are thrown away, so their NPCs forget with them. A
  dungeon that needs lasting memory keeps it in the world its door is in.
- **Rights**: brains read and write it through `memory` and `remember`; scripts through
  `vox.agents.memory` and `remember`, checked by authority. A pack's scripts reach only rows of
  that pack's own agent defs.
- **Privacy**: rows hold account ids, never names, and are deleted when the directory says an
  account is gone.

## 6. On the wire (protocol 18, no bump of its own)

Release 0.5.0 is held for agents (owner, 2026-12-05), so `ToClient::Agents` and
`Component::Agent` in `ToClient::Entities` join protocol 18 with the other 0.5 additions, as they
do, with no bump of their own (`vox-agt.17`). Light's part 2, which light.md drew up for 18, takes
a later number. A client draws each agent 0.2 s behind its newest sample, stretched to the gap
between its last two samples (up to 0.6 s), so an agent beyond 16 m, whose moves come twice a
second, glides rather than stopping between them (`vox-world::agents`).

| Message | Contents | Rule |
| --- | --- | --- |
| `ToClient::Agents(Vec<AgentChange>)` | `Appear { id, look, name, at, yaw }`, `Move { id, at, yaw, anim, tick }`, `Gone { id }` | only agents within the player's view; a `Move` only when something changed, at most 10 a second for agents within 16 m of that player and 2 a second beyond; at most 64 changes a player a tick, the rest next tick in rotation; `at` quantised to 1/16 block |
| `ToClient::AgentActs(Vec<AgentAct>)` | bubbles (`Say`) and clips (`Clip`); as built, see "agents that act" | players within 16 m |
| `ToClient::Dialogue { agent, line, choices }` / `DialogueEnd { agent }` | the panel | one player |
| `ToServer::Talk { agent }` / `Choose { agent, choice }` | | rate-limited; checked on the server: in range, the agent has dialogue, the choice exists |
| `ToClient::AgentDebug { id, path, node }` | the path and the running node | editors only, when they turn the overlay on |

`anim` is a small enum (`idle`, `walk`, `run`, `talk`, `attack`, `emote(n)`, `use`, `fall`) that
the client maps to clips of the model's rig (`vox-world::clips`), so the server never builds a
pose. Every `sane_*` helper caps the counts and lengths, as the other variants have.

**Bandwidth.** A `Move` is about 20 bytes. The worst case, 128 awake agents all within 16 m of
one player, is about 25 KB/s to that player; with the rate by distance and agents spread over a
village, expect a few KB/s. The player capacity estimate (knowledge `measurements/player-capacity`)
needs this line added when agents land.

The client side is a new `vox-world::agents`: it spawns the character or prop, interpolates
`Move`s **0.2 s late** (two updates of slack, not players' 0.1 s, so one late message never
stalls the motion), draws name tags and bubbles, adds agents to its own push (section 1), and
opens the dialogue panel in the menu system with controller navigation.

## 7. Packs, rights and shipping without a recompile

### What goes where

| File | Content pack | Signed pack | Level folder |
| --- | --- | --- | --- |
| `agents/defs.json` | yes | yes (kind `data`) | yes |
| `agents/brains/*.json` | yes | yes (kind `data`) | yes |
| `agents/profiles/*.json` | yes | yes (kind `data`) | yes |
| `agents/dialogue/*.json` | yes | yes (kind `data`) | yes |
| `scripts/*.luau` | yes | yes (new kind `script`, below) | yes (`<stem>.scripts/`) |
| models, sounds | as today | `model`, `sound` | no |

Brains, profiles and dialogue are server-only files; clients never fetch them (a client fetches
only the entries it uses). A tree whose `script` node names a script the world does not have, or
may not run, is refused at load with a clear log line, and that agent runs a fallback (`idle`).

### Luau in signed packs (owner decision 1)

This amends signed-packs.md's owner decision 2 to "data only, except Luau scripts run only by
world servers".

- A new kind, **`script`**, is appended last to the closed list, as `circuits` was. An older
  build refuses a manifest that carries it; agents need a protocol bump anyway, so that costs
  nothing more. Clients never fetch a `script` entry.
- **The world opts in per pack.** A world runs a signed pack's scripts only when its
  `signed_packs` entry says `"scripts": true` (default false). Without it the pack's script
  entries are ignored with one log line and the rest of the pack loads. **Why:** a world that
  names a texture pack by `min_version` takes newer versions at its next start; a publisher must
  not be able to start running code there by adding a script to version 5.
- Signed-pack scripts run exactly as content-pack scripts do: the Pack authority, a VM of their
  own (4 MiB), and the same `MAX_SCRIPT_PACKS` (4 a world, content and signed together).
- Trust is the publisher's key, not a moderator's reading, which is the difference from content
  packs. The per-pack opt-in is what stands in for review.

### Authority

| Source | Authority | May |
| --- | --- | --- |
| A level's own agents | World | everything a World trigger may, within the leash; damage (below) |
| An editor's placed agent | that editor's account | what the editor may (plots, edit rate); damage (below) |
| A pack's agents | **Pack**, extended | walk within the leash, talk, say, set its own blackboard and memory rows, set the state of its own pack's props within 16 m; open doors only through nav links the world placed; damage only with `"may_damage"` (below). No block edits, no player moves, no objectives |

The Pack authority today forbids moving players and setting blocks (content-packs.md, l). An agent
walking is not a player move, so the extension is "move my own agents within their leash". A
miner that breaks blocks is a **world's** agent, not a pack's, unless the owner decides otherwise
(open question 2).

### Damage (owner decision 3)

- **The world first.** No agent hurts anyone unless the world has `"damage": true`
  (health.md, b; off by default). Limbo never takes damage.
- **World and editor agents** may deal damage when it is on. **Pack agents** only when the
  world's entry for that pack also says `"may_damage": true` (default false): an owner who
  required a pack for its shopkeeper never finds it hostile after an update.
- **Checked on the server** as `Action::Damage` (health.md, e) through `check_action`: the agent
  within **2.5 m** of the player with a clear `vox_core::ray` between them (melee). Ranged attacks
  wait for a design of their own.
- **Rates**: at most 4 half-hearts a second from one agent to one player, 8 a second from all
  agents to one player.
- Agents have no health yet; players hurting agents is later.

### Live reload (owner decision 5)

Today a world resolves its packs at start and "does not re-resolve while running; a restart
does" (signed-packs.md, section 6). That stays the default.

- **Opt-in per pack**: a world's `signed_packs` entry may say `"live": true` (default false). A
  pinned pack cannot be live (a pin means exactly that manifest). An owner can let a script pack
  follow its publisher and keep its texture packs still.
- A live pack is checked once a minute and when an editor asks. It is fetched and verified by
  **the same path as at start**: https only, the address and redirect rules, the publisher list
  and revocations. There is no looser path for reloads.
- **Never swap in a broken version.** If the new version fails a check, a tree does not
  validate, a script does not compile, or it changes blocks, props, models or ids, the world keeps
  running the old one, logs one line and tells its editors. Ids and models wait for a restart.
- If only `agents/**` files and scripts changed, they are swapped **between ticks**: each agent
  of that pack keeps its position, blackboard and memory and restarts its tree at the root; open
  dialogues end; layers are kept (they hold geometry only). Scripts compile in a fresh VM, as a
  re-enabled trigger's do.
- **No automatic rollback.** A version that passed its checks and then misbehaves is switched
  off agent by agent and trigger by trigger by the runtime, as today; an editor goes back by
  pinning the old version, at the next start.
- Clients are told the new pack list (`ToClient::Packs`) only if a file they fetch changed; most
  reloads change only server-side files and need nothing from clients.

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

## 8. Budgets and caps (starting numbers; phase N0 replaces the search ones with measurements)

The search rows below come from the N0 bench, [nav-bench-2026-12.md](nav-bench-2026-12.md).
Uncached, one expansion costs about 40 µs, so the expansion budget assumes the nav layer cache.
A layer takes about 1 ms to build (measured with the cache, `vox-agt.13`). The cached cost of an
expansion is measured once agents run in the world tick (`vox-agt.14`), and these rows change
with it.

| Limit | Value | Over it |
| --- | --- | --- |
| Placed agents | 256 a world, 64 a zone (the agent being changed not counted) | `EntityWhy::TooMany`; a world whose files hold more brings the first 256 by id alive |
| Spawned agents | 64 a world; 16 per script trigger or pack | `spawn` raises an error |
| Awake agents | 128 | the farthest from any player sleep first |
| Brain nodes visited | 64 an agent a tick, 4,096 a world a tick | the agent's tick ends `running`; the rest wait |
| `script` nodes and Luau brains | called at most every 5 ticks an agent; share the scripting tick's 2 ms and 32 calls | as triggers |
| Path node expansions | 1,024 a world a tick on average, with the cache (was 16,384: about 650 ms uncached): a credit that grows by 1,024 a tick up to 1,024; a search starts while it is above 0 and is charged what it expanded, so over `n` ticks at most 1,024 `n` + 4,096. `max_nodes` per search 2,048 by default (no reachable 16 m goal in the bench needed more than 1,577); a profile may say up to 32,768, but the world thread cuts one search at 4,096 until N9 | the goal waits for a tick with credit |
| Heuristic weight | 1.2 by default (5 to 30 times fewer expansions than 1.0 on open ground in the bench) | |
| Searches pending | 4 an agent, 256 a world | oldest of the agent's dropped |
| Layer rebuilds | 1 chunk a tick whenever one waits, more while the agents' time lasts, at most 8 (about 1 ms each) | stale layers kept until their turn |
| Layer cache | 256 chunks per size class | least recently used dropped |
| Leash | at most 256 m from home, inside the world | goal refused, `return_home` |
| Agent speed | at most `moves::MAX_SPEED` | the def is refused |
| Blackboard, `params` | 4 KiB each (the blackboard as saved: a `set` that would pass it fails) | refused / a failed action |
| Memory | 32 flags, 4 KiB a row; 65,536 rows a world; 180 days unused | refused / oldest dropped |
| Damage | 2.5 m with sight; 4 half-hearts/s an agent to a player, 8/s all agents to a player | refused |
| Trees, profiles, dialogues | 64 each a pack; 256 nodes a tree or a graph; depth 16 | the pack is refused |
| Lines, names | 280 and 32 characters | refused at load |
| `Talk` / `Choose` | 4 a second a player | dropped |
| Agent changes on the wire | 64 a player a tick; 10/s within 16 m, 2/s beyond | sent next tick in rotation |

The world thread's time for agents (brains, searches and layer builds, Luau excluded) gets a
budget of its own, 1 ms a tick to start, timed with the same thread CPU clock scripts use
(`scripting::cpu_now`); an agent that keeps the world over it is switched off as "too slow", with
the same strikes and hog rules triggers have. Node counts decide *what* happens; the clock only
decides *when*.

## 9. Security and the hard constraints

- **Everything in a pack is untrusted**: every JSON file goes through `validate` with checked
  arithmetic and finite numbers before it is used, on the server, in `vox-pack` and in the
  directory's checks. Nothing an agent does skips `check_action`.
- **Code runs only where it ran before**: Luau from any source runs only on world servers, in the
  scripting sandbox; a client never fetches or runs a `script` entry.
- **No power without the owner naming it**: a signed pack's scripts need `"scripts": true`, a
  pack's agents' damage needs `"may_damage": true`, a live update needs `"live": true`; all three
  default off, each per pack.
- **No denial of service by design**: every loop is bounded by a cap above, every search by
  nodes, every tick by a clock; layer rebuilds by a count a tick.
- **Griefing**: agents are soft; `push_apart` cannot pin a body (`body.rs:387-392`), so no agent
  traps a player or blocks a doorway, and an agent's goal is never a portal's doorway cells.
- **Hard constraints** (AGENTS.md): NPC models follow the same rules as characters: no real-person
  likenesses (Pub excepted), no trademarked characters; no synthetic voices; no poses of
  assaulting police, which holds for agent animations, `attack` and any `emote` a pack adds; a
  medic NPC's cross is green.

## 10. Where the code goes

| Crate | New | Holds |
| --- | --- | --- |
| `vox-core` | `agent`, `brain`, `nav`, `dialogue` | defs, the tree types, `validate`, the interpreter over a `Senses` trait (pure, deterministic, tested with a fake world); the grid, portals, the move set, profiles, the two-level A\* and partial paths over a `NavWorld` trait; dialogue types and checks; `signed_pack`'s `script` kind. No Bevy, wasm-safe (the editor may preview a path in the browser) |
| `vox-server` | `agents.rs`, `nav_cache.rs` | spawning, waking, the tick, steering, persistence (`agent_state`, `agent_memory`), the search budget, layer staleness, live reload, the host calls in `script_host.rs` |
| `vox-world` | `agents.rs` | drawing agents, interpolation, the push in `client/controls.rs`, name tags, bubbles, the dialogue panel, the debug overlay |
| `vox-pack`, `vox-format` | | the new paths and kinds in packs and their checks |

Rules in `vox-core`, rendering in `vox-world`, as AGENTS.md asks.

## 11. Phases

Each is a group of beads for `vox-writer`, with its acceptance command. Measure first; then a thin
slice end to end; then the hard parts.

| Phase | What | Acceptance |
| --- | --- | --- |
| **N0** Measure | `vox_core::nav` standable cells and block-level A\* only, and a timing harness over real world folders: a generated tile of `data/worlds/home`, the Crypt (`data/worlds/dungeons/crypt`), the yard. Section 8's search numbers are replaced by what it finds | `cargo test -p vox-core nav` (paths in fixed rooms; same answer twice); the harness's table committed under `docs/design/` |
| **N1** Brains | `vox_core::brain`: the node kinds, `validate`, the interpreter over `Senses`, the seeded RNG | `cargo test -p vox-core brain` |
| **N2** Agents on the server | `Component::Agent`, `agent_state`, the tick, steering with `Body::travel`, sleep, the layer cache with staleness, budgets; A\* within 16 m only | `cargo test -p vox-server agents` (a villager wanders the yard in a test world; a wall is never crossed) |
| **N3** Agents on clients | the wire variants and `sane_*`, `vox-world::agents`, the client push | `cargo test -p vox-core wire`; a screenshot of a villager in the yard (`tools/dev/screenshots.sh`) |
| **N4** Long routes | portals in the layer, the two-level search, corridors, partial paths | `cargo test -p vox-core nav` (a route round a building found within the node cap) |
| **N5** Luau | `script` nodes and their throttle, Luau brains, the host calls, `Watch::Agent` | `cargo test -p vox-server script_host` and the definition file test |
| **N6** Dialogue and memory | `vox_core::dialogue`, `Talk`/`Choose`, the panel, `agent_memory` with its expiry and cap | `cargo test -p vox-core dialogue`; `cargo test -p vox-server agent_memory` |
| **N7** Packs and reload | the files in both pack kinds, the signed `script` kind and `"scripts"`, `"live"` and the reload rules, `vox-pack check`, `--agents-dev`, `--agent-sim`; signed-packs.md and content-packs.md amended | `cargo test -p vox-server pack_agents` (a live version swaps a tree without a restart; a failing one is not swapped; scripts without `"scripts": true` do not run) |
| **N8** Nav links and the editor | `Component::NavLink`, placing agents and links in Advanced mode, the overlay | `tools/test/editor_e2e.py` with a placed agent |
| **N9** Searches off the world thread | layers shared read-only with a task pool | timing of 100 agents across a 1 km tile, before and after |
| **N10** Damage | `attack`, `Action::Damage` from agents, `"may_damage"`, reach and rates. **After health (health.md) is built** | `cargo test -p vox-server agent_damage` (out of reach refused; a pack without `"may_damage"` refused; a no-damage world ignores it) |

The first playable slice is N0 to N3: one villager wandering the yard on a hand-written tree.

### As built: N0 to N3 (2026-12-06)

- **Where the villager lives.** The owner chose Home's landing tile. The yard is a place on that
  tile, so its villager is level data: `data/levels/yard.json` places it (`world.agents`: `def`,
  `at` in blocks, `leash_m`, `params`?) and `data/levels/yard.agents/` holds its files
  (`defs.json`, `brains/wander.json`, `profiles/walker.json`); `vox-convert --all` copies both into
  `data/worlds/yard/`. It looks like `cat_gardener`, an animal character (no real-person
  likenesses); it walks to a spot within 4 m, waits 4 s, and goes again, inside a 6 m leash.
- **Places bring agents to tiles** (`vox-server/src/agents/places.rs`, planet.md "Places"): a
  tile's agent files are the merge of its places' files, and a place's placed agents move onto
  the tile once, recorded by the meta row `place_agents:<place>`. A tile made before the place
  had agents (the landing tile on vox.fail) has them put at its next open. The mark does not
  count: an agent added later to a place already marked does not reach that tile.
- **No wire bump.** `ToClient::Agents(Vec<AgentChange>)` is appended to protocol 18 (section 6),
  which 0.5.0 already bumped; positions go in sixteenths of a block, headings in 256 steps.
  The server sends the agents within 16 m every tick and the rest every fifth, at most 64
  changes a player a tick (gone first, then never sent, then the oldest sent).
- **On the client** (`vox-world::agents`): each agent is its own glTF scene with an idle and a
  walk clip, drawn 0.2 s behind the newest sample and stretched up to 0.6 s when samples are
  late; at most 1,024 are drawn. Players are pushed off agents, on the client only.
- **Seen:** [docs/screenshots/villager.png](../screenshots/villager.png), drawn by the real client
  (`tools/dev/screenshots.sh docs/screenshots villager`).
- **Not built:** everything from N4 (long routes, Luau, dialogue, packs, nav links, damage).

### As built: places and a day's plan (2026-12-13)

- `agents/places.json` (`vox_core::agent_places`) names places (a cell, or up to 8 spots) and routes
  (up to 32 legs), in blocks. `move_to "well"` and `patrol` read them; before this the server
  answered "no such place" to every name.
- A place with several spots gives one by a salt of the agent's id and the hour: it holds while the
  agent walks there, and differs from agent to agent and from hour to hour.
- The yard villager's brain `villager_day` picks a weighted chore by the hour (garden, oak, path,
  sand pit, bench, home for the night) with random waits and lines. Leash 14 m. Goals are still
  within the leash and one short search (16 m); farther goals wait for N4, long routes.
- Check: `cargo test -p vox-server a_villager_walks_to_the_place_of_the_hour`.

### As built: needs and moods (2026-12-13)

- A def may have `needs` (`{"hunger": {"rise": 9, "start": 20}}`: 0 to 100, rising that much each game
  hour) and `moods` (`[{"mood": "hungry", "key": "hunger", "over": 70}]`, the first that holds wins,
  else `calm`). `vox_core::agent_needs`. They live on the agent's blackboard (so they are saved with
  its mind), and the server passes game time over them before each brain tick. A brain tests one
  with a `blackboard` guard or a utility curve and meets it with `set`.
- The yard villager has hunger, energy and social needs: he eats in the garden, naps on the bench,
  waits by the path when lonely, greets differently when he is, and sleeps at night.
- Check: `cargo test -p vox-core agent_needs`, `cargo test -p vox-server a_need_sends_the_villager`.

### As built: moods spoken and animals that shy (2026-12-13)

A dialogue line may wait for a mood (`"if": {"mood": "tired"}`; `Facts::mood`, read from the
agent's `mood` blackboard key), so the gardener says she is tired, hungry or lonely when she is.
The yard's grazer and pecker brains start with a flee guard (a player within 4 m for the cow and
sheep, 3 m for the hens) and stand still between 21:00 and 05:00. The cow and sheep have no sit
clip yet, so "resting" is standing. The mood is not yet on the nameplate: that needs a wire
message and comes with the Companions page.

### As built: taming by patience (2026-12-13)

`agents/taming.rs`, as animals.md 6a describes, with no new table: an agent whose def blackboard
has `tame_secs` is won by a signed-in player who stands still (under 2 m a second) within 3 m for
that long; a rush at it takes trust away and it drains slowly when alone. Trust, then `owner` (an
account id), `follow` and `owner_pid` live on the agent's blackboard, so they are saved with the
agent. The yard's cow (25 s), sheep (20 s) and hens (15 s) are tameable; the grazer and pecker
brains stay put near a trusted player, follow their owner at 3 m, stay when told to, and flee
only at 2 m (3 m away for cows) so a still player is not run from. The owner's Talk press toggles
follow and stay (a bubble says which). An account keeps at most 8. Guests cannot tame. Not built
yet: the Companions page, the nameplate mood, calling an animal from afar, setting one down beside
an owner who has left (all need wire messages and client pages).

### As built: village gossip (2026-12-16)

A dialogue effect `{"gossip": "helped"}` does what `remember` does, and a minute later (600 ticks)
every other kind of talker within 32 m of where it was told remembers `heard_helped` about the
same player (`agents/gossip.rs`; at most 64 items wait; animals, having no dialogue, hear nothing;
the teller is not told its own news). So a standing spreads at walking pace and a line can wait
for it with `{"flag": "heard_helped"}`. The yard has a second villager, the Neighbour, who thanks
whoever weeded the gardener's row. Not built: gossip that fades, bad news that outruns good, or
a numeric standing with a village.

### As built: agents that change blocks (2026-12-16, first step of "needs shape the world")

A brain node `{"place": [<target>, "<block>"]}` (a cell, `"@key"` or a named place, then a block name)
asks the world to put that block down. Like `strike`, the server decides: the cell must be within
2 m across and 3 blocks up or down of the agent's feet, the block must be in the world's palette, the
cell must not already hold it, and the world's laws must let the agent build there (`Verb::Build`,
asked as the agent's roles and factions, so a city that refuses building refuses a villager too;
a world with no laws allows it). One block an agent every 2 s. The edit goes out as the circuit's
system player and is logged as "agent" (`world/laws.rs` `land_places`). With a need, a brain can
walk to a place when `thirst` is high and water a bed (`place` a `sodden_dirt`), or mend a fence it
finds gone. Not built: breaking blocks, reading a block (so tending a crop to ripeness), crop
blocks themselves (a new block set in the catalogue), and trade (no items yet). The yard's
villagers do not use it yet; it waits for those blocks.

### As built: professions (2026-12-17)

A profession is a def's fields kept as data (`vox_core::agent_professions`): a file
`agents/professions/<id>.json` with `"profession": "<id>"`, `"version": 1` and any of `profile`,
`brain`, `dialogue`, `speed`, `herd`, `needs`, `moods`, `blackboard`, `roles` and `factions`
(never `id`, `name` or `look`). A def that says `"profession": "<id>"` takes every field it does not
set from it; the merge is done on the JSON, so a merged def passes every check a hand-written one
does, and a profession cannot name another. A def's `roles` and `factions` join those of a placed
agent's params when the laws ask who it is (`Agents::actor_of`), so every guard of a profession is a
guard to the town's laws. The yard's two villagers are the "villager" profession plus a name, a look
and a dialogue each. A pack ships professions in its agents folder like any agent file; the
folder reader and writer carry the new folder, capped at 64 files of 16 KiB.

### As built: a companion that warns (2026-12-17)

A tame animal (taming, above) keeps a `stranger` key on its blackboard: true while a player who is
not its owner stands within 6 m. The yard's grazer and pecker brains answer it, while the owner is
in the world, by saying the `alert` line and waiting a few seconds (`agents/lines.json`), so a
companion tells you someone is near you before you see them. Still to come in this step: a companion
that carries.

### As built: a companion that finds (2026-12-17)

A def whose blackboard says `finder: true` (the yard's chicken) is told, each tick its owner is in
the world, where the owner's nearest waypoint they have not found is within 80 m: the `find` key
holds `"cell:x,y,z"` (`vox_core::nav::cell_text`; a `"@key"` target reads it). While it follows, the
pecker brain says `find` and walks there, so a hen leads you to the next shrine. Say Stay and it
stops. Found waypoints come from the player's own found sets, on a planet by name.

### As built: travellers and away-simulation (2026-12-17)

An agent whose blackboard names a `route` (`"route": "road"`, a route in `agents/places.json`) is a
traveller. While a player is near, its brain walks it (the yard's `traveller` patrols `road`). Out
of range it is not simulated at all, which is what keeps it cheap on the Deck; instead, when it wakes
after 60 s or more asleep (`AWAY_MIN`), `Live::away` puts it where a walker of its speed circling the
route since the agents' clock began would be now (`along`: a function of the clock alone, no per-tick
cost). A short sleep leaves it where it was. Routes are closed loops inside one world; crossing
tiles and caravans of several agents are not built.

### As built: carrying and selling (2026-12-19)

An agent's bag is its blackboard: `item_<id>` counts an item (ids from `data/items.json`, [items.md](items.md)) and
`item_coin_copper` its coins, so a bag is saved with the mind and tested with the ordinary `blackboard` guard. Two
brain nodes: `{"add": [key, n]}` (a number up or down, kept within 0 and 9,999) and `{"sell": [item, n]}`, which fires
`Intent::Sell`. The server settles it in `agents/trade.rs`: the buyer is the nearest agent with the role `shopkeeper`
within 3 m; it pays 80% of the item's value in copper coins from its own purse (at least 1 each), never more than it
has, and coins only move, so none appear or vanish. The stock shopkeeper starts with 400 coins and refills 20 every 10 s
below 400. The village farmer adds 4 wheat at each harvest and, at 8, walks to the plaza (`market`) and sells them.
Not built: buying, players in a trade, prices that move with stock. `brain.rs` shed its parsing helpers to `brain/parse.rs`
and `agents/mod.rs` its tests to `agents/tests.rs` to stay inside the file budget.

### As built: village farmers (2026-12-18)

Each generated village (generator 5, Home) gets a `farmer` from the stock files (`agents/stock.rs`), put once
per village under its own mark `village_farmer:<x>:<z>`, so villages made earlier get one too. It stands two blocks east
of the village's box and sows the cell beside that, through the stock `farmhand` brain (the yard farmer's year:
moss, leaves, a straw bale, moss). The spots reach the brain through an agent's params, `{"blackboard": {"stand":
"cell:x,y,z", "bed": "cell:x,y,z"}}`, merged over its def's blackboard (`laws::params_blackboard`). The bed sits at the
pad's level, a block or two off the natural ground in places; nothing checks what the cell held (laws still apply where
a world has them). Not seen in a client.

### As built: the Companions page (2026-12-18)

Pause menu, Companions (shown only while you have a tame animal): one row per animal from
`ToClient::Companions`, with what it does now and buttons Come, Stay and, for a finder, Lead to shrines
(`Choice::Order`, sent as `ToServer::Order`; `menu/companions.rs`). `Companion` gained `can_scout`. The page
stays open after an order and redraws when the list changes. Never seen in a real client.

### As built: a farmer (2026-12-18)

The yard has a `farmer` (brain `farmer`, `data/levels/yard.agents/brains/`) who tends one bed, the place `bed`, with
the `place` node and blocks the world already has: moss is sown, leaves grow, a straw bale is ripe, and
the harvest puts moss back. Each stage is a guarded sequence on the blackboard number `crop` (0 to 3);
`crop` changes only after the stage's wait, because a guard that turns false would cut the wait short.
There is no way to clear a cell (`air` is not in a palette), so the cycle only ever overwrites. Real crop
blocks (new art, and a pack re-sign) are the next step; a brain then just names them.

### As built: orders to companions (2026-12-17)

There is no chat in the game, so orders are fixed words sent as a number (the owner chose "fixed
order words, no AI"). `ToServer::Order { agent, order }` (appended to protocol 20) takes `ORDER_STAY`,
`ORDER_FOLLOW` or `ORDER_SCOUT` (a finder's lead-to-waypoints, on or off). The server drops it unless
the animal is the sender's own tame animal within 48 m, the word is known, and the player's use rate
allows it; the animal says "Staying." or "Coming!" (so a follow order is a call from afar). Every two
seconds each signed-in player is sent `ToClient::Companions` (their tame animals with name, follow and
scout), only when it changed. The client keeps the list in `AgentViews::companions`. The panel is the talk panel already on
screen: pressing Talk on your own animal (it has no dialogue file) opens it with the animal's name and
state and the orders it understands (Come with me or Stay here; Lead me to shrines on or off, for a
finder; Goodbye), built in `agents/taming.rs` (`orders_show`, `orders_choose`) and sent as an ordinary
`ToClient::Dialogue`, so no new client screen was needed. Choices ride the same `Choose` message and
the same owner and reach checks. Pressing Talk on someone else's animal does nothing. Still unbuilt: a
Companions page listing all your animals at once (the list message is ready for it).

### As built: long routes (2026-12-13, N4 without portals in the layers)

- `vox_core::nav_route::find_route` replaces the block search on the server. Within a chunk (32
  blocks, 8 m) of the goal it is `find_path` unchanged. Farther, a coarse A* runs over chunks:
  two neighbours are joined when a cell on their shared face stands on solid ground and has a
  legal move across it. Each crossing's cell is the one that shortens the trip, then block A* runs
  one leg at a time, each inside the two chunks it joins, so it never floods the rooms a wall
  closes off. A leg that cannot be walked gives a partial path, as before.
- Not the full design: the layers do not store portals, so a crossing is found by scanning a face
  (1,024 cells, charged to the search credit, 32 probes to a node). A chunk's two ends not joined
  inside it are caught by the leg, not the coarse level. The leash bounds goals: raised from 64 to 256 m (2026-12-13), a tile's width.
- Check: `cargo test -p vox-core nav_route` (a route round a 160-block wall where the plain search
  with the same cap ends partial), `cargo test -p vox-server a_goal_behind_a_long_wall`.

### As built: agents that act (2026-12-12, the first step of N6)

- **What a brain's acts do.** `say`, `emote`, `animate` and `face` were parsed by N1 and dropped by
  the server; now they act. `say` names a line in the level's (or, with N7, a pack's) optional
  `agents/lines.json` (`{ "version": 1, "lines": { "<name>": "<text>" } }`, at most 256 lines of
  280 characters, `vox_core::agent::Lines`); a name with no line is shown as written. `emote` and
  `animate` both play a clip of the agent's model once, named as the brain names it (lower case,
  `_` between words: the model's "Water the plants" is `water_the_plants`). `face` turns a
  standing agent to the cell or the nearest player. A `wait` that starts stands the agent still
  unless something else in the tick moves it, so a brain can stop to talk.
- **Rates.** One line an agent each 2 s and one clip each 1 s (`SAY_EVERY`, `CLIP_EVERY` in
  `vox-server/src/agents/mod.rs`); more are not sent.
- **On the wire** (protocol 18, no bump): `ToClient::AgentActs(Vec<AgentAct>)`, each an agent id and
  an `Act` (`Say(text)` or `Clip(name)`), appended last. Sent only to players within 16 m who have
  been shown the agent, at most 64 a message, checked by `sane_agent_acts`; droppable. A client
  older than this skips it, as it skips any message it cannot decode. This replaces the table's
  `ToClient::Say { agent, text }`.
- **On the client** (`vox-world::agents`): a line is a bubble over the head (the HUD's font, plain
  text, 3 to 9 s by length, hidden past 24 m or behind the camera); a clip is added to that agent's
  graph the first time it is asked for (at most 16 a model) and plays over standing; walking cuts it
  short. Only the agents nearest the camera are animated: `Profile::animated_agents`, 64 on a
  desktop, 16 on the Steam Deck and in a browser, 8 on a phone; the rest stop where they are, which
  costs no pose a frame.
- **The yard's villager** turns to a player within 3 m, says one of three lines (at most every
  30 s) and stops; otherwise it wanders and now and then waters the plants or harvests.
- **Not yet:** `use_prop`. Dialogue and memory are the next section.

### As built: dialogue and memory (2026-12-13, N6)

- **The file.** A def may name a dialogue (`"dialogue": "<id>"`), read from the level's
  `agents/dialogue/<id>.json` (`vox_core::dialogue`): named nodes, each a line and at most 4
  choices; `start` lists where a talk may begin, the first whose `if` holds. A condition is any of
  `flag`, `not_flag`, `hours` (`[from, to]`, wrapping past midnight) and `chance`; effects (`do`)
  are `remember`, `forget` and `emote`. A choice without `next` ends the talk. At most 64 nodes,
  every `next` checked at load; the file is refused whole on any unknown key.
- **On the wire** (protocol 18, appended, no bump): the world tells a player which agents talk
  (`ToClient::Talkable`, after their `Appear`); the client sends `ToServer::Talk`, `Choose` and
  `TalkEnd` only for those, since an older world drops a client for a message it cannot decode.
  The world answers `ToClient::Dialogue { agent, line, choices }` and `DialogueEnd`.
- **On the world** (`vox-server/src/agents/talk.rs`): a talk starts within 3 m and ends past 6 m,
  when either side leaves, or on a choice with nowhere to go. The agent stops and faces the
  talker; its brain's `say` waits. Starting and choosing take from the player's use rate.
- **Memory** (`vox-server/src/agents/memory.rs`): flags per agent def and account in the world's
  database (`agent_memory`), at most 32 a player, written with the world's flush; guests are
  remembered for the visit only. Rows unused 180 days go at open, and a world keeps at most 65,536.
  Not part of snapshots: restoring blocks does not make the villagers forget.
- **On the client** (`vox-world::talk`): the talkable agent within 2.5 m and in front of you gets a
  "Talk" prompt over its head on the Place button; a fresh Place talks instead of building. The
  panel at the bottom shows the name, the line and the choices, takes a click, Confirm on the
  focused choice (d-pad, stick or arrows move it) or keys 1 to 4, and closes on Back or Menu.
- **The yard's villager** greets newcomers, remembers having met you and whether you weeded the
  fence row, and says goodnight when the world's time of day (its `time` setting) is between 9 pm and 5 am.

## Open questions for the owner

1. **Plot builders.** May a plot builder place agents in a plot (with tighter caps), or are they
   for owners and editors only, as triggers are? (Proposed: owners and editors only.)
2. **Pack agents and blocks.** May a pack's agent ever edit blocks (a pack's miner), and with
   what opt-in? (Proposed: no, in version 1.)
3. **Players hurting agents.** Agents have no health in this design. When should they?

## Stress Test Results: agents, brains and navigation

Run 2026-12-05 with the owner (bead `vox-11j`); ten branches, all agreed. The owner's five
decisions above came in during it.

### Resolved Decisions

- **Brains as data, Luau at the leaves**: kept. Luau alone fails on the existing call cap (1,280
  calls a second needed, 320 allowed). Added: the `script` node throttle (every 5 ticks while
  running) and the evidence rule for new node kinds.
- **Search resolution**: block-level A\* floods at about 22 m behind a wall, so the two-level
  search (chunk portals, then a block corridor) moves from the last phase to N4; block A\* only
  within 16 m.
- **Bumping into agents**: agents are soft. Clients push their own body off agents (pushing is
  client-side today, `controls.rs:127`); the server pushes agents off players. Nothing rideable.
- **Smoothness and bandwidth**: a 0.2 s playout delay for agents (two updates of slack), 10 Hz
  within 16 m and 2 Hz beyond, at most 64 changes a player a tick; worst case about 25 KB/s.
- **Live reload**: per-pack `"live": true`, default off, never with a pin, by the same checked
  fetch path; a version that fails any check is never swapped in; no automatic rollback.
- **Damage**: the world's `"damage"` first; pack agents also need `"may_damage": true`; melee
  reach 2.5 m with sight; 4 and 8 half-hearts a second.
- **Memory**: `agent_memory` per world, (def, account), 32 flags and 4 KiB, nothing saved for
  guests, 180-day expiry and 65,536 rows, out of snapshots, none in dungeon instances.
- **Luau in signed packs**: a `script` kind clients never fetch; a world runs it only with
  `"scripts": true`; Pack authority and the shared 4-script-pack cap.
- **Phasing**: measure on real worlds first (N0), a thin villager slice (N0 to N3), then long
  routes, Luau, dialogue, packs, the editor, the thread, and damage after health.
- **Cache churn** (added by the self-review): layers hold geometry only and state costs are read
  live; stale layers are kept and rebuilt at most 8 a tick; props mark their chunks stale; goals
  stay inside the world's bounds.

### Changes Made

- Decisions table rewritten (12 rows); owner decisions recorded; open questions cut to three.
- Sections 1 (soft bodies, never leaving the world), 2 (`memory`, `remember`, `attack`, `emit`,
  the evidence rule), 3 (cache and two-level search rewritten), 4 (throttle, new host calls),
  5 (memory), 6 (rates, delay, bandwidth), 7 (signed `script` kind, damage, live reload),
  8 (caps), 9 (opt-ins) and 11 (phases N0 to N10) changed to match.

### Deferred / Parking Lot

- Rideable agents (carts, lifts): the vehicle design, ADR 0006.
- Ranged attacks; players hurting agents (no agent health).
- Searches off the world thread (N9) and navmeshes (rerecast) until measurement says so.
- Translation of dialogue; language-model dialogue (out of this design).
- signed-packs.md's decision 2 carries a pointer to the amendment now; the full rewrite of its
  kinds, content-packs.md and the player capacity estimate are done with N7 and N3.

### Confidence Assessment

- Overall: **Medium**. The shape is sound and reuses built, reviewed parts (body, scripting,
  packs), but every search budget is a guess until N0 measures it.
- Areas of concern: the world thread's total (scripts 2 ms + agents 1 ms + fire, snow and
  reactions) on a busy planet tile; portal extraction in caves and overhangs (several standable
  heights per chunk edge); trusting a signed publisher's scripts without a moderator's reading,
  with only the per-pack opt-in in its place.
