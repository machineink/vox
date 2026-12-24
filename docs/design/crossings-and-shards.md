# Design: seamless crossings, warm tiles and shards

- **Status:** built (2026-12-16; shards off by default), epic in beads (`bd show` the epic named "Seamless crossings
  and shards")
- **Replaces:** the cross-host parts of [gateway.md](gateway.md) (rewritten to point here)
- **Builds on:** [ADR 0004](../decisions/0004-seamless-transitions.md) (make before break),
  [ADR 0005](../decisions/0005-traversing-servers.md) (neighbour links),
  [planet-edges.md](planet-edges.md), [cloudflare-hosting.md](cloudflare-hosting.md)

## Why

Players see three things on vox.fail:

1. **A hitch at a crossing.** The client already watches the next world ahead of a crossing
   (`Prepare`, a second socket as a watcher, `Prepared` in `vox-world::client`), but at the
   crossing it drops that socket and opens a third one, says `Hello`, and waits for the world to
   stream the view again from nothing.
2. **"The way to the next tile is opening/closed".** A neighbour tile is woken only by `Prepare`,
   3 s ahead of the edge (`PREPARE_SECS`), and a cold planet tile takes far longer to start. The
   client gives up on an edge after 5 s with no door state (`ASK_WITHIN`) and says "The way is
   closed". Borrowed ground past the edge is made nearest first, 4 ms a tick, so a fast walk
   outruns it in the direction it walks.
3. **Reconnects** that start the player again at the spawn.

And one container cannot hold a tile, its neighbours and the rest of the worlds (about 1 GB a
planet tile once a player is on it, in a 4 GiB container).

The environment is an alpha: worlds may be deleted and remade, old clients may be refused. Every
choice below takes the simplest path, with no migration of world data.

## The decisions

### 1. Instrumentation first

- Client: the session record (`stat_event`) gains `first-chunk` (the first chunk after a
  `travel-start`) and `promote`. At `ready` after a crossing, one log line:
  `[world] crossing <path>: open <ms>, welcome <ms>, first chunk <ms>, ready <ms>` (each from the
  `Travel`).
- Server: `vox-host` logs `started <id> in <ms>` (from the start of `World::ensure` to `RUNNING`);
  a world logs `held <door> <ms>` when a held player is sent on (`send_held`).

### 2. Prerequisites

- **The arriving world reads `Ticket.motion`.** `Admitted` carries the ticket's motion; `join_as`
  starts the player moving as it says (held to what a player can do, `Motion::sane`), so the
  world's move check allows the first fall or run without a `Correct`.
- **One connection per account.** (So one account cannot play from two devices in one world: an
  accepted cost in the alpha.) A signed-in (non-witness) player who joins a world where the
  same account already has a player connection replaces it: the old one gets `Bye "you joined
  again from another place"` and leaves first (the witness rule, `world.rs`, made general).

### 3. A warm ring of tiles

- **Wake by distance** (`check_warm`, beside `check_prepare`, every second): for each player on a
  planet tile within `WARM_NEAR_M` (64 m) of an edge, the tile across it is warmed; within that of
  two edges, the diagonal tile too (`Tile::next([dx, dz])`). Standing still counts. The world
  calls `Ways::warm(name)`.
- **Leases and a budget** (`vox-host`): `warm(name)` starts a stopped tile and sets its lease
  (`warm_until`, 2 minutes, renewed while a player stays near). `stop_if_done` keeps a leased tile.
  `--warm-max <n>` (default 3: a corner's two edges and its diagonal) is a soft cap on the running tiles with nobody in them: over it, an empty
  tile with no live lease and unused for 30 s (`WARM_GRACE`) is stopped, the oldest lease first. A
  tile with players, watchers or witnesses, a live lease, or a use in the last 30 s (a tile just woken
  for a crossing) is never stopped for it, so the count may stay over the cap while players need the
  tiles. It runs only with `--idle-stop`.
- **What changes with one container too.** The warm ring and `--warm-max 3` are on in production
  whatever `VOX_SHARDS` says: neighbour tiles start while a player is within 64 m of an edge, and
  empty tiles past three stop after 30 s unused rather than at the 10-minute idle stop.
- **Progress, not "closed".** While a warmed neighbour starts, players near that edge are told
  `DoorState::Waking` before they reach it, and told `Open` once it runs (`check_edge_doors`
  refreshes `Waking` as well as `Unlinked`). The client waits `HELD_WITHIN` for a waking edge as
  for a waking doorway. No new door state on the wire.
- **Front-first borrowed ground.** `stream_borrowed` orders the chunks to make by distance minus a
  bias along the player's heading (from the velocity `check_prepare` already reads). The send
  queue (`Interest::queue`, shared with watchers) is left as it is.

### 4. Promote the prepared socket

- At the crossing the client keeps the prepared watcher socket (when it is up and welcomed) and
  sends `ToServer::Promote { protocol, name, avatar, token }` on it, with the ticket from `Travel`
  as the token. No new socket, no `Hello`.
- The server's watcher task accepts `Promote` as its one allowed message: it admits it as a
  `Hello` (the same ticket checks, in the same order: the nonce is spent before the world checks capacity, as for `Hello`) and the world thread
  turns the watcher into a player, **keeping its `Interest` and `FarInterest`** (the chunks and far
  tiles already sent are not sent again), re-centred on the ticket's arrival, and sends again the
  light and state of every chunk already sent (small; a watcher's client keeps only chunks, so
  light batches it was sent before are not relied on). Then the connection runs the player loop.
- The prepared world on the client applies the `Edits` its watcher socket is sent, so chunks
  kept across a promote are current. A prepared link that drops and redials is not up until it
  is welcomed again; only a link that is up and welcomed is promoted.
- If the promoted socket is refused or closes before its welcome, the client goes back to the old
  world as a failed crossing does today, and crosses again with a fresh ticket (the ticket's nonce
  is spent; no path gives it back).
- Without a prepared socket (no `Prepare` came, it dropped, or it is not welcomed yet) the client
  crosses as today.
- `PROTOCOL` goes to 20 once for this and the resume token; older clients are refused.

### 5. A world's resume token

- `vox-core::resume`: a token `r1.<body>.<mac>`, the body (world, account, name, position,
  motion, issued, nonce) MACed with `blake3::derive_key("vox.fail resume token v1", world secret)`,
  five minutes' life, each nonce admitted once while the world runs.
- A world with a secret sends each signed-in player `ToClient::Resume { token }` after their
  welcome and every 30 s.
- The world remembers the newest nonce it gave each account and admits only that one, so a player
  cannot keep old tokens to go back to an earlier place. After a world restart the map is empty
  and any live token of the account is admitted (its own place, so harmless). The same holds after
  the book drops an account (it keeps 4,096): a live token of that account may be admitted again,
  and that is accepted. A token is not issued to a player who is dead (it would bring them back
  where they died); a death also makes the account's older tokens stale. A resumed player's health
  is as any join's ([health.md](health.md), **Leaving and coming back**).
- A resume never passes `tickets_only`, `max_players` or the witness rules, and is ignored in
  Limbo.
- `Hello` gains `resume: Option<String>`. On a redial of the same world the client sends its
  newest token with its sign-in token; the world admits it only with a valid sign-in token of the
  same account, for this world, not used before, and starts the player at its position (and the
  one-connection rule replaces a ghost connection the world had not yet noticed was dropped).
- Never sent to another world or host.

### 6. Shards

- `VOX_SHARDS` (a Worker var; absent or `1` = one container, as today).
- `shard_of(world id, shards, region)`: a pure function in `vox-core::shard` and `apps/edge/src/shard.ts`,
  checked against the same table of cases (`data/shard_vectors.json`) by `cargo test` and
  `bun test`. Shard 0 holds every world that is not a planet tile (Limbo, the Sea, Orbit, dungeon
  instances, sessions). Every planet's port alias and name (`7781`, `home`) goes where the planet's landing tile goes.
  A planet tile `atlas-<name>-<i>-<j>` belongs to its region of `region × region` tiles
  (`VOX_SHARD_REGION`, default 16: 4 km): a landing tile's region is on 0, any other on
  `fnv1a32("<name>:<ri>:<rj>") % shards`. With `VOX_SHARD_REGION=0` a whole planet is one region, on
  `fnv1a32("<name>") % shards`, so no tile has a neighbour on another shard. The landing tiles and
  aliases are one table, `data/shards.json` (Rust reads it with `include_str!`; the Worker embeds a
  copy its test checks against the file); planet.ron names no landing tile, so the table follows
  `deploy/docker/directory.args`.
- **The Worker** sends `/w/<id>/…` to the Durable Object of `shard_of(id)` (`vox` for shard 0,
  `vox-<n>` for the others); `/api/` and `/auth/` always go to shard 0 (the directory).
- **One container per shard**, from the same image: shard 0 runs the directory and a `vox-host`
  as today; shard `n > 0` runs `vox-host` only (`VOX_ROLE=host`), with `--shard n --shards N`,
  its own Litestream prefix (`vox-s<n>`, fresh: no migration) and the directory's public key from
  `VOX_DIRECTORY_PUBKEY`. A host refuses, and never makes, a tile of another shard. For any world
  of another shard its doorways say `Running` (passed on: the other shard's Durable Object wakes it
  and the client retries the 503), and it warms it across shards only by asking: with `--shard-warm <base>` (`https://vox.fail` on
  Cloudflare, the proxy locally) a warm of another shard's tile is a `POST <base>/w/<id>/warm`,
  at most once a name every 30 s, which the Worker sends to that shard's Durable Object (starting
  its container if asleep) and that host answers by warming the tile (`204`, or `404` for a world
  it does not hold). The route needs the world secret as a bearer (`Authorization: Bearer <secret>`; a shard always holds it), so a visitor cannot keep tiles leased past `--warm-max`; without it, or with a wrong one, the host answers `404` and starts nothing. A
  container reaching `https://vox.fail` goes out through its internet egress, not a Worker
  subrequest, so the same-zone limit should not apply (to check on Cloudflare).
  A shard's container holds only the directory's public key and the world secret (plus its R2
  settings for Litestream): never the directory's signing key nor the sign-in, mail, passkey or
  OAuth secrets (`apps/edge/src/container_env.ts`; `start.sh` also unsets `VOX_DIRECTORY_KEY` there).
- **Turning it on for a live deployment:** a tile that moves to shard `n > 0` when `VOX_SHARDS` goes
  above 1 leaves its edits in shard 0's Litestream prefix, and shard `n` starts with a fresh one:
  the tile is generated again there. This is accepted for the alpha; there is no migration.
- **Reaching the directory:** worlds on other shards call `https://vox.fail/api/world/*` with the
  world secret, as they call `127.0.0.1:7700` today (no change in `vox-server`). The Worker lets
  `/api/world/*` through only with `Authorization: Bearer <VOX_WORLD_SECRET>` (constant-time
  compare); the directory checks it again.
- **Links across shards:** decided by the Cloudflare spike (below). The fallback when no path
  works: a region border is unlinked, as a stopped neighbour's is today (ground generated from the
  seed, no edits or ghosts across it), and `read_offline` skips a tile of another shard.
- **Local test:** `tools/dev/shards.sh` starts a directory, two `vox-host`s (`--shard 0/1
  --shards 2`) and `tools/dev/shard_proxy.ts`, a Bun proxy that routes by `shard.ts` as the
  Worker does; the witness scripts run through it.

## The Cloudflare spike

Found (2026-12-15, Cloudflare docs and the `cloudflare/computer` repository):

- There is no private network between containers: "A Container can only be accessed through its
  Durable Object."
- A container's outbound HTTP can be intercepted by Worker code (`interceptOutboundHttp`, 2026-03),
  which can call another Durable Object. The docs say intercepts handle HTTP only; a WebSocket
  through one works in Cloudflare's own `cloudflare/computer`, but is not documented.
- Dialling the public hostname (`wss://vox.fail/w/<id>/link`) from a container meets the
  same-zone fetch limit for Worker routes, and the edge refuses `/link` by design.
- `getTcpPort().fetch()` passes a WebSocket through when its response is returned directly.
- The `durable_object` scheduling policy has no `max_instances`; one container per Durable
  Object id, bounded by the account's limits.

Decision: region borders are **unlinked** in this slice (the fallback the owner chose):
`neighbours::plan` and `read_offline` skip tiles of other shards. The intercept path is a
follow-up bead, to be tried on Cloudflare itself before it is relied on. With
`VOX_SHARD_REGION=0` no border crosses shards at all.

## Measurements

Local, before (2026-12-16, commit `f2752d38`: the instrumentation and prerequisites only), on a
24-thread desktop, the client under Xvfb with `--quality low`, `tools/dev/witness.sh --directory`
(every crossing by ticket), worlds made fresh each run:

| | Before | After |
| --- | --- | --- |
| portal (Orbit → Home), Travel → open / welcome / first chunk / ready | 21-42 / 45-53 / 106 / 238-340 ms | 33-36 / 42 / 109-118 / 350-376 ms (portal-loop; the witness walks in without a `Prepare`, so a new socket as before) |
| edge east, held at the edge waiting for the next tile | 4,906 and 4,926 ms | 5,122 ms (edge-cross teleports to the edge and crosses at once, so the warm ring has no time: see edge-walk) |
| next planet tile: wake → running (cold, made on first visit) | 4,545 and 4,576 ms | 3,410-4,817 ms (the same cold start; the warm ring moves it ahead of the crossing) |
| landing tile: wake → running | 1,020-1,414 ms | 971-1,438 ms (not changed by this work) |
| edge-walk witness (32 m from the edge for 12 s, then cross): held at the edge | 4,808 ms (held) | 0 (not held: the warm ring started the tile while the player stood near; warm ring, `effa678f` and the witness fix) |
| edge-walk: Travel → open / welcome / first chunk / ready | 152 / 185 / 185 / 1,489 ms | 147 / 188 / 110 / 1,500 ms (warm ring) |
| orbit fall (prepared, then promoted): Travel → open / welcome / ready | 37 / 53 / 298 ms (new socket) | 0 / 16-17 / 257-300 ms (promoted, `bcee1ad1`) |
| edge-run witness (walk across: warm, prepared, promoted): held / open / welcome / ready | not run before (edge-walk: held 4,808 ms, open 152 ms) | not held / 0 / 315 / 1,420 ms; ready is the client re-keying and meshing the 10,000 chunks it carried |
| edge-cross witness | fails at line 35 both runs: status not `In` right after the edge crossing (the new socket still joining) | still fails at line 35 for the same reason (teleport, no `Prepare`, held crossing); edge-walk and edge-run replace it for these measurements |
| portal-loop, orbit-fall witnesses | pass | pass |
| local, two shards (`tools/dev/shards.sh --region 8`, Home's 39-154 on shard 0, 40-154 on shard 1): portal-loop, orbit-fall, edge-run | not possible (no shards before) | all pass; edge-run's crossing across shards: open 2,620 ms (no warm across shards), then open 0 / welcome 323 / ready 1,561 ms with `--shard-warm` |
| vox.fail: Travel → ready | not measured yet | not measured yet (needs the deploy) |
| vox.fail: wake → running | not measured yet | not measured yet (needs the deploy) |

The edge crossing is the hitch players see: nearly 5 s held at the edge while the next tile starts
(a `Prepare` 3 s ahead wakes it too late), then a fresh socket and join.
