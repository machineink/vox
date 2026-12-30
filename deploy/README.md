# Deploying Vox

vox.fail runs entirely on Cloudflare (design: [cloudflare-hosting.md](../docs/design/cloudflare-hosting.md)).
To host Vox on your own machine instead, see [Hosting Vox yourself](#hosting-vox-yourself).

## vox.fail on Cloudflare

```
browser ──► Worker vox-edge (vox.fail/*, apps/edge)
             ├─ pages, /pkg, /assets, /data ──► the Worker's files
             └─ /api, /auth, /w ──► Durable Object "vox" ──► one container (basic)
                                                              ├─ vox-directory :7700
                                                              ├─ vox-host :7790 (every world)
                                                              └─ litestream ⇄ R2 bucket vox-data
```

- **The Worker** serves the site's files itself.
- **The container** starts on the first request to `/api/`, `/auth/` or `/w/`, and sleeps after
  15 minutes with no requests and no players. The front page asks `/api/me` and `/api/worlds`,
  and its live view opens a socket to the first world the directory lists other than Limbo, only on a click. A signed-out visit does not wake a
  sleeping container once the Worker holds a copy of the world list at that location (up to an hour;
  the first visit per location still wakes it; unverified on Cloudflare until a release: bead
  `vox-6iq.5.2`, `docs/design/cloudflare-hosting.md`).
- **Each start** restores the databases from R2 (`deploy/docker/start.sh`).
- **While it runs**, Litestream streams every change back to R2, with a week of history.
- **If it can't start**, the site shows the offline page (`/_offline/`).
- **Portals** in the levels name worlds by port (`":7781"`), so from `wss://vox.fail/w/7780/ws`
  that's `wss://vox.fail/w/7781/ws`. vox-host answers each world at its old port's path too, so
  the levels work unchanged.

### Setting it up (once)

1. **The Workers Paid plan** ($5 a month). Containers need it: dash.cloudflare.com → Workers &
   Pages → Plans.
2. **Cloudflare:** run `deploy/cloudflare-setup.sh` with the `cf` command line signed in
   (`cf auth login`). It's safe to run again. It sets:
   - the zone settings and rules (below);
   - the DNS records;
   - the R2 bucket `vox-data` and its token;
   - the R2 buckets `vox-packs` and `vox-originals` (see "Signed packs" below);
   - the private R2 buckets `vox-support` (support bundles, deleted after 30 days) and `vox-symbols` (the desktop client's debug info; see "Debug symbols" below);
   - the Worker's secrets:
     - `VOX_DIRECTORY_KEY`, the signing key: never change it once set, or everyone is signed out;
     - `VOX_WORLD_SECRET`;
     - Litestream's two R2 keys.
3. **The sign-in sites:** run the script again with their secrets in the environment:
   `VOX_DISCORD_CLIENT_ID=… VOX_DISCORD_CLIENT_SECRET=… VOX_STEAM_KEY=… VOX_GITHUB_TOKEN=… deploy/cloudflare-setup.sh`.
   - **Discord:** discord.com/developers/applications → New Application → OAuth2, with the
     redirect `https://vox.fail/auth/discord/return`. Only the `identify` scope is asked for.
   - **Steam:** nothing to register. A Steam Web API key (steamcommunity.com/dev/apikey) lets
     new accounts take their Steam name.
   - **Reports to GitHub:** the site's Report / Suggest form (every page, and the closed alpha's
     banner) files issues on machineink/vox for people without a GitHub account. Make a
     fine-grained token (github.com/settings/personal-access-tokens → only that repository →
     Issues: read and write; nothing else) and pass it as `VOX_GITHUB_TOKEN=…`. Make the labels
     `alpha`, `bug`, `enhancement`, `stream` and `prop` in the repository first (an issue is
     filed without labels if they're missing). Without the token the form says reports are off.
     Reports are limited to 3 an hour (10 a day) per guest address; signed in, 5 an hour (20 a
     day) per account and 10 an hour (30 a day) per address; and 60 an hour (200 a day) in all
     (`bins/vox-directory/src/reports.rs`).
   - **Apps signing in with vox.directory** (OAuth 2.1, ADR 0015): pass the registered apps as
     `VOX_OAUTH_CLIENTS="$(cat clients.json)"` (a JSON list of `client_id`, `name`,
     `redirect_uris` and `scopes`; a first-party site signing in for a session cookie, such as
     vox.fail through vox.directory, adds `"session": true` and may list no scopes) and the APIs their tokens may be for as
     `VOX_OAUTH_RESOURCES="https://… https://…"`. They are secrets so the list of apps stays out
     of this repository. Without them no app can sign in. Check after the next deploy:
     `curl https://vox.fail/.well-known/oauth-authorization-server` names the issuer
     `https://vox.fail`.

### Shards (off until VOX_SHARDS is raised)

The worlds can run on several containers, one per shard (`docs/design/crossings-and-shards.md`,
section 6). It is off: `VOX_SHARDS` is `1` in `apps/edge/wrangler.jsonc`, which is one container.

To turn it on:

1. In `apps/edge/wrangler.jsonc`, set `VOX_SHARDS` in `vars` to the number of shards (for example
   `"2"`). Optionally set `VOX_SHARD_REGION` (default `16`: the side, in tiles, of a region that a
   shard holds; `0` puts a whole planet on one shard).
2. Check that `VOX_DIRECTORY_PUBKEY` is set. `deploy/cloudflare-setup.sh` sets it from the directory
   key when `VOX_DIRECTORY_KEY` is in the environment. A key set by an earlier run can't be read back
   from Cloudflare, so pass it again for that run.
3. Deploy, as a release does (`bunx wrangler deploy` in `apps/edge`).

**Alpha caveat:** a tile that moves to shard `n > 0` when `VOX_SHARDS` goes above 1 starts fresh
there. Its edits stay under shard 0's Litestream prefix, and the tile is generated again on shard `n`. This is accepted for
the alpha; there is no migration.

**Local test:** `tools/dev/shards.sh --region 8 <script.witness>` starts a directory, two
`vox-host`s and `tools/dev/shard_proxy.ts`, and runs the witness script through the proxy. The
witness client opens a window, so run it under `xvfb-run -a -s "-screen 0 1280x720x24"` without a
display, for example `tools/dev/shards.sh --region 8 tools/witness/edge-run.witness`.

### Moving the issuer to vox.directory (B1c)

Until this is done vox.fail is the issuer and nothing below applies. The directory's own address
(`--public-url`) is also the OAuth issuer, Steam's realm and Discord's redirect, so they move
together, in **one release that carries nothing else** (`deploy/docker/directory.args` holds the
line, commented, until then). Needs first: the Worker answering on vox.directory and its zone set
up (B1a): vox.directory is a zone in vox.fail's account, the Worker has a route on it
(`apps/edge/wrangler.jsonc`), and `cloudflare-setup.sh` gives it vox.fail's zone settings and a
proxied placeholder record. Until B1c, vox.directory serves exactly what vox.fail does.

1. **Register the site.** `VOX_OAUTH_CLIENTS` gains
   `{"client_id": "vox-fail", "name": "Vox", "redirect_uris": ["https://vox.fail/signed-in"],
   "scopes": [], "session": true}`, beside the apps already registered (the list is a secret and
   stays out of the repository).
2. **Discord.** Add the redirect `https://vox.directory/auth/discord/return` in the developer
   portal (keep the old one until the release is checked). Steam's realm follows `--public-url`.
   `VOX_DISCORD_CLIENT_ID`, `VOX_DISCORD_CLIENT_SECRET` and `VOX_STEAM_KEY` must be set on the
   Worker (`vox-vdir.14`), or those sign-ins stay off.
3. **Secrets.** `deploy/cloudflare-setup.sh` sets them, on the owner's computer, with his approval.
4. **The release.** In `deploy/docker/directory.args`, `--public-url` becomes
   `https://vox.directory` (replace the `https://vox.fail` line, as its comment says), then the
   owner pushes the tag. Tell every app that names the issuer, so it switches in the same window.
5. **Check.** `curl https://vox.directory/.well-known/oauth-authorization-server` says
   `"issuer": "https://vox.directory"`; signing in on vox.fail goes to vox.directory and back;
   the home page's "Apps signed in" and "Link your Steam account" go to vox.directory.

Everyone's sessions end once (the cookie is for the new host), and every app signs in again. To
go back, restore the old `--public-url` and release again: the registered clients stay valid.
Do not set `--oauth-issuer` alone: Steam and Discord return to `--public-url`, so a sign-in
started on vox.directory would come back to vox.fail without its cookie.

### Third-party apps (Client ID Metadata Documents)

Off by default. `--oauth-cimd-scope <scope>` (repeat it) or `VOX_OAUTH_CIMD_SCOPES` (spaces
between) lets an app named by an https metadata document sign in, each person allowing it first
on `/consent`; the scopes are the most any such app may ask for, whatever its document says. Leave
them unset until the external security review of the OAuth server (A11) is done. The directory
fetches each document itself, so the container must reach the public internet; it refuses
addresses that are private, loopback or link-local after DNS. `--oauth-cimd-allow-loopback` is
for local play only.

### The vox MCP server

`vox-mcp` (a person's own AI lists, reads and deletes their support bundles, and reads their account)
runs in the same container as the directory, started by `vox-supervise` only when `VOX_MCP_SECRET` is
set (flags: `deploy/docker/mcp.args`). The Worker sends `/mcp` and
`/.well-known/oauth-protected-resource` to it (`apps/edge/src/ports.ts`). To turn it on, on the owner's
computer, with his approval:

1. `VOX_MCP_SECRET="$(openssl rand -hex 32)"`; keep it for step 2 and pass it to `cloudflare-setup.sh`.
2. Add `https://vox.fail/mcp` to `VOX_OAUTH_RESOURCES`, and
   `"https://vox.fail/mcp": "<sha256 of the secret>"` to `VOX_OAUTH_INTROSPECT` (see below).
3. Let the AI apps that may connect sign in: list them in `VOX_OAUTH_CLIENTS` with the scopes
   `vox:profile vox:workspaces.read vox:listings.read vox:support.read vox:support.delete` (or turn on
   metadata-document clients with `VOX_OAUTH_CIMD_SCOPES`).
4. `cloudflare-setup.sh`, then a release (the image carries `vox-mcp`).
5. Check: `curl https://vox.fail/.well-known/oauth-protected-resource` names the resource and the
   issuer; `curl -i https://vox.fail/mcp` answers 401 with a `WWW-Authenticate` challenge.

### Token introspection

APIs that check access tokens themselves (`crates/vox-oauth`) need nothing here. One that can't,
or that must know at once when a person signs an app out, asks `POST /api/oauth/introspect`
(RFC 7662) with `token=<access token>` and its own secret as `Authorization: Bearer <secret>`.
It learns only about tokens for its own resource; a token is live while its sign-in is (revoking
or signing the app out ends it at once, not after its ten minutes). Off until listed:

1. Make the API's secret: `openssl rand -hex 32` into a private file, given to that API only.
2. Its SHA-256: `printf %s "$(cat api.secret)" | sha256sum | cut -c1-64`.
3. `VOX_OAUTH_INTROSPECT='{"<resource URL>": "<that hash>"}'` (or `--oauth-introspect <file>`),
   one entry per API, each resource one of `VOX_OAUTH_RESOURCES`, at most 16, every secret its
   own; then `cloudflare-setup.sh` and a release (or a restart where only the secret changed).

To change a secret, replace its hash and restart: the old secret stops at once. The check:
`introspection_says_whether_a_token_is_live` in `bins/vox-directory/tests/oauth.rs`.

### Email

The directory sends the email verification codes (B2) through Cloudflare Email Service
(`--mail-cloudflare <account id>` or `VOX_MAIL_CLOUDFLARE_ACCOUNT`). Until it is set, asking for
a code answers 503. Once:

1. In the dashboard, Email Service, Email Sending: onboard the sending domain (vox.directory; it
   must use Cloudflare DNS) and let it add the SPF and DKIM records. The account needs the
   Workers paid plan; on the free plan mail goes only to verified addresses.
2. An account API token with **Email Sending: Edit** and nothing else.
3. `VOX_MAIL_TOKEN=<token> VOX_MAIL_CLOUDFLARE_ACCOUNT=<account id> VOX_MAIL_FROM=<address on that
   domain> deploy/cloudflare-setup.sh`, then a release (or a restart where only the secrets changed);
   or set the three in the `production` environment on GitHub, and the next release puts them on.

The from address is one plain address (no display name); the account id is 32 hex digits; the
directory refuses to start when either is wrong or the token is missing, and names which. A
self-hosted directory can send through its own service instead: `--mail-webhook <url>` posts
`{to, subject, text}` with `VOX_MAIL_TOKEN` as its bearer, and wins when both are set.
`--mail-log` writes the codes to the log, for local play only.

### Passkeys

Passkeys (B3) are off until the directory has a relying party id: `--passkey-rp <host>` or
`VOX_PASSKEY_RP`. Pages at `https://<host>` may use them, and so may `--public-url` when its host is
the id or under it; an id that isn't a host name stops the directory starting. A passkey works only for the id it was made for, so changing the id later
strands every passkey made before: set it once, to where sign-in will live for good (vox.directory,
once sign-in moves there with B1c). Then `VOX_PASSKEY_RP=vox.directory deploy/cloudflare-setup.sh`, or
the `production` environment on GitHub, and a release. Signed in, people add a passkey under
Passkeys on the home page; signed out, "Sign in with a passkey" asks for no name. The check:
`cargo test -p vox-directory --test passkeys`.

### Rotating the OAuth signing key

Access tokens are signed with a key derived from the directory's own (`seed`) unless
`VOX_OAUTH_KEYS` names others. The first key listed signs; every key listed is published at
`/api/oauth/jwks`, so a token stays good until its key leaves the list. APIs checking tokens
(`crates/vox-oauth`) should cache the JWKS for at most an hour and fetch it again, once, when a
token names a `kid` they don't have. Rotate in three deploys (`cloudflare-setup.sh` with the new
value, then a release, or a container restart where the secret is all that changed):

1. **Publish the new key.** `openssl rand -hex 32` into a private file, then
   `VOX_OAUTH_KEYS="seed $(cat new.key)"` (the old key still signs). Wait an hour, so every
   API's cached JWKS has the new key.
2. **Sign with it.** `VOX_OAUTH_KEYS="$(cat new.key) seed"`. Access tokens live 10 minutes:
   wait at least 11 (the checkers allow a minute of clock leeway).
3. **Retire the old one.** `VOX_OAUTH_KEYS="$(cat new.key)"`. Tokens it signed are now refused.

The next rotation starts from that list (`"<current> <next>"`), never more than 4 keys at once.
Refresh tokens are not signed, so a rotation signs nobody out. Never reuse a retired key. For a
leaked key, skip the waits: go straight to step 3 with a fresh key, and every app signs in again
with its refresh token. The check: `keys_rotate_and_old_tokens_pass_until_their_key_leaves`
in `bins/vox-directory/tests/oauth.rs`.
4. **GitHub:** the `production` environment holds `CLOUDFLARE_API_TOKEN` and
   `CLOUDFLARE_ACCOUNT_ID`, and only `main` and `v*` tags may use it. The token, "vox-edge CI",
   has Workers Scripts, Workers Containers and Cloudchamber Write on the account, and Workers
   Routes Write and Zone Read on vox.fail and vox.directory (the Worker has a route on each).

### Releasing

**Before tagging**, bring the docs up to date in the release's pull request (or one merged just
before the tag), by hand or by an agent:

1. **`README.md`**: the version line, and what Vox is and can do if the release changes that. Keep it
   short: what changed goes in the release notes, and building goes in `docs/development.md`. Redraw the
   pictures (`tools/dev/screenshots.sh`) if the look changed.
2. **`knowledge/`**, with `akb` (see the end of `AGENTS.md`):
   - bring the status notes (`current-state`, `roadmap`, `verification-gaps`) up to what ships;
   - add a `Decision` note for each decision made since the last release (`git log <last tag>.. -- knowledge`
     shows what is already recorded);
   - close or change the `Risk` notes the release settles;
   - `tools/dev/knowledge.sh refresh`, then `tools/dev/knowledge.sh check` passes.
3. Before the deploy, the witness account `witness-runner` (named in `deploy/docker/directory.args`) must exist on
   production. It has existed since 2026-12-04; its password is the operator's and is not in the repository.
4. Bump the workspace version (`[workspace.package]` in `Cargo.toml`) in the same pull request,
   and merge it.

Release notes live in `docs/releases/<version>.md` (for 0.2.0, `docs/releases/0.2.0.md`).

**Releases tag themselves** (`.github/workflows/tag.yml`): when CI passes on main and the
workspace version has no tag yet, that commit is tagged `v<version>` and the release, Steam and
server workflows start on the tag. Merges that leave the version alone ship nothing. Tagging by
hand (`git tag v0.5.0 && git push origin v0.5.0`) still works, and tag.yml then finds the tag and
does nothing. `.github/workflows/release.yml` then:

1. builds the image once (`deploy/docker/Dockerfile`, which includes the browser client, and
   lists the release's desktop downloads on the site);
2. takes the site, assets and data out of it for the Worker;
3. pushes the image to Cloudflare's registry;
4. puts the Worker's secrets that are set in the `production` environment (the sign-in sites',
   the report token, the OAuth settings and the mail sender's: the names `cloudflare-setup.sh` takes from its
   environment) on the Worker; one not set there is left as the Worker has it. So a secret is
   changed by changing it in GitHub and releasing, with no run on anyone's computer. The keys
   `cloudflare-setup.sh` makes once (`VOX_DIRECTORY_KEY`, `VOX_WORLD_SECRET`, Litestream's) are
   never touched;
5. deploys the Worker, its Durable Object and the container with `wrangler deploy`.

The browser client takes a while to build, so a release goes live in about half an hour. A
running container keeps its image until it next sleeps, so nobody playing is cut off; the next
start uses the new one. Pull requests and `main` only run the Worker's checks (`edge.yml`).

To go back: `bunx wrangler rollback` in `apps/edge` (the Worker and its image reference), or tag
the older commit again.

The same tag also builds the desktop client for Steam (`.github/workflows/steam.yml`): see
[steam/README.md](steam/README.md).

The same tag also builds the self-hosting servers (`.github/workflows/servers.yml`):
`vox-server-<tag>-linux-x64.tar.gz` and `…-linux-arm64.tar.gz`, each `bin/` (vox-directory,
vox-server, vox-host, vox-relay), `web/`, `assets/`, `data/`, `systemd/` and a README. They are
built in Debian bookworm, as the image is, so they need glibc 2.36 or newer.

The stream app ships as **vox-stream**, with its own tag, so it never shares a release with Vox:
`git tag stream-v0.1.0 && git push origin stream-v0.1.0`. `.github/workflows/stream.yml` builds
`vox-stream-v0.1.0-windows-x64-setup.exe`, `vox-stream-v0.1.0-windows-x64.zip` and
`vox-stream-v0.1.0-linux-x64.tar.gz` and attaches them to the release `stream-v0.1.0`. A tag of
`v*` never runs it, and an `stream-v*` tag never runs `release.yml`, `steam.yml` or `servers.yml`.
A manual run (Actions → vox-stream → Run workflow) builds the files as artifacts and attaches
nothing. Its Steam app: [steam/README.md](steam/README.md#vox-stream).

**Every download is signed.** Each archive is packed by `tools/release/pack.py`: one top folder,
a `MANIFEST.sha256` of every file inside, and the same bytes for the same files (fixed order,
owners, modes, and the tagged commit's time as `SOURCE_DATE_EPOCH`; the programs themselves are
not yet built reproducibly). Each product's `<product>-<version>-SHA256SUMS.txt` lists
its files and is signed keylessly with cosign (`…SHA256SUMS.txt.sigstore.json`), and every file
gets a GitHub build attestation. Only the release jobs get `id-token: write` and
`attestations: write`. How people check them: [docs/help/verify-downloads.md](../docs/help/verify-downloads.md).
CI runs `tools/release/test_pack.py` and `tools/ci/release_dry_run.sh` on every pull request.

Each release is made as a draft, filled, and then published: a published release on this
repository is immutable and refuses new files (HTTP 422). `tools/release/publish.sh` does this
for every workflow. A `v*` release holds two products (the game from `steam.yml`, the servers
from `servers.yml`): it is published only when both products' SHA256SUMS are on it, and the two
release jobs share a concurrency group so they never fill it at once. While it waits, the draft's
title says what for ("v0.6.1 (draft: waiting for vox-client; it publishes itself, do not publish
it by hand)"), and the workflow run's summary says the same.

**Never publish a draft release by hand**, on GitHub or with `gh release edit`. Only
`publish.sh` publishes. v0.6.0 was published outside it (no workflow run did it) with the
servers on it while the macOS client was still building; the clients could then never be
attached, and they ship with the next version instead. If a workflow fails, the release stays a draft with what arrived: fix
the cause and rerun the failed job (its builds are kept as artifacts for 90 days), and it
publishes. A workflow that finds its tag's release published without one of its products stops
with a message, and those files need a new version. A rerun on a release that is already
published and whole does nothing. `release.yml` (the vox.fail deploy) has no part in this: when
it fails, the GitHub release is not affected and is not to be touched.

CI runs `tools/release/publish.sh --self-test` (a fake `gh`: both orders of the two workflows, a
release published early, an unreadable GitHub, a rerun).

The unmerged branch `origin/ci/installers` (bead `vox-u0m`) rewrites `release.yml` and adds
`client-build.yml` and `nightly.yml`. Its `release.yml` creates the `v*` release itself, with the
files on it and not as a draft, and still says `windows.yml` runs on the same tag. Once it merges,
`steam.yml` stops at "already published" unless that release is made the draft-then-publish way
too. Settle that in the branch before it lands.

### Signed packs

The game's art packs (docs/design/signed-packs.md) live in two R2 buckets:

- **`vox-packs`** holds what players download: each file under its hash, each signed manifest
  under its pack id, and the latest-version pointer under `heads/<publisher>/<name>`. The edge
  Worker serves it at `https://vox.fail/packs/`, through its `PACKS` binding in
  `apps/edge/wrangler.jsonc`. It serves only those names, GET and HEAD, and no listing.
- **`vox-originals`** holds the source files the packs are built from. It is private: nothing
  serves it, and the setup script gives it no public URL.

Uploading a pack is the owner's step. `vox-pack` never uploads. `cargo run -p vox-pack -- upload
<signed> <dir> --dry-run` checks the signed manifest and every file in `<dir>`, then prints the
`npx wrangler r2 object put` lines for `vox-packs`. Run them in the printed order (files, then the
manifest, then the head) with your own Cloudflare login. The script's names can be changed with
`VOX_PACKS_BUCKET` and `VOX_ORIGINALS_BUCKET`. If the packs bucket gets another name, the Worker's
binding and `vox-pack upload --bucket` must name it too.
### Releasing the launcher

The launcher (`bins/vox-launcher`) ships on its own tag, so it never shares a release with the
game: `git tag launcher-v0.1.0 && git push origin launcher-v0.1.0`. The tag must be `launcher-v`
plus the version in `bins/vox-launcher/Cargo.toml`, which must equal the one in
`tauri.conf.json`; the workflow stops otherwise. `.github/workflows/launcher.yml` builds, from
the page in `apps/launcher`:

- Windows: `vox-launcher-v0.1.0-windows-x64-setup.exe` (NSIS);
- macOS: `vox-launcher-v0.1.0-macos-universal.dmg` and `…-macos-universal.app.tar.gz`;
- Linux: `vox-launcher-v0.1.0-linux-x64.AppImage` and `…-linux-x64.deb`.

The setup.exe, the app's tar.gz and the AppImage are what the launcher updates itself from; each
has a `.sig` beside it, signed by Tauri with its own minisign key. The release job lists all the
files in `vox-launcher-v0.1.0-SHA256SUMS.txt`, signs that with cosign, attests the files and
publishes the release (`tools/release/publish.sh`), as for the other products. The `r2` job
(when `VOX_DL_BUCKET` is set, in the `downloads` environment) puts the three updater files and
their signatures at `launcher/<version>/` on R2 and then writes `launcher/latest.json`
(`tools/release/launcher_latest.py`; served at `https://vox.fail/dl/launcher/latest.json`). A
tag with a dash in its version (a pre-release) uploads its files but leaves `latest.json` alone.
A manual run (Actions → vox-launcher → Run workflow) builds the files as artifacts and attaches
or uploads nothing. If the `r2` job fails, re-run that job only (it reuses the built files); a
whole re-run rebuilds the files with new bytes under the same immutable keys, so make a new tag
instead. The updater key must have a password (`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`).

Set once in the repository:

- the secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (a key made
  with `bunx @tauri-apps/cli@2 signer generate`; keep it apart from the release key);
- the variable `TAURI_UPDATER_PUBKEY`, that key's `.pub` file (the workflow puts it into the
  build; `tauri.conf.json` keeps a placeholder);
- the variable `VOX_RELEASE_PUBKEY`, the same one the game's downloads use (see
  [steam/README.md](steam/README.md)): the launcher checks the game's index with the key built
  into it, so the build stops if it is missing;
- the R2 variables and secrets of the `downloads` environment, as for `steam.yml`.

Not signed yet: Windows has no Authenticode certificate, so SmartScreen warns about the
installer. The macOS app is signed and notarised only when the five Apple secrets `steam.yml`'s
macOS job uses are all set; otherwise it is built unsigned and the log says so. The workflow
has run for `launcher-v0.1.0`, which is published.

### Data, backups and restores

- **What's stored:** the databases in R2, under `vox-data/vox/<name>.db/`: `directory.db`
  (accounts, characters, wallets and ledger, plots, structures), `bags.db` (the players' bags, one
  per host; a shard's under `vox-s<n>/`) and one per world.
- **History:** Litestream keeps a daily snapshot and every change for a week.
- **Point-in-time restore:** with the container asleep, run
  `litestream restore -timestamp <time> -o directory.db s3://vox-data/vox/directory.db?endpoint=https://<account>.r2.cloudflarestorage.com`
  with an R2 token in `LITESTREAM_ACCESS_KEY_ID` and `LITESTREAM_SECRET_ACCESS_KEY`. Copy the
  result into a fresh replica only with care: the next start restores the latest copy from R2.
- **Trying it locally:** `tools/dev/litestream_probe.sh` and `tools/dev/container_probe.sh` run
  the container's start against a test bucket. `tools/dev/stop_probe.sh` needs neither: it stops the
  servers the way a runtime does (one signal to every process at once) and checks the world was
  saved.
- **Rolling back past the world editor:** world snapshots from that release on are zone format 2,
  which holds each zone's entities (portals, props, nodes, settings) as well as its blocks, and
  older binaries can't read them. Before going back to an older image, restore each world with the
  newer binary to a snapshot from before the upgrade (`vox-server --db <world>.db --restore <id>`,
  world stopped): it keeps the world's current entities, since that snapshot predates them. The
  restore is itself a snapshot, so the newer binary can still undo it. This needs a shell where the
  databases are (self-hosting; on Cloudflare, not yet: see below). The directory and the worlds
  are in one image, so they always update together.
- **Editing:** a world's owner and the editors they name edit it live at `/edit?world=<id>`
  (`docs/help/editor.md`). `--editors-all`, which lets guests edit a world with no directory, is
  for local play only (`tools/dev/play-local.sh`): it is refused alongside a directory and must
  never go into `deploy/docker/host.args`.

World owners (who may issue a world's currency) and grants of authority are made with the
directory's `admin` commands against `directory.db`:
`/opt/vox/bin/vox-directory --db /var/lib/vox/directory.db --key /var/lib/vox/directory.key <world flags> admin own-world limbo "Their Name"`,
or `admin grant "Name" 50`. The world flags are the `--world` lines in
`deploy/docker/directory.args`. **Not yet possible on Cloudflare:** there's no shell into the
container (`wrangler containers ssh` needs SSH set up in `wrangler.jsonc`, which it isn't), and
editing a copy outside would be overwritten by the next restore from R2.

### Debug symbols (`vox-symbols`)

The desktop client's debug info is not shipped: steam.yml builds it with the `release-sym` profile and
keeps the split files in the private `vox-symbols` bucket under `<commit>/<target>/`, uploaded on a
v* tag with the `R2_SYM_ACCESS_KEY_ID` and `R2_SYM_SECRET_ACCESS_KEY` secrets and the `R2_ENDPOINT`
variable (without them the files stay as run artifacts). `deploy/cloudflare-setup.sh` makes the bucket
without a public URL. To read a player's crash bundle, `tools/dev/symbolicate.sh --symbols <dir> <bundle.zip>`
names its frames from a local copy of the bucket; the commit and the target come from the bundle
(docs/design/support-bundles.md, section 7).

### Zone settings (`deploy/cloudflare-setup.sh` sets these)

- **Always Use HTTPS:** on.
- **WebSockets:** on.
- **Rocket Loader and Email Address Obfuscation:** off. Both rewrite the pages, which their
  content policy then blocks.
- **A cache rule** for `/pkg/`, `/assets/` and `/data/`: eligible for caching, respecting the
  five minutes the Worker sets.
- **A 301 redirect** from `www.vox.fail` to `vox.fail`. `www` has a proxied `AAAA 100::` record
  only so the rule sees requests.
- **`vox.fail` itself** has a proxied `AAAA 100::` record: the Worker answers everything.
- **Bot Fight Mode:** leave it off, or skip it for `/w/`. The desktop client isn't a browser and
  can't answer a challenge.

The desktop client goes to Limbo at vox.fail by default: `vox-client --token <launch code>`.
The start page's download buttons are the launcher's: `/download/windows`, `/download/macos`,
`/download/linux` and `/download/linux-deb` on the edge Worker redirect to the installer of the
launcher release `launcher/latest.json` names (on GitHub), or to the releases page before the
first one. A self-hosted directory can still list other files with `--download "Label=url"`
(the API returns them; the site no longer shows them). Each `v*` tag attaches the desktop game
(`vox-client-<tag>-windows-x64.zip`, `vox-client-<tag>-linux-x64.tar.gz`, the macOS build and
their signed `SHA256SUMS.txt`, from `steam.yml`) and the servers (from `servers.yml`) to its
GitHub release. Each `stream-v*` tag attaches vox-stream (from `stream.yml`) to its own.

## Pull request gate

`.github/workflows/ci.yml` runs on every pull request and on each push to `main`. Its jobs:

- `rust`: `cargo test --workspace`, `cargo check --workspace`, `cargo check -p vox-client` for wasm32, and clippy on the lines the pull request adds (`tools/ci/clippy_new.sh`). The check reads cargo's JSON output, not its terminal text, so a colour setting cannot hide a warning. The tree has older clippy warnings; the check ignores those. Its `--self-test` runs in CI too.
- `site`: the site's typecheck, tests and build, and the edge Worker's tests, typecheck and build.
- `docs`: the markdown links (`tools/dev/check_links.sh`), the knowledge base (`tools/dev/knowledge.sh check`), actionlint on the workflow files, and `bash -n` on the scripts in `tools/ci/` and `deploy/steam/`. The actionlint binary is pinned by a sha256 literal in `ci.yml`; the step fails when the download does not match it. akb is built from the commit in `tools/dev/akb.rev` and cached.
- `gate`: passes only when `rust`, `site` and `docs` all passed.

To stop a pull request from merging until CI passes, a repository owner adds the job `gate` as a required status check in the branch protection (or ruleset) for `main`. Requiring `gate` alone covers the three jobs above. This repository cannot set that rule itself.

The repository owner also sets these on `main` (branch protection or a ruleset, and the Actions settings):

- require the `gate` status check, as above;
- block force pushes to `main`;
- require approval before workflows from fork contributors run.

Follow-up: the third-party actions (`dtolnay/rust-toolchain`, `Swatinem/rust-cache`, `oven-sh/setup-bun` and others) are pinned by tag, not by commit SHA. Pinning them by SHA is still to do. Until then the `rust` job saves its cache only on `main`, so a pull request cannot evict main's entries.

## Hosting Vox yourself

The same servers run on any Linux machine (Debian 12 / Ubuntu 22.04 or newer). Alternatives:
the container image in `docker/`, or the Helm chart in `helm/` for Kubernetes (see
[helm/README.md](helm/README.md)).

1. **Build:** `cargo build --release -p vox-directory -p vox-host -p vox-server -p vox-client` and
   `tools/dev/build_web.sh` (the browser client), then the pages:
   `bun install && (cd apps/site && bun run build)`.
2. **Install:** copy to `/opt/vox`: `bin/` (the binaries), `apps/site/dist/` as `web/`,
   `assets/` and `data/`. Make a `vox` user and `/var/lib/vox` owned by it.
3. **Secrets:** copy `directory.env` to `/etc/vox/directory.env` (root, mode 600) and fill it in:
   the Discord client ID and secret, optionally a Steam Web API key, and a world secret from
   `openssl rand -hex 32`. Put the same `VOX_WORLD_SECRET=` line in `/etc/vox/worlds.env`
   (mode 600).
4. **Services:** install `vox-directory.service` and `vox-host.service` in `/etc/systemd/system`,
   then `systemctl enable --now vox-directory vox-host`.
   - The directory goes first: it makes the signing key (`/var/lib/vox/directory.key`, and
     `.pub` for the worlds).
   - vox-host runs every world on 127.0.0.1:7790, at `/w/<id>/ws` and at its old port's path. The old id `void` still reaches Limbo for one release (`/w/void/`).
   - With `--idle-stop 10`, a world starts with its first player and stops ten minutes after the
     last; `--keep limbo` keeps Limbo running.
   - With `--instances` (and the directory's `--instances-at http://127.0.0.1:7790`), it makes
     raid parties' copies of the dungeons.
   - `vox-world@.service` runs one world per unit instead. Its `/etc/vox/<id>.env` holds `PORT`
     and `SEED`.
   - Caps per world: 24 players and 20 watchers, set by `--max-players 24 --max-watchers 20` in
     `vox-host.service`, in `docker/host.args` (vox.fail's container) and in the Helm chart's
     `worldDefaults`. These are estimates from the code, not measurements (vox-6iq.5.1); the load
     test (vox-6iq.1.18) replaces them. The Rust defaults (`vox-server`'s `Config`) are still 100 players
     and 200 watchers; they apply only where no flag is given. A dungeon instance keeps the 20
     watchers and takes its own party size (`--instance-players`, 8). `vox-world@.service` has no
     caps flags, so it runs the 100 and 200 defaults.
5. **Expose it** through a Cloudflare Tunnel, with no open ports. `cloudflared/config.yml` is a
   locally managed tunnel's routes, for one world per port:
   - `cloudflared tunnel create vox`, then `cloudflared tunnel route dns vox <your host>`;
   - install the file as `/etc/cloudflared/config.yml`, then `cloudflared service install`.
   - With vox-host, route `^/w/` to `http://127.0.0.1:7790` instead, below the rule that refuses
     `^/w/[^/]+/link/?$`.
   - Keep `/w/<id>/link` and `/api/world/` refused, and never route `/api/` to vox-host (it serves
     `/api/host/instance`): they're for the servers on localhost.
   - `vox-directory.service` sets `--public-url https://vox.fail`: change it to your address.

   After a release, `deploy/purge-cache.sh` clears Cloudflare's cached files.
6. **Back up `/var/lib/vox`:** the directory's accounts, key, wallets and ledger, and every
   world's blocks.

**A server's crash, for a bug report.** A panic writes `crash/<time>.json` in the folder of the
server's database (`/var/lib/vox/crash/`). `sudo -u vox /opt/vox/bin/vox-host --data /var/lib/vox --support-bundle /tmp/host.zip`
(the same flags as the service) writes a zip of those records, the command line with secrets
removed, and no player data; with `VOX_WORLD_SECRET` set, the running host also serves it at
`/api/host/support-bundle` (not through the public address). With the same secret,
`/api/host/stats` shows each running world's players' streaming and light queues (no names), and
`/healthz` answers `ok`; the edge Worker serves neither publicly.

**From the Void.** The Void is now Limbo (ADR 0008). Limbo starts new from its own level (`data/levels/limbo.json`): a world is seeded only once, so the Void's saved world would keep its pillars and doorways and none of Limbo's settings. The Void's copy in R2 (`void.db`) is left as a backup. The directory renames its stored world ids from `void` to `limbo` once, the first time it starts on this code (`bins/vox-directory/src/rename.rs`). Self-hosting is the same: a `void.db` stays put, and a `limbo.db` starts new.

World owners and authority: `sudo -u vox /opt/vox/bin/vox-directory --db /var/lib/vox/directory.db --key /var/lib/vox/directory.key --world "limbo=Limbo=/w/7780/ws" admin own-world limbo "Their Name"`
(the same `--world` list as the service), or `admin grant "Name" 50`.
