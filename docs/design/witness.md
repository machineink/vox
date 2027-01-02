# Design: the witness

Status: **built (0.5.0)** · 2026-12-04, on the branch `fix/0.4.3-play`. Steps W1 to W7 are built; W6, the production run,
passed against vox.fail on 0.5.2 (2026-12-06, see "As built"). Each step in section 8 was a bead for `vox-writer` (see [AGENTS.md](../../AGENTS.md), "Models and
subagents"). Numbers marked **proposed** are starting points, not measurements. Items marked **owner**
need a decision from the owner before the step that depends on them starts.

Related: [support-bundles.md](support-bundles.md) (the style of this note),
[signed-packs.md](signed-packs.md) (the directory's other operator-named role, pack moderators),
[planet-edges.md](planet-edges.md), [health.md](health.md), [copy-paste.md](copy-paste.md) and
[char-decay-and-far-state.md](char-decay-and-far-state.md) (the 0.5 notes that share one protocol bump to
18), [fall-playtest-2026-12-02.md](fall-playtest-2026-12-02.md) (the fall, run locally with
`--trust-moves`), ADR [0004](../decisions/0004-seamless-transitions.md) (crossings) and
[0008](../decisions/0008-the-planet-and-limbo.md) (the planet and Limbo).

## Summary

A **witness** is a test character with extra reach. It signs in like anyone, but it can go to any place
in any world at once, on the real servers, and it can only look. It cannot build, use, claim, earn,
talk, or be counted as a player. Other players see it as a faint, hollow outline. A client mode
(`vox-client --witness --script <file>`) drives it from a script and writes a log, pictures and an exit
code, so a bug that needs a long trip can be run again by a machine.

Three rules hold the design together:

1. **The server decides.** A client that says it is a witness is nothing. The world checks a signed
   role from the directory, the same way it checks a sign-in.
2. **Look, never touch.** Every power is a way to be somewhere or to see. None changes a world.
3. **The real path stays real.** A witness still crosses worlds with a ticket from the directory. Only
   the checks of where it stands are skipped, so the crossing code that players use is the code under test.
   That holds only on a run that has a directory. A local run with no directory has no tickets (section 2,
   "Local play"), and proves the physics and nothing about tickets.

## 1. Goal and non-goals

### Why

Two bugs from 2026-12-04 could not be reproduced:

- **The orbit fall.** Falling from orbit's floor through `edge:down` onto the planet tile
  (`atlas-home-39-154`) gets stuck. The production logs show the client never connected to
  `/w/7781/ws`. Orbit's way down is in `data/worlds/orbit/world.ron:173-177` (`"down": {"url": ":7781",
  "y": 8000}`); its floor is `bounds.lo.y = -32064` (`world.ron:4-7`); it falls at 9.81 m/s² up to 120 m/s
  (`world.ron:178-181`). A run from the station takes about 73 s
  ([fall-playtest-2026-12-02.md](fall-playtest-2026-12-02.md)).
- **The portal re-entry loop.** You arrive facing the way you went in, and walking on takes you back
  through the portal.

Local runs cannot get to the right place fast. A `goto` (`crates/vox-world/src/client/commands.rs:20-25`)
only moves the client's body. The server then checks each pose against a distance budget
(`crates/vox-core/src/moves.rs`, `MAX_SPEED`, `MAX_RISE`, `MAX_FALL`) and answers a jump with
`ToClient::Correct` (`bins/vox-server/src/world.rs:5271-5315`). Doorways, edges and the way down are
refused unless you stand at them (`world.rs:1976`, `world.rs:2022`, `world.rs:5225`). The only switch that
lifts this is `--trust-moves` (`bins/vox-server/src/flags.rs:62`; used at `world.rs:1693`, `1976`,
`2022`, `5225`, `5273`). That switch is for test worlds. Production must not use it, and the bugs are
about production.

### Goals

- Reach any place in any world, on production, within seconds, as a character the world knows.
- See what a player would see there, and take pictures of it.
- Run the same trip again from a script, with a pass or fail.
- Be nearly invisible to other players: a faint outline, no name, and no effect on what they do. That
  means no push, no voice, no "is here" or "left" notice, and no place in a count or a list.

### Non-goals

- Not an admin. A witness cannot edit, fill, use, claim, change the weather, or moderate.
- Not a way to skip checks for players. The move check, the door check and the rate limits stay as they are.
- Not a bot framework. The script has a handful of commands (section 5).
- Not a replacement for `--trust-moves` in local test worlds. That stays.
- No change to how a player signs in or what their token holds.

## 2. Who is a witness

### On the directory

An account is a witness when its number is in a new table, `witnesses (account INTEGER PRIMARY KEY)`,
beside `pack_moderators` (`bins/vox-directory/src/state.rs:93`). It is filled from a flag at start, like
pack moderators (`bins/vox-directory/src/main.rs:187-192`, `add_pack_moderator` at
`bins/vox-directory/src/packs.rs:138-143`): `vox-directory --witness <name>` (repeatable). The name must
be an existing account (`crate::people::named`, as `add_pack_moderator` uses it).

One difference from pack moderators, on purpose: pack moderators are added with `INSERT OR IGNORE` and
stay. The witness table is **cleared and refilled from the flags at each start**, so removing a flag and
restarting the directory removes the role. That is the revocation (section 6).

### In the signed token

A witness needs a world to know it is one, with no call to the directory (worlds hold only the public key;
`crates/vox-core/src/auth.rs:1-6`). Two ways were weighed:

- **A new `Claims` field.** `Claims` is postcard, which has no field names. A field added at the end
  makes an old world still read a new token (postcard ignores trailing bytes), but a new world could not
  read an old token. And a `Ticket` holds `Claims` first and `world` after it (`auth.rs:81-95`), so a field
  in `Claims` moves every later field and breaks every old world on every ticket. Refused.
- **A separate signed role, with its own prefix.** Chosen. Nothing about player tokens changes.

The design:

| | Player | Witness |
| --- | --- | --- |
| Token | `v1.<claims>.<sig>` (`auth.rs:53-57`) | `w1.<claims>.<sig>`, claims as `Claims`, signed over `b"vox witness\0"` + body |
| Ticket | `t1.<ticket>.<sig>` (`auth.rs:98-102`) | `wt1.<ticket>.<sig>`, `Ticket`, signed over `b"vox witness ticket\0"` + body |
| Lifetime | `LIFETIME` 24 h; `TICKET_LIFETIME` 60 s | witness token **15 min** (proposed, `WITNESS_LIFETIME`; see "Revocation" in section 6); ticket 60 s |

The signing **domain** matters, and it has to hold in both directions. A `v1` signature covers the body
alone (`auth.rs:55`). Without a domain, an attacker could take a player's `v1` token, change the prefix
to `w1`, and the signature would still hold. The ticket already signs over `TICKET_DOMAIN` (`auth.rs:28`,
`100`) for the same reason.

The other direction is not covered by a domain alone. A `w1` signature covers `domain + body`, and
`verify` checks the body alone, so `v1.<b64(domain + body)>.<sig>` verifies as a player token if
`domain + body` happens to decode as `Claims`. For `b"vox witness\0"` it would decode as an account with
a 111-byte name, which length and UTF-8 checks make impractical, but `TICKET_DOMAIN` has the same shape
today and nothing guards it. So the witness domains are chosen so that they cannot decode as `Claims`:
each starts with ten `0xFF` bytes, which postcard refuses as the first field (a `u64` varint), followed by
the text (`b"vox witness\0"` and `b"vox witness ticket\0"`). The text still differs at the same byte, so
neither domain is a prefix of the other. The old `TICKET_DOMAIN` is left as it is: changing it would
break every ticket in flight. As a second guard, `verify` rejects a body that starts with `TICKET_DOMAIN`
or either witness domain. W1a tests all of it (see W1a).

Compatibility:

- **Old worlds** refuse a witness. `verify` accepts only `v1` (`auth.rs:62`), and `is_ticket` is true only
  for `t1.` (`auth.rs:105-107`), so a `wt1.` ticket falls to `verify` and fails with "not a sign-in token".
  That is the safe default: an old world never takes a witness for a player.
- **Old clients** never meet a witness token. Only the witness client holds one.
- **`peek`** (`auth.rs:137-140`, a client reading its own name) takes the middle part and decodes `Claims`.
  It works on `w1.` tokens as they are.
- The wire format of `Hello` does not change: its `token` is a string (`crates/vox-core/src/wire.rs:257-265`).

New functions in `vox-core::auth`: `sign_witness`, `verify_witness`, `sign_witness_ticket`,
`verify_witness_ticket`, `is_witness_ticket`, each next to its player twin and with the same checks
(expiry, "from the future", finite `arrive`, and for a ticket `expires <= issued + TICKET_LIFETIME`, as
`verify_ticket` does at `auth.rs:124`). A witness token also needs `expires <= issued + WITNESS_LIFETIME`,
so a signer's mistake cannot make a long-lived witness token.

### How a witness gets its token

`POST /api/witness/token` on the directory (next to `POST /api/token`, `bins/vox-directory/src/state.rs:280`;
the handler beside `launch_token`, `bins/vox-directory/src/routes.rs:244-262`). It needs the session of a
signed-in account that is in `witnesses`. Anyone else gets 403. It answers `{ token, expires, name }`.

The witness client signs in with `POST /api/signin` (name and password: `routes.rs:87`) and then asks for
the token. The password comes from the environment (`VOX_WITNESS_PASSWORD`), never from the command line.
The client may also be given a token it was handed (`VOX_WITNESS_TOKEN`), for a run that has no password.

The route is rate-limited as `POST /api/signin` is (`d.tried(..)` by address and by name, `routes.rs:95`),
so a guessed password and a stream of token requests both stop.

There is no command that mints a witness token from the signing key. The key stays in the directory.

### On a world: tickets

`travel` in the directory (`bins/vox-directory/src/game.rs:1566-1617`) builds a `Ticket` for an account.
For an account in `witnesses` it signs a `wt1.` ticket instead of a `t1.` one. The world it arrives in
admits a `wt1.` ticket once, as for `t1.`: the nonce list in `Gate::used`
(`bins/vox-server/src/connection.rs:30-38`) is shared.

A witness whose row was removed in the meantime gets a plain `t1.` ticket, and arrives as a player at the
arrival point. That is safe, and the 60-second ticket makes revocation take effect on the next crossing.

The directory also refuses some trips for a witness (section 6, "What a witness can still affect"): a
`dungeon:` portal, and an atlas tile the operator has not listed.

### On a world: admitting

`admit` (`connection.rs:57-80`) grows a `witness: bool` on `Admitted` (`connection.rs:45-51`):

- `w1.` token with a good signature: `witness: true`, `account: Some(..)`.
- `wt1.` ticket: `witness: true`, `arrive: Some(..)`.
- A world started with `--no-witness` refuses both ("this world does not take witnesses").
  Worlds take witnesses by default (the owner asked for production to, **owner**: section 9, point 1).
- One witness account holds one place in a world: a new connection from it **replaces** a live one (the
  old one is closed), so a reconnect or an orbit -> yard -> orbit loop is never refused while the old
  connection is still being cleaned up. Across worlds the world cannot tell; the short token life and the audit log are
  the limit there.

### Local play

Without a directory there are no accounts. `vox-server` and `vox-host` take `--witnesses <name>[,<name>]`:
a guest whose name is in the list is a witness. It is checked in `admit`'s no-key arm
(`connection.rs:57`, the `let Some(key) ... else` line), and the flag is **refused with `--directory-key`
and with `--directory-url`**, as `--editors-all` is (`bins/vox-server/src/flags.rs:66-68`), because a name
is not a proof. It is refused again in `Server::start`, for a `Config` built in code, as `editors_all` is
(`bins/vox-server/src/lib.rs:573-575`, tested at `lib.rs:1156-1165`). `vox-host` takes the same flag
through `vox_server::flags`.

A local witness has no account, so it gets no tickets: `send_on` answers a plain `Travel` with
`ticket: None` (`world.rs:1719-1731`), and the client rejoins by name. So a run with no directory skips
the ticket path, and a production symptom that may be a ticket, auth or world-wake fault ("never
connected to `/w/7781/ws`") cannot be shown by it. A local run without a directory **proves physics
only**: the doorway maths, the carried facing, the fall's speed. To test tickets locally, run a local
`vox-directory --witness <name>` with `vox-server` or `vox-host` started with `--directory-key` and
`--directory-url`; step W5 does this. Production (W6) covers the real servers.

## 3. What a witness may do

The world keeps a `witness: bool` on `Player` (`bins/vox-server/src/lib.rs:721`) from `Admitted`.

### May

| Power | How | Where |
| --- | --- | --- |
| Go anywhere in the world | The move check is skipped for that player only. The bounds guard stays. | `world.rs:5271-5280` |
| Cross from anywhere | `Through { portal }`, `edge:*` and `edge:down` skip the "are you at it" test. A ticket still comes from the directory. **But the world takes the door's arrival from the witness's last `Pose`, not from the client**: `trip_door(&portal).zip(at)` (`world.rs:5221`), then `door.carry(at, side)` (`world.rs:1853`, `portal.rs:119-124`). `edge_way` and `down_way` also use `at`. A witness 27 blocks from a doorway arrives offset by the same 27 blocks, from a pose that may be stale. So a script must stand at the doorway first (see below). | `world.rs:1976`, `2022`, `5225` |
| Join any world directly | Connect to `/w/<id>/ws` with the witness token. No ticket needed. A signed-in witness starts at the spawn, as a signed-in player does (`world.rs:1693`), and the move check that would follow is skipped. | `world.rs:1693` |
| Stream the world | `View`, as any player. | `world.rs:5183` |
| Respawn | `Respawn`, so the way back to Limbo is testable. | `world.rs:5160` |
| Waypoint trips | `GoTo` and `GoToFar` (the script's `travel <name>`), from a waypoint the witness stands at, to any waypoint without having found it (waypoints.md). | `world/waypoints.rs` |

**Teleport is `Pose`, not a new message.** The `Pose` handler already refuses anything outside the world's
bounds plus a margin (`world.rs:5264-5270`), and runs the move check only when `trust_moves` is off
(`world.rs:5271-5280`). For a witness the check is skipped, so a `goto` in the client followed by the next
pose is a teleport. Reasons to choose it over `ToServer::Teleport`:

- No wire change, so no part of the teleport waits on the protocol bump.
- The server cannot be asked for a place it would not otherwise allow: the bounds guard is the same.
- The client's `goto` already exists and sets `w.body.pos` (`commands.rs:20-25`).

The fall to Limbo (`world.rs:5250-5262`) still applies to a witness below the floor. It is the real
behaviour, and a script can test it.

**Crossing from afar is not a player's crossing.** Two ways to make it one were weighed:

- The server snaps a witness's `at` onto the door for a `Through`. Simple, but then the witness's trip
  differs from a player's in the one place the bugs live, the arrival.
- **The script goes to the sill first (chosen).** `goto` to the doorway's `at`, `wait` for a pose or two
  to reach the server, then `through`. The server's arrival is then a player's, so it tests the player's
  path. The scripts in section 5 do this. `through`, `edge` and `down` with no `goto` before them still
  work for a witness, and arrive offset, which is useful to nobody; the runner warns in the log when a
  `through` follows no `goto` or `walk` in the same world.

### May not

Everything else a player can send is dropped on arrival, at the top of `message`
(`world.rs:5096`): a witness's `Edit`, `Fill`, `Put`, `Remove`, `Build`, `Unbuild`, `PutScript`, `Use`,
`UseBlock`, `Climate` and `Voice` do nothing. Each kind is counted and logged once per connection. The
list in the code is an **allow-list**: only `Pose`, `Through`, `View`, `Respawn`, `GoTo` and `GoToFar` are handled, so a
variant added later is dropped until someone allows it.

| Thing | Rule |
| --- | --- |
| Edit, fill, use, claim a plot | Dropped. |
| Earn Authority | A witness is not in `report_players` (`world.rs:1153-1175`), so nothing is paid and nothing is reported. |
| Chat, voice | `Voice` from a witness is dropped (`world.rs:5319`). A witness also **hears no nearby voice**: `others` there takes every player (`world.rs:5326-5333`), so the witness is left out of it. |
| Reach an objective | A witness's `Pose` onto an objective would call `self.reach(None)` (`world.rs:5304-5306`), which sets `reached`, tells everyone, and sends every present account (the witness's too) to the goals (`world.rs:2388-2397`). That ends a raid. The check is skipped for a witness. |
| Be seen by a script | A witness is left out of the player lists a Luau script gets (`PlayerInfo`, `script_host.rs:77`; the `player` lookup at `world.rs:10178`) and out of `tell_struck` (`world.rs:3261`), so a script can neither see it nor be told about it. |
| Push others | A ghost has no body for the others' push: the client leaves it out of `others_at` (section 4). |
| Change the weather or time | `Climate` dropped. Its own time of day is the world's. |
| Count as a player | Not in `max_players` (`world.rs:1669`, 100 by default, `lib.rs:281`). A witness has its own cap, `max_witnesses` (4, proposed). Not in the status page's name list (`world.rs:1223`). |
| Be in a friend list or a presence report | Not in `report_players`, so the directory never hears of it. (How friends read presence was not checked; step W2c checks it.) |
| Open doors, press plates | Not counted in the door check (`world.rs:1901`) or the plates' list of feet (`world.rs:2947`). |
| Take the editor's rights | `send_rights` is not asked for it, and the directory is not asked for its role (`world.rs:1707-1713`). |

**Triggers (scripts).** Recommendation: **off**. A witness raises no trigger events (enter, use, and the
rest of `docs/design/scripting.md`), so a script in a world cannot be fired by the tester. Off keeps a
production test from setting off a world's own scripts. A per-run switch would need the witness to ask the
world, which is a wire change; instead it is a **world flag**, `--witness-triggers` (off by default), for a
test world that wants to see the triggers fire. (**owner**, section 9, point 4.)

Step W2c lists every place `self.players` is walked in `world.rs` (about 36) and decides each one. Those
named above are the ones found so far. Step W2b makes the rules about moves and messages; W2c is the
audit of what is left.

## 4. What others see

### The ghost

Other players see a witness as a **black ghost cat** (owner, 2027-01-02; before that, a faint hollow
outline of the avatar's own model). Whatever the witness asks for or its account names, the server
sends every witness the look `models/cat.glb` with nothing worn (`connection::look_bytes`,
`WITNESS_MODEL`), and the witness's client uses the same model, so its own picture matches.

Drawn with its own material (`vox-world`, the `ghost` module and `assets/shaders/ghost.wesl`):

- **Smoke.** The body is near-black smoke (`GHOST_COLOUR`). Two octaves of value noise drift up
  through it, and it thins and thickens slowly, so it is never quite solid. Alpha is about 0.18 to
  0.6 in the body and up to 0.85 at the edge (`pow(1 - |N.V|, 2)`), which is the densest part.
- **A cold sheen at the edge** (`pow(edge, 4)`, a dim blue-violet) so a black cat still shows at
  night and in space.
- **Blended, no depth write, no shadow.** The meshes are marked so they cast no shadow, and the
  material writes no depth, so the ghost never hides anything and never throws a shadow on the ground.
- **No texture.** The material ignores the model's own textures.
- **No name tag.** Others cannot tell who it is. (A dim "witness" tag was considered and left out: a tag
  draws the eye. **Owner**, section 9, point 3.)

### How the server marks it

A new message, **`ToClient::Ghost { player: u32 }`**, appended after the last variant of `ToClient`
(`wire.rs:465`, `ScriptDone`, or after whatever the other 0.5 notes append before it). It is sent after the
`Joined` for that player, to every player and every watcher, and to a player joining later with the rest of
the room (the loop at `world.rs:1621-1624`; `broadcast` at `world.rs:1408-1430` already copies messages to
watchers).

`Joined` for a witness carries **no real name**: the server sends the name `witness`. The real name
stays in the server's log. `Joined`'s encoding does not change.

A client that receives `Joined` spawns the remote (`crates/vox-world/src/client/receive.rs:659-678`) and
says "<name> is here". On `Ghost` it marks that entity with a `GhostLook` component. A system gives every
mesh under it the ghost material once the model's scene has loaded (a glTF scene spawns its meshes some
frames later, so the mark cannot be applied at `Joined`). Because the mark comes after the notice, the
client drops the "is here" notice when `Ghost` for the same id follows it in the same batch. The "left"
notice (`ToClient::Left`, `receive.rs:682-689`) is dropped for a player marked as a ghost. A ghost is not
in the control page's `players` list (`commands.rs:164`, `players()` at `client/mod.rs:1701`).

**A ghost does not push.** The remote players feed `push_from_others` (`controls.rs:481-482`, fed by
`others_at`, `client/mod.rs:1597`), so a ghost would shove a player it stands among. A player marked as a
ghost is left out of `others_at` (the `Other` struct is at `client/mod.rs:337`). It still draws.

### Until the ghost exists

Step W2 (server rules) ships before step W3 (the ghost). In between, a witness is **invisible**: the
server sends no `Joined`, no `Pose` and no `Left` for it to anyone. This is the safe state, and it needs no wire
change. W3 turns it into a ghost.

### The witness's own view

Normal. The witness sees the world, the others (as they look to anyone) and the weather as a player does.
It sees other witnesses as ghosts.

## 5. The harness

### The command

```
vox-client --witness --world <url> --script <file> --out <dir>
           [--directory <url> --witness-login <name>]
```

With `--witness` and no `--directory`, the client joins as a guest named by `--name`, which a local
world started with `--witnesses` takes as a witness (section 2, "Local play").

`--witness` starts the client in witness mode, one of two ways to run a script (the other is player mode,
below): no intro (as `--no-intro`), no settings written, and the
witness token in place of the player's (the client's `--token` and `VOX_TOKEN` are for launch codes:
`bins/vox-client/src/main.rs:111-114`). `--script` runs a script. `--out` is a folder for the log and the
pictures. The client needs a display and a GPU, as `tools/dev/support_e2e.sh` does; a headless runner
needs a virtual display (**unverified**: not tried here).

`tools/dev/witness.sh --start <world-id> <script>` starts the client in that world (`/w/<world-id>/ws`)
instead of the default start. A script that starts in a planet tile (such as `atlas-home-5-35`) does not
go through `home` first. The id is checked to be lower-case letters, digits and dashes.

### Player mode

The local rig for it is `tools/dev/m1_accept.sh`: it makes the player account and runs the host with
`--instances`, `--trust-moves` and `--solo-dungeons`.

A witness may not enter a dungeon (the directory refuses it one), and the server allows it only a few
messages (it may not cast an ability or pick up a drop). To walk a quest the way a player does, a script
runs as a normal signed-in player:

```
VOX_PLAY_PASSWORD=<password> vox-client --play-login <name> --directory <url> --world <url> \
           --script <file> --out <dir>
```

- `--play-login <name>` signs in to the directory with `POST /api/signin` and then `POST /api/token`: the
  player's own launch token, not a witness token. It needs `--directory` and `--script`, and it cannot be
  used with `--witness` (each is an error, exit code 2). `--witness` alone behaves as before.
- The password is read only from `VOX_PLAY_PASSWORD`, never from the command line. It is sent only to the
  `--directory` given (in either form, `--directory <url>` or `--directory=<url>`), over `https://` (plain
  `http://` only for `127.0.0.1` and `localhost`), and never to the log. The token is not saved or logged
  either, and the session is signed out once the token is fetched.
- As with `--witness`, no intro is played and no settings are written.
- A teleport (`goto`, `goto_agent`, `goto_portal`, `goto_marker`, a `pickup` or `fight` that closes in)
  is checked by the server's move rules for a player, which a witness skips. A world that runs the script
  needs `--trust-moves`, or the server sends the player back.

### Script commands

One command per line. `#` starts a comment. Numbers are blocks, as the client's commands are
(`crates/vox-world/src/client/commands.rs`); seconds are real time.

| Command | Does | Built on |
| --- | --- | --- |
| `goto x y z` | Teleport (a `Pose` the server does not check) | `world:goto` (`commands.rs:20`) |
| `land x y z` | Teleport, then waits up to 30 s for the ground under the target to stream in (a WARN if it does not), and teleports again so the body stands on it. If the world has changed or a crossing has begun in the meantime, it does not teleport again and ends at once | `world:goto` (`commands.rs:20`); the wait is `ground_loaded` in `witness.rs` |
| `look yaw pitch` | Turn, in degrees | `world:look` (`commands.rs:26`) |
| `wait s` | Wait `s` seconds | none |
| `walk forward\|back\|left\|right s` | Push the stick for `s` seconds (at most 30) | `world:walk:x:y:s` (`commands.rs:105-110`) |
| `through name` | Go through the portal `name` of this world | `world:portal:<name>` (`commands.rs:33`, `portals.rs:676`) |
| `edge east\|west\|south\|north\|down` | Ask the crossing at this edge, from where you are | `ToServer::Through { portal: "edge:..." }` (`world.rs:2013`) |
| `travel <name>` | Ask to travel to the waypoint `name`: a `GoTo` if this world has it, else a `GoToFar` (a planet's other tile) | `ToServer::GoTo`, `GoToFar` (waypoints.md) |
| `until <condition> s` | Wait up to `s` seconds for the condition; fail on timeout | the state in `commands.rs:136-180` |
| `expect <condition>` | Check now; fail if false | the same |
| `shot name` | Save `<out>/<name>.png` | the screenshot system (`bins/vox-client/src/lib.rs:362-435`) |
| `fail text` | Stop with the exit code 1 and `text` | none |

The play commands are for a player-mode script (`bins/vox-client/src/witness/play.rs`). A name may have
spaces and matches a part of an agent's name, in any case.

| Command | Does | Built on |
| --- | --- | --- |
| `camera <mode>` | Set the camera mode (`camera diablo`) | `world:camera` |
| `talk <name>` | Talk to the nearest talkable agent with that name; fails, listing the names seen, if there is none | `ToServer::Talk` |
| `choose <n>` | Pick line `n` (from 1) of the open dialogue; fails with `choose: no open dialogue` if none is open (wait for the line first: `until dialogue <text> s`) | `ToServer::Choose` |
| `goto_agent <name>` | Teleport one block from the nearest agent with that name; fails, listing the names seen, if there is none | `world:goto` |
| `goto_portal <name>` | Teleport one block from the nearest portal in this world whose name contains the text (any case) | `world:goto` |
| `goto_marker <quest>` | Teleport to the quest's marker; fails, listing the quests and markers seen, if it has none | `world:goto` |
| `fight <name> <s>` | Face the nearest agent with that name and cast the first ability of the warrior kit at it, once per its ready interval (the longer of the cooldown and cast plus recovery), going to it when it is out of reach. Ends when the agent is gone after it was seen; fails after `s` seconds | `ToServer::Ability` |
| `pickup` | Ask for the drops within 3 m, after going to the nearest one if none is; at most three rounds, and it never fails (check with `bag gained`). With no drops left it passes at once | `ToServer::Pickup` |

The play verbs reach the server through the client's own commands (`talk:<agent>`, `choose:<agent>:<i>`,
`pickup:<drop>`, `ability:<id>:<agent>:<x>:<y>:<z>`; `crates/vox-world/src/client/commands.rs`), because
the script runner cannot send messages itself.

Conditions (the names are the control page's state: `commands.rs:136-180`):

- `status <text>`: the `status` field starts with `<text>`. It is `In <world>` when the world has
  answered (`receive.rs:617`) and `Can't reach the world: <why>` when a trip failed (`receive.rs:110`,
  `731`).
- `ready`: `ready` is true.
- `travelling`: `travelling` is true (use `expect not travelling`).
- `near x y z r`: `pos` is within `r` blocks of the point.
- `world <text>`: the `world` field contains `<text>`.
- `url <text>`: the world's address (`url`) contains `<text>`. **Do not use it to mean "arrived".** The
  client sets `url` when a trip *starts*, before any connection is made (`client/mod.rs:1073`; the test at
  `receive.rs:1179-1180` asserts `url` and `travelling()` together). `until url /w/7781/ws` passes while
  the connection is still being made, which is the very bug being hunted.

Play conditions, from the client's quest log, dialogue, agents and bag:

- `quest <id> step <step>`: the quest is on the step with that id; `quest <id> done`: it is finished.
- `dialogue <text>`: the open dialogue's line contains `<text>` (case matters).
- `agent <name> within <n>`: an agent with that name is within `n` blocks.
- `portal <name> within <n>`: a doorway with that name is within `n` blocks.
- `bag <item> <n>`: the bag holds at least `n` of the item (`coin_copper` is the purse).
- `bag gained <item> <n>`: it holds at least `n` more than when the first inventory arrived. Use this for
  coins: a new account starts with 100, so the plain form passes at once.

`not` may precede any condition. **Arrived** means `until ready`, then `expect not travelling`, then
`expect status In`. Every `goto`, `land`, `through`, `edge` and `walk` is preceded by `until ready` and
`expect not travelling`: a `goto` sent before the welcome can be overwritten by the arrival.

`fall` is not a command of its own: it is `goto` to a point above a floor and a wait. The client falls
with the world's gravity and asks `edge:down` by itself within 16 m of the bottom
(`WorldClient::edge_check`, `crates/vox-world/src/client/mod.rs:1386-1405`); while the ask is open it
holds the body a block above the bottom (`hold_for_answer`, `mod.rs:1410`). The script gives the fall its
time and its speed: 2,000 m at 9.81 m/s² reaches the 120 m/s terminal speed (`world.ron:178-181`) after
about 12 s and 730 m, and takes about 23 s in all, so the crossing is asked at speed, as a player's is.

### The runner

A system in a new `bins/vox-client/src/witness.rs`: the parser is a pure function from text to a list of
steps (so it has tests with no engine), and the runner takes one step at a time. Lines that are client
commands go to `w.cmds`, the queue `VOX_SCREENSHOT_DO` fills (`lib.rs:407-409`). `shot` uses the same
`Screenshot` and `save_to_disk` as the existing screenshot mode, but may fire many times and does not
quit. Every step is written to `<out>/witness.log` with its time, the world's url and `pos`.

Exit code: **0** every `expect` and `until` held; **1** one failed or timed out (the log names the line);
**2** the client could not sign in, connect or read the script.

### Example scripts

They live in `tools/witness/` (step W5). The world is named by the `--world` address, so the scripts do
not name it; `witness.log` has the `world` and `url` of every step. A script says it has arrived with
`ready`, `not travelling` and a `status` prefix, never with `url` (see the conditions).

**The orbit fall** (`orbit-fall.witness`): from 2 km above orbit's floor, fall and cross.

```
# Start in orbit. The floor is y -32064 (data/worlds/orbit/world.ron:4-7).
until ready 30
expect not travelling
expect status In
shot orbit-hub
# 2 km above the floor, over the Hub: about 23 s of falling to 120 m/s.
goto 0 -24000 0
look 0 -90
shot falling
# The client asks edge:down by itself near the bottom. While it asks, `ready` stays true and
# `travelling` false (client/mod.rs:1386-1405), so wait for the world to change, then for the arrival.
until world atlas-home 120
until ready 90
expect not travelling
# The bug: the client never connects. status would read "Can't reach the world".
expect status In
shot arrived-over-home
# Land, and stay there.
until near 0 8 0 200 60
expect not travelling
expect status In
shot landed
```

(The landing point is a placeholder to fix when the script is first run: `near` is checked against what
the first good run reports. The `near` line is what shows the fall reached the yard.)

**The portal loop** (`portal-loop.witness`): go through, walk straight on, stay.

```
# Orbit's "home" portal is at (0, 0, -27) and leads to the yard (data/worlds/orbit/world.ron:224-233).
until ready 30
expect not travelling
# Stand in the doorway and let a pose or two reach the server: it works the arrival out from the last
# pose it has, so this crossing is then a player's.
goto 0 0 -27
wait 1
through home
# let the trip start before waiting for it to end
wait 1
until not travelling 60
until ready 60
expect status In
shot just-arrived
# Walk on, away from where you came in. The bug takes you back to orbit.
walk forward 4
shot after-walk
expect not travelling
expect status In
walk forward 4
expect not travelling
expect status In
shot after-second-walk
```

The loop shows as a trip that starts again (`travelling`), or a `world` in the log that goes back to
orbit's; the log has both for each step.

**The GPU smoke test** (`smoke.witness`): one view in each world, to check the renderer on a GPU runner.

```
until ready 60
expect not travelling
shot orbit-hub
goto 0 0 -27
wait 1
through home
wait 1
until not travelling 60
until ready 60
expect status In
wait 5
shot home-arrival
look 90 -10
wait 2
shot home-east
expect not travelling
```

**Limits (as built in `bins/vox-client/src/witness.rs`).** A script has at most 1000 steps and 10,000
lines; a line at most 512 bytes. `wait` and `until` run 0 to 600 s, `walk` 0 to 30 s. `near` takes a
radius of 0 or more. `not` may appear once. `#` starts a comment anywhere on a line, so no text argument
holds one. A `shot` name is ASCII letters, digits, `-` and `_`, at most 64 of them. A portal name for
`through` is one word with no `:`. Numbers are `f32`.


## 6. Security

Everything is checked on the server. The client's `--witness` flag is a convenience for the tester and
gives no power by itself.

- **Who can be a witness.** Only an account named by an operator on the directory's command line
  (`--witness`), signed in with its password. The password is a secret kept in the test runner's
  environment, never in the repo.
- **The audit log.** The world writes to its log (stderr, as `{name} joined` does: `world.rs:1685`), one
  line each for: a witness joined or left (name, account); a `Through` it made (portal or edge, and
  where it stood); a teleport, meaning a pose that jumps farther than the fastest plausible move over
  `PREPARE_SECS` (the check at `world.rs:5287` already makes); each kind of message it sent that was
  dropped (once per kind per connection). No more than one such line a second. The directory logs each
  witness token it gives and each `wt1.` ticket it signs. Where production keeps these logs was not
  checked for this note.
- **Rate limits.** A witness takes the same limits as a player: 60 poses a second
  (`lib.rs:106`, applied in `connection.rs:170-185`), the `Through` bucket (`world.rs:5207`), 10 views a
  second (`connection.rs:115`, `MAX_VIEWS_PER_SECOND`). The directory's `POST /api/signin` limits per
  address (`routes.rs:87-93`) apply to its login, and `POST /api/witness/token` is limited the same way.
  The cap of 4 witnesses a world (proposed) is per world, not global; one connection per account per
  world (section 2) keeps one stolen token from filling it.
- **What a witness can still affect.** Not a world's blocks, but load and durable things:
  - `Through dungeon:*` makes the directory call `instance_for` (`game.rs:1574`), which uses the
    party's three-an-hour instance quota and starts a world on the host. **Refused for a witness**: the
    directory's `travel` refuses a `dungeon:` portal when the account is a witness.
  - `edge:*` from anywhere reaches atlas tiles the directory knows by name only (`game.rs:1577-1580`,
    `tile` at `game.rs:199`), and the host makes a tile on its first visit and records it in
    `atlas-<id>.db`. That is a durable effect on production. **Refused for a witness** unless the tile is
    one the operator listed with `vox-directory --witness-tile <id>` (repeatable), or a tile the directory
    already lists as a world (`--world`, as the planet's landing tile `atlas-home-39-154` is on vox.fail).
    The directory keeps no record of which other tiles exist, so an existing but unlisted tile is refused too. The other option, a budget of new tiles a witness may make an
    hour, is left to the owner (section 9, point 11).
  - Each `goto` makes the server stream a full view and far tiles again. `View` is held to 10 a second per
    connection (`MAX_VIEWS_PER_SECOND`), and a fall at 120 m/s already comes near that. Scripts keep
    scripted `goto`s at least a second apart and follow each with a `wait`; `land` is the exception: it sends its
    second `goto` as soon as the ground is in, which is the next frame when that ground was loaded already,
    so a script follows a `land` with a `wait` too.
- **A stolen witness token.** It lasts at most 15 minutes. In that time it can join any world that takes
  witnesses, move anywhere, cross by ticket (not to a dungeon or an unlisted tile), and watch. It sees
  what any player sees, and is not seen as anyone. It cannot edit, fill, use, claim, earn, talk or set the
  weather. It cannot get a longer token: that needs the password. A stolen **password** is worse, as it
  can ask for a token whenever the row exists. So the account must have a long random password, no other
  use, and no character worth anything.
- **Revocation.** Remove `--witness <name>` and restart the directory. The row is gone, so no new token
  is given and no more `wt1.` tickets are signed (a crossing from then on is as a player). **The cost is
  high on production:** the directory and `vox-host` run in one container (AGENTS.md, "Production"), and
  the flag lives in the deploy's args, so a restart is a redeploy that drops every player. And a world
  never re-checks a `w1` token after it admits it, so a leaked token works on every world for the rest of
  its life. Two things make that short. **Recommended: a 15-minute token** (`WITNESS_LIFETIME`), which a
  run asks for afresh at its start. **Optional: a deny-list** in the worlds' once-a-minute report
  (`report_players`, `world.rs:1153`): the directory's answer lists accounts that are no longer
  witnesses, and a world drops those connections. (How the report is answered, and whether it can carry a
  list, was not read; the deny-list is a step of its own if the owner wants it, section 9, point 5.)
- **Production worlds never run `--trust-moves`, and `--witnesses` is refused with a directory key and
  with a directory URL** (in the flags and in `Server::start`). So the powers above are reachable on
  production only by a signed `w1.` token or `wt1.` ticket.
- **Keyed portals.** Whether `go_through` (`world.rs:1850`) checks a portal's key, and whether a witness
  should pass one, was not read. Step W2c checks it. Recommendation: a witness passes, since that is a
  trip a player with the key makes.

## 7. Wire changes (protocol 18)

`PROTOCOL` is 17 (`wire.rs:53`), and 17 was **released in 0.4.x**, so a change to the messages needs 18.
A world refuses any other protocol (`world.rs:1666`), so client and servers move together.

| Change | Why |
| --- | --- |
| `ToClient::Ghost { player: u32 }`, appended last | Marks a remote player as a witness (section 4). |

Nothing else: no `ToServer` message (teleport is `Pose`), no change to `Hello`, `Joined` or `Welcome`,
and the tokens are strings.

[health.md](health.md), [char-decay-and-far-state.md](char-decay-and-far-state.md),
[copy-paste.md](copy-paste.md) and [planet-edges.md](planet-edges.md) plan one **shared bump to 18**, made
by a first shell bead (`PROTOCOL`, the history line in `wire.rs:30-52`, the test at `wire.rs:675-684`,
AGENTS.md). The witness uses the same rule: it only appends a variant, with no literal slot number.

- If the shell bead has landed, step W3a appends `Ghost` and does not bump.
- If the witness goes first, step W3a makes the shell bump (and the other notes then append, as they
  already say they will).

Steps W1 and W2 need no bump: they change no message, and a witness is invisible until W3.

## 8. Steps (beads)

Each is one `vox-writer` bead. They run in order; a step needs the ones above it. Each ends with a
reviewer pass.

**W1a. The signed role (vox-core).**
- Read: `crates/vox-core/src/auth.rs` (all), this note section 2.
- Change: `crates/vox-core/src/auth.rs`.
- Do: add `WITNESS_LIFETIME` (15 min), the two domains (each starting with ten `0xFF` bytes, so postcard
  cannot decode `domain + body` as `Claims`), `sign_witness`, `verify_witness`, `sign_witness_ticket`,
  `verify_witness_ticket`, `is_witness_ticket`; `verify` refuses a body that starts with a domain.
  Tests: a witness token passes `verify_witness` and fails `verify`; **all six cross-pairs** fail (player
  token, player ticket and witness token, witness ticket, each checked by the other verifiers); the
  reverse case, a `v1` built from a `w1`'s signed bytes (`domain + body`), fails; a `v1` token with its
  prefix changed to `w1` fails; `peek` reads a `w1.` token; expiry, future, and
  `expires <= issued + lifetime` checks.
- Acceptance: `cargo test -p vox-core auth` -> all pass.

**W1b. The directory's role: table, flags, token.**
- Read: `bins/vox-directory/src/packs.rs:130-150`, `state.rs:75-110` and `270-285`, `main.rs:180-195`,
  `routes.rs:235-265`, `game.rs:1560-1620`.
- Change: `bins/vox-directory/src/state.rs`, `main.rs`, `routes.rs`, `game.rs`; new:
  `bins/vox-directory/src/witness.rs` (the table's code, `add_witness`, `is_witness`, the token route).
- Do: the `witnesses` table; `--witness <name>` (clear, then fill, at start) and `--witness-tile <id>`
  (repeatable); `POST /api/witness/token`, limited per address and name as `signin` is (`d.tried`); log
  each token.
- Acceptance: `cargo test -p vox-directory witness_token` -> a witness gets a token, another account
  gets 403, repeated requests are limited, and removing the row takes the token route away.

**W1c. The directory's role: tickets and refusals.**
- Read: `bins/vox-directory/src/game.rs:1560-1620`, `witness.rs` (W1b).
- Change: `bins/vox-directory/src/game.rs`, `witness.rs`.
- Do: `travel` signs a `wt1.` ticket for a witness and refuses it a `dungeon:` portal and an unlisted atlas
  tile; log each ticket.
- Acceptance: `cargo test -p vox-directory witness_travel` -> a witness gets a `wt1.` ticket, another
  account a `t1.` one, and a witness is refused a `dungeon:` trip and an unlisted tile.

**W2a. Admitting a witness (vox-server).**
- Read: `bins/vox-server/src/connection.rs:36-80`, `flags.rs:55-85`, `lib.rs` around `Gate` (line 579),
  `Server::start` (line 571) and `Player` (line 721), `world.rs:1662-1732` (`join` and the `Player`
  literal at 1699).
- Change: `bins/vox-server/src/connection.rs`, `flags.rs`, `lib.rs`, `world.rs` (only the `join(..)`
  signature, `Event::Join` and the `Player` literal; the rules are W2b).
- Do: `Admitted.witness`; `admit` takes `w1.` and `wt1.`, and a second connection of a witness
  replaces the account's live one (it replaces it, it is never refused); `--witnesses`, refused with `--directory-key` and with `--directory-url` in `flags.rs` and again
  in `Server::start`; `--no-witness`; `Player.witness`; `Event::Join` and `join(..)` carry it.
- Acceptance: `cargo test -p vox-server admit` -> pass, including: old `v1`/`t1` behave as before,
  `--witnesses` with `--directory-key`, and with `--directory-url`, is an error in the flags and in
  `Server::start`, and a second connection of one witness account replaces the first.

**W2b. Dispatch and move rules (vox-server).**
- Read: `world.rs:1964-2050`, `5098-5110`, `5205-5320`.
- Change: `bins/vox-server/src/world.rs`.
- Do: skip the move check and the through, edge and down tests for a witness; an allow-list at the top
  of `message`: only `Pose`, `Through`, `View`, `Respawn` are handled, the rest dropped and counted once
  per kind; skip the objective check on a witness's `Pose` (`world.rs:5304-5306`).
- Acceptance: `cargo test -p vox-server witness` -> a witness's far `Pose` is accepted and a player's is
  corrected; `Through` and `edge:down` work from the sill for a witness and are refused for a player; the
  arrival after a `goto` to the sill equals a player's; an `Edit` from a witness changes nothing; a
  witness `Pose` onto an objective does not set `reached` and sends no one to the goals.

**W2c. Exclusions (vox-server).**
- Read: `world.rs:1153-1175`, `1662-1732`, `1895-1910`, `2940-2950`, `3255-3265`, `5319-5335`,
  `10170-10180`, `script_host.rs:70-85`; grep `self.players` for the sites in section 3 (about 36).
- Change: `bins/vox-server/src/world.rs`, `bins/vox-server/src/script_host.rs`.
- Each `self.players` site is listed in the bead with what to do. A writer who finds a site that is not
  listed, or one whose choice is unclear, stops and asks rather than guessing.
- Do: keep a witness out of `max_players` (its own cap), `report_players`, the status names, doors,
  plates, rights, `tell_struck`, the script player lists and the voice audience; no `Joined`, `Pose` or
  `Left` broadcast for now; check the keyed portals and the friend list as sections 3 and 6 say.
- Acceptance: `cargo test -p vox-server witness` -> a witness is not in a report, the status names, a
  script's player list or a `tell_struck`; it hears no `Voice`; its `Joined`, `Pose` and `Left` go to no
  one.

**W2d. The audit lines (vox-server).**
- Read: `world.rs:1680-1690`, `5287-5300`, and the dispatch from W2b.
- Change: `bins/vox-server/src/world.rs`.
- Do: the audit lines of section 6: join and leave (name, account), each `Through` (portal or edge, where
  it stood), each teleport, each dropped kind once per connection; at most one line a second.
- Acceptance: `cargo test -p vox-server witness` -> the lines appear once for a join, a `Through`, a jump
  and a dropped kind, and not more than one a second.

**W3a. The wire (vox-core).**
- Read: `crates/vox-core/src/wire.rs:28-56`, `380-470`, `690-710` (the `ToClient` slot asserts) and
  `830-835` (`protocol_is_17_and_welcome_carries_signed_packs`); AGENTS.md "Conventions".
- Change: `crates/vox-core/src/wire.rs`, `AGENTS.md` (only if making the bump).
- Do: append `ToClient::Ghost { player }`, with the roundtrip test and the slot test (slot 26, after
  `ScriptDone` at 25); bump to 18 only if the shell bead has not, which also changes the protocol test at
  `wire.rs:832-833` (section 7).
- Acceptance: `cargo test -p vox-core wire` -> pass.

**W3b. The server sends it.**
- Read: `world.rs:1405-1430`, `1612-1626`, `1662-1690`.
- Change: `bins/vox-server/src/world.rs`.
- Do: `Joined` for a witness with the name `witness`, then `Ghost`; for a late joiner too; poses and
  `Left` broadcast again. A watcher gets them.
- Acceptance: `cargo test -p vox-server ghost` -> pass.

**W3c. Drawing the ghost.**
- Read: `crates/vox-world/src/client/receive.rs:640-700`, `crates/vox-world/src/pose.rs:170-190`,
  `assets/shaders/water.wesl` (the edge term only), `crates/vox-world/src/client/commands.rs:136-180`,
  `crates/vox-world/src/client/mod.rs` (`Other` at 337, `others_at` at 1597, `players` at 1701),
  `crates/vox-world/src/client/controls.rs:470-490`.
- Change: `crates/vox-world/src/client/receive.rs`, `crates/vox-world/src/client/mod.rs`,
  `crates/vox-world/src/client/controls.rs` (only if `push_from_others` needs the change; leaving the
  ghost out of `others_at` should do); new: `crates/vox-world/src/ghost.rs`, `assets/shaders/ghost.wesl`;
  the module line in `crates/vox-world/src/lib.rs`.
- Do: handle `Ghost`; the `GhostLook` mark; the material and the system that applies it; no "is here"
  or "left" notice, not in the `players` list, not in `others_at` (so no push).
- Acceptance: `cargo test -p vox-world ghost` -> pass (the mark, the list, no notice, no push), and
  `cargo check --workspace` clean. The picture is checked by hand in W5.

**W4a. The script parser.**
- Read: this note section 5.
- Change: new: `bins/vox-client/src/witness.rs` (parser and `Step`, no engine); `bins/vox-client/src/lib.rs`
  (the `mod` line).
- Do: parse the commands and conditions; clear errors with the line number.
- Acceptance: `cargo test -p vox-client witness` -> pass (every command, `not`, a bad line, a comment).

**W4b. Witness mode: sign-in.**
- Read: `bins/vox-client/src/main.rs:100-140`.
- Change: `bins/vox-client/src/main.rs`, `witness.rs`.
- Do: `--witness`, `--witness-login`, `VOX_WITNESS_PASSWORD`, `VOX_WITNESS_TOKEN`; the sign-in that gets a
  `w1.` token from `POST /api/witness/token`.
- Acceptance: `cargo test -p vox-client witness_login` -> pass (token from the environment, from a
  login, refused without either).

**W4c. Witness mode: the runner.**
- Read: `bins/vox-client/src/lib.rs:75-140`, `lib.rs:360-435`, `witness.rs` (W4a, W4b).
- Change: `bins/vox-client/src/lib.rs`, `witness.rs`.
- Do: `--script`, `--out`; the runner system; the log; the exit codes.
- Acceptance: `cargo test -p vox-client witness` -> pass, and a local run of a two-line script against
  `tools/dev/play-local.sh` exits 0 (by hand: needs a display).

**W5. A local run and the scripts.**
- Change: new: `tools/witness/orbit-fall.witness`, `portal-loop.witness`, `smoke.witness`,
  `tools/dev/witness.sh`. It has two modes. The default starts local worlds with `--witnesses ghost` and
  no directory: **physics only**, no tickets. With `--directory` it starts a local `vox-directory
  --witness ghost` and the worlds with `--directory-key` and `--directory-url`, so the ticket path runs.
  It runs a script and prints the exit code.
- Do: fix the placeholders in the scripts from a first good run. The orbit fall script must fail on a
  build with the bug and pass on one without, **in the `--directory` mode**: a bug in tickets, auth or
  world waking cannot show in the no-directory mode. The no-directory run is a quick check of the
  doorway and fall physics.
- Acceptance: `tools/dev/witness.sh --directory tools/witness/portal-loop.witness` -> exit 0 (needs a
  display); `tools/dev/witness.sh tools/witness/portal-loop.witness` -> exit 0 (physics only).

**W6. A production run.**
- Change: `deploy/README.md` (the `--witness` flag, the account, the secret) and `docs/help/` only if a
  player-facing line is needed (none is planned: the ghost has no menu).
- Do: name the account, set its password in the runner's secrets, run `orbit-fall.witness` against
  production.
- Acceptance: `tools/dev/check_links.sh` -> all links ok; and the
  run's `witness.log` and pictures are attached to the bug.

**W7. The docs.**
- Change: this note (status to "built"), `AGENTS.md` (the layout row of the directory and server flags;
  the design list line), `docs/help/` none.
- Acceptance: `tools/dev/check_links.sh` -> all links ok.

### As built

Steps W1a to W5 are built as this note says.

| Step | Built | Where |
| --- | --- | --- |
| W1a signed role | done | `crates/vox-core/src/auth.rs` |
| W1b, W1c directory role, token, tickets | done | `bins/vox-directory/src/witness.rs`, `--witness`, `--witness-tile` |
| W2a to W2d admitting, rules, exclusions, audit lines | done | `bins/vox-server/src/connection.rs`, `world.rs`, `flags.rs` (`--witnesses`, `--no-witness`, `--max-witnesses`, `--witness-triggers`) |
| W3a `ToClient::Ghost` | done, slot 26 | `crates/vox-core/src/wire.rs` |
| W3b, W3c the server sends it, the client draws it | done | `bins/vox-server/src/world.rs`, `crates/vox-world/src/ghost.rs` |
| W4a to W4c parser, sign-in, runner | done | `bins/vox-client/src/witness.rs`, `witness_login.rs` |
| W5 local run and scripts | done | `tools/dev/witness.sh`; scripts in `tools/witness/`: `orbit-fall`, `portal-loop`, `portal-walk`, `smoke`, `edge-cross`, `health`, `water-sea`, `procgen` |
| W6 production run | done, 2026-12-06, on 0.5.2 | `orbit-fall` (18 steps), `portal-loop` (21) and `smoke` (16) exit 0 against vox.fail, run as `witness-runner` (`deploy/docker/directory.args`; its password is the operator's). The runs before it found three faults, each fixed in a 0.5.x patch (below). |
| W7 docs | done | this note, `AGENTS.md`, the 0.5.0 release notes |

The witness role follows the account, not the session: a listed account signed in with a normal `v1.` token still gets `wt1.` tickets when it crosses (`bins/vox-directory/src/game.rs`, `is_witness` on the ticket's account).

What the runs found:

- **The portal loop** was reproduced by `tools/witness/portal-walk.witness` (exit 1) and is fixed: you step out
  of the doorway you arrive in, onto the side you face, and the doorway stays latched until you leave it
  (`crates/vox-world/src/portals.rs`, `LATCH`).
- **The hello gate.** A held crossing sent a `View` and a `Pose` before its `Hello`, and the new world answered
  "say hello first". The client now sends nothing but its one `View` and its `Hello` until the new world
  greets it, and the server takes a repeated `View` before `Hello` (`bins/vox-server/src/connection.rs`,
  `before_hello`). `tools/witness/edge-cross.witness` covers it.
- **The orbit fall** from production. Three faults stood between it and the planet, each found by a run
  against vox.fail:
  - a crossing to a world that was still waking was lost, and a world's start died with the request that
    asked for it (0.5.0: crossings wait for a waking world; `vox-host` starts a world on its own task);
  - orbit and Limbo on vox.fail were saved before their levels gained the way down, the `home` doorway and
    the yard spawn, and a saved world never took its level's later changes (0.5.1: `level_hash`, the
    level's settings keys and portals are taken at the next open; `bins/vox-server/src/world.rs`);
  - joining Home sent the whole planet view at once, about 9,000 chunks and their light, more than a
    connection's queue of 2,048 holds, so a player on a slow link was dropped and reconnected forever
    (0.5.2: a join sends the nearest 400 chunks, `JOIN_CHUNKS`, and streams the rest).
- **`portal-loop` passed on vox.fail while staying in orbit**, before orbit had its `home` doorway: it now
  expects to arrive on Home (`expect world atlas-home`).

## 9. Owner's answers (2026-12-04)

All recommendations accepted:

1. All production worlds take witnesses by default; `--no-witness` refuses them.
2. The ghost's rim is pale grey (superseded 2027-01-02: the witness is a black ghost cat, section 4).
3. No tag.
4. Triggers are off for a witness.
5. Revocation is the 15-minute token only; a deny-list if a leak is ever real.
6. Tokens live 15 minutes.
7. One witness account per runner.
8. At most 4 witnesses a world.
9. A witness may pass keyed portals.
10. The harness runs by hand for now.
11. Witnesses are refused `dungeon:` portals and unlisted atlas tiles.

Support roles and entitlements beyond the witness are a later conversation.
