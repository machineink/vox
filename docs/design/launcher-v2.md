# Design: the launcher, second version (two games, every setting)

- **Status:** built, 2026-12-07 (PRs #133 and #134 the design and the owner's answers, #136 the
  directory, #138 `vox-dist` and the avatar's settings, #139 the new shell, #141 the avatar's page, the
  Display card, the Account section and Friends, #142 the avatar's published index, the client's display
  settings and rich presence, #143 Steam mode, the SteamOS AppImage and the one Steam app, #144 `VOX_STREAM_HOME`, #145, #146 the game's default packs). What differs
  from the plan, and what is left, is under "As built" and "Known gaps". No release tag is made without the
  owner (decision 10).
- **Builds on:** [launcher.md](launcher.md) (the launcher as built: Tauri, the signed index, sign-in
  with device credentials, profiles, settings files, packs), [ADR 0007](../decisions/0007-launcher-updates-and-links.md),
  [deploy/steam/README.md](../../deploy/steam/README.md) (the Steam depots), the avatar manual
  ([docs/avatar/manual.md](../avatar/manual.md)).
- **Mocks:** [launcher-v2/mocks.png](launcher-v2/mocks.png), seven static screens (HTML rendered to PNG).
  Names, friends and devices in them are made up. The built pages follow them, with the differences
  under "As built".

## What changes

The launcher becomes the one front door for everything we ship, laid out like a modern game
launcher:

- a left rail listing the **games**, **Vox** and **Vox Stream**, then Friends, Settings and What's new,
  with the signed-in account at the bottom;
- each game has a page with tabs, a large picture, a news panel and a bottom bar with pickers and one
  big **Play** (or **Launch**) button;
- **one Settings page** holds every setting: Vox's graphics, detail, controls, voice and packs; Vox
  Avatar's character, lip sync and stream settings; the account, Steam and privacy; the launcher's own
  updates and storage;
- a **Friends** page: friends, requests, crews, which world each friend is in, and Join.

## Owner decisions (2026-12-06)

| # | Question | Answer |
| --- | --- | --- |
| 1 | Who uses the launcher? | Everyone, Steam players included |
| 2 | Settings shared, or per installation? | Shared: one set of settings for everything. An installation keeps only its version (channel), start world and packs |
| 3 | Does the launcher install and update Vox Stream? | Yes, from a signed index of its own; the first release is `stream-v0.1.0` |
| 4 | Look | Dark, the site's gate blue as the one accent, Barlow and Bebas as the fonts |
| 5 | Two Steam apps? | No: Vox Stream becomes a free tool inside the Vox Steam app. One launcher on Steam; the avatar joins the Vox app's Windows and Linux depots, and the separate avatar Steam app is retired |
| 6 | Presence by default | Off until the player turns it on |
| 7 | The launcher on Steam | Must run on Steam on every platform with a depot (Windows, Linux/SteamOS, macOS). There is no fallback that skips the launcher |
| 8 | SteamOS outside Steam | The launcher's AppImage must install on SteamOS: it runs in Desktop Mode with no system packages on the read-only root, installs itself into the home (desktop entry, icon, `vox://`), works in Game Mode as a non-Steam game with a controller and the on-screen keyboard, installs and updates both games from `/dl/`, and updates itself |
| 9 | Testing | The lead tests what it can locally (a read-only-root container without webkit, the Steam Linux Runtime); the owner runs the Deck and beta-branch checks |
| 10 | Done | Merged to main with green CI; no tag without the owner |

## Signing in from the launcher (needed by Friends and Account)

Today the launcher holds a **device credential** (`Authorization: Bearer vl1_...`), and the directory
accepts it only on `/api/launcher/token` and `/api/launcher/signout` (`bins/vox-directory/src/launcher.rs`).
Every account route the new pages use reads the browser's `vox_session` cookie (`Directory::account`,
`state.rs`). So:

- **New:** the directory accepts the device credential, as well as the cookie, on an allow-list of
  routes that cannot take over the account: `GET /api/me`, `PUT /api/character`, `GET /api/people`,
  `/api/friends*`, `/api/crews*`, `GET /api/launcher/devices`, `POST /api/privacy` (below), and since
  the Character page took in the inventory, `GET /api/inventory` and `PUT /api/inventory/bag`. Every
  other route still needs the cookie. A bearer header is never sent by a browser on its own, so this
  adds no cross-site request path.
- **Kept on the site (cookie only):** setting or changing the password, changing the name, and signing
  out other devices (`POST /api/launcher/revoke`). With the device credential these would let a stolen
  credential take the account over: set a password on an account that has none, then sign in on the
  web, or sign the owner's other devices out. The launcher opens these pages in the system browser.
  Today a stolen credential gives launch tokens only; with this list it also reads the friends list and
  changes the character, and removing the device on the site still ends it at once.
- **New (on the site):** `POST /api/password` sets a password (an account made through Steam or Discord
  has none) or changes it (the current one is required when one is set). Same hashing and limits as
  sign-up. Cookie only.
- **New (Steam mode):** `POST /api/launcher/steam` trades a Steam Web API ticket for a device credential,
  the way `/api/steam/ticket` trades it for a launch token today (`tickets.rs`), so a Steam player is
  signed in without the browser.
- Linking Steam or Discord stays on the site (`/auth/steam`, `/auth/discord`); the launcher opens it in
  the system browser.

## Steam (decision 1)

**What Steam's review allows.** Steamworks' review rules (Review Process, "At Least One Build
Configured") say: "your app should include all required content downloaded through Steam. Your app
cannot download additional content that is required to launch outside of Steam." and "a third-party
installer shouldn't open in place of your game." So on Steam the launcher may not download the game
before it can start.

**The plan, on Steam:**

- The depot holds the launcher and, in a `game/` folder, the client of the same `v*` tag (as the depot
  holds it today). The Steam launch option names the launcher instead of `vox-client`
  (deploy/steam/README.md, step 3, changes). A small `steam.json` beside the launcher, written by the
  workflow, holds the Steam app id and the two entries (`game/<entry>` and `avatar/<entry>`).
- Started with `steam.json` present, the launcher is in **Steam mode**: it starts `game/<entry>` from
  the depot, downloads no game version and does not update itself (Steam does both), offers no channel
  (beta testers use Steam's `beta` branch), and writes nothing into the depot (its data folder is the
  usual one). Steam checks the depot's files; the signed index is not used in Steam mode. The page asks
  the launcher for each product's state (`versions_state`, `avatar_state`) and in Steam mode gets the
  depot's answer with no network: Play (or Launch) is there when the entry exists, the "channel" is
  `steam`, and the page hides the channel picker, the install and update buttons and the launcher's
  own update check.
- The launcher can link the Steamworks SDK (the `steamworks` crate, behind a `steam` feature as in
  `vox-client`; the `steam_api` libraries would go into the depot) and trade a Web API ticket for a
  device credential (above). **Not yet shipped:** `steam.yml` builds the launcher without the feature
  and stages no `steam_api` library, so a Steam player signs in through the browser for now; CI checks
  that the feature compiles (`cargo check --features steam`). Turning it on is the owner's call. The directory today accepts tickets for one app id (`VOX_STEAM_APP_ID`); it takes
  a list instead (`VOX_STEAM_APP_IDS`), so a test app or a later second app can sign in too. The launcher
  sends its app id (from `steam.json`) with the ticket; the directory checks it is in the list, then
  checks the ticket against that app id as today.
- **Packs** are content, not what's needed to start, so they are added locally, from a file, as today (the launcher does not download packs).
- **The game's environment on Linux.** The depot's `vox-launcher.sh` sets the AppImage's library path
  and GTK variables for the launcher. It first saves each original in `VOX_ORIG_<NAME>` (or a marker
  when there was none), and in Steam mode the launcher gives `game/` and `avatar/` that environment
  back, so they load the Steam runtime's libraries and not the launcher's.
- **Windows needs WebView2.** The depot ships the bare `vox-launcher.exe`; Tauri's installer would
  bootstrap the Edge WebView2 runtime, the bare program does not. Windows 11 and current Windows 10
  have it. A machine without it cannot open the launcher and has no other way to start the game
  (decision 7). Adding it as a Steam redistributable is not done.
- **One Steam app (decision 5).** Vox Stream is a free tool inside the Vox app. Each platform's depot
  holds the launcher, `game/` (Vox) and `avatar/` (Vox Stream): Windows and Linux both, since the avatar
  has a native Linux build (`stream.yml`, built in the Steam Linux Runtime 3.0 SDK as the game is). macOS
  has no avatar build, so its depot has no `avatar/` and the launcher shows Vox Stream as not available
  there. No Proton is involved.
- **How the avatar gets into the depots.** The game and the avatar keep their own tags (`v*`,
  `stream-v*`). `deploy/steam/stream-release.txt` names the `stream-v*` release the Steam app ships.
  `steam.yml` (on `v*`) downloads that release's `vox-stream-<v>-windows-x64.zip` and
  `-linux-x64.tar.gz` from GitHub (`<v>` keeps its leading `v`, as `stream.yml` names them), checks them
  against the release's signed `SHA256SUMS` (cosign, as `docs/help/verify-downloads.md` describes), and
  stages each archive's top folder (`vox-stream-<v>-<platform>/`, as `pack.py` packs it) as `avatar/`. A new avatar release reaches
  Steam with the next `v*` tag. `stream.yml`
  stops uploading to its own Steam app; the `STEAM_AVATAR_*` variables and Vox Stream in the Steam
  README are retired.

**Unknowns, settled by a spike (L2a) before anything else in L2:**

- **Linux:** the Linux depot runs in the Steam Linux Runtime 3.0 (sniper), and Tauri needs webkit2gtk,
  which sniper may not carry. The launcher must run there regardless (decision 7): either inside sniper
  with webkit2gtk and its libraries bundled in the depot (as the AppImage bundles them: 86 MB, against
  8.6 MB for the `.deb`), or as a depot that runs outside the runtime with the same bundled libraries.
  L2a picks the one that starts, with a log and a screenshot.
- **The avatar inside the runtime:** the native Linux avatar runs in sniper as the game does; the spike
  checks that the launcher starts it there, with its microphone and its control page on `127.0.0.1:7777`.
- **The overlay:** Steamworks says it "automatically hooks into any game launched from Steam" and loads
  in `SteamAPI_Init` before the renderer. Whether it hooks a game the launcher starts is not documented;
  if not, the client calls `SteamAPI_Init` itself before its window (it already links the SDK).
- **Controller navigation:** the Deck's review expects the launcher to work with a controller. The
  launcher's pages need focus order and gamepad input (the Web Gamepad API in the webview).
- **Size:** the launcher's installers are 4.6 MB (Windows), 8.6 MB (`.deb`) and 13 MB (macOS app) for
  `launcher-v0.1.0`; the Linux depot's share depends on the webkit answer.

There is no fallback that starts the client without the launcher (decision 7). If the spike finds a
platform where the launcher cannot run on Steam, the work stops there and the owner is asked.

Outside Steam nothing changes: the launcher installs and updates the games from `/dl/` and itself from
`/dl/launcher/latest.json`.

## SteamOS, from the AppImage (decision 8)

The Linux AppImage (`vox-launcher-<version>-linux-x64.AppImage`) is the way to install the launcher on
SteamOS outside Steam:

- **Self-contained.** It runs on SteamOS's read-only root with no system packages: webkit2gtk, GTK and
  their libraries are inside it (Tauri's AppImage bundling, built on Ubuntu 22.04 by `launcher.yml`). It
  needs FUSE to mount itself, which SteamOS has. An AppImage cannot fall back on its own when FUSE is
  missing (it fails before our code runs), so the install instructions name `--appimage-extract-and-run`
  for that case; when the launcher was started with that flag (or with the runtime's
  `APPIMAGE_EXTRACT_AND_RUN` variable set), the desktop entry's `Exec=` carries the flag too. Whether the
  runtime hands the flag on to the launcher is unverified here; the variable form is the fallback.
- **Installs itself into the home** when the player asks, in Settings · Updates & storage ("On this computer"); it
  does not offer it on first start. The AppImage copies itself to
  `~/Applications/vox-launcher.AppImage` (the AppImage convention; a file there that is not this
  launcher's own recorded install is replaced only after asking), and it writes a desktop entry
  (`~/.local/share/applications/fail.vox.launcher.desktop`, with `MimeType=x-scheme-handler/vox`), an
  icon (`~/.local/share/icons/hicolor/256x256/apps/fail.vox.launcher.png`), and registers `vox://` with
  `xdg-mime` for the user (which writes `~/.config/mimeapps.list`). Nothing outside the home is written.
  The `Exec=` path is quoted. The launcher records the files it wrote (`install.json` in its data
  folder), and "Remove from this computer" in Settings · Updates & storage deletes only those, by their recorded
  paths, and takes our entry out of `mimeapps.list` (the whole line when it is ours alone, and the entry
  alone from a KDE-style list with others). `xdg-mime` and `xdg-open` are run with the AppImage's own
  `LD_LIBRARY_PATH` cleared (and, in the Steam depot, with the wrapper's settings put back), so they use
  the system's libraries; every browser and `steam://` link opens through `xdg-open` that way.
- **Game Mode.** Settings · Updates & storage has "Add to Steam" instructions (Steam's own "Add a non-Steam game",
  pointing at the installed AppImage); writing Steam's `shortcuts.vdf` ourselves is not done (Steam
  rewrites it while running). It is read, though: at start the launcher finds its own shortcut there
  and copies library art into that user's `config/grid` for each empty slot (`steam_art.rs`). In Game Mode the launcher is driven by the controller (L2e), and text
  fields open Steam's on-screen keyboard when the pad presses A on one and Steam started the launcher
  (Steam mode, or `SteamGameId` in the environment, which Steam sets for a non-Steam shortcut too; the
  launcher asks with `steam://open/keyboard`; unverified until the Deck test). Moving the focus over a
  field opens nothing. Y opens the launcher's own on-screen keyboard, which is also the fallback when the
  link is not handled and the keyboard outside Steam.
- **Games and updates.** Outside Steam it installs and updates Vox and Vox Stream from `/dl/` as on any
  Linux, and updates itself through the Tauri updater (the AppImage is one of the updater files today).
  On Linux the launcher installs the avatar's native Linux build from `/dl/stream/` (L3a and L3b list
  `linux-x64` as well as `windows-x64`).
- **Tested locally (L2f):** `tools/dev/appimage_smoke.sh` starts the AppImage on a read-only root with
  the host's webkit, GTK and soup libraries masked (under Xvfb) and checks that a window named "Vox"
  draws and the screenshot is not uniform. This proves only that it starts with no system packages. The
  self-install and the gamepad navigation are covered by `cargo test` and `bun test`, not by this script. The Deck's own failure modes stay for the owner's check and the
  findings: SteamOS's Mesa and EGL against the bundled libraries (the `WEBKIT_DISABLE_DMABUF_RENDERER`
  kind of problem), gamescope in Game Mode, and the on-screen keyboard.

## Installations (decision 2)

Today a profile holds a channel, a world, a detail, far overrides, the intro switch, a game folder and
packs, and its `detail`, `far` and `intro` become flags that win over `settings.toml` (launcher.md,
"Profiles"). So:

- A profile is called an **installation** on the page. `profiles.json` stays schema 1: `Profile` reads
  `detail`, `far` and `intro` as optional (`#[serde(default)]`, `profiles.rs`), so an older launcher still
  reads the new file.
- **The move, once:** for each folder the profiles use (the player's Vox folder, and each `game_dir`),
  the launcher writes the values of the profile selected among those using that folder into that
  folder's `settings.toml`, key by key, only where the file has none. Then it writes `profiles.json`
  without the three fields, after keeping the old file as `profiles.json.v1`. `settings.toml` is written
  first, so a crash between the two only repeats the move. Profiles whose values were not taken are
  listed once on the page ("these installations had their own graphics settings; they now share
  these").
- The launcher stops passing `--detail`, `--far-*` and `--no-intro`; the client keeps the flags (scripts
  and tests use them).
- **The one exception to "shared":** an installation with its own `game_dir` is a separate Vox folder
  (as `VOX_HOME` makes it), so it has its own settings files. The Settings page edits the selected
  installation's folder and says which one.
- `vox-settings` keeps tables it does not know when it rewrites `settings.toml` (today `to_toml` writes
  only `[graphics]`), so the new `[display]` survives an older writer from this version on. A launcher
  or client older than that would still drop it.

## Vox Stream as a product (decision 3)

- **A second signed index:** `/dl/stream/index.json` and `.sig`, schema 1 like the game's, with
  manifests at `/dl/stream/v/<id>/<platform>.json` and objects in the same `/dl/o/<sha256>`. Old
  launchers never read it, so no schema bump and no transition. (A schema 2 index holding both products
  was considered; it needs two indexes published side by side until old launchers update, and buys
  nothing.)
- `vox-dist` takes the index's base path per product. The avatar's `protocol` is `0` (it speaks no world
  protocol) and the launcher skips the protocol check for it. Its versions live under the launcher's
  data folder in `avatar/versions/<id>/` with `avatar/manifests/`, so its `v0.1.0` never meets the
  game's `versions/v0.1.0/`.
- `stream.yml` publishes like `steam.yml`: objects and manifests first, then the signed index, in the
  `downloads` environment with `VOX_RELEASE_KEY`, under its own concurrency group (`dl-avatar-index`).
  The channel rules (no move back without `--allow-older-channel`, pre-releases move only `beta`) apply.
- The launcher keeps the avatar's channel in `products.json` in its data folder (`{"vox-stream":
  {"channel": "stable"}}`).
- `news.json` per product (a few lines from the release notes), signed with its index (not built).

**The avatar's settings in the launcher (mock 7):**

- The file is `stream_settings.txt` in the avatar's folder: `VOX_STREAM_HOME` if set, else `Avatar/`
  in the Vox folder (`bins/vox-stream/src/app/applog.rs`). The launcher starts the avatar with
  `VOX_STREAM_HOME` set to that folder, so its settings and log stay there and never in its version
  folder. A portable copy that keeps its files beside the program is not edited by the launcher.
- The launcher edits an **allow-list** of keys, each with its own check: `model` (a model the avatar
  lists), `background`, `framing`, `lip_mode` (their names), `gate_db` (−80 to −10, the range the avatar's own control accepts), `reactions`,
  `bop`, `auto_talk`, `body_language`, `hud`, `webcam` (booleans), `sleep_after` (0 to 600), `mic`
  (printable, at most 128 characters), `twitch_channel`, `kick_channel` (the services' name rules).
  Every other line, `youtube_key` and other secrets included, is kept as it is and never sent to the
  page. A write keeps the file's other lines and order, strips control characters from values (as the avatar's own
  `save_keys` does) and from keys too, and goes through `vox_settings::write_atomic`.
- Editing is refused while the avatar runs: one the launcher started, or any answer on
  `127.0.0.1:7777` (the control page). The control page is how to change settings then.
- The Launch page's checklist (mock 2) is **from the settings file, before launch**: mic set, vowels
  calibrated (`vowels=` present), background and framing, Twitch channel set. The real go-live check
  stays in the app (manual, "Go-live check").

## The pages (mocks 1 to 7)

- **Vox · Play (1):** tabs Play, Installations, Packs, Worlds (not built), Patch notes. Pickers: installation, start
  world (the directory's `/api/worlds`), and the detail preset (a shortcut to the setting).
- **Vox Stream · Play (2):** tabs Play, Characters (not built), Stream setup (not built), Patch notes. Launch starts `vox-stream`;
  its control page is at `127.0.0.1:7777` as today.
- **Settings · Graphics (3):** the existing graphics settings and a Display card (window mode, frame limit,
  brightness), new client work (L4).
- **Settings · Controls (4):** the existing controls editor, grouped by Moving, Building and Talking.
- **Friends (5):** friends, requests and crews, with each friend's world and Join (L5).
- **Settings · Account (6):** character, signed-in devices, the presence switch; name, password,
  signing out other devices and linked sign-ins open the site in the browser; and, with the `steam` feature (not shipped yet), signing in with Steam in Steam mode. Showing your world in Steam
  (rich presence) is L6. The overlay's settings are Steam's own and are not in the launcher.
- **Settings · Vox Stream (7):** the allow-listed keys above.

Fonts: the launcher loads nothing from the network (`theme.ts`), so `BarlowSemiCondensed-*.ttf` and
`BebasNeue-Regular.ttf` (OFL, in `assets/fonts/`) are copied into the launcher's bundle by
`apps/launcher/build.ts`, with their licence files. The theme goes from today's light "pale stone" to dark.

## Presence (L5)

- The directory keeps, in memory, each account's last world from the worlds' minute reports
  (`POST /api/world/report`, whose `players` list each `account`), with the time. It expires after two
  report intervals (two minutes): a player who left shows as not in a world.
- Shown only to friends (`friends()` in `people.rs` decides) and only when the player allows it: a
  stored `presence` column on the account, **off by default** (decision 6), switched in Settings · Account (`POST /api/privacy`). The
  directory enforces it; the page only displays.
- A planet tile (`atlas-home-i-j`) shows as its planet's name (`planet_of`). A dungeon instance shows as
  "in a dungeon" with no Join, since it is private to a party.
- `GET /api/people` gains `where: {name, url}` per friend who is in a world. Join starts Vox with that
  world as the start world; joining the friend's exact place would need a ticket and is not planned.
- Presence comes only from worlds, so a friend in the launcher or in Vox Stream shows as not in a world.

## Phases and beads

Each bead is one `vox-writer` run on a few named files, ending with a command that prints pass or fail,
and is reviewed by `vox-reviewer` (AGENTS.md). Screens are checked by the owner against the mocks.

**L1 · The new shell (existing features only)** (built, #139)
- L1a Fonts in the bundle and the dark theme (`build.ts`, `theme.ts`). `cd apps/launcher && bun run build && bun test`.
- L1b The rail and the Vox game page, Play wired as today (`App.tsx`, new `Rail.tsx`, `VoxPage.tsx`). `bun test`.
- L1c Settings as one page with sections, from today's Settings, Packs and Account tabs. `bun test`.
- L1d The installations move (`profiles.rs`, `settings.rs`) with tests for each case above. `cd bins/vox-launcher && cargo test profiles`.
- L1e `vox-settings` keeps unknown tables. `cargo test -p vox-settings`.

**L2 · Steam mode** (built, #136 for L2b and #143 for the rest)
- L2a The spike (lead, with the owner on a Deck): the launcher in or beside sniper with bundled webkit, the native avatar started from it in the runtime, the overlay, controller input. Output: a findings section in this note and the owner's go or no-go per platform.
- L2b `POST /api/launcher/steam` and `VOX_STEAM_APP_IDS`, the app id sent with the ticket (`tickets.rs`, `launcher.rs`). `cargo test -p vox-directory steam`.
- L2c Steam mode in the launcher (`steam.json` with the app id and both entries, start from `game/` and `avatar/`, no downloads); the Steam ticket sign-in is behind the `steam` feature. `cargo test` in `bins/vox-launcher`.
- L2d The depot layout and launch option in `steam.yml`, `stage_depot.sh`, the README. `tools/ci/steam_dry_run.sh`.
- L2e Controller navigation in the launcher's pages (focus order, Web Gamepad API) and the on-screen keyboard hand-off. `bun test`.
- L2f The SteamOS AppImage: self-contained bundle check, the self-install into the home and its removal, the Game Mode text entry, and the container smoke test (`tools/dev/appimage_smoke.sh`, new). `cargo test` in `bins/vox-launcher` and `tools/dev/appimage_smoke.sh`.
- L2g One Steam app: `deploy/steam/stream-release.txt`, `steam.yml` fetches and checks that avatar release and stages it as `avatar/` in the Windows and Linux depots, `stream.yml` stops its own Steam upload, the README's app and depot list. `tools/ci/steam_dry_run.sh`; actionlint.

**L3 · Vox Stream as a product** (built: L3a and L3d in #138, L3c and L3e in #141, L3b in #142)
- L3a `vox-dist`: a product's base path, protocol 0, per-product folders; the avatar's platforms are `windows-x64` and `linux-x64`. `cargo test -p vox-dist`.
- L3b `stream.yml` publishes manifests and the signed `/dl/stream/index.json`. `actionlint` and a dry run.
- L3c The launcher installs, updates and starts the avatar (`products.json`). `cargo test` in `bins/vox-launcher`.
- L3d The avatar settings reader and writer with the allow-list. `cargo test stream_settings`.
- L3e The avatar's page and its Settings section. `bun test`.

**L4 · Display settings** (built: L4a in #138, L4c in #141, L4b in #142)
- L4a `[display]` in `vox-settings`. `cargo test -p vox-settings`.
- L4b The client applies window mode, frame limit and brightness. `cargo test -p vox-client display`; `cargo check -p vox-client --target wasm32-unknown-unknown --lib` (the browser ignores window mode).
- L4c The Display card. `bun test`.

**L5 · Account and friends** (built: L5a to L5c in #136, L5d in #141)
- L5a The device credential on the allow-listed routes (`state.rs`, `launcher.rs`). `cargo test -p vox-directory launcher`.
- L5b `POST /api/password` (cookie only) and the site's password form. `cargo test -p vox-directory password`.
- L5c Presence and `POST /api/privacy`; the column defaults to off and existing accounts start off (decision 6; the mocks were drawn with it on). `cargo test -p vox-directory presence`.
- L5d The Account section and the Friends page. `bun test`.

**L6 · Steam extras (optional)** (built, #142)
- L6a Rich presence from the client (the world's name). `cargo test -p vox-client steam`.

## As built

What differs from the plan above:

- **A Character tab on the Vox page** (`apps/launcher/src/Character.tsx`, logic in `cast.ts`). It reads
  `GET /api/catalogue` and the account's character, and saves with `PUT /api/character` under the device
  credential (the route was already on the allow-list); the directory is unchanged. With no character it
  is a wizard (who, outfit when the character has outfits, wear, review); with one it is a single page, and
  New character starts the wizard. A switch also sets Vox Stream's `model=` through the avatar settings
  allow-list (not while the avatar runs; the account save stands either way).
  - **3D preview.** A three.js turntable (`apps/launcher/src/preview/`: `Preview.ts`, `Turntable.tsx`,
    and `placement.ts` for where hats, faces and held things sit, the numbers of `data/head_fit.json` and
    `data/bare_heads.json`, as the site's create page uses them) shows the pick with what it wears. three.js
    is a dynamic import, so the launcher starts without it. The page may fetch nothing, so Rust fetches
    every file (`catalogue_file`: `models/<name>.glb`, `props/<folder>/<name>.glb` for the wardrobe's five
    folders, and the two fit tables; each path checked, each kind capped, GLBs and tables checked for what
    they claim to be) and keeps them in memory for the session (`character::Cache`, 48 MB). The portrait
    (`catalogue_portrait`: `portraits/<name>.png`, 256 KB, returned as a `data:` URI) stands in when WebGL
    is missing or the character's model cannot be had; an item that cannot be had is left off.
  - **CSP.** The one change: `blob:` in `connect-src`. three.js reads a GLB's embedded textures by fetching
    a `blob:` URL it makes itself, and without it the model draws white. A `blob:` URL is a local object
    of the page's own, so it opens no way to the network. Everything else (`img-src 'self' data:`,
    `script-src 'self'`) is as before.
- **Steam sign-in is behind the `steam` feature and is not shipped.** `bins/vox-launcher` has the feature
  (the `steamworks` crate); `steam.yml` builds the launcher without it and stages no `steam_api` library,
  so a Steam player signs in through the browser. CI checks only that `cargo check --features steam`
  compiles. The same holds for rich presence (L6a): the client sends it only in a build with its own
  `steam` feature, which `steam.yml` does not pass either.
- **Presence is off by default** (decision 6). The `presence` column starts off for every account,
  existing ones included; the mocks were drawn with it on.
- **One Steam app.** Vox Stream is a tool inside the Vox app, on Windows and Linux; the separate avatar
  Steam app is retired and `stream.yml` no longer uploads to Steam. The avatar's release for the depots is
  named by `deploy/steam/stream-release.txt`, and the upload fails until that release is published.
- **FreeType is bundled.** Steam's sniper runtime has a FreeType older than webkit2gtk needs, so the
  AppImage and the Linux depot carry a newer one (Findings), and the launcher sets
  `WEBKIT_DISABLE_DMABUF_RENDERER=1` for itself in Steam mode on Linux.
- **Display.** `[display]` in `settings.toml` (window mode, frame limit, brightness) is applied by the
  desktop client only. The browser does not read `settings.toml`, and a measurement run or a
  `VOX_SCREENSHOT` picture keeps the defaults (`bins/vox-client/src/display.rs`). Settings · Graphics
  has the Display card.
- **Pages.** The Vox page has the tabs Play, Installations and Packs: the start world is a
  field on the installation, there is no Worlds tab, and no world picker beside Play (the pickers are
  Installation and Detail; Detail shows the client's profiles as Low, Medium, High and Ultra). The Vox Stream
  page has no tabs; its settings are Settings · Stream & OBS, so there are no Characters or Stream setup tabs.
  The Vox page has a Patch notes tab (`PatchNotes.tsx`): the notes for the version the channel
  offers, read in Rust from the public repository (`docs/releases/<version>.md` at the tag, else the
  GitHub release's text; `bins/vox-launcher/src/notes.rs`) and kept for an offline start; Play has a
  "What's new" button to it. There is still no per-product `news.json`, so the avatar has no notes and
  the rail has no "What's new". Before Vox Stream's first release its page says "Not released yet".
- **Settings sections:** Vox (Graphics & detail, Controls, Voice & audio, Packs), Vox Stream (Stream &
  OBS), You (Account) and Launcher (Updates & storage). Account opens vox.fail in the browser for the name,
  password, signed-in devices and linked sign-ins; the presence switch is in it too. The character is edited on vox.fail; the launcher shows it
  (the wardrobe count and an Edit link).
- **Controller keys:** the d-pad or left stick moves, A presses, B goes back, LB and RB switch tabs, Start
  opens Settings, Y opens the launcher's keyboard (`apps/launcher/src/gamepad.ts`).

## Known gaps

- **The avatar's old folder.** The launcher starts Vox Stream with `VOX_STREAM_HOME` set to the folder its
  Stream & OBS section edits (`stream_settings::folder`, `game::avatar_command`), so the two always agree
  and nothing is kept in the version folder an update replaces. The avatar's one-time move of an old Block
  Avatar folder (`applog.rs`, `choose_dir`) runs only on its `VOX_HOME` path, so it does not run for an avatar the launcher starts outside Steam mode: a player with old Block Avatar
  settings starts from defaults there. In Steam mode the launcher does not set `VOX_STREAM_HOME`
  (`start_steam_avatar`), so the avatar's own folder choice and that move still run.
- **Rich presence cannot be turned on from the launcher.** The client's Steam presence runs only with
  `VOX_STEAM_PRESENCE=on` (`steam.rs`, `presence_asked`), and the launcher does not set it. The presence
  switch in Settings only decides whether friends see your world in the directory.
- **The owner's Deck checks** are not done: the Steam overlay on a game the launcher starts, Game Mode
  (gamescope), Steam's on-screen keyboard (`steam://open/keyboard`) and the launcher's own keyboard,
  SteamOS's Mesa and EGL against the bundled libraries, the avatar the launcher starts inside the Steam
  Linux Runtime (its microphone and `127.0.0.1:7777`), and the Linux depot from Steam's `beta` branch.
- **The AppImage runtime may strip `--appimage-extract-and-run`** before the launcher sees it, so only the
  `APPIMAGE_EXTRACT_AND_RUN` variable is detected for the desktop entry's `Exec=` line
  (`selfinstall.rs`, `started_extracting`).
- Windows needs WebView2 on the machine; adding it as a Steam redistributable is not done (Steam,
  above).

## Not in this design

Watching a friend's stream, messages between players, blocking players, Steam friends lists in the
launcher, achievements, Authenticode and Apple signing (still known gaps), and the content-pack registry
(launcher.md, phase 6).

## Open questions for the owner

None open: decisions 5 to 10 answered them (2026-12-06). The spike's findings (L2a, L2f) are below.

## Findings (L2a, L2f)

Run by the lead on 2026-12-07 (CachyOS host, Xvfb), with the released `launcher-v0.1.0` AppImage
(SHA-256 checked) and the Steam Linux Runtime 3.0 (sniper, platform 3.0.20261110.268881, SHA-256
checked). `tools/dev/appimage_smoke.sh` repeats both runs.

- **Inside sniper, as released: fails.** `libwebkit2gtk-4.1.so.0: undefined symbol:
  FT_Get_Color_Glyph_Paint`. The AppImage bundles webkit2gtk but not FreeType, and sniper's FreeType
  (2.10.4) is older than webkit needs. **With a newer `libfreetype.so.6` in the bundle it starts and
  draws** ([picture](launcher-v2/findings/sniper-v0.1.0-with-freetype.png); `appimage_smoke.sh --add-libs
  <dir> --sniper <runtime>` exits 0). So the AppImage (`launcher.yml`) and the Linux depot
  (`stage_depot.sh`, the `vox-launcher.sh` wrapper) bundle FreeType, and the launcher sets
  `WEBKIT_DISABLE_DMABUF_RENDERER=1` for itself on Linux in Steam mode.
- **Read-only root, no webkit, GTK or libsoup on the host: works.** With `/` read-only and the host's
  webkit2gtk-4.1, javascriptcoregtk-4.1, gtk-3, gdk-3 and soup-3 libraries masked, the AppImage's own
  copies are used and the page draws ([picture](launcher-v2/findings/readonly-root-no-webkit-v0.1.0.png);
  `appimage_smoke.sh <AppImage>` exits 0). dconf warns that `/run/user` is read-only; harmless.
- Under Xvfb (no DRI3) both runs need `WEBKIT_DISABLE_DMABUF_RENDERER=1`, and on a host with a Wayland
  session `GDK_BACKEND=x11` with `WAYLAND_DISPLAY` unset; the smoke script sets them.
- **For the owner's Deck checks** (not testable here): the Steam overlay on a game the launcher starts;
  Game Mode (gamescope); Steam's on-screen keyboard (`steam://open/keyboard`) and the launcher's own
  fallback keyboard; SteamOS's Mesa and EGL against the bundled libraries; the avatar started by the
  launcher inside the runtime, with its microphone and `127.0.0.1:7777`; the Linux depot started
  from Steam's beta branch.
