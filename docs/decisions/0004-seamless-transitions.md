# ADR 0004: Seamless transitions between worlds: falling from orbit into the sea

- **Status:** proposed; amended 2026-11-28 (preparing by time, waking the destination, the live
  echo, doorways that show their destination's state); traversing servers in general is [ADR 0005](0005-traversing-servers.md);
  **amended by [ADR 0008](0008-the-planet-and-limbo.md) (2026-12-02): the fall lands on the planet
  `home` (the yard, generated), not in the sea.** Read "the sea" in decisions 5 to 10 as `home`;
  the dark sea stays a hand-built world reached from the station.
- **Date:** 2026-11-28
- **Decider:** the owner
- **Builds on:** [world-network.md](../design/world-network.md) (tickets, atlas edges);
  [chunk-streaming.md](../design/chunk-streaming.md) (streaming, the far-field octree);
  [ADR 0001](0001-simulation-in-the-voxel-octree.md) (gravity as a world setting)
- **Beads:** epic `vox-81l`

## Context

The owner asked how a player can go from orbit down into the sea, onto the planet, **by
falling**: no doorway and no loading screen.

What exists today:

- **Orbit** (`data/levels/orbit.json`) is a station 250 km above the planet. The planet is drawn
  by the sky shader (`outdoors::orbit_limb`, `orbit_ground`, a fixed `ORBIT_KM`); it is not
  blocks. The Down Gate is a doorway to the sea.
- **The sea** (`sea.json`) is a surface world: water, stacks and a lighthouse, with the default
  height (-16 m to +48 m). Its Sky Door leads back up.
- **Going between worlds is a hand-off with a gap.** The client sends `Through`. The world asks
  the directory for a ticket, answers `Travel { url, ticket, arrive }`, and the client drops the
  connection, dials the new world, says hello with the ticket and starts at `arrive`. A ticket
  carries a position and a yaw: **no velocity**. An echo (a picture through the doorway) shows
  the far side first. Atlas edges (`edge:east` and so on) work the same way.
- **Falling has no top speed on the client and a hard one on the server.** The client
  accelerates at 22 m/s² without limit (`client/mod.rs` `GRAVITY`). The server's move check
  refuses falls faster than 70 m/s (`moves::MAX_FALL`). Below a world's floor you are put back
  at the spawn.
- Streaming by view radius and the far-field octree are planned, not built (vox-cti).

Real numbers to design against: a skydiver falls at about 55 m/s at terminal velocity. From
250 km, a real fall would take over an hour, and re-entry speeds are kilometres a second. The
fall has to be a designed experience, not a simulation.

## Decision

### The general mechanism: make before break

Every crossing between worlds (doorways, atlas edges, and the new vertical edges below) becomes
**seamless**, built from four parts:

1. **Prepare early, by time.** The server prepares a crossing when a player would reach it
   within the time a crossing takes to set up: speed × (connection setup + join + first chunks)
   + a margin. A walker at 3.2 m/s is prepared 10 to 20 m out; a faller or a vehicle much
   further. It asks for the ticket at once and sends `ToClient::Prepare { url, ticket, frame }`.
   `frame` says how the two worlds' coordinates meet: an offset in blocks, and later a turn.
   - **Wake the destination.** Preparing also starts the destination world if `vox-host` has
     stopped it (`--idle-stop`), so its start-up hides behind the approach. A whole container
     waking from sleep (up to two minutes on vox.fail) can't be hidden. It happens only when
     the site is empty, so never in the middle of a crossing.
   - Opening a WebSocket costs about three round trips (TCP, TLS, the upgrade): 150 to 300 ms
     on a home connection, before the join. The prepare distance covers it.
2. **Connect and stream before crossing.** The client opens the second connection in the
   background as an *arriving* player: not yet in that world, no avatar. It asks for chunks and
   far tiles round the expected arrival point (streaming, `View`). It draws them **in the
   current scene**, placed through `frame`, as part of the world below or beyond. They are not
   an echo on a quad.
   - **A live echo.** The arriving connection joins as a *watcher* first, the read-only mode the
     front page already uses. So a doorway shows the far side as it is now, with its players
     moving, its weather and its edits, instead of its level file. Nothing changes the moment
     you step through.
   - **Same host, one socket.** Between worlds on the same `vox-host`, the second connection
     can be a second world on the same WebSocket. The crossing is then a switch, with no new
     handshake (ADR 0005 step 3).
3. **Cross with state.** The crossing itself is decided by the origin world as now (`Through`,
   or `edge:down`). The ticket gains **velocity** and **facing**, so the destination starts you
   moving as you were. The client switches its poses to the new world, which already has its
   chunks on screen, and closes the old connection once the new world has accepted the ticket.
   No frame is drawn without a world.
4. **Fail safe.** If the destination isn't ready, because it's still connecting or the ticket was
   refused, the crossing waits rather than blanks. A walker is held at the edge; a faller slows
   and hangs in the haze. If it fails, they stay where they are, as today.

Tickets, `Travel` and the directory's travel API gain velocity and the frame, which means a
protocol bump. The new connection proves itself with the ticket exactly as now: one world, once,
for a minute.

*As built (vox-81l.7, vox-81l.3):* the four parts above are built as follows.

- **Prepare (1).** `Prepare` carries no ticket. The prepared link is a watcher without a ticket,
  centred where you will be in 3 s (`prepared_view`). The server sends `Prepare` about 3 s ahead
  of a crossing (`PREPARE_SECS`), at most once every 15 s per player per crossing (`PREPARE_EVERY`,
  below the client's 20 s hold, so a player still near is told again in time). A stopped
  destination on this host is woken at the same time. Velocity is taken over at least 50 ms, and a
  pose that jumps farther than the fastest plausible speed over 3 s (the world's `max_fall`, or 30
  m/s on foot) is a teleport, not a velocity. The way down is prepared the same way, with the
  straight-down frame (`down_way`). On the way down the ground below is drawn from the planet's
  own map (vox-81l.5) in the orbit's descent and on the landing tile until its far field and
  chunks take over, so the crossing doesn't change the look.
- **Connect (2).** The client keeps a prepared world for 20 s (`PREPARED_FOR`). Its chunks serve
  the doorway's echo (`prepared_echo`) and, at the crossing, are laid in over the carried scene
  (`carry_scene`). A prepared link is a watcher on the destination, so the destination's watcher
  cap is `max_watchers + max_players`.
- **Cross (3).** A frame that moves the world by whole chunks (an atlas edge) carries the old
  chunks and meshes through it, re-keyed and with their block names translated, until the new
  world's own chunks arrive. Any other frame (the way down) drops the old scene; the prepared
  world's chunks are what is on screen. With no prepared world, nothing is kept.
- **Fail safe (4).** After a crossing that keeps ground under the arrival point, you walk on
  borrowed ground for up to 6 s (`HELD_FOR`) while the new world's welcome is awaited; after that
  you wait as before. (Since 2026-12-25, only the first 8 steps, about 0.13 s, until the new link has
  said hello: the server's walk could not take more at once, `vox-1eg.20`.)

### Orbit to sea: two worlds, one fall

5. **A shared planet frame.** A world may say where it is on its planet: `"frame": { "planet":
   "home", "surface": [x, z], "altitude_m": a }`. The sea is at the surface (sea level at y = 0).
   The station is 250 km above the same place. Crossings between worlds that share a planet take
   their `frame` from this, so falling straight down from the station lands you in the sea below
   it.
6. **The sea gets a tall sky.** Its level's `bounds` reach 2 km up (8,000 blocks). Empty air
   costs nothing to store, since only built chunks are kept. The top of that sky is the sea
   world's **upper edge**.
7. **Orbit's empty space below the station is the high descent, compressed.** Below the
   station, the orbit world maps its height to a true altitude. Falling 8 km in the orbit world
   carries you from 250 km down to 2 km, on a log scale: fast where the air is thin, slower as
   it thickens. The sky, the planet's curve, the horizon's dip and the atmosphere's glow are
   drawn for the **true** altitude: `ORBIT_KM` becomes a value that changes, and the orbit and
   sea skies blend through 20 to 100 km. A re-entry glow (plasma and heat) wraps the player
   through the middle of it, which also hides the moment the planet's surface switches from the
   sky shader to real far-field tiles of the sea.
8. **The crossing is `edge:down`.** Reaching the bottom of orbit's descent (2 km true altitude)
   is a vertical edge, like the atlas's side edges. The sea world was prepared and has been
   streaming since the fall began (decision 1), so the player arrives at the top of the sea's
   tall sky, still falling, on the clouds and water they were already watching. From there it is
   real: 2 km at about 55 m/s is about 36 s, into the swell. The Sky Door's way up stays a
   doorway, and an *upper edge* back into orbit is possible later, for a lift or a rocket.
9. **Falling becomes a world setting.** Gravity, terminal velocity and the fastest fall the
   server accepts are per-world settings (ADR 0001 decision 6), shared by the client's body and
   the server's move check, so they can't disagree as 22 m/s² and 70 m/s do now. The sea: 9.81
   m/s² and 55 m/s. Orbit's descent: a fall speed set by the altitude mapping, with the move
   check reading the same mapping. Water slows a fall. Whether a fall onto solid ground hurts is
   left to a health decision.
10. **What you see on the way down** comes from the destination's own data, once streaming and
    the far field exist: the sea's far tiles and clouds from its weather grid, with
    simulation summaries (ADR 0001) colouring them. Before that, the planet stays the sky
    shader's, and the prepared sea world's chunks appear as the fall nears them.

### Doorways show whether the way is open

11. **A doorway shows its destination's state** before anyone reaches it. Its look comes from
    one of five states, each different in **colour and in motion**, so nobody needs to tell the
    colours apart. Coming close also shows a line of text naming the state.

    | State | When | How it looks | Walking through |
    | --- | --- | --- | --- |
    | **Open** | The destination is running and will take you | Today's look; a live picture of the far side once prepared (decision 2) | You cross |
    | **Waking** | The destination is stopped and starting (`--idle-stop`, woken by Prepare, decision 1), or its host is starting | The picture is gone; slow rings ripple out from the centre across the whole surface, quickening as it comes up | You're held at the sill until it's open (decision 4), then you cross |
    | **Unlinked** | Nothing answers: no such world, its host down or refusing, the directory unreachable, a ticket refused | Drained of colour: a cold grey with a faint violet edge, **still** (no shimmer, no ripple), a fine static in place of the picture | You bump gently back, with the text "The way to *name* is closed" |
    | **Restricted** | The world is there but not for you: a dungeon without your raid party, a full world, a world that needs sign-in | Amber, with a slow pulse and the picture faint behind it | You bump back, with the reason in general terms ("for a raid party") |
    | **Unknown** | Not checked yet (just arrived, a new doorway) | Today's faint look | As today |

12. **The world server decides a doorway's state, from what it already knows.**
    - The directory knows which worlds exist, when each last reported, and who is in which
      raid party.
    - `vox-host` knows which of its worlds are running and which are starting.
    - A Prepare's answer, or a failed one, says the rest.

    The server checks doorways that players are near when they approach, and every 30 s while
    anyone is near. It sends `ToClient::DoorState { portal, state }` (reliable, a few bytes)
    when a state changes, and the current states with the welcome. It rides the same protocol
    bump as decision 1.

    A state describes only that doorway's own destination, so it can't be used to probe for
    worlds. A restricted reason is told in general terms.

    *As built (vox-81l.8):* a stopped destination is woken when a player near its doorway is
    checked, at most every 30 s per world. So someone lingering by a doorway wakes its world
    again each time `--idle-stop` stops it: an idle world can cycle while anyone stands near a
    doorway to it. That is the price of the doorway being honest; Prepare by time (vox-81l.7)
    will narrow it to players actually heading through.
13. **Drawing it** extends the doorway's material: `PortalMaterial` gains a state and the time
    the state began, beside today's `params` (presence, echo ready, aspect, seed).
    `assets/shaders/portal.wesl` draws the five looks and blends between them over half a
    second, so a waking doorway opening up is itself a small event.

## Playtest and tuned numbers (vox-81l.6)

The fall from the station onto home was played locally on 2026-12-02, from Limbo through the
station's Hub, down orbit's descent, across `edge:down` onto `atlas-home-39-154` and onto the
yard's path: [fall-playtest-2026-12-02.md](../design/fall-playtest-2026-12-02.md), with the
pictures and the numbers as tuned (8 km of descent for 250 km to 2 km, 120 m/s in orbit's
descent, Prepare about 3 s ahead, arrival 2 km above the yard, about 33 s for the last 2 km). Decisions not met, or met another way, are listed there too.

## Options considered

| | Option | Verdict |
| --- | --- | --- |
| A | Keep doorways and loading gaps (today) | Rejected for this: the owner asked for falling, without a break. |
| B | One world from orbit to sea floor, 250 km tall, sparse | Rejected: different skies, gravity and weather in one world; positions far from 0 lose precision (needing a floating origin everywhere); one server for all of it; worlds can't be owned separately. |
| C | Three worlds stacked: orbit, an empty "sky" world, sea | Kept as a variant: a sky world is worth having only if the descent needs content of its own (weather to fly through, encounters). Two worlds first. |
| D | A cutscene or a fade between orbit and sea | Rejected: not falling. |
| E | Two worlds, a compressed high descent in orbit, a tall real sky over the sea, seamless crossing | **Chosen.** |

## Consequences

- **Good:**
  - The same make-before-break crossing makes doorways and atlas edges seamless too.
  - The fall from the station is one continuous experience into the sea below it.
  - Falling rules stop disagreeing between client and server.
- **Costs:**
  - Two connections at once for a few seconds per crossing: more memory, and a second join.
  - The protocol bump for `Prepare`, velocity and the frame.
  - The sky shader generalised to any altitude.
  - The descent mapping must be the same on the client, on the server's move check, and in the
    shader.
  - The fall is only as seamless as streaming makes it, so this depends on vox-cti.7 and .8 for
    the sea's chunks and .12 and .13 for its far tiles.
- **Open:**
  - ~~The descent's numbers (8 km, the log curve, 2 km): tune by feel.~~ Settled by the playtest
    (see *Playtest and tuned numbers*).
  - Whether you steer while falling, and how much.
  - Fall damage (with health).
  - Several stations or seas on one planet: the frame allows it, and the atlas could hang under
    the station.
  - What other players see: a falling player shows in the sea's sky only after their crossing,
    unless the sea also gets their poses while they're prepared.

## Beyond one crossing

Seeing and reaching across a border before crossing it is ADR 0005's: neighbouring servers share
their borders, each cell has one owner, and a gateway holds each player's single connection. This
ADR's crossing is its first step.

## Follow-up beads (epic `vox-81l`)

1. `vox-81l.1` Per-world falling settings: gravity, terminal velocity, and the fastest fall the
   server accepts.
2. `vox-81l.2` Tickets and travel carry velocity, facing and a frame; `Prepare` (protocol bump).
3. `vox-81l.3` Client: make-before-break crossings, doorways and atlas edges first (after
   streaming, vox-cti.8). Prepare by time, wake the destination, and the live echo through a
   watcher (`vox-81l.7`). Doorway states (`vox-81l.8`).
4. `vox-81l.4` The planet frame, the sea's tall sky, orbit's compressed descent, and `edge:down`.
5. `vox-81l.5` The sky at any altitude, and the re-entry glow.
6. `vox-81l.6` Review, and a recorded playtest of the fall from the station.
