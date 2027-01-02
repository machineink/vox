# Playtest checklist: 0.5.3 to 0.5.7

What to try after the 2026-12-06 playtest's fixes, one release at a time. Each item says what you
should see. The **Covered by** lines name a witness script that checks it on a local server:
`tools/dev/witness.sh [--directory] [--start <tile>] tools/witness/<script> <out-dir>`.

Play the latest release from the launcher, or the Windows zip of a pull request (its checks, under
**PR Windows client**). If something is wrong, open the launcher's **Diagnostics** page and press **Send a report now**. The report
carries `perf.json`, the game's record of the last hour. If it is slow, turn on **Capture performance
on next launch** there first: the next run records 30 s of play and the launcher sends `capture.json`
(frame times, the 1% low and the slowest frames) when the game stops. On a Steam Deck, the launch option `VOX_PERF_CAPTURE=60 %command%` does it from the start.

## 0.5.3: never stuck

- [ ] **Go through a portal and back twice** (orbit's "home" doorway to the yard, the yard's
  "station" doorway to orbit, and again). No "say hello first" and no reconnect loop. Each trip ends
  "In" the world, and you can move.
  - Covered by: `portal-return.witness` (with `--directory`). Locally the worlds load no signed
    packs, so vox.fail is the real test of this one.
- [ ] **Respawn**, from the menu and from Limbo. You come back and can move. If the connection
  dropped, Respawn rejoins.
- [ ] **A dropped connection** (turn the network off for a few seconds, then on). The game says
  "Reconnecting" and comes back by itself. A final reason (joined elsewhere, full) stays on screen.
- [ ] **Too fast for the server** (fly fast at a wall, or over a lag spike). "Moved back: the world
  did not accept that move" shows at most once every 5 seconds, and not when you die or respawn.

## 0.5.4: nothing changes

- [ ] Play as before. 0.5.4 only reorganised the code. Anything that changed is a bug.
  - Covered by: `smoke.witness`.

## 0.5.5: loading

- [ ] **Fly away fast from the yard** (faster than a run). The ground fills in ahead of you sooner,
  with fewer gaps than before.
- [ ] **Break a block of a house wall.** Its shadow follows at once, not a few beats later.
- [ ] **Trees.**
  - Walking away, a tree fades from its near look to its far one instead of popping.
  - Trees reach farther (96 m) and fade out at the edge.
  - Grass and flowers fade before their reach.
- [ ] **F3** shows the performance overlay: frame times, GPU time, meshing, what is arriving, the
  connection. Press F3 again to hide it.
- [ ] **On your machine** (9800X3D, RTX 5080), run `tools/dev/perf_bench.sh` from the repository on
  Windows (Git Bash) or WSL with a GPU, and send the two summaries. They are the "after" numbers
  0.5.5's notes could not measure there.

## 0.5.6: movement

- [ ] **Walk and run.**
  - Faster: walk 4.5 m/s, run 7.5 m/s.
  - You speed up and stop with grip, not like skating.
  - Turning is quick, and the overhead camera steers you while you walk.
- [ ] **Your character** walks and runs at the pace you move, falls when you fall (through the top of
  a jump), and stops striding against a wall. Flying low animates.
- [ ] **Grass and flowers** barely slow you. Tree crowns slow you some.
- [ ] **Drop from orbit.** The sun's hour on landing is the hour you left; there is no jump. Crossing
  a tile edge never jumps either.
  - Covered by: `orbit-fall.witness`, `edge-cross.witness`.

## 0.5.7: buildings

- [ ] **Walk or fly onto a tile no one has visited.** You find farmsteads (a house and a well),
  cabins and ruins on level ground. The houses are planks in forests, stone in the mountains and
  sandstone in the desert. You can walk in through a door 2 m high.
  - Covered by: `settle-farmstead.witness` (tile `atlas-home-37-151`) and `settle-ruin.witness`
    (`atlas-home-37-153`). Pictures are in `docs/screenshots/settlements/`.
- [ ] **Tiles visited before** are unchanged: no building appears on top of what anyone built.
- [ ] **Trees and grass** don't grow inside a house or on its pad.
- [ ] **Lanternford's doors** are taller than you (2.25 m on a house, 3 m on a hall), and its counters and
  tables come to your waist or below.
  - Covered by: `city-door.witness`.

## M1: The Crypt's Heart (one quest, from above)

`m1.witness` through `tools/dev/m1_accept.sh` checks the quest's steps, the Warden's lines, that
you arrive at the crypt's own entrance, the boss kill, the boss's coins and the reward (a ring and at least 130 more
coins; the Warden says 150). It teleports between places. Walking the way (to the doorway, through the crypt to the boss, and
out), the journal panel (the Heart is shown there, not in the bag), the minimap marker, arriving back at the gate and the log-out are checked by hand.

- [ ] **The view from above is the default.** The game starts looking down on your character.
  - Covered by: the test `start_camera` in `crates/vox-world/src/client/camera_modes.rs` (the
    default view); `tools/dev/topdown_bench.sh` measures its frame time (the gate in
    `docs/design/m1-plan.md`).
- [ ] **Take the quest.** The Warden stands beside you where you start in the yard. Talk, choose
  "Any work?", then "I will do it." The journal (J) lists the quest.
- [ ] **Follow the marker** to the doorway east of the yard and go through. The quest moves on to
  its next step.
- [ ] **Walk the crypt.** You arrive in its entrance room, and from above you can see yourself, the rooms
  and the monsters all the way to the boss. No wall can be climbed.
  - Covered by: `level_the_generated_crypt_has_no_way_up_onto_the_rock` (`crates/vox-format`) for the walls.
- [ ] **Defeat the Crypt Lord.** The journal moves on to leaving through the door you came in by,
  you hold the Heart, and the coins the boss drops reach your bag.
- [ ] **Leave and hand it in.** The exit door brings you back to the gate on the planet, the
  Warden's marker shows, and handing in the Heart pays 150 coins and a ring. The quest is done.
- [ ] **Leave and come back.** Log out and in again mid-quest: the step and the Heart are still there.

## After the checklist

The next build slice of the connected world (ADR 0020, `docs/design/one-world.md`) waits for your
choice. The recommended order:

1. Measure a crossing.
2. Orbital drop anywhere.
3. Keep the connection across a crossing.
4. A personal instanced space.

[docs/design/one-world.md](../design/one-world.md), section h, has the options.
