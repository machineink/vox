# Vox on Steam

## First upload checklist (owner)

Work down the list. Each step names where its details are. Steps 1 to 11 set things up or run a dry
run that uploads nothing. The first upload is step 12, the `v*` tag.

1. **Steamworks: the app.** Create it and note its App ID ([Setting it up](#setting-it-up-once),
   step 1).
2. **Steamworks: the depots.** Windows, Linux + SteamOS, and macOS. Note each depot id (step 2).
3. **Steamworks: launch options.** The launcher starts the game: Windows `vox-launcher.exe`, Linux
   `vox-launcher.sh`, macOS `Vox Launcher.app/Contents/MacOS/vox-launcher` (not checked, step 3). The launch options need no `vox://`
   entry. Steam's own launch does not pass a link, and the Steam depots register no scheme, so a
   player's launch code reaches the client through `VOX_TOKEN`, which the launcher sets when it starts the
   game (`--token <code>` is for a client started by hand; [The vox:// link](#the-vox-link)).
4. **Steamworks: runtime and redistributable.** Steam Linux Runtime 3.0 (sniper), and Visual C++
   Redist 2022 (steps 4 and 5).
5. **Steamworks: the `beta` branch,** with a password (step 6). Publish last (step 7).
6. **The build account.** Invite it with only Edit App Metadata and Publish App Changes To Steam,
   sign it in once with steamcmd, and encode its `config.vdf` ([A build account](#a-build-account)).
7. **GitHub: the environments.** `steam` admits `v*` tags (the upload job runs on `v*` only). Its secrets
   are `STEAM_USERNAME` and `STEAM_CONFIG_VDF` ([GitHub](#github), step 1 and 2). The `downloads`
   environment, for the `/dl/` jobs of `steam.yml`, `avatar.yml` and `launcher.yml`, admits `v*`,
   `avatar-v*` and `launcher-v*` tags ([Launcher downloads](#launcher-downloads-dl)).
8. **GitHub: repository variables.** `STEAM_APP_ID`, `STEAM_DEPOT_WINDOWS` and
   `STEAM_DEPOT_LINUX`. Set `STEAM_DEPOT_MACOS` only once the macOS build works: until then the
   upload sends Windows and Linux. `STEAM_BRANCH` is optional (`beta` if unset). The launcher build
   and the upload job do not run until `STEAM_APP_ID` is set ([GitHub](#github), step 3).
9. **The directory's Steam sign-in (can wait).** On the server, in the directory's environment
   (as for `VOX_STEAM_KEY`), set `VOX_STEAM_PUBLISHER_KEY` (a publisher Web API key) and
   `VOX_STEAM_APP_IDS` (a comma-separated list of the Steam app ids tickets may be for; the first is this game's; `VOX_STEAM_APP_ID` with one id still works). Without them the directory checks no Steam tickets.
   Until then players sign in through the launcher, which gives the game its launch code.
10. **The macOS secrets (only for a Mac build).** See [macOS](#macos).
11. **A dry run, on your machine.** `tools/ci/steam_dry_run.sh` prints the upload script for three
    fake depots, stages the client, and builds three depots from stand-ins (the launcher, the game and
    the avatar), and uploads nothing. The stage needs GNU `cp` and `realpath` (on macOS, GNU coreutils). `deploy/steam/fetch_packs.sh --dry-run` prints the
    official packs' URLs and paths (see [The official signed packs](#the-official-signed-packs)).
12. **Tag** a `v*` version, as for the release ([Releasing](#releasing)). `steam.yml` builds the
    three depots and uploads them to `beta`.
13. **Check the build** in Steamworks (SteamPipe → Builds): it is on `beta`, with each depot.
14. **Play it** from the `beta` branch on Windows, Linux, a Steam Deck and, if its depot is up, a
    Mac. Check that the launcher starts, that **Play** starts the game and, on the Vox Avatar page, the
    avatar (not on a Mac), that signing in in the launcher (through the browser) gives you a signed-in game, and
    that `vox.log` is where [Sign-in from the game](#sign-in-from-the-game-and-where-the-client-writes)
    says.
15. **Promote by hand.** Set the build live on `default` in Steamworks. No script does this.

Steam installs, updates and uninstalls the game, so there is no installer. Each depot holds the
Vox Launcher, which starts the game from the depot's `game/` folder (the layout is
[below](#the-depots-layout-the-launcher-is-the-launch-entry)). The game folder holds the client and
the files it looks for beside it (`find_root` in `bins/vox-client/src/main.rs`):

```
game/vox-client(.exe)   (macOS: game/Vox.app)
game/assets/
game/data/
```

`.github/workflows/steam.yml` builds the Windows, Linux and macOS depots for every `v*` tag, the
same tag `release.yml` puts live on vox.fail, so the Steam client always matches the servers. It
uploads them to a test branch (`beta`). Setting a build live for players is done by hand. The
macOS depot is described in [macOS](#macos).

Every `v*` tag also attaches the three builds to its GitHub release, whether or not the Steam
upload works: `vox-client-<tag>-windows-x64.zip`, `vox-client-<tag>-linux-x64.tar.gz`,
`vox-client-<tag>-macos-universal.tar.gz` and their `SHA256SUMS`, signed and attested (see
[Checking a download](../../docs/help/verify-downloads.md)). Each unpacks to one folder holding
the client, `assets/`, `data/` and `MANIFEST.sha256` (for macOS, `Vox.app` as well). They are also kept as
the run's artifacts (`vox-client-windows`, `vox-client-linux`, `vox-client-macos`) for 90 days.

vox-avatar (the avatar app) is a free tool inside the Vox Steam app, on Windows and Linux: see [vox-avatar](#vox-avatar).

The release is made as a draft, filled, and then published, because a published release refuses
new files. A tag whose release is already published fails with a message: see
[deploy/README.md](../README.md#releasing).

## The depot's layout (the launcher is the launch entry)

Each depot holds the Vox Launcher at the top, the game in `game/`, and on Windows and Linux the
avatar in `avatar/`, with `steam.json` beside the launcher. `deploy/steam/stage_depot.sh` assembles
it; the upload job runs it after the builds, the launcher and the avatar are in hand.

```
Windows:  vox-launcher.exe, steam.json, game/ (vox-client.exe, assets/, data/), avatar/ (vox-avatar.exe, ...)
Linux:    vox-launcher, vox-launcher.sh, lib/, share/, steam.json, game/ (vox-client, ...), avatar/ (vox-avatar, ...)
macOS:    Vox Launcher.app; game/ and steam.json in its Contents/MacOS (no avatar)
```

- `steam.json` is `{"app_id": <the app id>, "game": "game/<entry>", "avatar": "avatar/<entry>" or null}`.
  The launcher reads it strictly (`bins/vox-launcher/src/steam_mode.rs`). Its Steam mode starts the
  game from the depot, downloads nothing, and does not update itself.
- `vox-launcher.sh` (Linux) sets the environment the AppImage's own runner and GTK hook set, with the depot's
  `lib/` and `share/`, and `WEBKIT_DISABLE_DMABUF_RENDERER=1`, then starts `vox-launcher`. It first saves each
  original value in `VOX_ORIG_<NAME>` (or `__vox_unset__`), and the launcher gives `game/` and `avatar/` that
  environment back, so the game and Vox Avatar load the Steam runtime's libraries, not the launcher's.
- The launcher is built as `launcher.yml` builds it (Ubuntu 22.04 for Linux; the AppImage's files
  are extracted, FreeType 2.13.3 included), with the updater's artifacts off, so no signing key is
  needed. The macOS app is not signed here. The launcher is built without the `steam` feature, so
  Steam mode signs in with the browser (see [Steam sign-in in the client](#steam-sign-in-in-the-client)
  for what the client does with the feature). Building with it needs `libsteam_api.so` or `steam_api64.dll`
  staged beside the launcher; that is not done yet, and CI only checks that the feature compiles
  (`cargo check --features steam`). The Linux launcher is built on Ubuntu 22.04 (glibc 2.35). It runs under
  the Steam Linux Runtime (glibc 2.31) because pressure-vessel uses the host's glibc when that is newer; a
  host with an older glibc than 2.35 would not start it.
- The Windows depot ships the bare `vox-launcher.exe`. It needs the Microsoft Edge WebView2 runtime, which
  Windows 11 and current Windows 10 have; Tauri's installer would fetch it, the bare program does not. A
  machine without it cannot open the launcher, and there is no other way to start the game (decision 7).
  Adding WebView2 as a Steam redistributable is not done yet.
- The avatar is the release named in `deploy/steam/avatar-release.txt` (`avatar-v<version>`). The upload
  job downloads its Windows and Linux archives, checks `SHA256SUMS` with cosign and then sha256, and
  stages each archive's top folder as `avatar/`. Until that release is published, the upload fails at
  the avatar step; the builds still run.

## What the depot holds

`deploy/steam/stage.sh` builds each folder, the same way for every platform (the workflow runs it
under bash on Windows and macOS too). It copies the client and the paths listed in
[`client-assets.txt`](client-assets.txt), then `data/`. It fails if a listed path matches
nothing, or if the folder lacks `data/blocks.json` or `assets/shaders`.

The list is the files the client loads. Each entry's comment names the code that loads it, and
the comments also say what is left out and why (Vox Avatar's sets, portraits, sounds and
speech bubbles; the lead's early and variant models). Before you add a file to the client, add it
to the list too, or the depot won't have it.

Sizes, from a local stage of the release build: the staged `assets/` is 116 MB (the full folder
is 130 MB) and `data/` is 3.6 MB. Nearly all of the assets are the 41 character models, and each
is named in `data/characters.json`, so a player can be given any of them. The client binary is
the bigger part of a depot: 201 MB for the release build here.

### The official block packs (owner)

The depot's one optional entry is `assets/blocks/packs/`: the KTX2 files and `packs.json` that
`crates/vox-world/src/materials.rs` reads (`PACK_DIR`, `PACK_LIST`). The folder is not in git.
`stage.sh` skips it with a notice when it is missing, and the depot then has only the fallback
materials. To ship the packs from your machine, build them before you stage (run the maps first;
the script's header in `tools/assets/build_materials.py` says how):

1. `python3 tools/assets/build_materials.py index`: writes `data/materials.json`.
2. `python3 tools/assets/build_materials.py pack --out assets/blocks/packs`: needs `ctt`, `b3sum`
   and `ktx` on the `PATH`, or in `$CTT`, `$B3SUM` and `$KTX` (see
   [block-catalogue-spike-encoder.md](../../docs/design/block-catalogue-spike-encoder.md)). With no
   `--sizes` or `--formats` it makes 1024, 512, 256 and 128 px in `bc`, `astc` and `raw`.
   Each run rewrites `packs.json`, so a second run into the same folder drops the first run's packs
   from the list.
3. `bash deploy/steam/stage.sh target/release/vox-client <folder>`: stages the folder with the rest.

`steam.yml` does not see this folder: it is not in git, and each runner checks out a clean tree.
The official signed packs are a different thing, and the upload job fetches them: see
[The official signed packs](#the-official-signed-packs).

### The official signed packs

`data/packs/vox.signed` and `data/packs/vox-textures.signed` are the official packs (the signed
manifests in git). Their files are not in git: `vox-pack upload` puts them on vox.fail's `/packs/`,
under their hashes. Before the upload, the `upload` job of `steam.yml` fetches them into each
depot with [`fetch_packs.sh`](fetch_packs.sh):

```
<depot>/signed-packs/<pack id>/<logical path>
```

- Each file is fetched from `https://vox.fail/packs/<its BLAKE3 hash>`, and each signed file from
  `https://vox.fail/packs/<its pack id>` (the BLAKE3 of the signed bytes). Those are the two names
  the edge Worker serves under `/packs/` (`apps/edge/src/worker.ts`).
- The fetched signed file must equal the committed one. Each depot's folder is then checked with
  `vox-pack verify --official`, so a wrong or damaged file fails the job.
- A file the store does not have yet (HTTP 404) fails the job and names its URL. Upload the packs
  first: `vox-pack upload <signed> <folder> --dry-run` prints the `wrangler` lines, and the owner
  runs them. `vox-pack` uploads nothing itself.
- The depot's layout is the one `vox-world` names its pack folders by (`pack_dir` in
  `crates/vox-world/src/signed_packs.rs`). Nothing in the client reads this copy before it has fetched the
  pack over the network, so the folder is not yet used by play. Not checked: whether any path
  reads it offline.

A dry run prints each URL and each path it would write, and fetches nothing. It still reads the
committed signed files and checks their signatures. It needs `cargo` (or `VOX_PACK`, the path to a
built `vox-pack`):

```
deploy/steam/fetch_packs.sh --dry-run steam/windows steam/linux
```

`VOX_PACKS_BASE` changes the store (`https://vox.fail/packs` if unset); only `https://` is used,
and a loopback `http://` address is accepted for tests against a local server.

## Setting it up (once)

### Steamworks (partner.steamgames.com)

1. **The app.** Pay the Steam Direct fee and create the app. Note its **App ID**.
2. **Depots** (SteamPipe → Depots). Make two, or three with macOS, and note their ids:
   - Windows: Operating System **Windows**.
   - Linux: Operating System **Linux + SteamOS**. The Steam Deck uses this one.
   - macOS (optional until you have a signed build): Operating System **macOS**. See [macOS](#macos).
3. **Launch options** (Installation → General Installation). The launcher is the entry; it starts
   the game (see [The depot's layout](#the-depots-layout-the-launcher-is-the-launch-entry)):
   - Windows: executable `vox-launcher.exe`, Operating System Windows.
   - Linux: executable `vox-launcher.sh`, Operating System Linux + SteamOS.
   - macOS: executable `Vox Launcher.app/Contents/MacOS/vox-launcher`, Operating System macOS (to
     confirm against Steamworks' own help for macOS launch options; not checked here).
4. **The Linux runtime**: choose **Steam Linux Runtime 3.0 (sniper)** for the app (under
   Installation). The workflow builds in that runtime's SDK, so the libraries match.
5. **Redistributables** (Installation → Redistributables): tick **Visual C++ Redist 2022**.
   Rust programs built for Windows need `vcruntime140.dll`.
6. **The test branch** (SteamPipe → Builds): add a branch named `beta`. A password on it keeps
   it to testers.
7. **Publish** (Publish → Prepare for Publishing). Nothing above takes effect until you do.

### A build account

The workflow signs in as a Steam account of its own, never yours:

1. Make a new Steam account for building.
2. In Steamworks (Users & Permissions → Manage Users), invite it with only **Edit App
   Metadata** and **Publish App Changes To Steam**, for this app only.
3. On any machine with steamcmd, sign in once: `steamcmd +login <account> +quit`. It asks for
   the password and the Steam Guard code (from the account's email, or the Steam app if it
   has the mobile authenticator).
4. That leaves a saved login in steamcmd's `config/config.vdf`. Encode it for GitHub:
   `base64 -w0 config/config.vdf`.

The saved login lasts a while but not forever. When it runs out, the upload fails with
"steamcmd did not report a finished build": repeat steps 3 and 4 and replace the secret.
steamcmd's own logs are kept as the `steam-build-logs` artifact when the upload fails.

### GitHub

1. **The environment.** Settings → Environments → New environment **`steam`**. Under
   Deployment branches and tags, allow only tags matching `v*`. (The `downloads` environment is
   separate and admits `v*`, `avatar-v*` and `launcher-v*`: [Launcher downloads](#launcher-downloads-dl).)
2. **Its secrets:**
   - `STEAM_USERNAME`: the build account's name.
   - `STEAM_CONFIG_VDF`: the base64 text from step 4 above.
3. **Repository variables** (Settings → Secrets and variables → Actions → Variables). They are
   the repository's, not the environment's, because the upload job checks `STEAM_APP_ID`
   before it enters the environment:
   - `STEAM_APP_ID`, `STEAM_DEPOT_WINDOWS`, `STEAM_DEPOT_LINUX`: the ids from Steamworks.
   - `STEAM_DEPOT_MACOS` (optional): the macOS depot's id. Until it is set, the upload sends only
     Windows and Linux.
   - `STEAM_BRANCH` (optional): the test branch, `beta` if unset.
4. **The macOS signing secrets** (Settings → Secrets and variables → Actions → Secrets). These are
   the repository's, not the `steam` environment's, because the macOS job runs without it. See
   [macOS](#macos) for what each one is.

Until `STEAM_APP_ID` is set, the workflow still builds the depots and keeps them as artifacts
(`vox-client-windows`, `vox-client-linux`, `vox-client-macos`) to try, and skips the upload. A
manual run from a branch (Actions → Steam → Run workflow) does the same: only tags upload.

The upload job waits for all three builds, so a macOS build that fails also holds back the Windows
and Linux upload (and the release files). Once the macOS build works, that is the behaviour you
want: a tag ships all three or none.

## macOS

The macOS depot is one universal `Vox.app` (Intel and Apple silicon in one program), built on a
Mac runner in `steam.yml`'s `macos` job. Nothing in this section has run on a Mac yet; see
[Not checked](#not-checked).

**What is automated**

- `cargo build --release --locked -p vox-client` for `aarch64-apple-darwin` and
  `x86_64-apple-darwin`, then `lipo -create` into one binary.
- `stage.sh` stages the binary with `assets/` and `data/`, as on the other platforms. The macOS
  job puts Homebrew's GNU coreutils first on `PATH`, because `stage.sh` uses GNU `cp` and
  `realpath`.
- [`macos/make-app.sh`](macos/make-app.sh) moves the binary into `Vox.app/Contents/MacOS/` and
  writes `Contents/Info.plist` from [`macos/Info.plist`](macos/Info.plist): bundle id
  `fail.vox.client`, minimum macOS 11.0, high-resolution capable, and an
  `NSMicrophoneUsageDescription` (without it macOS gives the game silence for voice chat).
- Signing and notarising, only when all five secrets are set. Otherwise the app is left unsigned
  and the log says so.

**The depot layout.** The game folder (`game/` in the depot) holds `Vox.app`, `assets/` and `data/`, side by side:

```
Vox.app/Contents/MacOS/vox-client
assets/
data/
```

`find_root` looks up to four folders above the program: `MacOS`, `Contents`, `Vox.app`, then the
game folder, where `assets/` and `data/` are. Putting them in `Contents/Resources` would not
work, because `find_root` never looks there. They are also outside the bundle, so they are not
part of the signature.

**What the signing does.** It uses a Developer ID Application certificate, the hardened runtime
and [`macos/entitlements.plist`](macos/entitlements.plist). The hardened runtime blocks the
microphone unless the app asks for audio input in its entitlements, so that file is needed as
well as the `Info.plist` key. The app is then notarised with `notarytool`, and the ticket is
stapled to `Vox.app`.

**What the owner must do**

1. **An Apple Developer Program membership**, and a **Developer ID Application** certificate
   for it. Export the certificate with its private key as a `.p12` file, then encode it:
   `base64 -i Certificates.p12 | pbcopy` (macOS). Paste it into the secrets below.
2. **Repository secrets** (see [GitHub](#github) above):
   - `MACOS_CERT_P12`: the base64 text of the `.p12`.
   - `MACOS_CERT_PASSWORD`: the password the `.p12` was exported with.
   - `APPLE_ID`: the Apple ID that belongs to the membership.
   - `APPLE_TEAM_ID`: the team id from the Apple Developer account.
   - `APPLE_APP_PASSWORD`: an app-specific password for `APPLE_ID` (made at appleid.apple.com).
   If any one is missing, the app is built unsigned, and the other steps still run.
3. **A macOS depot** in Steamworks (step 2 above), its id in the repository variable
   `STEAM_DEPOT_MACOS`, and the launch option (step 3 above). Check the executable path against
   Steamworks' help for macOS: it is written from memory, not from Steam's documentation.
4. **Try it on a Mac, on the `beta` branch.** Test on an Apple-silicon Mac and, if you have one,
   an Intel Mac. Rosetta 2 runs the Intel half on Apple silicon, so an Apple-silicon Mac alone does
   not test the Intel binary. Check that the game starts, that the microphone prompt appears and
   voice works, and that the `vox.log` location is what you expect (below).

**Where the log goes.** A macOS app bundle (`Something.app/Contents/` in the program's path) is a
managed install: the client uses `~/Library/Application Support/Vox`, not the bundle's folder,
because the bundle is signed and a log written inside it may break the signature. See
[Sign-in from the game, and where the client writes](#sign-in-from-the-game-and-where-the-client-writes).

### Not checked

None of this ran on macOS, or on the Steam client:

- `lipo`, `codesign`, `notarytool`, `stapler` and `ditto`: the macOS job has never run. The
  layout and the plist were checked on Linux with a stand-in binary.
- The notarisation result, the microphone prompt, and whether the game runs on macOS 11.
- The macOS depot upload, the launch option, and whether Steam's macOS client starts the app.
- The log's location (above): `applog::is_managed_install` sends a bundle to the player's folder,
  but that is unit-tested on paths only. Nothing has written a log on a Mac.

## Releasing

1. Update the README and `knowledge/` first ([Releasing](../README.md#releasing)), then tag a
   version (`v0.2.0`). `release.yml` deploys vox.fail; `steam.yml` uploads the client to
   `beta`.
2. In the Steam client: the game's Properties → Betas → `beta`. Play it on Windows, Linux and
   a Steam Deck.
3. In Steamworks (SteamPipe → Builds), set the build live on **default**. `upload.sh` refuses
   to do this itself.

To try the upload by hand, `deploy/steam/upload.sh --dry-run` prints the build script it would
run (its header lists the arguments). Before the first real upload, it's worth running that
script once through `steamcmd +login <account> +run_app_build -preview <script> +quit`, which
lists what would go in each depot without uploading.

The unmerged branch `origin/ci/installers` (bead `vox-u0m`) rewrites `release.yml`, which also
makes a `v*` tag's release, and adds `client-build.yml` and `nightly.yml`. Read
[deploy/README.md](../README.md#releasing) before it merges: its release step has to make the
release the draft-then-publish way that `steam.yml` now uses.

## Launcher downloads (/dl)

The `downloads` job in `steam.yml` puts the launcher's files on R2 (docs/design/launcher.md,
"Game versions" and "Formats (as built)"): each platform's files by hash, a manifest per
platform, and a new `index.json` signed with the release key. It runs on a `v*` tag, after the
three client builds, and only when the variable `VOX_DL_BUCKET` is set. It doesn't touch Steam or
the GitHub release. The steps are in `tools/release/dl_publish.py`; `tools/ci/dl_dry_run.sh`
tries them on a folder (the docs job runs it, with no bucket).

The vox-avatar's files go up the same way, by the `downloads` job in `.github/workflows/avatar.yml`,
on an `avatar-v*` tag: its index is `/dl/avatar/index.json` (signed with the same key), and its files
are the same `/dl/o/` objects as the game's. The game's `index.json` is not touched by it. The channel
rules below apply to avatar tags too, with the `avatar-` prefix left off the version.

Repository variables:

- `VOX_DL_BUCKET`: the R2 bucket, `vox-dl`. Setting it turns the job on.
- `VOX_RELEASE_PUBKEY`: the release public key (64 hex digits). The job checks the index already
  published with it, and the new one, and publishes nothing without it.
- `R2_ENDPOINT`: the R2 S3 endpoint for the account, passed to the aws CLI as `--endpoint-url`.

Secrets, in the `downloads` environment (set it to admit `v*`, `avatar-v*` and `launcher-v*` tags):

- `VOX_RELEASE_KEY`: the release seed (64 hex digits). It signs `index.json` and is never printed.
- `R2_DL_ACCESS_KEY_ID`, `R2_DL_SECRET_ACCESS_KEY`: an R2 API token with Object Read & Write on `vox-dl`
  only.

To make the key, run this on Linux or macOS (vox-dist's usage):

```bash
cargo run -p vox-dist -- keygen
```

It prints a `seed` line and a `public` line, once. Keep the seed only in the `VOX_RELEASE_KEY`
secret. Put the public value in `VOX_RELEASE_PUBKEY`. The launcher checks `index.json` with the key
built into it, so the launcher's release build must have `VOX_RELEASE_PUBKEY` set at build time:
the launcher reads it with `option_env!` (`bins/vox-launcher/src/dl.rs`). Without it a release build
has no key and refuses every install and refresh. The launcher workflow (`launcher.yml`,
docs/design/launcher.md) requires it and stops without it. A new key means launchers built with the old public key
can't check the new index.

**Channels.** A tag with a dash (`v0.4.0-rc1`) moves only `beta`. Any other tag moves `beta` and
`stable`. A channel never moves to a version released earlier than the one it names now. Such a
publish is refused before anything is uploaded. `dl_publish.py --allow-older-channel` does it on
purpose and warns. The version is listed either way. `released` is the tag's commit time, which
`dl_publish.py` reads from the tag (`--released` gives it).

**A failed run.** If the job fails after it uploaded some files or manifests, re-run the failed job.
It finds the same bytes and doesn't send them again. A rebuild that changes a manifest's bytes is
refused for that tag, because a published version doesn't change: publish a new tag.

The objects and manifests go up first, then `index.json`, then `index.json.sig`. Between those two
uploads a launcher can see a new index with the old signature. Its check fails there, and it
tries again (docs/design/launcher.md).

## vox-avatar

vox-avatar, the streaming avatar app (the `vox_avatar` crate), is a free tool inside the Vox Steam
app. The Windows and Linux depots carry it in `avatar/` (see [The depot's layout](#the-depots-layout-the-launcher-is-the-launch-entry)),
and the launcher starts it there. Its GitHub release is still built by `.github/workflows/avatar.yml`
on every `avatar-v*` tag. The avatar's separate Steam app is retired: `avatar.yml` no longer uploads
to Steam, and the `STEAM_AVATAR_APP_ID`, `STEAM_AVATAR_DEPOT_WINDOWS` and `STEAM_AVATAR_BRANCH`
variables are no longer read. Nothing else is needed on Steamworks for the avatar.

To ship a new avatar, bump `deploy/steam/avatar-release.txt` to its `avatar-v<version>` tag. The new
avatar reaches Steam with the next `v*` tag's upload. The upload job fails until the release that file
names is published.

Not checked:

- Whether the virtual webcam works under Proton. It writes OBS's DirectShow queue, which a
  Windows OBS inside the same Proton prefix would need.
- How the microphone behaves under Proton.

## Sign-in from the game, and where the client writes

The directory accepts a Steam ticket from the game (`POST /api/steam/ticket`, see
[docs/vox/README.md](../../docs/vox/README.md)). Its policy:

- Family-shared borrowers get their own Vox accounts. They do not sign in to the lender's.
- A player with a VAC ban is refused, and so is a player with a ban from this publisher. The
  directory reads both from Steam's answer.

`vox-client` keeps its files in one folder: `vox.log`, the key bindings, the voice and emote
settings, the player's own levels, and the saved launch code (`launch-code.txt`). The folder is
set in `bins/vox-client/src/main.rs` (`files::set_user_dir(applog::user_dir())`) and chosen by
`choose_dir` in `bins/vox-client/src/applog.rs`:

- for a **managed install** (a `steamapps` folder in the program's path, Steam's app id in the
  environment, or a macOS app bundle), the player's own folder: `%APPDATA%\Vox` on Windows,
  `~/Library/Application Support/Vox` on macOS, `$XDG_DATA_HOME/vox` (or `~/.local/share/vox`)
  elsewhere. Steam replaces the depot on an update, so nothing is kept there;
- otherwise, the program's folder when it is writable (a portable copy, or running from source),
  and the player's own folder when it is not;
- `VOX_HOME`, when set, is always used.

Two changes from earlier builds. A source run (from `target/debug` or `target/release`) used to
keep its settings and `vox.log` at the repository root. Now they are in the program's folder, so
`cargo clean` removes them. A managed install does not migrate settings left in the depot folder
by an earlier build: its player's own folder starts empty.

## The vox:// link

A `vox://login/<code>` link carries a launch code (a sign-in token, a day long); the site no
longer makes such links (its **Copy launch code** is for `--token`). The client takes the code from a `vox://login/` or
`vox://login?token=` link anywhere on its command line (`parse_launch_url` in
`bins/vox-client/src/launch.rs`). A code given as `--token` or `VOX_TOKEN` is saved in
`launch-code.txt` in the player's folder, except a `VOX_TOKEN` with `VOX_TOKEN_NOSAVE=1`: that code
is used for that start only and not saved, as a link's is. The desktop launcher is designed to pass
its codes this way (`docs/design/launcher.md`). A code from a link is used for that start only and
is not saved, because any web page can open a link. An expired code is skipped, and the next source is
tried. A later start with none of those uses the saved code, until its expiry. The code is never
written to `vox.log`; the log names the player a link's code signs in as
(`signing in as <name> from a link`).

`launch-code.txt` is written to a new temporary file in the same folder and renamed over the old
one, so a symlink at its path is replaced, not followed. The file is mode 0600 on Unix. Windows
sets no permissions of its own: the file takes its folder's ACL, which for `%APPDATA%` is the
per-user one.

Where the link reaches the client:

- **The launcher owns the scheme.** It is the only app that declares `vox` (ADR 0007):
  `bins/vox-launcher/tauri.conf.json` lists it under `deep-link`, and `macos/Info.plist` no longer
  declares it. The launcher takes `vox://login/cb?...` only for a sign-in it started; any other
  `vox://` link only brings its window forward (`docs/design/launcher.md`, "Sign-in").
- **Windows and Linux.** The Steam depots register nothing (`stage.sh` stages files only). The
  launcher's Windows setup.exe and its `.deb` register the scheme when they are installed. An
  AppImage registers it when the player presses **Install on this computer** in Settings · Updates &
  storage (`xdg-mime`, for the user only).
- **macOS.** The Steam app does not declare the scheme, so macOS does not hand it a link. The
  launcher's app does, through `tauri-plugin-deep-link`, which the client never could (it reads
  only its command line). Not checked on a Mac.
- **Installs without the launcher.** The client still takes a code from a `vox://login/` link on
  its command line (above), so a player who runs `vox-client` by hand can still use the link.
- **Steam's launch.** The Steam build does not pass a link. `steam://run/<app id>` can carry
  launch arguments, which would be the way to do it, but nothing implements or checks that here.

When the launcher starts the game, it passes the launch code in `VOX_TOKEN` (with `VOX_TOKEN_NOSAVE=1`,
so the client does not save it). Only for a client started by hand does a player copy the launch code from
the site and give it as `--token <code>` on a terminal. The client saves a code given as `--token`; the
saved code is used until it expires.

## Steam sign-in in the client

The client signs in with Steam's ticket when it is started with `--steam-sign-in`, or by Steam
(Steam sets `SteamAppId`), and no `--token` is given. The ticket is exchanged at `--directory`
(default `https://vox.fail`). This needs the `steam` cargo feature of `vox-client`, which is off
by default: `cargo build --release -p vox-client --features steam`. Without it the start says so
and goes on as a guest. The Steam workflow does not pass the feature yet.

- **The depot must ship Steam's API library beside `vox-client`:** `steam_api64.dll` on Windows,
  `libsteam_api.so` on Linux, `libsteam_api.dylib` on macOS. The `steamworks-sys` crate bundles
  them from the Steamworks SDK (`lib/steam/redistributable_bin`), and `cargo build` copies them
  into its build folder, not next to the program. `stage.sh` copies only what
  [`client-assets.txt`](client-assets.txt) lists, so the library has to be added there. Shipping
  it is under the Steamworks SDK licence.
- **Linux needs the library found at run time.** A feature build does not start until
  `libsteam_api.so` is on the loader's path (here it failed with "cannot open shared object
  file" until its folder was on `LD_LIBRARY_PATH`). This build sets no run path, so the Linux
  depot needs an `$ORIGIN` run path or a launcher. Not done yet.
- **Local runs.** Steam's client must be running; otherwise the start says "Steam isn't
  running". The app's number comes from `VOX_STEAM_APP_ID`, else Steam's `SteamAppId`, else a
  `steam_appid.txt` holding the number alone, in the working folder or beside `vox-client`.

## Not done yet

- **Signing in with Steam.** The directory checks a Steam ticket at `POST /api/steam/ticket` (and
  the launcher's `POST /api/launcher/steam`), given `VOX_STEAM_PUBLISHER_KEY` (a publisher Web API
  key) and `VOX_STEAM_APP_IDS` (see [docs/vox/README.md](../../docs/vox/README.md)). The client and the
  launcher can ask for a ticket, each behind its own `steam` feature, but the shipped builds do not
  enable it and the library is not staged. Until then a Steam player signs in in the launcher through
  the browser, and the launcher gives the game its launch code. A client started by hand takes
  `--token <code>`. The token lasts a day, and the client does not renew it during a session: a
  reconnect after that sends the same, expired token.
- **The Steam Deck.** The launcher is driven by the controller and asks Steam for its on-screen keyboard
  when Steam started it (`steam://open/keyboard`), with its own keyboard as the fallback. The owner's
  checks are still to do: the overlay on a game the launcher starts, Game Mode, Steam's keyboard, the
  launcher in the Steam Linux Runtime on the Deck, and the HUD at 1280×800; then ask for the Deck
  compatibility review in Steamworks (docs/design/launcher-v2.md, "Known gaps").
- **macOS.** Built and staged, but not run: see [macOS](#macos), including the log's location
  inside the bundle.
- **Size.** The depots carry the files the client loads, not all of `assets/`: see "What the
  depot holds". The client binary is the bigger part.
- **Pinning.** The workflow pins the runtime SDK to `3.0.20261110.268881`, the newest dated 3.0
  tag in the registry's tag list when it was pinned (the list is `/v2/steamrt/sniper/sdk/tags/list`
  on `registry.gitlab.steamos.cloud`; it needs a pull token from the realm named in its 401
  response). When Steam's runtime moves on, pick the newest dated 3.0 tag again and check the
  Steamworks runtime choice still matches.
