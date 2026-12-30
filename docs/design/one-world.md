# Design: one connected world, portals and instances

- **Status:** proposed; opus gate GO WITH CHANGES applied (2026-12-08); awaiting the owner's choice of the first slice (vox-f44.1, G6)
- **Decision record:** [ADR 0020](../decisions/0020-one-world-portals-and-instances.md)
- **Owner's direction (2026-12-06):** "I really like concepts of different areas but want them to all
  be in same world and traversable. The portal technology must be fleshed out because that mechanic
  is important. Instancing is key."
- **Builds on:** [ADR 0004](../decisions/0004-seamless-transitions.md) (make-before-break
  crossings), [ADR 0005](../decisions/0005-traversing-servers.md) (neighbour links, the gateway),
  [ADR 0008](../decisions/0008-the-planet-and-limbo.md) (the planet, Limbo),
  [ADR 0010](../decisions/0010-urns-for-every-resource.md) (URNs),
  [world-network.md](world-network.md), [gateway.md](gateway.md), [planet.md](planet.md),
  [planet-edges.md](planet-edges.md), [modularization.md](modularization.md)

## Summary

The game already has the parts of one world: many areas, tickets, a prepared second connection, a
live echo in each doorway, planet tiles that meet at their edges, and party instances. What it
lacks is one idea that joins them. This note proposes that idea: **a world graph**. Every area is
a node. Every way between areas is an edge with a kind. A node has one stable address that does not
name a host or a port. A crossing is the same sequence of steps whatever its kind: prepare, check,
cross with motion, arrive.

It asks you to choose the first slice (section h), after one measurement of what a crossing costs
now. The recommendation is **orbital drop anywhere**: you pick where on the planet you land. It
reuses the way down, the hold and the waking of a tile, and it changes no protocol. **Keeping the
prepared connection across a crossing** (no new socket) is the second slice, or the first if the
measurement shows seconds per crossing. Instance policy follows. Nothing in this note is built.

## a. Where we are

### Every way between areas today

| Way | What starts it | How it works | Where it is |
| --- | --- | --- | --- |
| Doorway to a world | You walk into a portal entity | The client sends `Through`; the world checks you are in the doorway, asks the directory for a ticket and answers `Travel { url, ticket, arrive, motion, frame, packs }` | `crossing.rs:87` (`go_through`), `join.rs:256` (`send_on`), `wire.rs:460` |
| Doorway to a dungeon | A portal whose url is `dungeon:<name>` | Same, but the directory first finds or makes the party's copy and signs a ticket for it | `entity.rs:82` (`Dest::Dungeon`), `game.rs:1569` (`travel`), `game.rs:1654` (`instance_for`) |
| Tile edge | You reach a side of a planet tile | `edge:<side>`: the same place on the next tile, a step inside, on its ground | `crossing.rs:308` (`over_edge`), `crossing.rs:333` (`edge_way`) |
| The way down | You fall to the bottom of orbit's descent | `edge:down`: the landing tile, 2 km up, still falling | `crossing.rs:359` (`over_down`), `consts.rs:64-76` |
| Limbo respawn | You join, fall out of a world or ask to respawn | A ticket to the destination in Limbo's settings | `health.rs:8` (`to_limbo`), ADR 0008 decisions 14 to 16 |
| Back out of an instance | An exit doorway inside the template | An ordinary doorway; no stored return point was found in code | `world-network.md` (section 4 says one is stored) |

Every one of them ends in the same call, `send_on`, and the same client step, `WorldClient::travel`
(`client/mod.rs:1147`). That is a good place to stand: one join point on each side.

### The seams

- **A new connection at every crossing.** `Prepare` opens a watcher link to the far side
  (`client/mod.rs:1455`). At `Travel` the client keeps what that link streamed (its chunks and far
  tiles) but not the link: `travel()` sets `self.link = None` and dials again with the ticket
  (`mod.rs:1357`, `mod.rs:1161`). You pay the socket setup (about three round trips, ADR 0004) and
  a full join after you had already connected once.
- **Packs reload the scene.** If the `Travel` carries any packs, the client drops the prepared world
  and the carried scene and runs the pack job first (`mod.rs:1348-1349`). The loader keeps files it
  already has (`packs.rs:451`), but the scene is dropped before it checks. Whether the common case,
  where the packs match, still pays this was not measured.
- **Holds.** A world that is stopped is woken by `Prepare`, but a crossing that cannot be hidden
  holds you at the sill (`Held`, `crossing.rs:103`, `crossing.rs:278`) for up to 90 s
  (`consts.rs:18`), told as "The way to X is opening" (`travel.rs:142-150`). After a crossing you
  walk on borrowed ground for up to 6 s (`HELD_FOR`, `mod.rs:139`; only 8 steps until the new link has said hello), then the client waits.
- **Dungeon doors cannot prepare.** A dungeon portal has no address until the directory has made
  the copy (`door_target` returns `Err(Dest::Dungeon)`, `crossing.rs:13`), so there is nothing to
  open early. This is the slowest crossing and the least hidden. (Inferred from `door_target`; I
  did not read all of `check_prepare`.)
- **Status as strings.** The client learns of a link's life from `Incoming::Status(String)` and
  matches the text (`link.rs:123`, `receive.rs:298`, `receive.rs:599`). Typed events are bead
  vox-f44.2.
- **Addresses are ports and paths.** Levels say `":7781"` (`data/levels/orbit.json`); the directory
  turns the port or the `/w/<x>/` segment into a world (`game.rs:1553`). Every address is host-shaped.
- **The way down lands on one tile.** `down` names one url and clamps you to the landing tile's
  bounds (`consts.rs:64-76`). You cannot choose where you land.
- **Frames carry space, not time.** `Frame` moves and turns the world's coordinates (`travel.rs:23`).
  It says nothing about the clock. The clock is fixed since 0.5.6: a world with `planet_below`
  (orbit) takes the planet's clock over the tile below, so the drop no longer jumps in time
  (`planet_clock`, `outdoors.rs:554`). Limbo, the sea and the islands still set their own hour.

### What the playtest felt

The 2026-12-06 playtest reported stalls, loops and a jump of the clock on the drop. They were
traced and fixed. In 0.5.3 a `Hello` was held behind a pack load, a client did not redial after a
`Bye`, and statuses were held; the record is the knowledge notes `decisions/playtest-plan-in-six-goals`
and `decisions/reconnect-and-hello-rules`. The jump of the clock was fixed in 0.5.6 (above). The
2026-12-02 fall playtest recorded the fall itself as working, and its follow-ups are in that note.
What is left is the cost of a crossing that works: the socket setup, the holds and the pack jobs.
Section h starts by measuring it.

## b. The target: one world graph

**Nodes** are areas. A node has a kind:

- a **planet tile** (a node of a planet, addressed by tile coordinates);
- a **hand-built world** (Limbo, the islands, the dark sea, orbit);
- a **template**, which is not a place you can stand in but the source of instances;
- an **instance**, a running copy of a template with an owner.

A *place* is not a node. The yard is a place on tile 39,154, and a village is a site on a tile
(`planet-settlements.md`); you reach them by walking.

**Edges** are crossings, and each has a kind (section c). A doorway is an edge you can see. A tile
edge and a fall are edges that run along a whole side of a node.

**Addresses.** Today a world is named by a port, a path or an id, and the name changes with the
host. Proposed: every node has an address that names no host.

- A listed world or a planet: `urn:vox:world:<id>` (ADR 0010 already has the `world` kind and a
  registry, `urn.rs:36`).
- A tile: the planet's URN plus `i,j`. The tile id `atlas-home-39-154` stays a private key.
- An instance: the template's URN plus a random instance id, owned by a party, a player or a
  world.

The directory resolves an address to a **locator** (host, path, state) and hands it out with
tickets. A level or a script says `to: "urn:vox:world:…"`. The client never dials a name a level
gave it; it dials the locator the directory signed for. The `url` field in today's levels stays and
is read first, so no level changes at once.

**How a client names where it is.** In step 1 it does not: `Travel.url` stays a path and the
client's `url` field stays as it is. Later `Welcome` says the address of the node you are in. That
gives you a link to share, a way back that does not depend on a doorway, and a place for the
directory's "where is everyone" list.

**Shared things per node.** A node says which **clock** it uses and which **planet frame** it
sits in. The rule is that nodes that share a frame share a clock. Orbit and `home` already do
(0.5.6, above); a new node that hangs over a planet follows the same rule.

## c. Portal kinds

Every kind runs the same four steps (ADR 0004): prepare early, connect, cross with motion, fall
back safely. Kinds differ in who may use them and what is ready on the far side.

| Kind | Who may use it | The far side must have | Carried | What you see while it opens |
| --- | --- | --- | --- | --- |
| **Linked doorway** (two-way, persistent) | Anyone the destination admits (`Restricted` states, `travel.rs:120`) | A world that is running or can be woken; an arrival point | Motion, frame, yaw. Not inventory | The doorway's five states (`travel.rs:109`); the echo from a prepared watcher |
| **One-way** | As above | An arrival point only; no doorway back | As above | The echo, but no doorway on the far side; a marked arrival |
| **Edge** (tile seams) | Anyone | The next tile, made on first visit; its ground is generated | Motion, frame (a move, no turn) | The seam itself: ground and far field continue (planet-edges.md) |
| **Fall** (orbit down, a tall sky up) | Anyone; a target tile chosen by you (section e) | A tile with a tall sky and its far field; the descent's height mapping | Motion including a fall speed held to `max_fall` | The planet below, drawn from its map (ADR 0004 decision 10) |
| **Instanced** | Per scope, see below | A running copy: made by the directory, on a host with room | Motion, frame; the return address stays with the directory | A waking hold, then (proposed) a reservation made early so it can open before you arrive |
| **Summoned** (a player's or script's, timed) | The creator's rights, checked again for each traveller | An existing node you may enter; the portal expires with a use limit | As a doorway | A doorway that fades as it expires |

Instanced scopes:

- **per party**: today's dungeons (`game.rs:1645-1650`);
- **per player**: your own copy, for you alone;
- **shared with a cap**: a shard. Players fill one copy to a limit, then the next. Limbo could be
  one if it ever fills, since it is shared by design (ADR 0008 decision 13).

What each needs to be written in data, not code: a doorway's `to`, its `kind`, and an optional
`reserve` flag. The `Dest` enum already has the shapes (`entity.rs:74-85`: `Here`, `World`, `Pair`,
`Dungeon`, `Url`). It gains `Instance { template, scope }` and `Return`. `Dungeon` becomes
`Instance { scope: party }`.

**Carried state stays small.** Motion and frame only. Inventory and health belong to the directory
(loaded on join, saved on leave); that proposal is in `world-network.md`'s open questions. A
crossing never carries them, so a ticket stays small and a hostile world cannot forge them.

**The doorway's state is about its own destination only** (ADR 0004 decision 12), so it cannot be
used to probe for worlds or instances. A summoned portal follows the same rule: a restricted reason
is told in general terms.

## d. Instancing

### Templates and instances

A **template** is a world folder (`data/worlds/...`, `data/levels/dungeons/crypt.json` today).
An **instance** is a running world made from it by `POST /api/host/instance`, with an id like
`crypt-<12 hex>`. Today it keeps nothing on disk and starts from the level
(`vox-host/src/lib.rs:279-282`). Because zone blobs are content-addressed, a later instance can
start from the template's manifest and write only its own changes (`world-network.md`, section 4).

A template carries its **policy**, as data beside its settings:

| Field | Values | Today |
| --- | --- | --- |
| `scope` | `party`, `player`, `shared(cap)`, `owner` | `party` only |
| `lifetime` | seconds | `INSTANCE_LENGTH`, one hour (`game.rs:1647`) |
| `empty_for` | seconds | a host option (`Instances.idle`, `lib.rs:289`) |
| `persist` | `none`, `run`, `forever` | `none` |
| `players` | most in one copy | a host option for every template (`Instances.players`, `lib.rs:293`, a raid party's size) |
| `per_hour` | new copies per owner per hour | `INSTANCES_PER_HOUR`, 3 a party (`game.rs:1650`) |
| (host limit) | copies running at once on one host | a host option (`Instances.most`, `lib.rs:291`); it stays a host limit and is not in a template |

`lifetime` today is `INSTANCE_LENGTH`, which is `RAID_LENGTH`, 3600 s (`game.rs:62`, `game.rs:1647`).
A template's `players` may only lower the host's cap; the host's `players` and `most` are the
ceiling, so a template cannot ask a host for more than it allows.

### Lifecycle

1. **Reserved** when you come near the doorway (the same time as `Prepare`): the directory finds or
   makes the copy and returns its locator. Today this happens only when you walk through.
2. **Held while occupied.** The host stops an instance that has been empty for `empty_for`, or whose
   time is up (`stop_if_done`, `lib.rs:382`).
3. **Kept** for a short time empty, so leaving and coming back is not a reset.
4. **Thrown away or saved**, by `persist`.

### Ownership

- **Party**: the raid party (crew) at the time you enter. Only members get tickets
  (`game.rs:1654-1672`).
- **Player**: one account. Only that account, and whoever the owner invites.
- **World owner**: a workspace's world (ADR 0012), for builds that are not personal.
- **Shard**: no owner; the cap and the directory decide.

### Limits

Per owner and per hour (3 a party today, `game.rs:1713`), the longest lifetime (4 h,
`lib.rs:299`), instances at once per host (`Instances.most`), players in one copy. The new limits
are per account (a player makes copies of several templates) and a host-wide cap that counts
reserved copies too.

### Persistence

- **`none`**: the run is lost with the copy. Dungeons stay here.
- **`run`**: the copy writes to a snapshot on shutdown and resumes within a window. This turns a
  deploy from a reset into a pause. It needs a place on disk for instance snapshots.
- **`forever`**: a personal space. It is a persistent world with one owner, started on demand like
  an atlas tile (`--idle-stop`), saved to its own database. `deploy/docker/start.sh` restores only
  top-level databases and listed tiles (`planet.md`, *Deployment*); personal spaces need their own
  list, and the many-small-databases cost in R2 is not measured.

### The way back

A new exit kind, `Return`, asks the directory for the place you came from. The directory stores it
per (account, instance), not in the ticket, so the ticket format does not change. If that place is
gone (a copy thrown away, a tile unreachable), you go to Limbo, as a respawn does (`to_limbo`,
`health.rs:8`).

### A host restart

Today an instance is in memory only (`lib.rs:279-282`). After a restart the directory still has its
row, asks the host (`ask(false)`, `game.rs:1700`) and gets "gone"; it then makes a fresh copy that
counts against the hourly limit (`game.rs:1713`). Proposed: a restart the host says it made is not
charged to the party. `persist: run` makes the copy come back as it was.

### Buildings later

A generated building's inside is ordinary blocks today and not an instance
(`planet-settlements.md:269-270`). Later a building's door becomes an `Instance` portal: the template
is built from the site's recipe and seed, the scope is per building or per player, and `Return` leads
to the door. Not in this work.

## e. Seamlessness

"Without breaks" can mean three different things. They are three steps, each removing a seam the
previous step left.

### Step 1: today's reconnect, hidden

Keep the Prepare and ticket flow, and remove what makes the join visible.

- **Keep the prepared socket.** A prepared link is already a watcher on the destination, with its
  chunks. At the crossing, send `Hello` with the ticket on that socket instead of dialling a new one.
  The server changes the connection from watcher to player. It saves the socket setup and keeps the
  scene. It needs no protocol bump (section g), but it does need work on both sides: a watcher's
  read loop ends at its first message today (`watch_connection`, `connection.rs:146-155`), and the
  client must take a second `Welcome` on one socket.
- **No scene drop when packs match.** Run the pack job only for packs that are missing.
- **Reserve instances early** (section d), so a dungeon door can prepare.
- **Hold ground.** Keep `HELD_FOR`'s borrowed ground; make it the normal case, not the fallback.

Cost: no protocol bump; changes on the server (a watcher's `Hello`) and the client (a second `Welcome`). The G2 parts that help are exactly the
ones G2 made: `session.rs` is a pure state machine whose `Act` results `WorldClient::apply` carries
out, and typed link events (vox-f44.2) let a prepared link's `Connected` and `Closed` drive it.
`crossing.rs` holds every server-side decision in one file, and `send_on` is the one emitter of
`Travel`.

### Step 2: one connection through a gateway

[gateway.md](gateway.md) holds each player's one socket in `vox-host`. A crossing is a swap of
slots: the old world decides, the gateway presents the ticket to the new one, the client is told
with `Slot`. No reconnect at all, and it works across hosts. It needs the envelope (`Slot`, `In`,
`Close`), a `Hello` flag, and the arriving world reading `Ticket.motion` (which it does not yet,
`auth.rs:150-153`). It is the end state ADR 0005 chose. Step 1 does not wait for it, and its work
(promoting a socket, holding a scene) is the same work the gateway needs on the client.

### Step 3: a shared far field

You see the other side before you cross. Two cases:

- **Continuous space** (tile edges, the fall): the far field already crosses the seam, because the
  generator is a function of the map (ADR 0008 decision 6, `planet-edges.md`). Nothing new but the
  vertical edge: draw the landing tile's far tiles from orbit's descent, not only the map.
- **A doorway** to another world: the echo stays a picture through the door, from the prepared
  watcher. It is never merged into your scene, because the two worlds have different skies,
  weather and clocks.

Cost: the far field's memory is already shared per planet (the 256 MB cache in `vox-host`). More
than one far scene in memory at once is the cost to measure.

## f. Security and limits

- **Tickets** stay as they are: one world, once, for 60 s (`auth.rs:29`), signed by the directory.
  The day-long token goes only to the host you started on.
- **Addresses.** A level or script gives an address; the directory decides what it resolves to. It
  answers "no world of this directory" for anything it does not list (`game.rs:1569-1600`). Neighbour
  links are never made from a doorway on another host (ADR 0005). Portal urls are capped
  (`DOOR_URL_MAX` 512, `DOOR_URLS_MAX` 64, `consts.rs:14-15`).
- **Instance spam.** A per-account quota and a host cap next to the party quota; reservation counts
  against them, so walking past a door ten times does not make ten copies. A reservation that is
  not used expires.
- **Summoned portals.** Rights are checked when you create one and again when anyone uses it; they
  expire; a creator has a small number at once; they cannot lead into someone else's private
  instance. Scripts need the host API's own budgets (`scripting.md`).
- **Prepare cost.** `Prepare` is limited per player per crossing (once in 15 s, `consts.rs:45`) and
  wakes a destination at most every 30 s (ADR 0004 decision 12, as built). Reservation adds a third
  limit rather than bypassing these.
- **Promoting a socket** must run the join's checks again: the ticket's world, nonce and expiry, the
  player cap, the sign-in. A watcher has proved nothing: it is admitted without a name or a ticket
  and counts against `max_watchers` (`join.rs:77`, `join.rs:94-116`), so promotion also moves it
  from a watcher slot to a player slot, and refuses if the player cap is full.
- **Where a client dials** comes from the directory's locator, so a hostile level cannot point it
  at a host of its choice.

## g. Migration

Today's areas on the graph:

| Today | Node | Notes |
| --- | --- | --- |
| Limbo (`limbo@7780`) | hand-built world, shared; a shard if it fills | Respawn is a `Return`-like edge from anywhere |
| `home`, the planet | planet; tiles are nodes by `i,j` | The landing tile `atlas-home-39-154` keeps the alias `home` |
| the yard | a place on tile 39,154 | Not a node |
| the crypt gate | a doorway place on a tile; kind `Instance`, scope party | Template `crypt` |
| the Crypt | template; instances `crypt-<hex>` | Persist `none` |
| the islands, the dark sea | hand-built worlds | Reached from the station's hub |
| orbit | hand-built world; frame `home`; fall edge to the landing tile | Takes `home`'s clock (done, 0.5.6) |

**0.5.x clients.** The wire protocol is 18 (`wire.rs:65`) and older clients are refused. A bump
therefore means every 0.5.x client refuses the world until it updates, so the plan avoids one:

- **Needs no bump:** addresses and locators (the directory resolves, `Travel.url` stays a path),
  instance policy and reservation, `Return`, summoned portals made by the server, orbital drop
  anywhere, and promoting a watcher. `Hello` already exists. A client that promotes a socket,
  talking to an old server, sees the socket close and redials, which the client already does
  (G1). So this is additive and falls back to a redial. Servers deploy first.
- **Would need a bump:** `Welcome` carrying the node's address if we want it then, and the
  gateway's envelope and `Hello` flag (gateway.md, steps 2 and 3). If we do force one, the cost is
  the refusal above: every 0.5.x client stays out until updated.

**Data.** `data/worlds/*/world.ron` gains `address`, `clock` and, for templates, `policy`. Doorways
gain `to` and `kind`, read after `url`. The directory gives atlas tiles and instances URNs when it
lists them.

## h. The first slice: your choice, measurement first

**This is your choice.** Two slices are ready. Both come after one measurement, because the
measurement says whether the second is urgent.

### Bead 0: measure a crossing

Run the witness `portal-return` script (`tools/witness/portal-return.witness`, with
`tools/dev/witness.sh`) and record the time from `Through` to `Ready`. Do it locally and, if
possible, on vox.fail. Log `[world] crossed to <path> in <ms>` from the client's `Travel` to its
`Ready`. Files: `client/mod.rs`, `tools/witness/` (a script change only if the existing one does not
time it). Acceptance: the two numbers reported.

### Recommended: orbital drop anywhere

You asked for it. It reuses the way down (`down_way`, `over_down`, `crossing.rs:359`,
`consts.rs:64-76`), the hold and `cross()`/`Held` (`crossing.rs:103`, `crossing.rs:278`), and the
waking and making of a tile on first visit. It needs no protocol change.

Beads (each haiku-sized; none created yet):

1. **Station console: pick a target tile.** A console in orbit or a map pick sends the chosen tile
   to the world as an existing entity or edit message; no new wire message if one fits. Files: to
   be named when the bead is made, from `crates/vox-world/src/` (the pick) and
   `bins/vox-server/src/world/` (the message). Acceptance: `cargo test -p vox-server` for a test
   that a pick is stored per player and refused when it is off the map.
2. **The server computes the target tile from the pick.** `over_down` today answers with one fixed
   url; it takes the player's pick and builds that tile's path instead, falling back to the landing
   tile when there is no pick. Files: `bins/vox-server/src/world/crossing.rs`, `consts.rs`.
   Acceptance: `cargo test -p vox-server crossing` with a test of a pick and a test of no pick.
3. **An hourly limit on newly made tiles per account.** Count tiles a pick makes for the first
   time; refuse past the limit with a plain reason. Files: `bins/vox-directory/src/game.rs` (beside
   `INSTANCES_PER_HOUR`) and its test. Acceptance: `cargo test -p vox-directory` for a test that the
   limit refuses and that visiting a tile already made is free.
4. **An ocean pick lands on the nearest land.** The server steps from the pick to the nearest land
   tile with the planet's map. Files: `bins/vox-server/src/world/crossing.rs` and the planet map
   call in `vox-core::planet`. Acceptance: `cargo test -p vox-server crossing` with an ocean pick.
5. **Settlements' skip list is unaffected.** A tile with stored edits keeps its ground and its
   settlements are not stamped (`planet-settlements.md`); a test shows a dropped-on tile follows the
   same rule. Files: a test only, in the settlements' own module. Acceptance: `cargo test -p
   vox-core planet` for that test.
6. **Review** (sonnet), then the gate.

It does not do: a new socket or a protocol change; instance policy; addresses; a gateway.

### Slice 2: socket promotion (slice 1 if the measurement shows seconds per crossing)

One socket across a crossing: the prepared watcher is promoted to a player. It improves every kind
of crossing at once and is the first half of the gateway's client work. Beads:

1. **vox-f44.2, typed `LinkEvent`.** Files: `client/link.rs`, `client/web_link.rs`,
   `client/receive.rs`, `client/mod.rs`. Acceptance: `cargo test -p vox-world --lib client::` and
   `cargo check -p vox-client --target wasm32-unknown-unknown`.
2. **Client: no scene drop when packs are held.** Files: `client/mod.rs` (the `travelled` step,
   `:1341-1349`), `packs.rs`. Acceptance: a test that a `Travel` whose packs are all in the store
   keeps the prepared world; `cargo test -p vox-world --lib client::`.
3. **Server: the watcher's read loop accepts a `Hello`.** `watch_connection` ends at the first
   Binary message and sends `Leave`; it must hand a `Hello` with a ticket to the admit path
   instead. Files: `bins/vox-server/src/connection.rs`. Acceptance: `cargo test -p vox-server` for
   a test that a `Hello` on a watcher socket reaches admit and that other messages still end it.
4. **Server: move the watcher's slot to a player's.** Admit checks the ticket's world, nonce and
   expiry and the player cap, then frees the `max_watchers` slot. A bad, used or foreign ticket
   leaves a watcher. Files: `bins/vox-server/src/world/join.rs`, `message.rs`. Acceptance:
   `cargo test -p vox-server` for a good ticket joins and a bad, used or foreign one does not.
5. **Client: send `Hello` on the prepared link and take a second `Welcome` on one socket.** If the
   link for that url is connected and welcomed, send `Hello` on it; otherwise dial as today (an old
   server closes the socket and the client redials). Files: `client/mod.rs`, `client/receive.rs`.
   Acceptance: a client test for both paths and the wasm `cargo check` above.
6. **Measure again** with bead 0's log and report both numbers.
7. **Review** (sonnet), then the gate.

**Neither slice does:** a gateway or an envelope; any change to the ticket format; addresses or
locators; instance policy, reservation or the dungeon door; the shared far field; crossings to
another host (those keep the redial until a gateway exists).

## i. Open questions for you

1. **The second slice: an instanced personal space?** *Recommended:* yes, after drop anywhere: one
   per account, owner-only editing, stored like an atlas tile, with a size limit and a reaping rule
   for accounts gone a long time. Cost `forever` persistence first: the many small databases in R2
   are not measured.
2. **Drop anywhere: how free is the pick?** *Recommended:* you pick a tile from a station console;
   the server checks it is on the map; there is an hourly limit on tiles you make for the first
   time; if you pick ocean you land on the nearest land; you arrive high up as now.
3. **Summoned portals: who may make them?** *Recommended:* scripts and items an owner grants first;
   players only to places they own or to their party's instance, timed at five minutes, one at a time.
4. **Should a deploy end a raid?** Today it does, because `run` persistence is not built.
   *Recommended:* build `run` (save on shutdown, resume within fifteen minutes) before any long
   dungeon is made; until then keep the answer as it is.
