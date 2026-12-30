# Design: vox.fail on Cloudflare Containers

Status: **approved** (2026-11-27). **Phases 1 and 2 built**: Litestream, `start.sh`,
`vox-supervise` and the args files are in the image. `tools/dev/litestream_probe.sh` and
`tools/dev/container_probe.sh` pass against R2 with the real servers. Each `v*` tag builds the image
and deploys it (`.github/workflows/release.yml`; tags from v0.1.0). **Phase 3 built**: the Worker serves the
site, and `bun test` in `apps/edge` covers it. **Phase 4 built** (`src/container.ts`,
`wrangler.jsonc`): `wrangler deploy --dry-run` accepts it with a placeholder image. It needs the
Workers Paid plan and Docker to deploy for real. **Phase 5 done** (2026-11-27,
`deploy/cloudflare-setup.sh`): the bucket `vox-data` and its token, the secrets
`VOX_DIRECTORY_KEY`, `VOX_WORLD_SECRET` and Litestream's two R2 keys. The tunnel is deleted and
`vox.fail` is a proxied placeholder. The Discord and Steam secrets wait for their values.
**Phase 6 built**: `release.yml` builds the image once, pushes it to Cloudflare's registry and
deploys with Wrangler. The CI token has Containers and Cloudchamber Write, and `v*` tags may
use the `production` environment. **Phase 7**: the server path is retired (`vox-update.*` and
`deploy.env` removed, `deploy/README.md` rewritten). The measuring (cold start, memory) is still to
do. Scaling and cost options for when one basic container is not enough: knowledge
`decisions/scale-production-in-steps`.

As built:
- Litestream **0.5.18**, which replicates the whole data folder (`dir`, `watch`, `recursive`).
  So databases made later, including atlas tiles, are streamed too. Restore is still only for
  top-level `<name>.db`.
- History is `snapshot.retention: 168h` (0.5 has no day unit).
- A wrong R2 secret stops `start.sh` before anything starts, rather than starting empty.
- The browser client's `.wasm` is 51 MB, over the Worker's 25 MiB file limit. The Worker keeps
  only its brotli (7.9 MB) and gzip (10.9 MB) copies and sends one with `Content-Encoding`.
- "Offline" is now the API's offline 503, because pages always load from the Worker. The site's
  API client then goes to the offline page, whose Try again returns to the page.
- The Worker's files include the browser client, which only a release builds. So `edge.yml`
  only checks, and releases deploy the Worker (phase 6).
- The Worker is configured with Wrangler (`apps/edge/wrangler.jsonc`), not `cf`: `cf` 1.0's
  `cloudflare.config.ts` doesn't accept containers yet. Wrangler builds the image from
  `deploy/docker/Dockerfile` and pushes it to Cloudflare's registry as it deploys.
- A new image takes over at the container's next start, after it next sleeps. A running
  container keeps its image, so a release never cuts off people who are playing.

Related: [deploy/README.md](../../deploy/README.md) (today's hosting: one server behind a tunnel),
[apps/edge/README.md](../../apps/edge/README.md) (the Worker in front of vox.fail),
[world-format.md](world-format.md) (world snapshots), `deploy/docker/Dockerfile` (the image).

## Summary

vox.fail moves off a self-run server onto Cloudflare. One **container**, made from the existing
image, runs the directory and every world (vox-host). It sits behind the existing **Worker**
(`apps/edge`) as a **Durable Object**. It sleeps when nobody is using it, and wakes on the next
sign-in or world visit. The data stays in **SQLite**, as today. **Litestream** streams every
change to an **R2** bucket and restores the databases when the container starts. The Worker
serves the pages and game files itself, so loading a page does not wake the container by itself;
the calls the page makes do (see [What wakes the container](#what-wakes-the-container)).

The owner's choices (2026-11-27):
- SQLite with Litestream to R2, not a rewrite for D1;
- sleep when idle, not always on;
- the **basic** instance (¼ vCPU, 1 GiB, 4 GB disk), raised later if needed;
- the dev server and its tunnel are **retired**.

### Shards (2026-12-16)

The worlds can run on several containers. `VOX_SHARDS` (a Worker var in `apps/edge/wrangler.jsonc`)
sets how many: unset or `1` is one container, as described here. With more:

- **Durable Objects:** shard 0 is `vox` (the directory and its `vox-host`, as above); shard `n` is
  `vox-<n>`, and runs `vox-host` only.
- **Routing:** the Worker sends `/w/<id>/…` to the object of `shard_of(id)`; `/api/` and `/auth/`
  stay on shard 0. `/api/world/*` (the worlds calling the directory) passes the Worker only with
  `Authorization: Bearer <VOX_WORLD_SECRET>`. `POST /w/<id>/warm` goes to the shard that holds the
  tile, with no secret.
- **Secrets:** a shard's container gets only the directory's public key (`VOX_DIRECTORY_PUBKEY`) and
  the world secret, plus its R2 settings. Its Litestream prefix is `vox-s<n>`, fresh.
- **Cost:** each shard is its own standard-1 container (`INSTANCE` in `apps/edge/src/container.ts`),
  and each costs while it is awake, as the one container does (see Costs and limits).
- **Details:** [crossings-and-shards.md](crossings-and-shards.md), section 6.

## What we have today (checked in code)

- **Directory** (`bins/vox-directory`): axum, synchronous `rusqlite`, about 24 tables in
  `/var/lib/vox/directory.db` (accounts, characters, wallets and ledger, plots, structures).
  Its signing key is two files beside the database, `directory.key` and `directory.key.pub`,
  made on first start. It also serves the site: the pages (`ServeFile`), and `/assets`,
  `/data` and `/pkg` (`ServeDir`) (`bins/vox-directory/src/state.rs`).
- **Worlds** (`bins/vox-host`): one process, every world on `127.0.0.1:7790`.
  - Each world is a SQLite file `/var/lib/vox/<id>.db` (tables `meta`, `chunks`, `edits`) with
    `vox-format` snapshots beside it (`<db>.snapshots/`, or `--no-snapshots`).
  - SIGTERM saves every world and stops (`bins/vox-host/src/main.rs`).
  - Dungeon instances keep nothing on disk. Atlas tiles are databases made on first visit
    under `<data>/atlas-<name>/`; vox.fail doesn't run an atlas.
- **Secrets** (`deploy/directory.env`): `VOX_DISCORD_CLIENT_ID`, `VOX_DISCORD_CLIENT_SECRET`,
  `VOX_STEAM_KEY`, `VOX_WORLD_SECRET` and `VOX_GITHUB_TOKEN` (the site's Report / Suggest form).
- **Cloudflare today:**
  - the `vox-edge` Worker on `vox.fail/*`, which shows the offline page when the origin is down;
  - the tunnel `vox`, with no server connected;
  - zone rules set by `deploy/cloudflare-setup.sh`.
- **Releases:** a `v*` tag builds the image and a bundle (`release.yml`), which a timer on the
  server installs (`deploy/vox-update.sh`). No server ever ran it, so there is no
  production data to move.

## The plan

```
browser ──► Worker vox-edge (vox.fail/*)
             ├─ pages, /assets, /data, /pkg, /_offline ──► the Worker's static files
             └─ /api/*, /auth/*, /w/* ──► Durable Object "vox" ──► container (basic)
                                                                   ├─ start.sh
                                                                   ├─ litestream ⇄ R2 bucket vox-data
                                                                   ├─ vox-directory :7700
                                                                   └─ vox-host      :7790
```

**The Worker.**
- Its static files grow from the offline page to the whole site: `apps/site/dist` (pages and
  `pkg/`), plus `assets/` (110 MB, 330 files, none near the 25 MiB per-file limit) and `data/`
  (3 MB).
- The Worker has to do what the directory did for these files (`bins/vox-directory/src/routes.rs`):
  - serve the clean page URLs (`/create` → `create.html`, and so on);
  - set the security headers: `nosniff`, `DENY`, `same-origin` referrer, and the content policy;
  - set the cache headers: `no-cache` for pages, `public, max-age=300` for `/pkg/`, `/assets/`
    and `/data/`, and `no-store` for `/api/` and `/auth/`;
  - serve `/pkg/` precompressed (brotli or gzip), as the directory did.
- `/api/world/*` and `/api/host/*` are answered 404 **before** the container route, as the
  tunnel does today. They are for the servers on localhost only (world reports, travel,
  objectives, structure checks, dungeon instances).
- Then `/api/`, `/auth/` and `/w/` go to the Durable Object. `/w/` carries the worlds'
  sockets (`/w/<id>/ws`) and their status pages (`/w/<id>/`).
- The Durable Object passes `cf-connecting-ip` on to the container. With `--behind-proxy`,
  the directory counts sign-in attempts by it (`visitor()` in `state.rs`). Without it, every
  visitor would share one rate-limit bucket.
- If the container can't start in time, the offline page and the JSON 503 answer as they do
  now.

**The Durable Object and the container.**
- One named Durable Object, `vox`, with the `durable_object` scheduling policy. It starts the
  container on the first request and proxies HTTP and WebSockets to ports 7700 and 7790.
- It stops the container (SIGTERM) after **15 minutes** with no requests and no open world
  socket.
- Because the Durable Object decides when to switch images, a new release stops the old
  container before starting the new one. Two containers never write the same databases.

**Processes and flags.** The image's command today starts only the directory, with none of
production's flags (`deploy/docker/Dockerfile`). `deploy/docker/start.sh` becomes the
entrypoint, with `tini` still PID 1 and the unprivileged user (uid 10001) that owns
`/var/lib/vox`. It runs, in order:

1. Write the signing key from `VOX_DIRECTORY_KEY`, as the exact file text (64 hex digits and
   a newline, `bins/vox-directory/src/util.rs`), and its `.pub` beside it.
2. `litestream restore -if-replica-exists` each database: `directory.db` and each world's
   `<id>.db`.
3. `litestream replicate`, with a supervisor as its child process. The supervisor:
   1. starts the directory with `vox-directory.service`'s flags: `--secure`,
      `--behind-proxy`, `--public-url https://vox.fail`, `--steam`, the `--world` list and
      `--instances-at http://127.0.0.1:7790`. Without `--secure` and `--public-url`, cookies
      lose `Secure` and the Steam and Discord return addresses are wrong;
   2. waits until the directory answers. vox-host reads `directory.key.pub` at start
      (`--directory-key`);
   3. starts vox-host with `vox-host.service`'s flags (`--directory-url
      http://127.0.0.1:7700`, `--idle-stop 10`, `--keep void`, `--instances`, the worlds)
      plus `--no-snapshots`;
   4. stops the container if either process exits.

Both processes get `VOX_WORLD_SECRET`. The directory also gets the Discord and Steam secrets.

**Storage.**
- The replica lives in an R2 bucket, `vox-data`, under `litestream/`. Litestream reaches it
  over R2's S3 API with an R2 token limited to that bucket.
- Litestream keeps **7 days** of history, matching the world format's snapshot week.
  `litestream restore -timestamp` can take a database back to any moment in that week.
- Inside the container, worlds run with `--no-snapshots`: the replica replaces the snapshot
  folder, which would vanish on every restart. Keeping `vox-format` snapshots in R2 (an R2
  `BlobStore`) is later work.

**Secrets.**
- Worker secrets, passed to the container as environment variables:
  - the four in `directory.env`;
  - `VOX_DIRECTORY_KEY` (the signing key file's text, made once by the setup script);
  - `LITESTREAM_ACCESS_KEY_ID` and `LITESTREAM_SECRET_ACCESS_KEY`.
- None are in the repository or the image.

**Releases.**
- A `v*` tag builds the image as now. The release job then pushes it to Cloudflare's
  registry and deploys the Worker with the new image reference.
- Worker-only changes on `main` deploy as now (`edge.yml`), with the image reference
  unchanged.
- The CI token gains Containers and Durable Objects rights. The bucket and its token are made
  once by the setup script, not by CI.

**Retiring the server path.**
- Delete the tunnel `vox`. `vox.fail` goes back to a proxied placeholder record, since the
  Worker answers everything.
- Remove the server-pull deploy (`vox-update.sh` with its service and timer, `deploy.env`,
  the bundle in `release.yml`), and the tunnel steps in `cloudflare-setup.sh` and
  `deploy/README.md`.
- The systemd units, the Docker image and the Helm chart stay, for anyone who hosts Vox
  themselves.

## What wakes the container

Checked in `apps/edge/src/worker.ts`, `container.ts` and `apps/site/src/components/LiveWorld.tsx`
(vox-6iq.5.2):

- **Not the Worker's own files:** the pages, `/pkg/`, `/assets/`, `/data/`, `/_offline/`.
- **`/api/worlds`** (GET, exact path, no query) is answered from a copy (`caches.default`; only
  200 answers are kept, for an hour at most). The copy is per Cloudflare location: `caches.default`
  is not shared across data centres. A copy under a minute old answers without the container. An
  older copy also answers while the container sleeps: the Worker asks the Durable Object whether
  the container runs (`isRunning`, which starts nothing) and forwards only when it does (then the
  copy is refreshed). If that question fails, the Worker forwards, as it did before. A location
  with no copy at all forwards: that one request wakes a sleeping container. When the servers
  are down, the last copy answers with `no-store` instead of the 503.
- **`/api/me` without a session** (GET, exact path, no query, no `vox_session` cookie) is answered
  from that copy: `{ name: null, sign_in_with }`, the same list as the directory's, `no-store`.
  A signed-out page view at a location with a copy never reaches the container. Without a copy,
  or with one stored before `sign_in_with` was added, the request forwards (a wake).
- **Still wakes a sleeping container:** the first request per location after a deploy or cache
  eviction (no copy yet); any request with a `vox_session` cookie, even a stale one (the directory
  checks it); sign-in and sign-out; every other `/api/` call (POST, HEAD, a query string); and a
  world's socket under `/w/`.
- **Not verified on Cloudflare.** The tests (`apps/edge/src/worker.test.ts`) use a stand-in
  Cache and a stand-in Durable Object. Not checked: how the Cache API behaves per location, and
  whether a copy past its `max-age` is still returned; that a read of `ctx.container.running`
  (`VoxServers.isRunning`) starts nothing; the RPC call's cost. A stored copy is served for at most
  its one-hour `max-age`, or until Cloudflare evicts it, whichever is first (not "until a request
  wakes the container"): after a deploy that changes the world list, downloads or sign-in options, a
  signed-out visitor can see the old ones for up to an hour. `release.yml` does not purge the cache.
- **What visitors notice (owner to approve before a release).** (a) During a real outage a signed-out
  visitor still sees the normal front page (sign-in form, world list); the offline page appears only
  when they sign in, sign up or press Play (before, `/api/me` answered the offline 503 at once).
  (b) The stale list above. (c) The first anonymous visit at a location with no copy still wakes the
  container and waits through a cold start, as before. (d) From PR #72: 24 players and 20 watchers
  per world, and the live hero starts on a click.
- **Check after the release (needed before calling `vox-6iq.5.2` done).** Wait until the container
  sleeps, open the front page in a fresh browser with no cookies, and confirm the Cloudflare logs show
  no container start. Until then the status is "done in code, unverified on Cloudflare".
- A signed-out `/api/me` at a location with no copy forwards (only `/api/worlds` stores a copy); the
  home page calls both, so the effect is small.
- Beads: `vox-6iq.5.2` and its follow-ups `vox-6iq.5.22` and `vox-6iq.5.23` cover this section.
- **The live view** does not start on the page view. A visitor clicks "Watch live", and it
  starts only in a tab that is showing. Its watcher socket keeps the container awake while it
  runs (`container.ts` renews the timeout while sockets are open). Stopping it after ten
  minutes in a hidden tab needs a client stop export: bead `vox-461`.
- The container sleeps after 15 minutes (`IDLE_MS`) with no requests and no open sockets.

## Costs and limits

- **Money.** The $5 Workers Paid plan includes 25 GiB-hours of memory, 375 vCPU-minutes and
  200 GB-hours of disk a month. A basic instance awake all month would use about 730 GiB-hours.
  It sleeps when idle, so a quiet month stays near $5. Every 100 hours awake beyond the
  included amount costs about $1. R2 costs little at this size.
- **Data loss.** A planned stop or sleep loses nothing: the worlds save, then Litestream
  ships the last changes. A hard kill loses about a second of writes, Litestream's sync
  interval.
- **Cold start.** Cloudflare quotes 1–3 s for a container. Restoring the databases adds a
  little: they are small today. The phase 7 bead measures it.
- **Memory.** Measured 2026-12-04: a planet tile holds about 1 GB once a player is on it (a
  fall from orbit to the planet peaks near 900 MB), so basic's 1 GiB froze the servers when the
  planet first ran in production. The container is standard-1 (4 GiB, half a vCPU;
  `INSTANCE` in `apps/edge/src/container.ts`), which costs more per awake hour than basic.
  vox-host's `--idle-stop 10` still stops worlds nobody is in. A container whose servers stop
  answering (a plain request unanswered for 30 s, then a health check of both ports, 5 s each,
  failing twice 3 s apart) is replaced by the Durable Object, once however many requests found it
  hung, since Cloudflare keeps a hung one running while requests arrive. It gets SIGTERM first, so
  the worlds save and Litestream sends the last changes; if it hasn't stopped after 20 s the stop
  is forced, which can lose the last second of writes. World sockets don't set the check off.
- **Atlas tiles** are made on demand, so Litestream wouldn't know their databases. Running an
  atlas on vox.fail needs Litestream's directory replication, or a list made at start. Not
  needed today.

## To check while building

- Whether an open WebSocket through the Durable Object counts as activity. The code doesn't rely
  on it: the Durable Object relays world sockets itself, counts them, and renews the inactivity
  timeout from an alarm every five minutes while any are open. A socket that arrives during a
  cold start is refused with 503 and `Retry-After`, and both clients reconnect.
- That `cf-connecting-ip` reaches the container through the Durable Object. If it doesn't,
  the Worker sets it from the request.
- How long Cloudflare waits after SIGTERM. With continuous replication, only the
  last second is at risk either way.
- That Litestream (0.3.x) restores from and replicates to R2 with a bucket-scoped token.

## Phases (beads)

Each phase is one bead for a writer, with a review bead after each group. The commands are the
acceptance checks.

1. **Litestream in the image.**
   - Change: `deploy/docker/Dockerfile` (add litestream, pinned with a checksum like oxen),
     new `deploy/docker/start.sh`, new `deploy/docker/litestream.yml`.
   - Accept: `docker build` works. `tools/dev/litestream_probe.sh` runs the image against a
     test prefix in R2: write, kill, start again, and the data is there.
2. **The signing key from a secret.**
   - Change: `start.sh` writes `directory.key` and `.pub` from `VOX_DIRECTORY_KEY`, and
     refuses to start without it. Its supervisor starts the directory and vox-host with
     production's flags, in that order.
   - Accept: the probe signs in, restarts, and an old token still verifies. A world socket
     connects with a directory token.
3. **The Worker serves the whole site.**
   - Change: `apps/edge/build.ts` copies the site, assets and data. A `_headers` file gives
     the directory's security and cache headers. Clean page URLs map to their files.
   - Accept: `bun test` in `apps/edge` passes, and new tests check the headers on `/`,
     `/pkg/` and `/api/`, and that `/play` serves `play.html`.
4. **The Durable Object and the container.**
   - Change: `apps/edge/src/worker.ts`, new `apps/edge/src/container.ts`,
     `cloudflare.config.ts`.
   - Accept: `bun test` covers the routing: which paths go to the container; `/api/world/`
     and `/api/host/` refused; `cf-connecting-ip` passed on. `cf deploy --dry-run` passes.
5. **Cloudflare setup.**
   - Change: `deploy/cloudflare-setup.sh` makes the R2 bucket and its token, the Worker
     secrets and the directory key, deletes the tunnel, and sets the placeholder record.
   - Accept: run twice; the second run changes nothing.
6. **Releases.**
   - Change: `.github/workflows/release.yml` pushes the image and deploys; the CI token's
     scope grows.
   - Accept: `actionlint`. A test tag deploys, and `/api/me` answers from the container.
7. **Retire the server path, and measure.**
   - Change: remove `deploy/vox-update.*` and `deploy/deploy.env`, and update
     `deploy/README.md`, AGENTS.md and okf. Measure cold start and memory, and set the
     inactivity timeout and instance size from what's measured.
   - Accept: `tools/dev/check_links.sh` (or a grep for removed paths) is clean, and the
     numbers are recorded here.
