# Design: players, edits and weather across a planet tile's edge

- **Status:** built (0.5.0)
- **Bead:** vox-5b3.12
- **Finishes:** the part of [ADR 0005](../decisions/0005-traversing-servers.md) step 2 that the
  planet's first release left out (`vox-7jh.2`): poses, voice and weather across the edge, and edits
  past the 32 m margin ([ADR 0008](../decisions/0008-the-planet-and-limbo.md) decisions 7 and 8)
- **Builds on:** [planet.md](planet.md) (seeing across edges, weather, *Not yet* notes),
  [gateway.md](gateway.md) (what a player's own world gathers and passes on),
  [world-network.md](world-network.md) (the atlas), `bins/vox-server/src/neighbours.rs` (the link)

## What is missing

Standing at the edge of a planet tile today, you see the next tile's ground and the builds within
32 m of the line (planet.md, *Layer B*). You do not see or hear the people on the other side, you
do not see builds farther than 32 m, and the rain on the other side may not match yours. The notes
say so: "Not yet: players across the edge, edits farther than 32 m" (planet.md:229), "Not built: over
the link, neighbours swapping edge columns" (planet.md:288), and "no shared cache in `vox-host` yet"
(planet.md:203). ADR 0005 promised all of it in step 2 (`0005-traversing-servers.md:64-66`). ADR
0008 decision 7 left players out of the first build (`0008-the-planet-and-limbo.md:85`).

This document settles how each one crosses the edge, what it costs, and in what order to build it.

## Decisions

| Question | Decision |
| --- | --- |
| Where do players cross the edge | Over the existing neighbour link, as **ghosts**: the sender exports the poses and voice of its players who are near the edge; the receiver shows them to its own players. Your own world is still the only stream you get (gateway.md, first draft, "What goes where"). |
| What a ghost is | A remote player on the receiver, with no rights, no edit order, no place in the player count and no vote in whether the world stays awake. It is never exported again. |
| How far from the edge | Poses: 128 m (the desktop's full-detail draw distance, chunk-streaming.md:28). Voice: the world's voice radius (16 m by default, `bins/vox-server/src/lib.rs:300`). |
| Wake a neighbour for ghosts | No. A stopped neighbour has no players to show. The link comes up when it runs (`bins/vox-host/src/lib.rs:650-657`). |
| Edits past 32 m | Pulled **on demand by view**: the receiver tells its neighbour which chunk rectangle its viewers want; the neighbour sends the edited chunks in it and keeps sending changes. The 32 m margin stays as the part always sent. |
| Weather | **Keep the formula as the one planet sky.** Add an exchange of the tiles' edge air columns over the link. Do not build the global simulation yet. |
| Protocols | Link protocol 2 → 3 (`LINK_PROTOCOL`, between servers only). The client's one new server message (`Elsewhere`, below) is **appended** to wire protocol 18, which the witness already made (`ToClient::Ghost`, `wire.rs:471`; docs/design/witness.md section 7). This note does not bump `PROTOCOL`. |
| Security | Nothing new is trusted: every ghost, voice packet and want is checked on arrival against the tile the link proved. |

## Decisions taken for 0.5.0

The owner took this note's own proposal for each of the seven open questions it ended with. One line each:

1. **Reach.** One export reach of 128 m for poses and ghosts' fan-out; the viewer's own draw distance is not used.
2. **Corners.** No diagonal links: four links a tile; a corner hides the players in the diagonal tile.
3. **Waking.** Ghosts do not wake a neighbour; ADR 0004's Prepare is the only thing that wakes one.
4. **Far tiles and edits.** Far tiles do not show a neighbour's edits; they stay generated, and edits show inside full-detail range only.
5. **Weather.** Option B (the edge-column exchange, every 2 s) is built, because cloud water and rain never cross under A; the global simulation is not built and stays under *The global simulation: conditions to start*.
6. **Cost of waking and keeping tiles.** No change: no waking and four links; bead E0a measures an idle tile's memory and E0c records it.
7. **Names.** A ghost shows its name as a local player does; watchers get none, as for anyone.

What checking this note against the code added (each is a consequence of the decisions, not a new question):

- **Wire.** `Elsewhere` is appended to protocol 18 after the witness's `Ghost` (`wire.rs:471`); `PROTOCOL` stays 18. `LINK_PROTOCOL` goes 2 → 3 (`neighbour.rs:26`); it is the servers' link, not the clients' protocol.
- **Export once per world tick** (100 ms, `lib.rs:656`), not per 50 ms link step: 10 `Ghosts` a second at most.
- **A witness is never exported** as a ghost (witness.md section 4 draws it on its own tile only).
- **"Ghost" here is a remote player.** The witness's `ToClient::Ghost`, `Other::ghost` and `GhostLook` are a different thing. New code says `Ghosts` (link), `Book` (server) and `Elsewhere` (client); never reuse the witness's names.
- **One shared edge.** Ghosts, wants and air from a neighbour that lies across two edges of this tile (a planet two tiles across) are refused; borders still work there as now.
- **The far-tile cache is already built** (see its section); bead E6 is only the sky.
- **Watchers** are sent every ghost, with no name, as `broadcast` does for `Joined` (`world.rs:1534-1541`).
- **A stalled player's ghost goes after 2 s without a pose** and comes back with its intro when poses resume. A live client sends a pose 30 times a second, standing still or not.

## How the link works today

Read these before changing anything:

- A link is one WebSocket per neighbouring pair. The world whose id sorts lower dials; the other
  answers on `/link` (`neighbours.rs:1-12`). Both ends prove the world secret with a keyed hash
  (`crates/vox-core/src/neighbour.rs:104-118`). The secret never crosses.
- After the proof only `Ping` and `Border` are spoken. The listener ends the link on anything else
  (`neighbours.rs:470-471`), and so does the dialler (`neighbours.rs:568`).
- A `Border` is a list of edited chunks in map chunk coordinates, at most 64 chunks and 4 MiB
  (`neighbour.rs:33-35`, `72-88`). `split_border` cuts a long list into messages that fit
  (`neighbours.rs:96-117`). Each neighbour's outbox holds at most 256 messages and 16 MiB, oldest
  dropped first (`neighbours.rs:49-51`, `224-242`). A neighbour may send at most 16 MiB in 10 s
  (`neighbours.rs:60-62`, `81-95`).
- The link task polls every 50 ms (`STEP`, `neighbours.rs:46`), and **sends every queued border
  before it reads or pings** (`neighbours.rs:443-449`). A deep border queue therefore delays
  everything behind it. Poses and voice must not wait in that queue.
- The world marks a margin chunk dirty when it changes (`mark_dirty`, `world.rs:2320-2325`), sends
  the dirty ones each tick (`send_border_edits`, `world.rs:2366-2372`), and sends the whole margin
  on link-up (`link_up`, `world.rs:2387-2399`). The receiver takes a chunk only if it lies in the
  sender's margin facing it and just outside its own bounds (`border_in`, `world.rs:2405-2487`),
  keeps at most 8,192 (`world.rs:354`), and re-sends it to views that held the chunk.
- With no link, a neighbour's margin is read read-only from its database, at most once a minute
  (`read_offline`, `world.rs:2495`, `OFFLINE_EVERY` `world.rs:351`).
- A link is only accepted by a **running** world. Waking neighbours would chain across the atlas
  (`bins/vox-host/src/lib.rs:650-657`).
- A world is kept awake by real players and watchers only (`stop_if_done`,
  `bins/vox-host/src/lib.rs:331`).

## Players across the edge

### What the sender exports

Every world tick (100 ms, `bins/vox-server/src/lib.rs:656`), a tile builds one `Ghosts` message per linked neighbour. It holds the
players in its `players` map whose last checked position (`p.at`, `world.rs:5522`) is within 128 m
of the shared edge. Ghosts it holds for other tiles are never exported, so nothing can loop. **A witness is never exported** (`Player::witness`, `lib.rs:761`): it is drawn as a faint ghost on its own tile only (witness.md section 4), and exporting it as a plain player would show it across the edge as a body.

```text
Hail::Ghosts(Ghosts) / Answer::Ghosts(Ghosts)
Ghosts { from: [i32; 2], players: Vec<GhostPose>, gone: Vec<u32> }
GhostPose { id: u32, account: Option<u64>, at: [f32; 3], blob: Vec<u8>, intro: Option<Intro> }
Intro { name: String, avatar: Vec<u8> }
```

- `id` is the sender's own player id (`conn as u32`, `world.rs:1818`).
- `at` is where the sender's move checks put the player, in the sender's frame. The pose `blob` is
  the client's own format (a `Placed` with its position inside) and the server does not read it
  (`wire.rs:9-10`, `crates/vox-world/src/client/receive.rs:687-688`).
- `intro` goes with a player's first pose in reach, and again for every ghost when a link comes up.
  `gone` lists ids that left reach, left the world or crossed.
- Only the **latest** pose of each player is sent, and only if it changed since the last export. If the link is slow, older poses are replaced,
  not queued. A separate one-slot lane per neighbour holds the pending `Ghosts`, so the border
  queue cannot delay it (the loop at `neighbours.rs:443` sends this lane first, then borders, at
  most a few per step).

### What the receiver does

The receiver keeps a `ghosts` map beside `players`, keyed by (neighbour, remote id), apart from
anything that counts players.

1. **Check.** The sender must be the tile across one of this tile's open edges, the same test
   `border_in` makes (`world.rs:2410-2415`). `at` must be finite and within 128 m (plus a slack of
   one chunk) of the edge it faces. At most 64 ghosts per neighbour; a bigger message is refused. A
   pose blob over **`GHOST_POSE_BLOB`, 1 KiB** (a new limit) is dropped. `MAX_POSE_BLOB` (32 KiB,
   `lib.rs:104`) is too loose here: 64 ghosts of 32 KiB is 2 MiB, and a real pose is under 250 bytes
   (`crates/vox-world/src/proto.rs:330`). The `Ghosts` cap below follows from this limit. A neighbour that sends more than
   its pose and voice budget is dropped like an over-budget border (`neighbours.rs:81-95`).
2. **Name it.** A ghost gets a local id from a range no `conn as u32` reaches: from `0x8000_0000` up
   to `u32::MAX - 16`, which stays clear of the reserved ids (`u32::MAX` for a watcher and
   `u32::MAX - 1` to `u32::MAX - 4` for fire, circuits, reactions and scripts, `wire.rs:58-70`).
   Check the connection counter before building. A ghost is not in `players`, so a script cannot
   name it, move it or hurt it. The sender's `account` stays on the link: the
   clients never see it. If the same account then joins this tile for real, the ghost is dropped at
   once, so a crossing does not show a player twice.
3. **Show it.** For each real player within 128 m of the ghost (in this tile's frame), send
   `Joined` once, then `Elsewhere { player, offset }` once, then each new pose as an ordinary
   `ToClient::Pose` with the ghost's local id. `Left` goes when the ghost leaves that player's
   reach, the link drops, or no update has come for 2 s. Watchers are told no name, as for
   anyone (`world.rs:1534-1541`).
4. **Never act on it.** A ghost has no `Player` row: it cannot edit, is not in the edit order, is
   not in `max_players`, the status page, the presence report to the directory, or the idle check.

### Frames: why a new message

The pose blob has the player's position in the **sender's** frame, and the server cannot rewrite it.
The receiver's frame differs by whole tiles: `(from.at - to.at) × TILE` blocks in x and z
(`TILE` = 1,024, `terrain.rs:18`), wrapped on the planet's circumference as `wrap` does for chunk
keys (`world.rs:494-497`). So:

```text
ToClient::Elsewhere { player: u32, offset: [i32; 3] }   // protocol 18
```

The client adds `offset` to the position it reads from that player's blob (and keeps it for voice). `offset` is in
**blocks**, but the blob's position is in **metres** (`Placed.at` is `body.pos * block_size`,
`crates/vox-world/src/client/avatar.rs:69`), so the client multiplies `offset` by its block size (`BLOCK_M`, 0.25)
when it stores the pose. The server's own `Pose { at }` is in blocks (`world.rs:5458`).
The alternative, decoding and rewriting `Placed` on the server, would tie the server to the client's
pose format. It is rejected.

### Voice

Voice is lossy by nature. A speaker's packet is 20 ms of ADPCM, 160 bytes (`wire.rs:220-222`), so
one speaker is 50 packets and about 8 KB a second before headers (a header is a few bytes; not
measured).

- The sender exports `Voice { id, at, packet }` for a nearby-channel packet (`VOICE_NEARBY`) from a
  player within the voice radius of the edge. It does not export party-channel packets: a party
  speaks in its raid instance, which is not a planet tile.
- The receiver puts the ghost's position (`at` plus the frame offset) through the same
  `voice_audience` as a local speaker (`world.rs:8220`), then sends `ToClient::Voice` with the ghost's
  local id. The audience is real players only; ghosts hear nothing.
- Each ghost speaker has the same rate limit as a player (60 a second, burst 100, `lib.rs:109-110`)
  and a packet that is not `valid()` is dropped (`wire.rs:247-255`).
- Voice goes in its own bounded lane (about 2 s of packets per neighbour). When the lane is full the
  **oldest packet is dropped**. Speech is never worth waiting for, as for local players
  (`world.rs:5563-5564`).
- You hear someone across the edge only inside the voice radius, so most of the ghosts that you see
  are silent. That is the same as on one side.

### Rates, interest and cost

| What | Rate | Cost (a formula; blob sizes are **not measured**, see bead E0) |
| --- | --- | --- |
| `Ghosts` over a link | one per world tick (100 ms, 10 a second), latest pose per player | ghosts × 10 × (blob + about 16 B) a second |
| Ghost fan-out to your players | the same, only to players within 128 m of the ghost | viewers × ghosts × 10 messages a second |
| Voice over a link | 50 packets a second per speaker | speakers × 8 KB a second |
| Intro (name, avatar) | on first sight and on link-up | once per ghost |

A client sends poses at 30 Hz (`crates/vox-world/src/proto.rs:23`; the server's comment says about
20, `lib.rs:105`) and the server allows 60 a second (`lib.rs:106`). At most 10 a second cross a
link, a third of what a viewer gets from the player's own tile; the client's pose stream
smooths the gaps (it draws others 100 ms behind: `apply_others`, `crates/vox-world/src/client/avatar.rs:76-112`). Today the server sends **every**
pose to **every** player (`world.rs:5522-5526`). The ghost's 128 m filter is new, and cheap: 64
ghosts × 100 players is 6,400 distance checks every 100 ms.

Time added by the hop: a pose waits up to one world tick (100 ms) for the sender to export it and up to
one `STEP` (50 ms) for the link task; the receiver forwards it as the message arrives. Both ends are on one host (`link_base`, ADR 0005's *As built* note), so the network adds
a loopback WebSocket. That is measured by bead E0a; gateway.md's figure for a different host in a region is
1 to 5 ms (gateway.md, first draft, "What a hop costs").

### Corners

A tile exports to the tiles across its four edges, and a corner player goes to two of them, as a
corner chunk does (planet.md:223). A player in the diagonal tile is not seen. Decided: no diagonal links (see *Decisions taken for 0.5.0*).

### Crossings

When you cross an edge the sender's `gone` and the receiver's real `Joined` arrive close together.
The receiver drops the ghost by account on join (step 2 above), so there is no duplicate. The
crossing itself is ADR 0004's, unchanged.

## Edits anywhere in a neighbour's view

### The problem

A viewer's full-detail radius can reach 64 chunks (512 m, `wire.rs:207`), and a chunk is 32 blocks, 8
m (`crates/vox-core/src/world.rs:8`). The margin carries the 4 chunks next to the line. Past it you see generated
ground even where someone built (ADR 0008:82-86). Sending every edited chunk within 512 m of an edge
all the time is too much for the many tiles nobody is looking at.

### On demand by view

The receiver already knows what its viewers want past its bounds: `Interest::wanted_outside`
(`bins/vox-server/src/interest.rs:177`, used by `stream_borrowed`, `world.rs:3565`). Add a message that
turns it into one rectangle per neighbour.

```text
Hail::Want(Want) / Answer::Want(Want)
Want { from: [i32; 2], rect: Option<[[i32; 2]; 2]> }   // x, z chunk range, map chunk coordinates
```

1. **Receiver:** once a second at most, and only when it changed, take the union of the chunks its
   viewers want that lie in the neighbour's tile (each view's square, its centre and `Interest::radius()`,
   cut to the neighbour's tile: a closed form, bead E4a, no walk over the view's chunks) and send their bounding rectangle, rounded outward
   to 8 chunks so a walking player does not send a new one every step. `None` clears it. The
   rectangle is **clamped to the neighbour's own tile, at most 32 × 32 chunks**. A view is wider than
   that (up to 129 chunks across, `MAX_VIEW_RADIUS` 64, `wire.rs:207`), so the tile is the real limit,
   not the view. When several viewers want different corners, the bounding rectangle simply grows to
   the whole tile; the cost is still only the edited chunks in it. Edits in a tile two away are not
   covered: a view that reaches past the neighbour sees generated ground there, as today.
2. **Sender:** keep the latest `Want` for each neighbour. When it arrives, send the edited chunks in
   it (the saved ones from the `chunks` table by a parameterised range query like `margin_rows`,
   `world.rs:2375-2385`, plus the dirty ones not yet saved, as `link_up` does), by `split_border`.
   After that, any chunk it edits that lies in the margin **or** the rectangle goes to that
   neighbour with the next tick's borders, as margin chunks do now (`world.rs:2366-2372`). With no
   `Want`, only the margin is sent, as today.
3. **Receiver checks.** `border_in` accepts a chunk if it is in the sender's facing margin **or** in
   the rectangle this tile last asked of it. The checks that keep a neighbour from speaking for
   the diagonal tile (`world.rs:2436-2442`) stay, and for a rectangle chunk they ask for both axes (`own` on x
   and z, not on one). The window of 4 chunks beyond this tile's bounds that `border_in` allows today (`near`,
   `world.rs:2437`: keys -20..=19) is widened to the rectangle for a chunk inside it. The version check that
   skips a chunk already held (`world.rs:2450`) stays.
4. **Forget.** When the rectangle shrinks or clears, the receiver drops its copies outside the new
   rectangle and the margin from `neighbour_chunks` and `borrowed`, then resends generated ground to
   the views that held them. Memory follows what is in view, not the 8,192 cap
   (`world.rs:354`).
5. **A stopped neighbour.** `read_offline` reads the margin now. It takes the same rectangle,
   from the database, read-only and parameterised, at most once a minute as now.

The margin stays because it costs almost nothing and because a stopped neighbour's builds must show
without any message.

### Cost

An edited chunk is one border chunk: its data plus 32 bytes (`CHUNK_OVERHEAD`, `neighbours.rs:56`).
A rectangle holds only the **edited** chunks in it, so the cost is the edits, not the area. The
existing caps stand: 64 chunks and 4 MiB a message, 256 messages and 16 MiB queued, 16 MiB in 10 s
accepted. A `Want` is one small message, at most once a second a neighbour. The size of an edited
chunk is not measured here; bead E0a measures it.

### Edits across the line

Seeing is this section. **Making** an edit past the line is `vox-7jh.3` (one owner per cell, forwarded
by your own world, gateway.md, first draft, "What goes where"). Today it is refused with `Why::Outside` (`crates/vox-core/src/world.rs:466`, planet.md
*As built (vox-pln.5)*). When the owner accepts it, the chunk is dirty in the owner and goes out
by the paths above; your own world gets it back as a border. Nothing here changes for that bead.

### Not in this design

The far tiles stay generated, so an edit shows only inside the rectangle's full-detail range, as ADR
0008 decision 7 says (`0008-the-planet-and-limbo.md:84-85`). Rebuilding far tiles with a neighbour's
edits needs the far grid and the 30 s rebuild rule (planet.md:199-203) to be thought through again.
Decided: no (see *Decisions taken for 0.5.0*).

## Weather

### Where the seam is

The formula is already **one planet sky**. Every tile, the client and the orbit view build the same
`Formula` from the same seed and parameters, and read the same planet time (`sky.rs:1-17`). It uses
integers and exact float operations only, so the same inputs give the same bits on every machine
and in wasm (`sky.rs:9-14`). A tile's edge column reads the sky at its own map column, and the next
tile's edge column reads the next one, so the **targets** are continuous across the line.

What is not shared is the simulation. Each tile steps its own air toward those targets. At an open
edge, air that comes from beyond the grid is the planet's air at the nearest edge column, with no
cloud water and no rain (`weather.rs:774-790`: `out[5]` and `out[6]`, cloud water and rain, are set to 0), and the pressure
solve treats the edges as walls (`weather.rs:876-883`). So cloud and rain that the neighbour's air is
carrying stop at the line. The wind, the temperature and the rain you see near an edge can differ
from the other side's by what each simulation has done since the last keyframe.

### Options

| | Option | Verdict |
| --- | --- | --- |
| A | Leave it: the formula's continuity bounds the seam | Today. The seam is small at the targets, but cloud water and rain never cross. |
| B | **Swap edge columns over the link**; use the neighbour's real column as the inflow when it is fresh, else the formula's | **Chosen.** ADR 0005 step 2 says "weather cells along the edge, every step" (`0005-traversing-servers.md:66`); this is it, at a lower rate. |
| C | A global simulation in `vox-host`, replacing the formula | Deferred, with its conditions below. |

### Option B: the exchange

- **What goes.** The columns along the shared edge: 32 columns, 10 levels, the seven fields the open
  edge sets (`u`, `v`, `w`, temperature, humidity, cloud water, rain: `weather.rs:781-790`). At 4
  bytes each that is 32 × 10 × 7 × 4 = **8,960 bytes** an exchange for the default grid
  (weather.rs:3). Both tiles' grids must have the same size and cell, or no exchange is made and
  the formula's air is used, as today.
- **How often.** Every 2 s (four steps of `WEATHER_STEP`, `lib.rs:1104`): 4,480 bytes a second an
  edge, about 17.9 KB a second for a tile with four linked neighbours. Air moves at most 30 m/s
  (`sky.rs:174`), about four cells in a second, so a 2 s old column is a rough but safe inflow;
  tune after a trial.
- **How it is used.** `Weather` gets a per-side `inflow: Option<Strip>` with an age. Where the
  backtrace leaves the grid (`weather.rs:774-790`) it takes the strip's value at the same height
  if the strip is no older than 10 s, and otherwise today's formula value. Outflow stays free.
  The wall pressure solve is not changed (a known limit: no mass flux is balanced across the
  line).
- **Carried by.** A new `Hail::Air` / `Answer::Air` on a lane of its own, latest value only. It is
  small and has its own size cap.
- **Check.** A strip is untrusted input. It is refused whole if any value is not finite, if its grid
  size or cell does not match, or if it is older than 10 s. Each field of an accepted strip is
  clamped to the ranges the weather keeps (the pattern of `Climate::sane`, `weather.rs:116-131`:
  non-finite values replaced, the rest clamped; wind to `WIND_MAX`, 30 m/s, `sky.rs:174`). Bead E5a
  reads the grid's own limits for the rest. Without this, one bad value would be carried inward by
  the backtrace and enter the pressure solve, and so spoil the whole grid, not just the edge.
- **The client.** A keyframe carries the whole grid, every 15 s (`KEYFRAME_EVERY`, `lib.rs:1105`), so
  the client's state follows the server's. Between keyframes the client steps with the formula's
  open edges (`receive.rs:699-710`), so its edge columns can drift from the server's for up to
  15 s. That is accepted; it is not worth sending strips to clients.
- **A neighbour that is not running** has no link: the formula's air is the inflow, as today. The
  tile does not wake it.
- **Snow and wetness** are not part of the exchange.

### One planet sky in `vox-host`

Checked against the code: the one-entry cache in `biome.rs` (`planet_for`, `crates/vox-core/src/biome.rs:461`)
belongs to the client and the orbit view. A server tile does not use it. Each tile's weather asks `planet_sky`
(`world.rs:7836`), which makes a fresh `Formula { planet }` on every call, and a `Formula` is only the
`Arc<Planet>` that the tiles of one atlas already share (`Tile::of_planet`, `crates/vox-core/src/terrain.rs:53`).
So the host rebuilds nothing today, and sharing one sky gains almost nothing now. The change stays small and in
the plan because a later global simulation (below) needs one place to live: the host makes one
`Arc<dyn PlanetWeather>` for each planet atlas when it starts (next to its far-tile cache,
`bins/vox-host/src/lib.rs:489-495`), puts it in the atlas's base `Config` in a new field `sky`, and `planet_sky`
returns it when it is set. Nothing about the sky's values changes, so the golden hashes stay (`planet.md`, *As
built (vox-pln.3)*). Bead E6. Nothing depends on it.

### One far-tile cache in `vox-host`

Already built; nothing to do. `FarCache::host()` (`bins/vox-server/src/far.rs:316`, 256 MB, `MAX_REMOTE_BYTES`
`far.rs:53`) is made once in `Host::start` (`bins/vox-host/src/lib.rs:489-495`) and set in each atlas's
`Config::far_cache`. Its key is `CacheKey` (`far.rs:174-190`: the planet's seed, version, size and identity, and
the tile's key in the planet's frame), and only tiles with no stored edit under them are cached. The test
`tiles_share_one_far_cache` (`bins/vox-host/src/lib.rs:836`) holds it, and planet.md describes it. This note
proposed it before it was built.

### Determinism

- **The sky** is deterministic: the same planet file gives the same answer on any host. Hosts on
  different machines need only the same `planet.ron`, seed and version, and clocks within a few
  seconds: a system's life is `system_days` days (`sky.rs:221`), so a skew of seconds moves nothing
  you can see. Time is read from the wall clock by each tile when it attaches its forcing
  (`world.rs:7808-7818`, planet.md *The clock*).
- **The edge exchange is not deterministic and need not be.** It is a boundary value: it depends on
  when each tile stepped. Each tile's own state is whatever it computed from its inputs. Nothing
  needs the two tiles to agree bit for bit.
- Golden hashes (`planet::golden`) and the wasm check (`tools/dev/wasm_golden.sh`) do not change.

### The global simulation: conditions to start

It stays in planet.md's *Later* (planet.md:339-348). Do not build it until these are decided:

1. **The trait.** `PlanetWeather::sky(x, z, t)` answers any `t`. A simulation answers only for
   now, but the catch-up walks a week back (`weather.rs:623`, planet.md *Catching up*) and the client
   reads the sky at its keyframe's time. The simulation would have to keep a history of coarse
   keyframes, or the trait would gain a horizon and a fallback to the formula for older times.
2. **An owner.** One host process steps it, saves it and sends it to tiles. Two hosts would need one
   of them to own it.
3. **A gain.** The formula has no feedback (rain does not dry the air). That is the only thing a
   simulation adds. If the exchange above is good enough, there is nothing to buy.

## Security

- **Who may speak.** Only a link that proved the world secret carries `Ghosts`, `Voice`, `Want` or
  `Air`; the proof is `neighbour::proof` (`neighbour.rs:104-118`). Links are only made to worlds on the
  same host, never to an address named by a doorway on another host (`neighbours.rs:11-12`).
- **No channel binding.** The handshake has none (ADR 0005's *As built* note,
  `0005-traversing-servers.md:71-75`). That does not matter on one host. Before any link crosses a
  network, it needs TLS or a session key from the handshake, as gateway.md says. These messages
  carry names and speech, so they raise the stakes. The rule stands: **no ghost or voice is sent over
  a link that leaves the host until that exists.**
- **Message caps.** The link refuses a long message by its tag before decoding it, and anything over
  1 KiB before the proof (`neighbour.rs:145-200`, `neighbours.rs:396` and `536`). The new messages get their own
  tags and caps: `Ghosts` 72 KiB (64 ghosts × (`GHOST_POSE_BLOB` 1 KiB + about 32 B of header and
  intro), rounded up; it follows from the per-ghost blob cap, not the other way round), `Voice` 1 KiB, `Want` 1 KiB, `Air` 16 KiB (the strip's 8,960 bytes
  plus its header). These are proposals; bead E0c sets them from the measurements.
- **Everything is checked as if it came from a stranger.** A neighbour holding the secret is trusted
  as a world, not as a source of truth: ids, counts, `at`, sizes, rectangles and strips are all
  checked on arrival (the lists above). A `Hello`'s name is cut to 32 characters with control characters removed (`clean`, `bins/vox-server/src/connection.rs:22-24`, used
at `connection.rs:193`), and its avatar has no cap of its own beyond the 64 KiB frame (`MAX_MESSAGE`). A ghost's `Intro` is held to the same
name rule and to a new cap, **`GHOST_AVATAR`, 1 KiB** (a real avatar is a short `proto::Hello`: a model path, a name and two
numbers, `crates/vox-world/src/proto.rs:54-62`). Decoding errors are answers, never
  panics.
- **What a bad neighbour can do.** It can show ghosts that are not there, within its own tile's
  reach and the receiver's caps; make noise; and send a wrong air strip. A strip with a bad value
  (not finite, or out of range) is refused or clamped on arrival (the *Check* above), so a wrong
  one is at worst a plausible wrong inflow, read for at most 10 s at the edge. It cannot edit, hold a place in the edit order, claim rights,
  keep the receiver awake, or fill its memory: ghosts are capped at 64 a neighbour and 1 KiB of pose
  each, and rectangles at 32 × 32 chunks.
- **Privacy.** A ghost's name reaches players as a local player's does, and watchers get none
  (`world.rs:1534-1541`). The account id never leaves the link.
- **Budgets.** Poses, voice, wants and air are counted per neighbour like borders, in their own
  window, and a neighbour past its budget is dropped with one log line a window.

## Tests

Each test below is part of a bead (see *Beads*). Existing tests to follow: `mod border_tests` in `world.rs`
(from line 6488: a planet tile with no sockets, `tile_world()`), the link tests in `neighbours.rs` (from line 692) and
`bins/vox-server/tests/neighbours.rs` (two linked tiles), and `bins/vox-server/tests/edge.rs` (two linked planet
tiles and real clients: `tile_at`, `join_east`, `until_msgs`, from line 298).

| Test | Bead | Where | Asserts |
| --- | --- | --- | --- |
| `link_messages_roundtrip_and_caps` | E1a | `crates/vox-core/src/neighbour.rs` | each new message encodes, decodes, is refused over its cap and by a wrong tag, and a garbled one is an error |
| `lanes_are_latest_wins`, `poses_do_not_wait_behind_borders` | E1b | `bins/vox-server/src/neighbours.rs` | a newer `Ghosts` replaces the pending one; the voice lane drops its oldest when full; with the border queue full the lanes still go out first, and at most 4 borders a step follow |
| `ghosts_cross_the_link_both_ways` | E1c | `bins/vox-server/tests/neighbours.rs` | a `Ghosts` sent by either end is counted by the other |
| `offsets_across_the_wrap`, `ghosts_from_a_stranger_are_refused`, `a_ghost_is_dropped_by_silence_link_and_account` | E2b | `bins/vox-server/src/ghosts.rs` | the offset is `(A.at - B.at) × TILE`, also across the wrap; wrong tile, `at` off the edge, NaN, too many, oversize blob, an id outside the sender's range: refused; a ghost goes on 2 s of silence, link-down, `gone`, and the same account |
| `the_export_sends_who_is_near_and_who_left` | E2c | `bins/vox-server/src/ghosts.rs` | players within reach, intro once, only changed poses, `gone` on leaving reach, a witness never |
| `a_player_sees_a_player_across_the_edge`, `a_ghost_is_not_a_player`, `a_witness_is_not_a_ghost`, `a_ghost_is_dropped_on_link_down_and_on_leaving_reach` | E2f | `bins/vox-server/tests/ghosts.rs` | `Joined`, `Elsewhere`, then poses, across a wrap too; not counted in status, `max_players` or presence, keeps no world awake; a witness is not shown; `Left` on link-down and when the sender's player walks away |
| `a_pose_with_an_elsewhere_offset_is_placed_at_at_plus_offset` | E2a | `crates/vox-world/src/client/receive.rs` | the stored pose position is `at + offset × block size` |
| `voice_crosses_the_edge` | E3 | `bins/vox-server/tests/ghosts.rs` | a nearby packet within the voice radius reaches a real player on the other side, nothing beyond it, no party packets |
| `outside_box_is_the_views_square_cut_to_a_region` | E4a | `bins/vox-server/src/interest.rs` | the view's square cut to a neighbour's tile |
| `want_rectangles` | E4b | `bins/vox-server/src/wants.rs` | rounded outward to 8, clamped to the neighbour's tile (at most 32 × 32 chunks), union, map keys across the wrap |
| `want_checks` | E4c | `bins/vox-server/src/world.rs` | a chunk outside the margin and the rectangle is dropped; a rectangle chunk off the sender's tile is dropped |
| `a_want_pulls_edits_beyond_the_margin` | E4d | `bins/vox-server/tests/wants.rs` | an edit 100 m from the edge shows on the other side only after a `Want` covers it, then follows later edits; clearing the `Want` forgets it |
| `read_offline_takes_the_rectangle` | E4e | `bins/vox-server/tests/edge.rs` | a stopped neighbour's edits show inside the rectangle |
| `sky_is_continuous_across_a_tile_edge` | E0d | `crates/vox-core/src/planet/sky.rs` | sky at map columns `x` and `x + 1` across a tile boundary differ by less than a set bound, over many columns, times and seeds |
| `a_bad_air_strip_is_refused`, `an_inflow_strip_replaces_the_formula` | E5a | `crates/vox-core/src/weather.rs` | a strip with NaN, infinity or a size mismatch is refused; an out-of-range value is clamped; the grid stays finite after many steps; with a fresh strip, rain and cloud water enter from that side; with a stale one the result equals today's (the numbers at `weather.rs:1210` do not move) |
| `air_exchange_between_two_tiles` | E5c | `bins/vox-server/src/air.rs` | a cloud made in A appears in B's edge columns within a few exchanges; an unlinked B is unchanged |
| `the_host_shares_one_sky` | E6 | `bins/vox-host/src/lib.rs` | two tiles of one atlas hold the same `Arc` sky |

Run: `cargo test -p vox-core`, `cargo test -p vox-server` (the bead's own acceptance line, `vox-7jh.2`: a player sees and
hears a player across the line; an edit there reaches both sides), `cargo test -p vox-host` and `cargo test -p vox-world`.

## Measured

The numbers from the E0 commands, as printed on the tree at commit `2dfbcaa2` (one run each; the hop and the memory
figures are rough, and the memory figure is one process holding four tiles). A built pose, not a captured one.

| What | Value | Command |
| --- | --- | --- |
| Voice packet in `ToClient::Voice` (320 samples, 160 data bytes) | 170 B | `cargo test -p vox-server measure_edge -- --ignored --nocapture` |
| Planet ground chunk (`Chunk::encode`) | 811 B | same |
| Planet ground chunk with 10 blocks set | 841 B | same |
| Busy chunk (every 7th block set) | 18,726 B | same |
| Hop between two linked tiles, min / median / max (20 borders, 1 ms steps) | 44.930 / 49.017 / 56.350 ms | same |
| Idle planet tile memory | 61.4 MiB per tile (RSS 10,484 KiB before, 262,008 KiB after four) | same |
| Pose blob (the 22-node pose of `messages_round_trip_and_stay_small`) | 231 B | `cargo test -p vox-world measure_edge -- --ignored --nocapture` |
| Pose blob with the `Placed` header (12 B `at`, 4 B `yaw`) | 247 B | same |
| Sky seam, worst difference at `x` and `x + 1`: temperature | 0.109111786 | `cargo test -p vox-core sky_is_continuous -- --nocapture` |
| Sky seam: wind speed | 0.18303537 | same |
| Sky seam: humidity | 0.05523449 | same |
| Sky seam: pressure | 0.13916016 | same |
| Sky seam: cloud | 0.08592796 | same |
| Sky seam: rain | 0.9527844 | same |

What the numbers change:

- `GHOST_POSE_BLOB` stays at 1 KiB. The pose blob is 231 B (247 B with the header), under 512 B.
- `LOSSY_IN_BYTES` is **128 MiB** (134,217,728 B) per `BORDER_WINDOW` (10 s), not 8 MiB. One neighbour's worst case per window is
  64 ghosts × 1,024 B × 10 a second × 10 s = 6,553,600 B, plus 10 speakers × 170 B × 50 a second × 10 s = 850,000 B: 7,403,600 B.
  Ten times that is 74,036,000 B (70.6 MiB), rounded up to a power of two. The proposed 8 MiB is only about 1.1 times the worst case.
  The ghost term uses the 1 KiB cap; at the measured 247 B it would be 1,580,800 B.
- `MAX_GHOSTS_MESSAGE` (72 KiB) stays. 64 ghosts × (1 KiB + about 32 B) is 67,584 B.
- `MAX_LINK_VOICE_MESSAGE` (1 KiB) stays. A voice packet is 170 B.
- The idle tile's memory is 61.4 MiB, under 100 MiB, so nothing changes for it. The decisions stand (no waking, four links).
- The rate tables agree with the measurements: 170 B × 50 a second is 8.5 KB a second per speaker (the table says 8 KB).

## As built

The beads E0 to E6 are built as this note says, with the differences below. Each test named in
the *Tests* table exists (the `measure_edge` ones are `measure_edge_*`).

- **Wire.** `ToClient::Elsewhere { player, offset }` is the last variant of `ToClient`, after
  `CopyDone`, not after `Ghost`. Its number is 29 (`crates/vox-core/src/wire.rs`, a pinned test).
  `PROTOCOL` stays 18. `LINK_PROTOCOL` is 3 (`crates/vox-core/src/neighbour.rs:29`).
- **Link caps.** As the note says: `Ghosts` 72 KiB, `Voice` 1 KiB, `Want` 1 KiB, `Air` 16 KiB, a
  pose blob 1 KiB (`GHOST_POSE_BLOB`), an avatar 1 KiB (`GHOST_AVATAR`), 64 ghosts. Not in the note:
  a `Ghosts` message holds at most 256 gone ids (`MAX_GHOST_GONE`).
- **Intro again after 1 s.** A player's intro goes again with its next pose once 1 s has passed
  since anything was last sent for that player (`STALE`, `bins/vox-server/src/ghosts.rs`). The note
  sends it on first sight, on a link coming up, and when poses resume after a ghost has gone (2 s of
  silence). A ghost that keeps moving is not sent a repeat intro; the sender does not repeat it while
  the ghost is still shown.
- **Budgets.** Ghosts, voice, wants and air have their own budget per neighbour (`lossy`,
  `bins/vox-server/src/neighbours.rs`: 128 MiB in a 10 s window). Borders keep their own budget
  (16 MiB in the same 10 s window). A neighbour past its lossy budget is dropped from these messages
  only; the link stays up.
- **Lanes.** Per neighbour, one slot each for the latest `Ghosts`, `Want` and `Air`, and up to 100
  voice packets (`VOICE_LANE_MOST`, two seconds of one speaker, the oldest dropped). The lanes go
  before the borders, and at most 4 borders go a step (`BORDERS_PER_STEP`).
- **Export.** Runs on every world tick (`bins/vox-server/src/world.rs`, the `Tick` handler), not on
  each link step.
- **Client.** The offset is kept in metres on the other player (`Other.offset`,
  `crates/vox-world/src/client/mod.rs`) and added in `take_pose` (`client/receive.rs`). The voice
  positions come from the same stored places, so voice follows the offset too.
- **Wants.** Sent at most once a second (`WANT_EVERY`). A rectangle is rounded out to 8 chunks
  (`wants::ROUND`), cut to the neighbour's tile, and at most 32 chunks a side (`MAX_WANT_SPAN`).
- **Air.** The edge column goes every 2 s (`AIR_EVERY`, `bins/vox-server/src/air.rs`). A strip with
  a value that is not finite, or with another grid's size or cell, is refused when it arrives
  (`Weather::set_inflow`). Its age is checked when the weather uses it: after 10 s of weather time
  (`INFLOW_FRESH`) the formula's air is used again. The note said the strip is refused on age; the
  result is the same.
- **A stopped neighbour.** `read_offline` takes the rectangle (E4e). Its read-only connection waits
  up to 2 s on a busy database (`busy_timeout`, `bins/vox-server/src/world.rs`), so a write in
  progress does not fail the read. It runs at most once a minute (`OFFLINE_EVERY`).
- **Shutdown.** `Server::shutdown` stops the world's links, so a stopped world keeps none up
  (`bins/vox-server/src/lib.rs`; test `a_stopped_world_keeps_no_links` in `tests/edge.rs`).
- **Sky.** The host makes one sky for each planet atlas and gives it to each tile (E6,
  `Config::sky`).
- **Still as the note says.** An edit past the line is refused (`Why::Outside`). Far tiles do not
  show a neighbour's edits. There is no global weather simulation.

## Beads

Each bead is for one `vox-writer` (haiku): at most about eight files to read, a few to change, under 100k tokens of
context. Line ranges were read against the tree at the time of writing; a range that has moved a little is not a
reason to stop, a type or function that is gone is. **`world.rs` (13.7 k lines) is read by range only.** Every bead
ends with its acceptance command; the lead reviews each bead before closing it (AGENTS.md), and **ER** is the review of
the whole.

Rules for all beads:

- New code goes in new files where it can (`ghosts.rs`, `wants.rs`, `air.rs` in `bins/vox-server/src/`), so `world.rs`
  changes are short hooks. A new file starts with a `//!` doc. `ghosts.rs`, `wants.rs` and `air.rs` are children of the
  crate root, so they read `WorldState`'s fields; a helper that is private in `world.rs` must be made `pub(super)`
  first (`voice_audience`, `VoiceWho`).
- One writer on `world.rs` at a time. The beads that change it are E1b, E2d, E2e, E3, E4c, E4d, E4e, E5b, E5c and E6, in
  that order. E1b, E2d and E2e are the biggest (three or more files, eight or more steps): a writer who nears its context budget
  stops and reports, and the lead splits the bead. Beads that change `lib.rs` (a `mod` line, an `Event` variant) are in the same list.
- Locks: `lock().unwrap_or_else(|e| e.into_inner())`. Logs: `crate::note!` / `crate::problem!` where the crate has them
  (`vox-server` logs with `eprintln!`; follow the file you are in). Comments say why.
- Every number from outside is checked (finite, capped) as *Security* says. Decode errors are answers, never panics.
- A `ToClient` or `ToServer` variant is **appended** after the last one that exists when the bead runs, with a byte pin
  at the next free number. `PROTOCOL` is not touched.
- The earlier uncommitted edits in `crates/vox-world/src/client/mod.rs`, `receive.rs` and `portals.rs` are committed
  (5c472f21), so **E2a** starts from a clean tree. Check `git status` before it starts.

### E0. Measure

**E0a. Measure the link, a chunk, a voice packet and an idle tile**
- **Depends on:** none.
- **Read:** `bins/vox-server/tests/neighbours.rs:1-56, 100-124` (two linked tiles; `linked`, `borders_in`, `until`),
  `bins/vox-server/tests/edge.rs:292-322` (`tile_at` for planet tiles, `linked_with`),
  `crates/vox-core/src/wire.rs:232-257` (`VoicePacket`) and `:414` (`ToClient::Voice`), `bins/vox-server/src/lib.rs:708-725`
  (`Server::neighbours`, `send_border`), `bins/vox-server/tests/edge.rs:130-140` (`expected`: a planet chunk).
- **Change:** new `bins/vox-server/tests/measure_edge.rs` (a `//!` doc, four `#[ignore]` tests).
- **Do:**
  1. `measure_edge_voice`: print the byte length of `wire::encode(&ToClient::Voice { player: 1, packet })` for a valid
     packet (320 samples, 160 data bytes) as `measure_edge: voice packet = N B`.
  2. `measure_edge_chunk`: print `Chunk::encode()` lengths for a planet ground chunk, the same with 10 blocks set, and a
     busy chunk (every 7th block set, as `crates/vox-core/src/neighbour.rs` `a_border_may_be_longer_than_a_link_message_but_nothing_else_may` builds one).
  3. `measure_edge_hop`: two linked tiles as in `tests/neighbours.rs`; 20 times, `send_border` an empty border and wait
     (1 ms steps) until the other end's `borders_in` rises; print the minimum, median and maximum in ms.
  4. `measure_edge_memory`: on Linux only (`#[cfg(target_os = "linux")]`), read `VmRSS` from `/proc/self/status`, start
     four idle planet tiles (`tile_at`, no clients), read it again, print the difference per tile in MiB. State in the
     test's comment that it is one process, so the figure is rough.
- **Acceptance:** `cargo test -p vox-server measure_edge -- --ignored --nocapture` -> four tests pass and the output
  has the `measure_edge:` lines (the voice packet, the three chunk sizes, the three hop times, the memory per tile).

**E0b. Measure a pose blob**
- **Depends on:** none.
- **Read:** `crates/vox-world/src/proto.rs:54-100` (`Hello`, `Pose`, `Node`), `:300-330` (the existing pose-size test),
  `crates/vox-world/src/client/mod.rs:315-321` (`Placed`: `at: [f32; 3]`, `yaw: f32`, `pose`), `crates/vox-world/src/client/avatar.rs:57-72`.
- **Change:** `crates/vox-world/src/proto.rs` (its `tests` module only).
- **Do:** add `#[test] #[ignore] fn measure_edge_pose_blob()`. Build the same 22-node pose as
  `messages_round_trip_and_stay_small`, then print `postcard::to_stdvec(&pose).len()` and that plus 16 (the 12 bytes
  of `at` and 4 of `yaw` that `Placed` adds in front of it): `measure_edge: pose blob = N B`. Say in the comment that this is
  a built pose, not a captured one.
- **Acceptance:** `cargo test -p vox-world measure_edge -- --ignored --nocapture` -> passes and prints the line.

**E0c. Record the measurements and set the caps**
- **Depends on:** E0a, E0b, E0d.
- **Read:** this document (*Rates, interest and cost*, *Security*, *Beads* E1a), and the output of the E0 commands.
- **Change:** `docs/design/planet-edges.md` only.
- **Do:** run the three commands (E0a, E0b, E0d); add a `## Measured` section before `## Beads` with a table of every
  printed number (what, value, command). Then, under it, one line for each cap that the numbers change: keep
  `GHOST_POSE_BLOB` at 1 KiB unless the pose blob is over 512 B (then the next power of two above twice the blob), and
  set the lossy budget of bead E1b (`LOSSY_IN_BYTES`, 8 MiB per 10 s proposed) to at least ten times one neighbour's worst
  case per window: 64 ghosts × blob × 10 a second × 10 s, plus 10 speakers × voice packet × 50 × 10 s. If the idle tile's
  memory is over 100 MiB, say so in the table; the decisions do not change (no waking, four links).
- **Acceptance:** `grep -c "measure_edge" docs/design/planet-edges.md` -> 4 or more, and `tools/dev/check_links.sh` -> all links ok.

**E0d. Measure the seam at the targets**
- **Depends on:** none.
- **Read:** `crates/vox-core/src/planet/sky.rs:1-60` (the trait), `:198-215` and `:285-345` (`Formula`, `sky`), `:430-475`
  (a test to copy), `crates/vox-core/src/weather.rs:1436-1460` (the two edge columns' targets, 32 blocks apart).
- **Change:** `crates/vox-core/src/planet/sky.rs` (its `tests` module only).
- **Do:** add `sky_is_continuous_across_a_tile_edge`: for seeds 7, 11 and 23 on a 4 × 3 planet, many times (spread over a
  year) and 64 rows, compare `sky(x, z, t)` at map blocks `x` and `x + 1` for the boundary `x = 512 + 1024 i`, on
  `climate.temperature`, `climate.wind_speed`, `climate.humidity`, `climate.pressure`, `cloud` and `rain`. Print the worst
  difference of each as `measure_edge: sky seam <field> = N`. Set the bound in the assertion to twice the worst difference
  seen on the first run, rounded up, and say so in a comment. The test does not change the decision to build E5.
- **Acceptance:** `cargo test -p vox-core sky_is_continuous -- --nocapture` -> passes and prints six `measure_edge:` lines.

### E1. The link carries more

**E1a. The link's new messages (vox-core)**
- **Depends on:** E0c (for the caps).
- **Read:** `crates/vox-core/src/neighbour.rs` (all, 325 lines), `crates/vox-core/src/wire.rs:232-257` (`VoicePacket::valid`),
  `crates/vox-core/src/wire.rs:58-70` (the reserved player ids).
- **Change:** `crates/vox-core/src/neighbour.rs`.
- **Do:**
  1. `LINK_PROTOCOL` = 3, and its doc line says 3 adds `Ghosts`, `Voice` and `Want`.
  2. Constants: `GHOST_POSE_BLOB` (1 KiB, or E0c's figure), `GHOST_AVATAR` (1 KiB), `MAX_GHOSTS` (64), `MAX_GHOST_GONE` (256),
     `GHOST_ID_BASE` (`0x8000_0000`), `GHOST_ID_LAST` (`u32::MAX - 16`), `MAX_GHOSTS_MESSAGE` (72 KiB),
     `MAX_LINK_VOICE_MESSAGE` and `MAX_WANT_MESSAGE` (1 KiB each), `MAX_NAME` (32).
  3. Types: `Ghosts { from: [i32; 2], players: Vec<GhostPose>, gone: Vec<u32> }`, `GhostPose { id: u32, account: Option<u64>,
     at: [f32; 3], blob: Vec<u8>, intro: Option<Intro> }`, `Intro { name: String, avatar: Vec<u8> }`,
     `LinkVoice { from: [i32; 2], id: u32, at: [f32; 3], packet: crate::wire::VoicePacket }`,
     `Want { from: [i32; 2], rect: Option<[[i32; 2]; 2]> }`. Append `Ghosts(Ghosts)`, `Voice(LinkVoice)`, `Want(Want)`
     after `Border` in both `Hail` and `Answer` (tags 4, 5, 6 and 5, 6, 7), with one tag constant each (`HAIL_GHOSTS_TAG` and
     so on) and a test that holds them to the variants, as `border_tags_are_the_variants` does.
  4. `decode_hail` and `decode_answer`: the size rule becomes a cap by tag (`fn cap_of(tag: u8) -> usize`: a border
     `MAX_BORDER_MESSAGE`, `Ghosts` `MAX_GHOSTS_MESSAGE`, `Voice` and `Want` 1 KiB, the rest `MAX_LINK_MESSAGE`), checked before
     decoding and again after, as today. After decoding: `Ghosts` has at most `MAX_GHOSTS` players and `MAX_GHOST_GONE` gone
     ids; every `at` is finite; every blob is at most `GHOST_POSE_BLOB`; every `id` is below `GHOST_ID_BASE` (a sender's
     ids are connection numbers; the top of the range is the receiver's); a name is at most `MAX_NAME` characters with no
     control characters (cut, as `Bye`'s reason is); an avatar at most `GHOST_AVATAR`. `Voice`: `packet.valid()`, `at` finite,
     `id` below `GHOST_ID_BASE`. `Want`: a rectangle has `lo <= hi` on both axes and is at most 32 chunks across.
  5. Test `link_messages_roundtrip_and_caps` (and extend `untrusted_messages_are_refused` only if a case moves): every new
     message round-trips; each is refused over its cap by its tag before decoding; a wrong tag is an error; a garbled body is
     an error; NaN, an oversize blob, 65 players, an id at `GHOST_ID_BASE`, a bad rectangle and an invalid packet are refused.
- **Do not:** touch `bins/vox-server`.
- **Acceptance:** `cargo test -p vox-core neighbour` -> pass; `cargo check -p vox-server` -> pass (nothing there matches
  `Hail` or `Answer` without a wildcard; if something does, report it).

**E1b. The link's lanes, budgets and events (vox-server)**
- **Depends on:** E1a.
- **Read:** `bins/vox-server/src/neighbours.rs:34-130` (constants, `admit`, `split_border`), `:196-330` (`Links`),
  `:371-480` (`listen`), `:523-600` (`Dialler::step`), `bins/vox-server/src/lib.rs:366-398` (`Event`), `:708-725`,
  `bins/vox-server/src/world.rs:1396-1404` (the `Event::Border` and `Event::LinkUp` arms).
- **Change:** `bins/vox-server/src/neighbours.rs`, `bins/vox-server/src/lib.rs`, `bins/vox-server/src/world.rs` (the `run` match only).
- **Do:**
  1. `Links` keeps, for each neighbour, three lanes beside the border queue: `ghosts` (one slot; `put_ghosts` merges a newer
     message into the pending one: poses by id, the newer replaces; `gone` ids are united and removed from the poses),
     `voice` (a ring of `VOICE_LANE_MOST` = 100 packets; `put_voice` drops the oldest when full, with one log line a window)
     and `want` (one slot, latest wins). `take_ghosts`, `take_voice`, `take_want` read them. All three go with the
     neighbour in `set`, like the outbox.
  2. Both send loops (`listen`'s at `:443-449`, `Dialler::step`'s at `:577-579`) send the three lanes first, then at most
     `BORDERS_PER_STEP` = 4 borders. Put the choice in one function (`Links::drain(&self, to) -> Vec<Out>`, `Out` an enum of
     the five messages) that both loops use, so a test can check the order.
  3. A second budget per neighbour, `LOSSY_IN_BYTES` (8 MiB, or E0c's figure) per `BORDER_WINDOW`, reusing `admit`, for
     `Ghosts`, `Voice` and `Want` together. Past it the messages are dropped (not the link), with the one log line a window that
     `admit_border` gives.
  4. Receive: in `listen` and in `Dialler::step`, `Hail::Ghosts`, `Voice` and `Want` (and the `Answer` forms) renew `heard`,
     pass the budget, and are told to the world as new `Event` variants `Ghosts { from, ghosts }`, `LinkVoice { from, voice }`,
     `Want { from, want }`; they no longer end the link. Anything else still does (`:470-471`, `:568`). `Neighbour` gains
     `lossy_in: u64`, counted like `borders_in`.
  5. `Event::LinkDown { id: String }` is told whenever `Links::down` ends a link that was up (the listener's end and
     `Dialler::lost`).
  6. `Server` gains `pub fn send_ghosts(&self, to: &str, g: Ghosts) -> bool` (like `send_border`, for tests).
  7. In `world.rs`, the four new events get one arm that does nothing yet (a comment says the world reads them in `ghosts.rs`
     and `wants.rs`).
  8. Unit tests in `neighbours.rs`: `lanes_are_latest_wins` and `poses_do_not_wait_behind_borders` (a `Links` with 256 borders and a
     ghost lane queued: the first message `drain` returns is the ghost lane's, and no more than 4 borders come with it).
- **Acceptance:** `cargo test -p vox-server neighbours` -> pass (the existing `a_window_admits_up_to_its_budget_then_refuses`
  and its neighbours included); `cargo check --workspace` -> pass.

**E1c. A ghost crosses a real link**
- **Depends on:** E1b.
- **Read:** `bins/vox-server/tests/neighbours.rs` (all, 177 lines).
- **Change:** `bins/vox-server/tests/neighbours.rs`.
- **Do:** add `ghosts_cross_the_link_both_ways`: as `borders_cross_the_link_both_ways`, with `send_ghosts` (one pose with an intro)
  from the dialler, then from the listener, and wait for the other end's `lossy_in` to reach 1. Add a case that a `Hail::Ghosts` sent
  by hand before the proof is refused (`the_listener_refuses_bad_hails` shows how to dial by hand).
- **Acceptance:** `cargo test -p vox-server --test neighbours` -> pass.

### E2. Players across the edge

**E2a. `Elsewhere` on the wire and in the client**
- **Depends on:** none in this document, but it shares `wire.rs`, `receive.rs` and `client/mod.rs` with the health
  (H3, H12) and copy-paste (P2, P4c) beads, so it lands **after H3 and P2** in `docs/design/health.md` and
  `docs/design/copy-paste.md`. The wire slots are then 17 `ToServer::Copy`, 18 `ToServer::Paste`, 27 `ToClient::Health`,
  28 `ToClient::CopyDone` and 29 `ToClient::Elsewhere`. One of the three at a time: two pins must not both claim a slot.
  `receive.rs` matches `ToClient` with no wildcard, so each needs an arm there.
- **Read:** `crates/vox-core/src/wire.rs:28-56` (the protocol history), `:365-395` and `:455-494` (`ToClient`, `droppable`),
  `:536-566` (the round-trip list), `:700-720` (the byte pins), `:960-980`; `crates/vox-world/src/client/mod.rs:336-346` (`Other`),
  `:1715-1775` (`add_other_for_test`, `joined`, `left`, `ghost`); `crates/vox-world/src/client/receive.rs:659-700` and `:870-880`.
- **Change:** `crates/vox-core/src/wire.rs`, `crates/vox-world/src/client/mod.rs`, `crates/vox-world/src/client/receive.rs`.
- **Do:**
  1. `wire.rs`: append `ToClient::Elsewhere { player: u32, offset: [i32; 3] }` after `Ghost`, with a doc comment (protocol 18,
     this document, added last, `offset` in blocks); add it to the history line for 18 (the comment before `PROTOCOL`); add it
     to the round-trip list; pin its first byte at the next free number (29 once `Health` and `CopyDone` are in; 27 only if nothing was appended after `Ghost`); assert it is
     **not** `droppable()` (a dropped one would draw the player in the wrong place). `PROTOCOL` stays 18.
  2. `mod.rs`: `Other` gains `offset: Vec3` (metres; zero), set in every constructor. `WorldClient::elsewhere(&mut self, player: u32,
     offset: [i32; 3])` stores `offset × block size` (`BLOCK_M` when `block_size` is not set, as `others_at` does) and does
     nothing for an unknown player or a non-finite result.
  3. `receive.rs`: move the `ToClient::Pose` arm's body into `WorldClient::take_pose(&mut self, player: u32, p: Placed, now: f64)`
     that adds the player's `offset` to `p.at` before it stores the place; the arm calls it. Add the `ToClient::Elsewhere` arm.
  4. Test `a_pose_with_an_elsewhere_offset_is_placed_at_at_plus_offset` in `receive.rs` (next to `ghost_tests`): `add_other_for_test`,
     `elsewhere(7, [-1024, 0, 0])`, `take_pose`, and the newest place is `at + (-256, 0, 0)` metres.
- **Acceptance:** `cargo test -p vox-core wire && cargo test -p vox-world elsewhere && cargo check --workspace` -> pass, and
  `cargo check -p vox-client --target wasm32-unknown-unknown` -> pass.

**E2b. The ghost book and its checks**
- **Depends on:** E1a.
- **Read:** `crates/vox-core/src/neighbour.rs` (the types from E1a), `bins/vox-server/src/world.rs:2405-2450` (`border_in`: how the sender is
  matched to an edge), `:494-497` (`wrap`), `crates/vox-core/src/terrain.rs:18, 38, 53-80` (`TILE`, `EDGES`, `Tile::next`),
  `crates/vox-core/src/world.rs:8` (`CHUNK`), `bins/vox-server/src/lib.rs:743-770` (`Player`).
- **Change:** new `bins/vox-server/src/ghosts.rs`; `bins/vox-server/src/lib.rs` (the line `mod ghosts;` only).
- **Do:** write the module's `//!` doc, then, pure and with no `WorldState`:
  1. `REACH` = `vox_core::in_blocks(128.0)`, `SILENT` = 2 s.
  2. `offset(sender: [i32; 2], me: [i32; 2], planet_tiles_wide: i32) -> [i32; 3]`: `(sender - me) × TILE` on x and z, y 0, the
     x part wrapped as `wrap` does (copy the three lines; do not make `world.rs`'s private).
  3. `Book`: a map keyed by (neighbour id, remote id) holding, for each ghost, its local id, account, last position (in this tile's frame),
     last heard (`Instant`), a voice `Bucket` (`MAX_VOICE_PER_SECOND`, `VOICE_BURST`, `lib.rs:109-110`) and the set of connections told
     of it. Local ids come from `GHOST_ID_BASE` up to `GHOST_ID_LAST`, skipping ones in use.
  4. `Book::apply(&mut self, from: &str, g: &Ghosts, me: &Tile, bounds: Bounds, now: Instant) -> Result<Vec<Change>, String>`, where
     `Change` is `Appeared { ghost, name, avatar, offset }`, `Moved { ghost, at, blob }` or `Gone { ghost }`. Checks, the whole
     message refused on the first failure: the sender is the tile across exactly one open edge of `me` and `g.from` is that tile's `at`
     (`sides.len() == 1`); at most `MAX_GHOSTS` ghosts a neighbour in all; every `at` lies in the sender's bounds with the slack a pose
     gets (`world.rs:5476-5484`) and within `REACH` plus one chunk of the edge it shares with `me`.
  5. `Book::expire(now)`, `drop_link(from)`, `drop_account(account)` each return the `Gone` changes (with who was told); `local_of(from, id)`.
  6. Tests: `offsets_across_the_wrap` (tile [3,1] and [0,1] of a 4 × 3 planet and [1,1] and [2,1]), `ghosts_from_a_stranger_are_refused`
     (every case in *Tests*), `a_ghost_is_dropped_by_silence_link_and_account`.
- **Acceptance:** `cargo test -p vox-server ghosts::` -> pass; `cargo clippy -p vox-server` -> no new warnings.

**E2c. The export**
- **Depends on:** E2b.
- **Read:** `bins/vox-server/src/ghosts.rs`, `crates/vox-core/src/neighbour.rs` (types), `bins/vox-server/src/lib.rs:743-770` (`Player`).
- **Change:** `bins/vox-server/src/ghosts.rs`.
- **Do:** add `Exporter` and `Candidate { conn: u64, id: u32, account: Option<u64>, name: &str, avatar: &[u8], at: [f32; 3], blob: &[u8],
  pose_n: u64 }`. `Exporter::build(&mut self, to: &str, from: [i32; 2], d: [i32; 2], bounds: Bounds, players: impl Iterator<Item = Candidate>) -> Option<Ghosts>`:
  a player whose `at` is within `REACH` of the edge in direction `d` (and not past it) is a ghost for `to`; the first time (or after
  `forget_link`) it carries an `Intro` (name cut to `MAX_NAME`, an avatar over `GHOST_AVATAR` sent empty); later only when `pose_n`
  changed; a player sent before and now out of reach (or gone from the iterator) is in `gone`; a blob over `GHOST_POSE_BLOB` is skipped; at
  most `MAX_GHOSTS` players a message (the rest wait for the next). `None` when there is nothing to say. `forget_link(to)` makes every
  player new again. The caller never passes a witness.
- **Test:** `the_export_sends_who_is_near_and_who_left`.
- **Acceptance:** `cargo test -p vox-server ghosts::` -> pass.

**E2d. Export from the world**
- **Depends on:** E1b, E2c.
- **Read:** `bins/vox-server/src/lib.rs:743-770` (`Player`), `:832-860` (`WorldState` fields), `bins/vox-server/src/world.rs:1096-1116`
  (the `WorldState` literal), `:1304-1308` (`Event::Tick`), `:1804-1870` (`join_as`, the `Player` literal at `:1860`), `:2310-2330`
  (`edge_open`, `planet_tile`), `:2387-2400` (`link_up`), `:5458-5530` (the `Pose` arm).
- **Change:** `bins/vox-server/src/lib.rs`, `bins/vox-server/src/world.rs`, `bins/vox-server/src/ghosts.rs`.
- **Do:**
  1. `Player` gains `blob: Vec<u8>` and `pose_n: u64`; `WorldState` gains `ghosts: ghosts::Book` and `exporter: ghosts::Exporter`; set
     them in the two literals.
  2. In the `Pose` arm, after `p.at = Some(at)`: on a planet tile (read `self.cfg.tile` directly, since `p` borrows `self.players`), keep a copy
     of the blob and bump `pose_n`, before the blob moves into the broadcast.
  3. In `ghosts.rs`, `impl WorldState { pub(crate) fn export_ghosts(&mut self) }`: for each direction `d` in `EDGES` whose edge is open and
     whose `tile.next(d)` is linked (`self.links.list()`), build the `Candidate`s from `self.players` (no witnesses), call `Exporter::build`, and
     `self.links.put_ghosts(id, g)`. Nothing on a world that is not a planet tile.
  4. Call it from `Event::Tick` (after `send_border_edits`); call `exporter.forget_link(&id)` from `link_up`.
- **Acceptance:** `cargo test -p vox-server ghost` -> pass (a unit test in `ghosts.rs` with a `Links` that has a linked neighbour and a player
  near the edge: `take_ghosts` returns the player; a witness near the edge gives nothing); `cargo check --workspace` -> pass.

**E2e. Import, fan-out and dropping**
- **Depends on:** E2a, E2d.
- **Read:** `bins/vox-server/src/ghosts.rs`, `bins/vox-server/src/world.rs:1520-1560` (`send_to`, `broadcast`: the watchers' anonymous `Joined`),
  `:1804-1870` (`join_as`), `:2602-2630` (`leave`), `:1396-1404` (events), `crates/vox-core/src/wire.rs:365-395`.
- **Change:** `bins/vox-server/src/ghosts.rs`, `bins/vox-server/src/world.rs`.
- **Do:**
  1. `ghosts.rs`: `impl WorldState { pub(crate) fn ghosts_in(&mut self, from: String, g: Ghosts) }`. It runs `Book::apply` (an `Err` is logged once a
     neighbour and drops the message), then for each `Change`: the **audience** is every real player (not a witness) whose `at` is within `REACH` (x and z) of the ghost's
     position in this tile's frame, and every watcher. A new member of the audience is sent `Joined { local, name, avatar }` (empty name for a watcher) then
     `Elsewhere { local, offset }`, once; then everyone in the audience gets `ToClient::Pose { player: local, blob }`. A member that has left reach is sent
     `Left` and forgotten. `Gone` sends `Left` to everyone told. Use `Self::send_to` (`pub(super)`), and drop a player whose queue is full as `broadcast` does.
  2. A ghost is in `Book` only: never in `players`, so it is not in `players_here`, `player_names`, `report_players`, `Status`, the scripts' players or the idle check.
  3. Hooks in `world.rs`: the `Event::Ghosts` arm calls `ghosts_in`; `Event::LinkDown` calls `drop_link`; `Event::Tick` calls `expire(now)` and sends the
     `Left`s; `join_as` calls `drop_account(account)` after the player is inserted (a crossing does not show the same account twice), and refuses a join
     whose `conn as u32` is at or over `GHOST_ID_BASE`; `leave` removes the connection from every ghost's told-set.
  4. Unit tests in `ghosts.rs` (a `tile_world()` like `border_tests`, a real player's `mpsc` receiver): a pose in reach gives `Joined`, `Elsewhere`, `Pose` in
     that order; out of reach, `Left`; a real join with the ghost's account drops the ghost; `status` and `players_here` do not count it.
- **Acceptance:** `cargo test -p vox-server ghost` -> pass; `cargo check --workspace` -> pass.

**E2f. Two real tiles, real clients**
- **Depends on:** E1c, E2e.
- **Read:** `bins/vox-server/tests/edge.rs:1-130` (imports, `palette`, `send`, `until_ready`, `gather`, `join`), `:292-370`
  (`tile_at`, `linked_with`, `until_msgs`), `bins/vox-server/tests/neighbours.rs:16-56`.
- **Change:** new `bins/vox-server/tests/ghosts.rs` (copy the helpers it needs; integration tests share no module).
- **Do:** four tests on planet tiles [3,1] and [0,1] of a 4 × 3 planet (the wrap) and again on [1,1] and [2,1]: `a_player_sees_a_player_across_the_edge`
  (a client on each; the one on the first sends a `Pose` 20 m from the shared edge with a blob of a few bytes; the other receives `Joined`, `Elsewhere` with the expected
  offset, then `Pose` with a local id at or over `GHOST_ID_BASE` and the same blob); `a_ghost_is_not_a_player` (the receiver's `status()` lists no player, a world with
  `max_players = 1` still admits one real player, and `stop`-relevant counts are zero); `a_witness_is_not_a_ghost` (`cfg.witnesses = ["ghost"]` on the sender, a guest named
  `ghost`: nothing arrives); `a_ghost_is_dropped_on_link_down_and_on_leaving_reach` (the sender's player walks out of reach: `Left`; then the sender shuts down: `Left` for the next).
- **Acceptance:** `cargo test -p vox-server --test ghosts` -> pass.

### E3. Voice across the edge

**E3. Voice**
- **Depends on:** E2f.
- **Read:** `bins/vox-server/src/ghosts.rs`, `bins/vox-server/src/world.rs:5541-5570` (the `Voice` arm), `:7603-7610` (`VoiceWho`), `:8205-8245`
  (`voice_audience`), `bins/vox-server/src/lib.rs:105-111`, `crates/vox-core/src/neighbour.rs` (`LinkVoice`), `bins/vox-server/tests/voice_e2e.rs:30-110` (helpers).
- **Change:** `bins/vox-server/src/ghosts.rs`, `bins/vox-server/src/world.rs`, `bins/vox-server/tests/ghosts.rs`.
- **Do:**
  1. `world.rs`: `voice_audience` and `VoiceWho` become `pub(super)`. In the `Voice` arm, after the local audience is sent: for a nearby packet from a
     player who is not a witness, call `self.export_voice(p.id, at, &packet)`, which puts a `LinkVoice` on the voice lane of each linked neighbour whose shared edge is
     within `self.cfg.voice_radius` of `at` (x and z). A party packet is never exported.
  2. `ghosts.rs`: `ghost_voice_in(&mut self, from: String, v: LinkVoice)`: the ghost must be in `Book` (else dropped); `packet.valid()` and nearby only; the ghost's voice
     bucket must allow it; its position is `v.at` plus the offset; the audience is `voice_audience(...)` over the real, non-witness players; each gets `ToClient::Voice { player: local, packet }`
     by `try_send` (a full queue drops the packet). The `Event::LinkVoice` arm calls it.
  3. Test `voice_crosses_the_edge` in `tests/ghosts.rs`: a nearby packet from 20 m reaches the real player 40 blocks away on the other side; one from a listener 100 blocks away does not; a party packet does not;
     the speaker's own side's players still hear it as before.
- **Acceptance:** `cargo test -p vox-server voice` -> pass (`voice_reaches_who_it_should_and_nobody_else` included); `cargo test -p vox-server --test ghosts voice_crosses_the_edge` -> pass.

### E4. Edits by view

**E4a. A view's square cut to a tile**
- **Depends on:** none.
- **Read:** `bins/vox-server/src/interest.rs:45-90, 170-225` (`Interest`, `wanted_outside`, `centre`, `radius`), `:322-340` (the test to copy).
- **Change:** `bins/vox-server/src/interest.rs`.
- **Do:** add `Interest::reach_in(&self, region: [[i32; 2]; 2]) -> Option<[[i32; 2]; 2]>`: the square of chunks `centre ± radius` on x and z cut to `region` (inclusive x and z ranges),
  `None` when the cut is empty. Test `outside_box_is_the_views_square_cut_to_a_region`: a view at the east edge of a planet tile, region = the east neighbour's tile as seen from this one (x 16..=47, z -16..=15).
- **Acceptance:** `cargo test -p vox-server interest` -> pass.

**E4b. Rectangle maths**
- **Depends on:** E1a, E4a, E2b (for `lib.rs` order; no code).
- **Read:** `crates/vox-core/src/neighbour.rs` (`Want`), `bins/vox-server/src/world.rs:440-500` (`margin_span`, `map_key`, `wrap`), `:2405-2450` (`border_in`).
- **Change:** new `bins/vox-server/src/wants.rs`; `bins/vox-server/src/lib.rs` (the line `mod wants;` only).
- **Do:** pure functions with a `//!` doc: `region_of(d: [i32; 2]) -> [[i32; 2]; 2]` (the neighbour's tile in this tile's chunk keys: `d × 32 - 16 ..= d × 32 + 15` on each axis); `round_out(rect, 8)`; `clamp(rect, region)`;
  `union(a, b)`; `to_map(rect, at)` and `from_map(rect, at, tiles_wide)` (map chunk keys and this tile's keys, x wrapped as `wrap` does); `holds(rect, key)`; and `sane(want: &Want, sender: [i32; 2], me: &Tile) -> Option<[[i32; 2]; 2]>` (the receiver's view of a `Want`: the rectangle in the sender's own tile, at most 32 × 32).
  Test `want_rectangles` (rounding, clamping to 32 × 32, union, the wrap).
- **Acceptance:** `cargo test -p vox-server wants::` -> pass.

**E4c. Ask, accept, forget (the receiver)**
- **Depends on:** E1b, E4b.
- **Read:** `bins/vox-server/src/world.rs:2405-2490` (`border_in`), `:3565-3665` (`stream_borrowed`, `forget_borrowed`, `trim_borrowed`), `:2387-2400` (`link_up`), `:1396-1404`; `bins/vox-server/src/wants.rs`;
  `bins/vox-server/src/lib.rs:849-851, 869-872` (`neighbour_chunks`, `borrowed` fields).
- **Change:** `bins/vox-server/src/world.rs`, `bins/vox-server/src/wants.rs`, `bins/vox-server/src/lib.rs` (a field).
- **Do:**
  1. `WorldState` gains `asked: HashMap<String, [[i32; 2]; 2]>` (the rectangle last sent to each neighbour, in map coordinates) and `asked_at: Instant`.
  2. `impl WorldState { pub(crate) fn want_step(&mut self) }`, called from `stream_step` (`:3687`, next to `stream_borrowed`) at most once a second: for each linked neighbour in direction `d`, take the union of every view's
     `reach_in(region_of(d))` (players and watchers), `round_out`, `clamp`, `to_map`; when it differs from `asked`, `links.put_want(id, Want { from: tile.at, rect })`, store it, and when it shrank or cleared, drop `neighbour_chunks`, `borrowed` and `encoded` entries
     for chunks outside the new rectangle and the margin, and `resend` them to the views that held them. `link_up` clears `asked[id]` so the next step sends it again.
  3. `border_in`: a chunk is accepted if it lies in the sender's margin facing us **or** in `asked[from]`; for a rectangle chunk `near` is the rectangle and `along` asks both axes. The version check and the caps stay.
  4. The `Event::Want` arm still does nothing here (E4d reads it).
  5. Test `want_checks`: a chunk outside the margin and the rectangle is dropped; one inside the rectangle is kept; one in the rectangle but off the sender's tile is dropped; clearing `asked` forgets what was kept.
- **Acceptance:** `cargo test -p vox-server want && cargo test -p vox-server border` -> pass (the existing `border_tests` unchanged).

**E4d. Answer a want (the sender)**
- **Depends on:** E4c.
- **Read:** `bins/vox-server/src/world.rs:2320-2400` (`mark_dirty`, `border_chunk`, `send_borders`, `send_border_edits`, `margin_rows`, `link_up`), `bins/vox-server/src/wants.rs`, `bins/vox-server/tests/edge.rs:298-402`.
- **Change:** `bins/vox-server/src/world.rs`, `bins/vox-server/src/wants.rs`, `bins/vox-server/src/lib.rs` (a field), new `bins/vox-server/tests/wants.rs`.
- **Do:**
  1. `WorldState` gains `want_from: HashMap<String, [[i32; 2]; 2]>`. `Event::Want { from, want }` sets it through `wants::sane` (a bad rectangle is logged and ignored; `None` clears it) and, for a new rectangle, sends the edited chunks in it:
     the saved ones from `chunks` by `SELECT x, y, z FROM chunks WHERE x BETWEEN ?1 AND ?2 AND z BETWEEN ?3 AND ?4` (parameters, as `margin_rows`), plus `self.dirty` in it, through `send_borders(.., Some(&from))`.
  2. `mark_dirty` also marks a chunk that lies in some neighbour's `want_from`; `send_borders` also addresses a chunk to each neighbour whose rectangle holds it. `Event::LinkDown` clears that neighbour's `want_from`.
  3. Test `a_want_pulls_edits_beyond_the_margin` in `tests/wants.rs` (planet tiles [1,1] and [2,1] as in `edge.rs`): an edit 100 m from the edge does not reach the other side; after a client there looks that way, it does, and a later edit follows; when the client leaves, the copy is forgotten.
- **Acceptance:** `cargo test -p vox-server --test wants` -> pass; `cargo test -p vox-server --test edge` -> pass.

**E4e. A stopped neighbour, by rectangle**
- **Depends on:** E4c.
- **Read:** `bins/vox-server/src/world.rs:501-525` (`read_margin`), `:2495-2530` (`read_offline`), `bins/vox-server/tests/edge.rs:404-430`.
- **Change:** `bins/vox-server/src/world.rs`, `bins/vox-server/tests/edge.rs`.
- **Do:** `read_margin` gets a second query for a rectangle (`x BETWEEN ?1 AND ?2 AND z BETWEEN ?3 AND ?4`, parameters); `read_offline` reads the margin and the rectangle in `asked[id]`, if any, once a minute as now, and feeds both to `border_in`.
  Test `read_offline_takes_the_rectangle`: as `an_edit_in_a_stopped_neighbours_margin_is_read_from_its_database`, with the edit 100 m in.
- **Acceptance:** `cargo test -p vox-server --test edge` -> pass.

### E5. Air at the edge

**E5a. Strips in the weather (vox-core)**
- **Depends on:** none.
- **Read:** `crates/vox-core/src/weather.rs:56-76, 108-135` (`Climate`, `sane`), `:228-262, 286-372` (`Weather`), `:405-445` (`nearest_column`, `set_forcing`), `:506-520` (`profile`, `climate_air`), `:760-830` (`advect`), `:870-940` (`project`, `moisture`), `:1210-1236`, `:1283-1330` (the test helpers), `crates/vox-core/src/planet/sky.rs:174` (`WIND_MAX`, private).
- **Change:** `crates/vox-core/src/weather.rs`.
- **Do:**
  1. `Strip { n: u16, ny: u16, cell: [f32; 3], fields: Vec<f32> }` (serde): the seven fields `u, v, w, t, q, qc, qr` of the edge column along one edge, laid out `fields[(f * ny + j) * n + k]`.
  2. `Weather::edge_strip(&self, side: usize) -> Option<Strip>`: `side` is the index into `terrain::EDGES` (0 east, 1 west, 2 south, 3 north) of the edge it is for: its own edge column (`i = nx - 1`, `0`, `k = nz - 1`, `0`). `None` without forcing.
  3. `Weather` gains `inflow: [Option<(Strip, f64)>; 4]` (a strip and the weather time it arrived). `Weather::set_inflow(&mut self, side: usize, s: Strip) -> Result<(), String>`: `side` is the side of **this** grid the air comes in through (the opposite of the sender's: `side ^ 1`); the strip is refused whole when its `n`, `ny` or `cell` do not match this grid, `fields.len() != 7 * n * ny`, or any value is not finite; otherwise each field is clamped (wind to ±30 m/s as `sky.rs:174` and a comment saying so; temperature, `q`, `qc`, `qr` to the ranges the simulation keeps: read `saturation` at `:158-168` and `moisture` at `:938-985` and cite them in a comment) and stored with `self.time`. `clear_inflow(side)`.
  4. `advect`: where the backtrace leaves the grid (`:774-790`), if the strip for that side is no older than `INFLOW_FRESH` = 10 s of weather time, take `u, v, w, t, q, qc, qr` from it at the nearest column along the edge and the same level `j`; else today's formula values. A corner exit tries the x side, then the z side. Outflow and the pressure solve (`project`) are not changed.
  5. Tests: `a_bad_air_strip_is_refused` (NaN, infinity, a wrong `n`, a wrong `ny`, a wrong `cell`, a wrong length; an out-of-range value is clamped; after 30 minutes of weather with a clamped strip the grid is finite) and `an_inflow_strip_replaces_the_formula` (with a fresh strip carrying cloud water and rain the west edge columns get them; with a stale strip the result equals a weather that never had one, bit for bit). `a_plain_weather_steps_as_before` must still pass unchanged.
- **Acceptance:** `cargo test -p vox-core weather` -> pass; `cargo check -p vox-client --target wasm32-unknown-unknown` -> pass.

**E5b. `Air` on the link**
- **Depends on:** E1b, E5a.
- **Read:** `crates/vox-core/src/neighbour.rs` (as after E1a), `bins/vox-server/src/neighbours.rs` (as after E1b: `Links`, `Out`, `drain`), `bins/vox-server/src/lib.rs:366-402` (`Event`), `bins/vox-server/src/world.rs:1396-1406`.
- **Change:** `crates/vox-core/src/neighbour.rs`, `bins/vox-server/src/neighbours.rs`, `bins/vox-server/src/lib.rs`, `bins/vox-server/src/world.rs` (one arm).
- **Do:** `AirMsg { from: [i32; 2], strip: crate::weather::Strip }` and `Hail::Air` / `Answer::Air` appended (tags 7 and 8), cap `MAX_AIR_MESSAGE` = 16 KiB, tag constants and a round-trip, cap, wrong-tag and garbled test beside `link_messages_roundtrip_and_caps`; a latest-wins slot (`put_air`, `take_air`) in `Links`, sent by `drain` with the other lanes; the lossy budget counts it; `Event::Air { from, air }` with a do-nothing arm in `world.rs`.
- **Acceptance:** `cargo test -p vox-core neighbour && cargo test -p vox-server neighbours` -> pass.

**E5c. Exchange air every 2 s**
- **Depends on:** E5b.
- **Read:** `bins/vox-server/src/world.rs:1304-1320` (the weather step in `Event::Tick`), `:2410-2420` (`sides` in `border_in`), `bins/vox-server/src/lib.rs:1104-1105`, `crates/vox-core/src/weather.rs` (the E5a API), `bins/vox-server/src/world.rs:6488-6530` (`tile_world`).
- **Change:** new `bins/vox-server/src/air.rs`; `bins/vox-server/src/lib.rs` (`mod air;` and a field); `bins/vox-server/src/world.rs` (the `Event::Air` arm and one call in `Event::Tick`).
- **Do:** `impl WorldState { pub(crate) fn export_air(&mut self); pub(crate) fn air_in(&mut self, from: String, a: AirMsg) }`. `export_air` runs from `Event::Tick` every `AIR_EVERY` = 2 s: for each linked neighbour in direction `d`, `weather.edge_strip(d)` and `links.put_air`. `air_in` finds the one edge the sender lies across (as `border_in`; none or two: refused, logged once), checks `a.from` is that tile, and calls `set_inflow(side ^ 1)`; a refusal is logged once a neighbour. Test `air_exchange_between_two_tiles` (unit, two `tile_world`-style tiles in one process, strips passed by hand): set `qc` and `qr` in A's east edge column, export, feed B, step B for 20 s of weather time, and B's west edge columns hold cloud water; a B that was never fed holds none.
- **Acceptance:** `cargo test -p vox-server air_exchange` -> pass; `cargo test -p vox-core weather` -> pass (the numbers at `weather.rs:1210` unchanged).

### E6. One sky in the host

**E6. The host makes one sky for each planet**
- **Depends on:** E5c (so `world.rs` has one writer at a time). Nothing else depends on it.
- **Read:** `bins/vox-host/src/lib.rs:151-200` (`Atlas`), `:485-500` (`Host::start`), `:836-855` (`tiles_share_one_far_cache`), `bins/vox-server/src/lib.rs:224-236` (`far_cache`), `:318-326`,
  `bins/vox-server/src/world.rs:7782-7850` (`weather_from`, `planet_forcing`, `planet_sky`) and its callers at `:1011`, `:1637`, `:7894`, `:7898`.
- **Change:** `bins/vox-host/src/lib.rs`, `bins/vox-server/src/lib.rs`, `bins/vox-server/src/world.rs`.
- **Do:** `Config` gains `sky: Option<Arc<dyn vox_core::planet::PlanetWeather>>` (default `None`). In `Host::start`'s loop over atlases (`:491-495`), for an atlas with a planet set `a.base.sky = Some(Arc::new(Formula { planet }))`. `weather_from` and `planet_forcing` take the config's sky (`Option<&Arc<dyn PlanetWeather>>`); `planet_sky` returns it when set and otherwise builds one as now (the test hook stays). Test `the_host_shares_one_sky`: an atlas with a planet and two tiles; `Arc::ptr_eq` on their `cfg.sky`.
- **Acceptance:** `cargo test -p vox-host the_host_shares_one_sky && cargo test -p vox-server weather` -> pass (the planet weather tests in `world.rs` unchanged).

### E7. Docs

**E7. Docs**
- **Depends on:** E2f, E3, E4d, E4e, E5c.
- **Read:** this document, `docs/design/planet.md:195-232, 280-292`, `docs/decisions/0005-traversing-servers.md:60-76`, `docs/help/voice.md:20-40`, `AGENTS.md:150-156`, and the code each claim comes from.
- **Change:** `docs/design/planet-edges.md` (status `built (0.5.0)`, an *As built* section listing what differs from the text above), `docs/design/planet.md` (the *Not yet* notes at `:229` and `:288`),
  `docs/decisions/0005-traversing-servers.md` (an *As built (vox-7jh.2)* paragraph), `docs/help/voice.md` (one sentence: you also hear players across a planet tile's edge, within the same 16 m), `AGENTS.md` (the *World <-> world* bullet: poses, voice, edit wants and air now cross the link; the `vox-server` row: `ghosts`, `wants`, `air`).
- **Do not:** write release notes (the lead's), or touch `knowledge/`.
- **Acceptance:** `tools/dev/check_links.sh` -> all links ok; `grep -n "Nothing but a heartbeat" AGENTS.md docs/design/planet.md` -> no match.

### E8. A witness run

**E8. A witness crosses an edge with the links up**
- **Depends on:** E2f.
- **Read:** `tools/witness/orbit-fall.witness` (all), `tools/dev/witness.sh:36-70, 120-132`, `docs/design/witness.md:340-392` (script commands and conditions), `bins/vox-server/src/world.rs:2140-2160` (`over_edge`: a witness is not position-checked).
- **Change:** new `tools/witness/edge-cross.witness`.
- **Do:** a script that starts as `orbit-fall.witness` does (the fall to the planet's landing tile), then `edge east`, waits until arrived (`until not travelling`, `until ready`, `expect status In`, `expect world atlas-home`), takes a `shot`, then `edge west` and arrives again. Comments say why: the run has the neighbour links up (the tiles are one host) and a witness must cross without being exported or hurting the crossing. The harness runs one client only, so it cannot show a player across an edge; it guards the crossing.
- **Acceptance:** `tools/dev/witness.sh tools/witness/edge-cross.witness` -> exit 0 (needs a display and a GPU; the lead runs it).

### ER. Review

**ER. Review of the whole**
- **Depends on:** every bead above.
- **Does:** one `vox-reviewer` run: facts against the code and this document; the caps and checks (*Security*): every message refused as a stranger's; that nothing wakes a neighbour, counts a ghost or keeps a world awake; that a witness is never exported; that locks recover from poison; that no new clippy warning is added (`tools/ci/clippy_new.sh <base>`); that the wasm client check passes; and the tests above run.
- **Acceptance:** `cargo test --workspace` -> pass; `cargo check -p vox-client --target wasm32-unknown-unknown` -> pass; verdict `PASS`.

## Order

```text
parallel at the start (no shared files):  E0a  E0b  E0d  E4a  E5a
then:  E0c  ->  E1a  ->  E1b  ->  E1c
the wire: H3 -> P2 -> E2a (health, copy-paste, then this document; E2a can start once P2 has landed)
the vox-server track, one writer at a time on lib.rs and world.rs:
       E1b -> E2b -> E2c -> E2d -> E2e -> E2f -> E3 -> E4b -> E4c -> E4d -> E4e -> E5b -> E5c -> E6
then:  E7  and  E8 (after E2f)  ->  ER
```

E2b, E2c, E4b and E5a to E5b can be written beside the `world.rs` beads when they share no file with the one running (E2b and E4b each add one `mod` line to `lib.rs`: not while E1b or E2d runs).
