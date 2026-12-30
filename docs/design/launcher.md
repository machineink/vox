# Design: the desktop launcher

- **Status:** being built (phases 1 to 4 built, phase 4's workflow run for `launcher-v0.1.0`, published; phase 5's local pack install built; see the phase list), 2026-12-01. Launcher v2 (built, 2026-12-07) changed the pages, the settings, the games and Steam: [launcher-v2.md](launcher-v2.md). Where this note and that one differ, that one is later.
- **Decisions:** [ADR 0007](../decisions/0007-launcher-updates-and-links.md) (release key, `vox://`)
- **Builds on:** [signed release downloads](../help/verify-downloads.md) (`tools/release/pack.py`),
  [cloudflare-hosting.md](cloudflare-hosting.md) (the edge Worker, R2), the launch code
  (`bins/vox-client/src/launch.rs`), [ADR 0003](../decisions/0003-lua-triggers.md) (scripts on the
  world server)

## What it is for

A small desktop app, like Minecraft's launcher. It installs and updates `vox-client`, signs the
player in, keeps installations (the profiles below: version, world, packs), shows the player's
settings in one Settings page and starts the game. Since launcher v2 it also installs, updates and
starts Vox Stream from its own signed index (`/dl/stream/`), edits the avatar's settings file, and has a
Friends page ([launcher-v2.md](launcher-v2.md), "Vox Stream as a product"). Later it fetches the packs a
world requires.

Since launcher v2 ([launcher-v2.md](launcher-v2.md), "Steam"), Steam builds use it too: the Steam
depot carries the launcher, the game and Vox Stream, Steam starts the launcher, and the launcher runs
in Steam mode (no downloads, no self-update). The client still runs without the launcher (running from
source, `--token`).

## Settled

| Question | Answer |
| --- | --- |
| Workspace | Its own Cargo workspace; the root `exclude`s it, so `cargo test --workspace` and CI need no webkit |
| Update trust | An Ed25519 release key signs the index; its public key is built into the launcher (ADR 0007) |
| Hosting | R2 behind the edge Worker, under `/dl/` |
| Steam | The launcher is the Steam launch entry, in Steam mode ([launcher-v2.md](launcher-v2.md), "Steam") |
| Packs in v1 | Resource packs and content packs a world requires |
| Profiles, settings | Since v2 a profile is an **installation**; graphics, controls and voice are shared settings, not per profile ([launcher-v2.md](launcher-v2.md), "Installations") |
| `vox://` | The launcher owns the scheme (ADR 0007) |

## Layout

```
apps/launcher/          Bun + React 19 + Mantine 9 (the site's theme and components)
bins/vox-launcher/      Tauri v2, the Rust side; its own [workspace]; frontendDist = apps/launcher/dist
crates/vox-dist/        engine-free, no Bevy: index and manifest types, signature check,
                        object store, install and rollback. In the main workspace (tested by CI);
                        the launcher uses it by path.
```

The launcher never links Bevy. It starts `vox-client` as a child process, so a crash in one
doesn't take the other down.

Tauri is locked down:

- Capabilities allow only the launcher's own commands.
- The webview loads only the bundled pages, under a strict content security policy.
- There is no shell plugin. One Rust command starts the version's entry (from its manifest:
  `versions/<id>/vox-client`, or `Vox.app/Contents/MacOS/vox-client` on macOS) with arguments the
  launcher builds itself, never text from the page.

## Updates

### The launcher itself

`tauri-plugin-updater` checks `/dl/launcher/latest.json`. Tauri signs with its own minisign key,
a second secret beside the release key (ADR 0007).

Since launcher 0.2.1 the page checks quietly on opening and offers an update at the top of every
page; the download reports `launcher-update-progress`. `install_update` refuses while the game or
Vox Stream runs, and holds the install lock from the download's end to the restart, so neither can
start in between: the restart ends this launcher, and the new one would not know a game is running
and could install over its files.

### Game versions

```
GET /dl/index.json           signed (index.json.sig): channels {stable, beta},
                             versions [{id, protocol, released, platforms: {<p>: manifest sha256}}]
GET /dl/v/<id>/<p>.json      files [{path, sha256, size, exec}], entry "vox-client"
GET /dl/o/<sha256>           objects, by hash
```

- `<p>` is `windows-x64`, `linux-x64` or `macos-universal`, as in today's release files.
- One signature covers the index. The index pins each manifest by hash, and each manifest pins
  its files by hash.
- `pack.py manifest` (new) writes the per-platform JSON from what it already hashes for
  `MANIFEST.sha256`.
- On a `v*` tag, `steam.yml` uploads the objects and manifests to R2. A last job signs and uploads
  the new `index.json` once every platform is there. Objects are uploaded before the index that
  names them.
- Executables are always copied, not linked, so setting their mode can't change a shared object.
- Objects are stored by hash, so a file that hasn't changed isn't downloaded again. The assets
  rarely change; the executable does. Binary diffs (`zstd --patch-from`) can come later.

Install layout, in the launcher's data folder:

```
objects/<sha256>
versions/<id>/          vox-client, assets/, data/   (find_root's layout; hardlinked from objects, else copied)
versions/<id>.ok        written last, after every file is checked
packs/<blake3>/         unpacked packs
profiles.json, launcher.log
```

Since launcher v2, Vox Stream installs beside these under `avatar/` (`versions/<id>/` and `manifests/`),
from `/dl/stream/index.json`, and `products.json` keeps its channel ([launcher-v2.md](launcher-v2.md),
"Vox Stream as a product").

- Objects are read-only (0o444 on unix, the read-only flag on Windows), so a file linked from one can't be changed in place; an object in another mode, from an older store, is copied instead of linked. On Windows a hard link shares the flag with its object, and deleting any link clears it for all, so an install locks again the objects it links, and clearing unused objects locks again those it keeps.

- A version is staged in `versions/.<id>.tmp`, checked, then renamed into place: all or nothing.
  Reinstalling an id moves the old folder to `versions/.<id>.old` first and puts it back if the
  swap fails.
- The last two versions are kept, for rollback.
- **macOS:** `versions/<id>/` holds the `Vox.app` that `deploy/steam/macos/make-app.sh` builds.
  Files the launcher writes itself get no quarantine flag, but the binary must still be
  code-signed (at least ad hoc) to run on Apple Silicon.

### Formats (as built)

All JSON is UTF-8. Hashes are lowercase hex SHA-256 (64 characters). Unknown fields are ignored;
a `schema` other than 1 is refused.

`/dl/index.json`:

```json
{ "schema": 1, "generated": 1795700000,
  "channels": { "stable": "v0.3.0", "beta": "v0.3.1" },
  "versions": [ { "id": "v0.3.0", "protocol": 14, "released": 1795700000,
                  "platforms": { "linux-x64": { "sha256": "<manifest hash>", "size": 12345 } } } ] }
```

- `index.json` is uploaded just before `index.json.sig`, so a launcher can read a new index with
  the old signature. On a signature failure it fetches both again once, a few seconds later,
  before giving up.
- `/dl/index.json.sig` is the Ed25519 signature over the exact bytes of `index.json`, as 128 hex
  characters (a trailing newline is allowed).
- Channels: a tag with a dash (a pre-release) moves only `beta`; any other tag moves `beta` and
  `stable`. A channel never moves to a version whose `released` is earlier than its current one
  unless the publish gives `--allow-older-channel` (it warns); such a publish is refused before
  anything is uploaded. `released` is the tag's commit time, unix seconds.
- The release key's seed is 64 hex characters in the CI secret `VOX_RELEASE_KEY`; its public key
  is 64 hex characters, built into the launcher (`vox_core::auth::public_hex` form).
- A version id matches `^v[A-Za-z0-9._-]{1,63}$`, it ends in a letter or digit, and it doesn't end in `.ok`, `.tmp` or `.old` (ignoring case). Platforms: `windows-x64`, `linux-x64`,
  `macos-universal`. A channel's name is 1 to 32 of `a-z`, `0-9` and `-`, and it names a listed
  version exactly. No two version ids may be equal ignoring case (each is a folder).

`/dl/v/<id>/<platform>.json` (the manifest):

```json
{ "schema": 1, "version": "v0.3.0", "platform": "linux-x64", "entry": "vox-client",
  "files": [ { "path": "vox-client", "sha256": "...", "size": 98765, "exec": true } ] }
```

- `entry` is the program to start, and is one of `files`. On macOS it is
  `Vox.app/Contents/MacOS/vox-client`.
- `/dl/o/<sha256>` is a file's bytes, uncompressed.

Limits (the launcher refuses anything larger): index 1 MiB, 256 versions; manifest 4 MiB,
20,000 files; one file 1 GiB; one version 4 GiB in total.

A file's `path` must be relative POSIX: at most 1,024 bytes; components of 1 to 255 bytes; no
empty, `.` or `..` component; no `\`, `:`, control characters or NUL; no component ending in `.`
or space; no Windows device name (`CON`, `PRN`, `AUX`, `NUL`, `COM1`-`COM9`, `LPT1`-`LPT9`, with
or without an extension, any case). No two paths may be equal ignoring case, and no path may be
both a file and a folder.

R2 layout (bucket `vox-dl`, bound to the edge Worker as `DL`): the same keys without the `/dl/`
prefix. The launcher's own updates are under `launcher/` (`launcher/latest.json`,
`launcher/<version>/<file>`).

### Install and start (as built)

- **Trust:** the release public key is built in (`VOX_RELEASE_PUBKEY` at build time); downloads
  come from `https://vox.fail/dl/`. A debug build alone reads both again from the environment
  (`VOX_RELEASE_PUBKEY`, `VOX_DL_BASE`), and then accepts `http://127.0.0.1` and
  `http://localhost` too. Without a key every install and refresh says "this build has no release
  key".
- **Reads are capped:** the index at 1 MiB, its signature at 200 bytes, a manifest at 4 MiB. The
  blocking HTTP client has no per-read timeout, so a document gets 30 s in all and a file gets
  30 s plus one second for each 256 KiB.
- **Folders:** `manifests/<id>.json` keeps each installed version's verified manifest (a start
  reads its entry from it, and checks it against the index again), `manifests/<id>.pin` what the
  index pinned for it (the manifest's sha256 and size), `manifests/last.txt` the id last started
  and `manifests/last-<channel>.txt` the id last started from each channel, and `manifests/installed-<channel>.txt` the id last installed for it. After an install the launcher keeps the new
  version, the one last started, and the one last started from each channel and last installed for it, removes other
  versions and their manifests, and removes store objects no kept manifest lists.
- **One at a time:** a second install is refused while one runs, and an install is refused while
  the game runs (it replaces files in use). A second game is refused while one runs.
- **Start:** reads the signed index, refuses the channel's version if it is not installed
  ("install the update first": the index moved on while the page still offered Play) or if its protocol
  differs from the worlds' ("does not match the worlds yet"; an unknown protocol does not block). The page
  knows both refusals: it checks the channel again, so its button says Update or Not ready, and shows no
  error. Otherwise it runs
  `versions/<id>/<entry>` there with `VOX_HOME` set to the player's folder and
  `VOX_TOKEN_NOSAVE=1`. `VOX_TOKEN` is the launch token when a player is signed in (see
  "Sign-in"); a guest start has none.
- **Offline start:** if reading the index fails for the network's reason (no connection, a
  timeout, a 5xx answer), the launcher starts the version the profile's channel last started, or
  failing that the one last installed for the channel (`installed-<channel>.txt`, written at
  install for every channel the signed index points at that version, and whenever the index names
  an installed version as the channel's; so a version that was never started can start offline),
  but only if it is still installed and its kept manifest still matches the pin saved at install
  (`Manifest::parse`). A refused signature, an index older than one seen, a 404 or a manifest
  that does not match its pin never starts anything. No other version can be chosen. The
  protocol is unknown then, so it is not checked. `versions_state` takes the same path, so the
  page offers Play for that version with an `offline` flag and says so before the press; after the
  start it says "Offline: starting <id>, the version installed here." Neither start checks the
  installed files again, only the kept manifest against its pin. An online start writes the pin
  (right after the manifest matched the fresh index), so a version installed before pins were kept
  gains one the first time it starts online; until then it cannot start offline.
- **Output:** the last 500 lines of stdout and stderr, each scrubbed, are kept and sent to the page
  as `game-line`; the exit is `game-exit` (no code when a signal ended the game). "Show vox.log"
  reads the last 200 lines of `vox.log` in the player's folder.

### Matching the servers

Servers and client ship from the same tag (wire `PROTOCOL`, 15 since content packs).

- **New:** `GET /api/version` on the directory answers `{protocol, current}`.
- The launcher won't start a version with another protocol for vox.fail's worlds; it updates first.
- A profile pinned to an old version still runs, against worlds that speak its protocol (local or
  self-hosted).

## Sign-in

Today the directory issues a launch code (`POST /api/token`, a day long, `vox_core::auth::LIFETIME`)
to a signed-in browser session. The launcher needs to keep a player signed in for longer than a
day without keeping a password:

1. The launcher makes a random `state` and a PKCE verifier, starts a loopback listener on
   `127.0.0.1:<port>`, and opens the system browser at `https://vox.fail/launcher?...`.
2. The page (signed in as usual) asks the directory for a one-time code (new
   `POST /api/launcher/code`). The browser is sent to `http://127.0.0.1:<port>/cb?code&state`.
3. The launcher exchanges the code and its verifier (new `POST /api/launcher/session`) for a
   **device credential**: long-lived, revocable, listed on the account page.
4. Before each start, the launcher trades the credential for a day's launch code (new
   `POST /api/launcher/token`, the same answer as `/api/token`).

The credential is kept in the OS keychain (`keyring` crate).

**As built** (`bins/vox-launcher/src/account.rs`):

- **Browser:** the page is `https://vox.fail/launcher?port&state&challenge&device`. The verifier is
  64 characters of `[A-Za-z0-9-._~]`, the challenge its SHA-256 in unpadded base64url, the state 32
  random bytes in base64url; all from the system's random numbers. The device name is the
  computer's name (`COMPUTERNAME`, `HOSTNAME` or `/etc/hostname`), cut to 64 characters, or "This
  computer". Only a debug build reads another address, from `VOX_DL_BASE`.
- **Listener:** `127.0.0.1` on a free port, for at most five minutes, one sign-in at a time. It
  reads at most 8 KiB and answers only `GET /cb?code&state` with the pending state (compared in
  constant time); everything else gets a 404 and the wait goes on. Each connection is answered on
  its own thread, so an idle one does not hold up the callback. Redirects are never followed
  when the launcher posts a code or a credential.
- **Keychain:** service `fail.vox.launcher`, account `device`. The account's name, which is not
  secret, is in `account.json` in the launcher's data folder. If the keychain refuses the
  credential, the launcher signs the device out again on the server.
- **`vox://`:** `tauri-plugin-deep-link` registers the scheme and `tauri-plugin-single-instance`
  hands a link to the running launcher. `vox://login/cb?code&state` finishes the pending sign-in
  only with the pending state. Every other link, the old `vox://login/<token>` included, only
  brings the window forward. The log keeps a link's scheme and host, never its path or query.
  A Linux debug build registers the scheme itself at start (`register_all`); a release build does
  not, so an AppImage never has `vox://` and only the `.deb` does. The loopback listener is the
  main route and needs no registration.
- **Limits** (`bins/vox-directory/src/launcher.rs`): a one-time code lasts five minutes and is used
  once; an account keeps at most five pending codes. An account may have 20 signed-in devices; the
  21st trade answers 409 ("too many devices; remove one on your account page"), and a launcher that
  is one of the 20 signs out first, then signs in again. A device unused for 180 days is
  forgotten. Asking for codes, or for launch tokens, too often answers 429. The launcher shows the
  directory's own message for these. The browser's "has your sign-in code" page appears before the
  trade, so a failed trade is reported in the launcher.
- **Removing a launcher** (on the site, or by idle expiry) stops its credential at once, but does
  not recall launch tokens already issued: they last until their day ends
  (`vox_core::auth::LIFETIME`, 24 hours).
- **No character yet:** the sign-in page sends an account with no character to `/create` and
  remembers the link, so the trip comes back to the page afterwards.
- **Start:** with a credential, the launcher posts it to `/api/launcher/token` just before it
  starts the game and passes the token as `VOX_TOKEN`. A 401 removes the credential and the saved
  name, sends `signed-out` to the page and refuses the start ("signed out: sign in again"). With
  no credential the game starts without a token, so only guest worlds work; the page says so. If
  the keychain cannot be read and no account is saved, the start is a guest start and the log says
  why; with a saved account the start is refused.
- **Sign out:** posts `/api/launcher/signout` (a network failure is ignored), removes both, sends
  `signed-out`.
- **Page:** no plugin permissions. The opener, deep-link and single-instance plugins are Rust
  only; the page has the commands `account_state`, `sign_in`, `cancel_sign_in` and `sign_out`.
- **Linux build:** the keychain's Secret Service client needs `libdbus-1-dev` (added to the CI
  launcher job).

The launch code goes to the client in the environment (`VOX_TOKEN`), not on the command line,
where other users of the machine can see it with `ps`. **New:** `VOX_TOKEN_NOSAVE=1` tells the
client not to save it to `launch-code.txt`, so the keychain stays the only copy.

`vox://` belongs to the launcher (ADR 0007). It takes `vox://login/...` only when that link
carries a `state` it issued and is still waiting on. Any other link opens the launcher without
signing anyone in. `tauri-plugin-deep-link` delivers links on macOS too, which the client never
could (it reads only its command line; `deploy/steam/README.md`, "The vox:// link").

## Starting the game and logs

- The launcher captures the client's stdout and stderr, reads the tail of `vox.log` in the
  player's folder (`bins/vox-client/src/applog.rs`), and shows the exit code.
- After a crash it shows "The game stopped (code N)" and the end of `vox.log` (**Show vox.log**),
  with **Copy log** (the page's clipboard; if that is refused, the text is selected) and
  **Report this**. The command `open_report` opens `/?report=bug` on the download base address
  (vox.fail; debug builds may change it) in the system browser through `tauri-plugin-opener`,
  called from Rust. The site's pages open the Report form when the address has `?report=<kind>`
  (`bug`, `enhancement`, `avatar` or `prop`). The page gets no plugin permission.
- A start normally needs the signed index: what runs is what the index pins. See "Offline start"
  under "Install and start" for the one case that goes on without it.

## Profiles and settings

### Profiles (as built)

Launcher v2 calls a profile an **installation** on the page and takes graphics out of it
([launcher-v2.md](launcher-v2.md), "Installations"). `profiles.json` in the launcher's data folder:

```json
{ "schema": 1, "selected": "main",
  "profiles": [ { "id": "main", "name": "Main", "channel": "stable",
    "world": "wss://vox.fail/w/void/ws", "game_dir": null, "packs": ["<blake3>"] } ] }
```

- An older file may still hold `detail`, `far` and `intro`; the schema stays 1 and the fields are
  optional. On first start the launcher moves them into `settings.toml` (only where the file has no
  value) and rewrites `profiles.json` without them, keeping the old file as `profiles.json.v1`.
- The launcher turns the selected profile into the flags `vox-client` takes, in this order:
  `--world <url>`, then `--pack <data>/packs/<blake3>` for each pack in order (`--pack` is new in the
  client, desktop only; see Resource packs). It passes no `--detail`, `--far-<key>` or `--no-intro`: the
  client reads those from `settings.toml`.
  `VOX_HOME` is `game_dir` when it is set (the launcher makes the folder), else the player's folder.
  Play and the log tail use the selected profile.
- Checked on load and on save, in Rust (`bins/vox-launcher/src/profiles.rs`): `id` and `channel` are
  1 to 32 of `a-z`, `0-9` and `-`; `name` is 1 to 40 printable characters; `world` is a `ws://` or
  `wss://` URL of at most 256 bytes without spaces; `detail` is `desktop`, `browser`, `mobile` or `high`;
  `far` keys, when an older file has them, are the client's override keys
  (`vox_world::detail::OVERRIDE_KEYS`) with values of 1 to 16 of `0-9` and `.`; `game_dir` is an absolute path with no `..`, outside the launcher's data
  folder, an existing folder or one that can be made; `packs` are installed hashes, each once.
  At most 64 profiles. Arguments are built only from checked values.
- A file that fails the checks is renamed to `profiles.json.bad` and replaced by one "Default"
  profile (stable channel, no options). A pack that is no longer installed (its folder removed by
  hand) is dropped from the profiles on load; it does not make the file bad. Writes go to a
  temporary file that is renamed into place.
- The last profile cannot be deleted. The Vox page has an installation picker beside Play, an
  Installations tab to edit one (name, channel, world, game folder, packs), and a Packs tab (now Collections, with a Wardrobe tab beside it: ADR 0022). The page calls `list_profiles`, `save_profile`, `delete_profile` and
  `select_profile`; none of them needs a plugin permission.

### Settings files (as built)

The `vox-settings` crate (`crates/vox-settings`: serde, serde_json and toml only; no Bevy; builds
for wasm32) defines the player's files, so the client and the launcher read and write the same
things:

- `settings.toml` (`Settings`): `[graphics]` with `detail` (`desktop`, `browser` or `mobile`),
  `intro` (a boolean) and a `[graphics.far]` table of the `--far-<key>` keys
  (`vox_world::detail::OVERRIDE_KEYS`) with values of 1 to 16 letters, digits or dots (a string,
  number or boolean in the file). Each field is read on its own: a wrong one is dropped and
  reported, the rest still applies; text that is not TOML is the defaults. Unknown keys and tables
  are ignored.
- `controls.json` (`Controls`) and `voice.json` (`Voice`): mirrors of the files `vox-world` already
  wrote, with the same JSON shape (actions by their names, inputs as `key:Space`, `mouse:Left click`,
  `pad:South`, and a settings block). `vox-world::input::bindings` and `voice::plugin` read and
  write through them and convert to the Bevy types. The browser keeps its controls in local storage,
  using the same text.
- Each has `load(dir)` and `save(dir)`. A missing or unreadable file is the defaults; a write goes to
  a temporary file that is renamed into place.
- The detail names, far keys and voice channels are copied into the crate (it cannot depend on
  `vox-world` or `vox-core`); tests in `vox-world` fail if they drift.

The client reads `settings.toml` from the player's folder at start. The file gives defaults for
`--detail`, `--no-intro` and the `--far-<key>` flags; a flag or `VOX_FAR_<KEY>` / `VOX_NO_INTRO`
variable that is given wins.

`--data-dir <path>` (or `--data-dir=<path>`) sets the player's folder exactly as `VOX_HOME` does, and
wins over it, so a profile can have its own folder and pack sets don't mix. The launcher does not
pass it yet.

### The launcher's settings tab (as built, 7c; one Settings page since v2)

Since launcher v2 the Settings page has the sections Graphics & detail (with a Display card),
Controls, Voice & audio, Packs, Stream & OBS (Vox Stream), Account, and Updates & storage
([launcher-v2.md](launcher-v2.md), "As built"). The first three are described here as they were
built in 7c. The page edits the three files in the folder a profile uses: its `game_dir`, else the
player's folder (the rule Play uses for `VOX_HOME`). The page calls `get_game_settings(profile_id)` and
`save_game_settings(profile_id, changes)` (`bins/vox-launcher/src/settings.rs`, through
`vox-settings`); neither needs a plugin permission.

- **Graphics:** the detail select, the intro switch and a table of the far keys. They are shared by
  every installation; a profile's own values were moved into `settings.toml` (see Profiles).
- **Controls:** a table of the actions (`vox_world::input::Action::ALL`) with their keyboard and mouse
  inputs and their gamepad inputs. An input can be cleared. Add key waits for the next key press and
  names it from the DOM's `KeyboardEvent.code` (`KeyW` is `key:W`, `Escape` is `key:Esc`); a key the
  game has no name for (`bindings.rs`'s `KEYS`) is refused. Mouse buttons and gamepad buttons come
  from a list. An action with no entry keeps the game's own inputs; adding one to it replaces the
  game's own for that device. Use the game's own deletes an action's entry; clearing every input
  leaves the action with none. How the controls feel (look speeds, dead zone) is kept as it was read.
- **Voice:** voice on, push to talk, channel (nearby or raid party), the microphone gain (0 to 4), the
  volume (0 to 1) and the device names as text.
- **Checks, in Rust:** a save is refused whole, and nothing is written, if any field fails: the detail
  and far keys and values (`Graphics::sanitized`), an action the game does not know, an input that is
  not `key:`, `mouse:` or `pad:` followed by a name the game has (at most eight per action and device),
  a gain that is not finite or out of range, a channel the game does not know. Device names lose
  control characters and outer spaces. A file is written only when its content changed. On load, an
  action or input the launcher does not know (from a newer game) is left out and reported; saving
  the controls then removes it from the file. Controls are always saved with `version` 1 (the game's
  `LAYOUT`; a test reads it), because the game runs its migration on older files and that puts back
  wheel and voice bindings a player cleared.
- **Staying current:** the game saves these files too. The page reads them when the tab is shown and
  when the game stops, and keeps a section the player has edited while it takes the others as the files
  now are. A read whose profile or folder was changed meanwhile is ignored. A save sends only the
  sections the player edited (`changes`: `graphics`, `controls`, `voice`, each optional), so an older
  copy of another section is never written back.
- **While the game runs:** a save is refused (the game saves these files itself), under the same lock
  that keeps a start from beginning during the write.
- The launcher's lists of action, key, mouse, gamepad, detail and far names are copies; a test reads
  `vox-world`'s source and `apps/launcher/src/api.ts` and fails if they drift.

### Later
- Audio settings beyond voice, and passing `--data-dir` from the launcher.

### Known gap (launcher v2)

The launcher starts Vox Stream with `VOX_STREAM_HOME` set to the folder it edits, so the avatar's
one-time move of an old Block Avatar folder (which runs only on its `VOX_HOME` path) does not run for an avatar the launcher starts outside Steam mode (in Steam mode it does not set the variable)
([launcher-v2.md](launcher-v2.md), "Known gaps").

## Packs

A pack is a folder, `packs/<blake3>/`, holding a `pack.json` (`id`, `version`, `kind`, `protocol`
range, its files) and those files. It is named by the BLAKE3 hash of `pack.json`, as `vox-format`
names zones. Packs hold no native code; a content pack may carry Luau scripts, which only the
world server runs ([content-packs.md](content-packs.md), section l; [scripting.md](scripting.md)).

### pack.json (as built)

```json
{ "schema": 1, "id": "cosy-tiles", "version": "1.0.0", "kind": "resource", "name": "Cosy tiles",
  "protocol": { "min": 14, "max": 14 },
  "files": [ { "path": "blocks/tiles/grass_top.png", "sha256": "...", "size": 1234 } ] }
```

- A pack is named by the BLAKE3-256 of its `pack.json`'s exact bytes (64 lowercase hex).
  `pack.json` pins every file by SHA-256, so that one hash covers the whole pack. On disk the pack
  is `packs/<blake3>/`, holding `pack.json` and the files.
- `schema` is 1. `id` is 3 to 32 of `a-z`, `0-9` and `-`, not starting or ending with `-`.
  `version` is 1 to 32 of `A-Z`, `a-z`, `0-9`, `.`, `+` or `-`. `kind` is `resource` or `content`.
  `name` is 1 to 64 characters, none of them control characters. `protocol.min` is at most
  `protocol.max`; the pack works with the wire protocols in that range.
- Each file's `path` follows the same rules as a manifest's path (see "Formats (as built)").
  `pack.json` cannot list itself.
- Limits (refused above them): `pack.json` 1 MiB; 2,000 files; one file 16 MiB; 256 MiB in total.
- A pack folder holds exactly `pack.json` and the listed files: no other file or folder, and no
  links. Each listed file has its pinned size and SHA-256.

### Resource packs (client only)

- They replace block tiles (`blocks/tiles/<name>.png`, with `<name>.height.png` and
  `<name>.glow.png`, each 128 by 128 pixels), ambience (`sounds/ambience/<name>.wav`) and fonts
  (`fonts/<name>.ttf`), where `<name>` is 1 to 64 of `a-z`, `0-9` and `_` (a font's may also hold
  capitals and `-`, as the base font's does). Nothing else may be named. Shaders are not allowed: a bad shader can hang the GPU driver.
- **Local install (built):** the Packs tab's Add button opens the system file dialog from Rust
  (a zip filter; the page has no dialog permission). The launcher reads the file (at most 16 MiB)
  and unpacks it with `vox_format::pack::unpack_kind(.., PackKind::Resource)` into
  `<data>/packs/<blake3>/`. That reader refuses any file `resource_path_ok` does not name (a shader
  among them), checks sizes, hashes and PNG headers, and stages the folder privately before it
  renames it into place. A height or glow map may be 8-bit grayscale; a plain tile must be 8-bit
  RGBA; all are 128 by 128. The folder is the only record: the list is read from each folder's
  `pack.json`, and a folder not named by its own hash is ignored. Removing a pack deletes its folder and drops it from every
  profile (not while the game runs). A pack whose protocol range leaves out the current game's
  protocol is shown as "may not work with this version"; the launcher does not block it, but the
  client leaves it out, with a note in `vox.log`.
- **Limits** on the zip (`vox_format::pack`, refused above them): the zip itself 16 MiB; 1,024
  entries, files and folders together; 64 MiB uncompressed in all; no entry may expand more than
  100 bytes per byte it takes in the zip; `pack.json` 64 KiB; one block tile 96 KiB; one ambience
  `.wav` 8 MiB; one font 4 MiB. A zip that breaks any of these is refused, and the folder is
  never made.
- **Built:** `vox-client --pack <dir>`, repeatable (desktop only). Each folder is checked
  (`pack.json`, kind resource, the protocol, `check_dir`); a bad one is left out with a note.
  Bevy's asset reader and `vox-world::files` look in the packs, last first, then in `assets/`.
- A pack can only replace files the base ships, and only the files its `pack.json` lists. A file
  the base does not ship (a height or glow map for a tile that has none) is ignored, with a note in
  `vox.log`.

### Content packs (a world requires them)

- They add data: blocks, props, biomes (`data/*.json`, VOXP props).
- The server loads them too, since the rules live in `vox-core`.
- **New** (a protocol bump): a world announces `required_packs: [{id, blake3}]` when a player
  joins. The launcher (or the client, when started without it) fetches them by hash from the
  registry and refuses a mismatch.
- Open: how pack blocks get ids beside the base palette (`data/blocks.json`) without two packs
  clashing. This needs its own short design before code.

### The registry

The directory keeps packs, next to `structures`:

- uploads, versions, and approval by the owner or a moderator;
- served from R2 by hash;
- the repo's hard constraints (`knowledge/constraints/no-real-likenesses.md`) become review rules for
  uploads.

### Later: scripted mods

- Server-side behaviour goes through Luau, as ADR 0003 proposes.
- Any client-side code would be WASM components (`wasmtime`) behind a capability API, never Rust
  dylibs: Bevy has no stable ABI, a dylib can't be sandboxed, and it can't run in the browser
  client.
- This needs its own ADR.

## Packaging

As built (`.github/workflows/launcher.yml`, `bins/vox-launcher/tauri.conf.json`; the workflow ran
for `launcher-v0.1.0`):

- The workflow runs on `launcher-v*` tags, like `stream-v*`. The tag must be `launcher-v` plus the
  version in `Cargo.toml`, which must equal `tauri.conf.json`'s.
- Windows: an NSIS setup.exe. macOS: a dmg of a universal app (`--target universal-apple-darwin`),
  notarised when the Apple secrets `steam.yml` uses are all set, otherwise unsigned. Linux: an
  AppImage and a deb, built on Ubuntu 22.04.
- Files are named `vox-launcher-<version>-<platform>.<ext>` (for example
  `vox-launcher-v0.1.0-windows-x64-setup.exe`). The bundle settings are in `tauri.conf.json`
  (`createUpdaterArtifacts`); the real updater public key (`TAURI_UPDATER_PUBKEY`) is put in by the
  workflow, which also needs `VOX_RELEASE_PUBKEY` and stops without it.
- The updater files are the setup.exe, the app's tar.gz (macOS) and the AppImage, each with a
  `.sig` Tauri made with `TAURI_SIGNING_PRIVATE_KEY`. The `r2` job uploads them to
  `launcher/<version>/` and then `launcher/latest.json`, which `tools/release/launcher_latest.py`
  builds with a URL `https://vox.fail/dl/launcher/<version>/<file>` per system (the macOS file
  serves both `darwin-aarch64` and `darwin-x86_64`). A pre-release version doesn't move
  `latest.json`. The `r2` job also uploads the macOS dmg and the Linux deb to
  `launcher/<version>/` (no Tauri signature; the release's SHA256SUMS covers them), so every
  installer is on vox.fail as well as on GitHub. The site's buttons (`/download/<platform>` on the
  edge Worker) redirect to the GitHub release's files.
- Listed in `vox-launcher-<version>-SHA256SUMS.txt` by `pack.py`, signed with cosign and attested
  like the other products, and attached to the tag's release by `publish.sh` (product
  `vox-launcher`).
- Windows has no Authenticode signing yet, so SmartScreen will warn about the installer (a known
  gap).

## Phases

1. **Foundation:**
   - `vox-dist` with tests;
   - `pack.py manifest`;
   - the release key and `index.json` signing in `steam.yml`;
   - `/dl/*` from R2 in `apps/edge`;
   - `GET /api/version`.
2. **Bare launcher:**
   - the Tauri shell and self-update;
   - install, check and start a version, and show its logs;
   - `VOX_TOKEN_NOSAVE` in the client.
3. **Sign-in and profiles:** (built) the loopback flow and device credentials, the keychain, `vox://`,
   profiles as flags.
4. **Packaging:** (built; the workflow ran for `launcher-v0.1.0`) `launcher.yml` and installers;
   the scheme moves off the client's Info.plist.
5. **Resource packs:** (built: `--pack`, the pack format, local install and per-profile use; not built: the registry)
6. **Content packs:** the palette design, `required_packs`, the registry and review.
7. **Settings:** (built: `settings.toml`, `--data-dir`, bindings, voice and graphics in the launcher) the launcher does not pass `--data-dir` yet.
8. **Launcher v2:** (built, 2026-12-07) the games' rail and pages, installations, one Settings page, Vox
   Avatar as a product, Friends, Steam mode and the SteamOS AppImage: [launcher-v2.md](launcher-v2.md).
