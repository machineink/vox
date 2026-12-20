# Vox: playing and running worlds

How to run a world, sign in from the web pages, and what authority, currencies, plots, portals,
friends and raids are. For how to play, see the [player help](../help/README.md). For a quick local game see the [README](../../README.md); for deploying
vox.fail see [deploy/README.md](../../deploy/README.md); the design documents are in
[docs/design](../design).

## Worlds: build together

A Vox world is a shared block space that stays: what people build is kept.

1. **Run a world:** `cargo run --release -p vox-server -- --listen 0.0.0.0:7780 --db
   world.db`. A new database starts as **Limbo** (the default seed; `--seed data/levels/yard.json` for the
   yard, or any level); after that it's whatever was built. Ctrl-C saves.
   `http://<server>:7780/` says who's in.
2. **Join:** `vox_stream --world ws://<server>:7780 --name Sam`.

**Voice:** `--voice-radius <blocks>` (default 64 blocks, which is 16 m) sets how far nearby voice carries. The server
decides who hears each voice: players within that radius, and raid party members in the same
world at any distance.

**View distance:** `--view-radius <metres>` (16 to 512, default 128) and `--view-rings <0 to 8>` (default 3)
are the most full detail and far rings the world sends a player; a client asks for what its device draws
(`--detail high` asks for 192 m) and gets no more than this. Each metre costs the server work and memory per
player, so keep the default on a public world. `tools/dev/play-local.sh` gives 256 m.

**Fire and snow:** `--fire off|on` (default `on`) lets a placed `fire` block light the wood beside it and
spread; `--fire-cap <1 to 4096>` (default 256) bounds how many burning cells spread in one tick; `--snow
off|on` (default `on`) turns snow on or off, and `--wet off|on` (default `on`) turns wetness on or off: rain
wets the tops it reaches, and a wet top does not catch fire. `--decay off|on` (default `on`) lets a burnt
plant grow back over time; `off` keeps it charred. Fire's changes are logged as `fire`, and a snapshot restore
undoes them. Fire can char and burn builds that no one has claimed, so claim plots to protect them. The state
these keep is in a `chunk_state` table, made when the world opens. What changes for players and for running
servers in 0.2 is in [the 0.2.0 release notes](../releases/0.2.0.md).

## Play Vox from a web page

Players sign in on a web page, make their character there, and walk into the game in the
browser, or download the desktop client.

1. **Run the directory** (accounts, characters, the pages):
   `cargo run --release -p vox-directory -- --listen 0.0.0.0:7700`. It makes a signing key
   the first time (`directory.key`) and writes its public half to `directory.key.pub`.
2. **Run Limbo so it checks sign-ins:**
   `vox-server --listen 0.0.0.0:7780 --db limbo.db --directory-key directory.key.pub`
   (add `--guests` to let people in without signing in, as guests).
3. **Build the browser client and the pages:** `tools/dev/build_web.sh` (puts the client in
   `apps/site/public/pkg`; needs the wasm32 target and wasm-bindgen-cli, see the script), then
   `bun install && (cd apps/site && bun run build)`. The directory serves `apps/site/dist`.
4. Open `http://<server>:7700/`: **Sign in with Steam** or **Sign in with Discord** (when the
   directory has them, below), or **New account** with a name and password; pick who you are (Blue first; some in several outfits) and what
   you wear (a hat, something on your face, something in your hand, seen on a turntable),
   **Save character**, then **Play** (it takes you to Limbo). The browser needs WebGPU (current Chrome,
   Edge, Safari and Firefox have it).

**Desktop instead:** copy your launch code on the start page and run
`vox-client --token <code>` (`--world ws://host:7780/ws` for another server). The code
lasts a day. List downloads on the page with
`--download "Windows=https://…/vox-client.zip"`. On vox.fail each release's image lists that
release's own builds (`VOX_VERSION` in `deploy/docker/Dockerfile`).

Worlds on the page come from `--world "limbo=Limbo=:7780"` (repeatable; `id=name=url`; `:7780` is the page's own
host, that port; `/w/7780/ws` a path on it).

**Steam and Discord sign-in:** start the directory with `--steam` and `--public-url <its
address>` (Steam sends people back there; no key needed), and set `VOX_DISCORD_CLIENT_ID` and
`VOX_DISCORD_CLIENT_SECRET` from a Discord application whose OAuth2 redirect is
`<address>/auth/discord/return`. With `VOX_STEAM_KEY` (a Steam Web API key) new accounts take
their Steam name. A first sign-in makes an account named after you there (the nearest free
name); signed in already, **Link your Steam account** adds it to yours. Name and password
still work.

**Signing in from the game (Steam tickets).** The directory also takes a Steam ticket from the
game: `POST /api/steam/ticket` with the JSON body `{"ticket": "<hex>"}`. It asks Steam's Web API
(`ISteamUserAuth/AuthenticateUserTicket`) whether the ticket was issued for the app, and finds
the account linked to that SteamID (made the first time, as the site's Steam sign-in makes it).
The answer is the same JSON as `POST /api/token`, so the token works the same way. Set
`VOX_STEAM_PUBLISHER_KEY` (the publisher's Steam Web API key, not `VOX_STEAM_KEY`) and
`VOX_STEAM_APP_IDS` (a comma-separated list of the Steam app ids tickets may be for; the first is the game's; `VOX_STEAM_APP_ID` with one id still works); with either unset the endpoint answers 503 and nothing
else changes. Each ticket works once (a second use gets 409; the directory remembers ticket
hashes for 24 hours, up to 100,000). Bad hex, an odd number of digits, or more than 2048 digits
gets 400 (upper case is the same ticket). Steam refusing the ticket, a ticket for another app, or a
banned owner (VAC or the publisher) gets 401 with the same message. Steam unreachable or giving an
unreadable answer gets 503 (try again), which does not count against the address. A new account has no character until one is made on the site, so the endpoint
answers 400 `make your character first` until then. More than 10 failures from one address in
5 minutes get 429 for the rest of that window. One SteamID may sign in 30 times in 5 minutes; more
than that gets 429 too.

The game must ask Steam for its ticket with `GetAuthTicketForWebApi` and the identity string
`vox-directory`, and send the directory a fresh ticket on every start and again when the token
expires (the desktop client does this with `--steam-sign-in`, or on its own when Steam starts it, in a build made with `--features steam`; see `deploy/steam/README.md`). The ticket itself is never logged. A ticket works once, so one kept from an earlier start
gets 409.

**Reports and suggestions.** Every page has a **Report / Suggest** button (and the closed
alpha's banner a link to it): a problem, an idea, a new avatar or a new prop, sent as a GitHub
issue on machineink/vox without a GitHub account. The page, browser, screen, world, the
player's position (from the browser client's `position()`) and the page's recent errors go with it (shown before sending); the reporter's name and character
only if they tick the box. The directory files it with `VOX_GITHUB_TOKEN` (a fine-grained token,
Issues: read and write, on that repository; `VOX_GITHUB_REPO` sends them elsewhere); without it
the form says reports are off. The banner's wording and its switch are in
`apps/site/src/report/alpha.ts`.

**Authority, coins, the inventory, friends and raids.** Authority is the currency every
world shares: 25 to start, then one for every 10 minutes you move in a world and every 200 blocks
you add net (up to 60 a day), and 15 for each raid your party wins. Standing still or only talking
earns no time, and the first minute after you enter a world does not count. A block placed into air
adds one; a block you break takes one away, which later placements pay off (the debt is kept for
your account in that world, up to 4800 blocks). A block placed over another, or a block placed and
broken again, adds nothing. A block that fire burns out counts as broken, against the player whose
fire lit it. It can't be sent: it's spent on feats. **Claim a plot** (20): 64 × 64 blocks (16 m) around where you last stood (in the last week), at least 12 m from the spawn, up to six in a world, holding up to two portals, which only you, or a
group you share it with, can build in. **Open a portal** (30): a doorway in your plot to another
world. **Issue a currency** (100): a world's owner gives it its own coin, with a fixed supply,
which anyone can then send to anyone. **Dungeons**: the Crypt's entrance moves to the planet; until then it has no doorway. A doorway
whose url is `dungeon:<name>` leads to your raid party's own copy of that
dungeon (`data/levels/dungeons/<name>.json`): nobody else can come in, and it's gone an hour
later or once it has been empty for five minutes. A party opens at most three copies an hour,
and coming back to one that has gone (a fresh copy) counts as one. **Start a raid** (10): your
party's leader picks a world, or a dungeon (`dungeon:crypt`); in a world, when two or more of you
spend ten minutes there together within the hour, everyone there gets 15 authority (at most twice a day) and a
trophy; in a dungeon, when one of you reaches its objective (the Crypt's altar), every one of
the party who's in there with you does. The **Inventory** page holds coins, deeds, portal keys, banners,
trophies and the wardrobe (filter by kind and world, search, sort), the feats and the ledger
of every coin moved. **Friends and raids** has friend requests, groups (up to 24, who build
together) and raid parties (up to 8).

For this, worlds report to the directory: start the directory and each world server with the
same `VOX_WORLD_SECRET`, give each world `--directory-url http://<directory>`, and list worlds
on the directory as `--world "limbo=Limbo=:7780"` (the id is the server's `--name`). The
operators make someone a world's owner with
`vox-directory --db directory.db --world … admin own-world limbo "Sam Hill"`.

**vox.fail** runs on Cloudflare: a Worker serves the pages and game files, and one container
runs the directory and every world (`wss://vox.fail/w/<port>/ws`), asleep when nobody is
playing, with its databases kept in R2. `deploy/README.md` has the steps, and how to host Vox
yourself instead. The desktop client goes to vox.fail by default.

**Moving and building:** you start from above, where the mouse points at things (witness,
script, measurement and picture runs start in first person; `--camera first|behind|diablo` chooses). **F5**
changes the view: from above, then first person, then behind your shoulder. From above, **left
click** walks to the point under the pointer, **right click** places a block, **Shift + right
click** removes one, the **wheel** zooms and **Q** and **R** turn the view. In first person and
behind, a click captures the mouse to look round, **left click** breaks a block, **right click**
places one and the **wheel** steps through the quick blocks. **1–9** choose a quick block. The
block wheel is off for now, so it has no button; hold **B** for the emote wheel. Some places have
a fixed camera that takes over while you're there. A controller: left stick walks, right stick
looks, South jumps, D-pad down flies, RT breaks, LT places, **LB** and **RB** step through the
quick blocks (they wrap) and **D-pad left** holds the emote wheel. The
show's hotkeys are off while you're in a world. Others appear as their own characters, moving as
they move. Every control is listed in [the player help](../help/controls.md).

**Limbo** (id `limbo`, port 7780) is the first world: the white place you wait in before you
spawn. Its floor and sky are the same white, with no horizon; nothing stands there and you can't
build there. You come here when you join, when you fall out of a world (where the world has
`--limbo :7780`), and on **Respawn** (or `world:respawn` from the control page). After 5 seconds you may respawn (press
Jump); after 60 seconds it happens by itself. From Limbo you go on to the yard, on the planet. The
station in orbit, the Hub, is through the yard's station door. `tools/assets/build_limbo.py` makes it (`data/levels/limbo.json`). The old floating islands in dark fog are now their own world
(`data/levels/islands.json`, `tools/assets/build_islands.py`).

**Portals:** walk towards a portal and an echo of its far side fades into it, faint and pale
at first, solid close up; walk through and you're there, facing away from the doorway you
come out of (no fade or other effect on the way). The station in orbit (the Hub), 250 km
above the planet, has the **Down Gate** to the Dark Sea and the **Ember Gate** to the islands. The
islands' **Pale Door** and the Dark Sea's **Sky Door** lead back up to the station. A
level lists its doorways under `"portals"` in its `"world"` object (where, which way, how big,
which level, which server, and the matching point on the far side); `":7781"` means another
port on the same host. To try them all (or run `tools/dev/play-local.sh`):

    vox-server --listen 127.0.0.1:7780 --db limbo.db
    vox-server --listen 127.0.0.1:7781 --db yard.db --seed data/levels/yard.json --name yard --limbo :7780
    vox-server --listen 127.0.0.1:7782 --db islands.db --seed data/levels/islands.json --name islands --limbo :7780
    vox-server --listen 127.0.0.1:7783 --db sea.db --seed data/levels/sea.json --name sea --limbo :7780
    vox-server --listen 127.0.0.1:7784 --db orbit.db --seed data/levels/orbit.json --name orbit --limbo :7780

Falling out of a world takes you to Limbo only where the world has `--limbo :7780` (play-local.sh
gives it to the other four). Without it you're put back where you last stood.

If nobody answers on the other side, you're put back where you were. `world:portal:<name>`
goes through by command.

**Atlases:** a big map made of tiles, each a world 256 m across: `vox-host --atlas
earth=40x30@7` (and the directory's `--atlas earth=40x30`) makes tile `atlas-earth-<i>-<j>` the
first time someone goes there, its ground generated from the seed (hills, plains, lakes and
seas). Walk off a tile's edge and you're on the next one, in the same place on the map. Give
players a way in with a portal to `/w/atlas-earth-0-0/ws`, or list a tile:
`--world "atlas-earth-0-0=Earth=/w/atlas-earth-0-0/ws"` (the id must be the tile's own name). Tiles are kept in
`<data>/atlas-<name>/<i>-<j>.db`; the seed defaults to 1. On vox.fail's container only top-level
databases are restored at start (`deploy/docker/start.sh`), so an atlas there would lose its tiles at
each restart.

**Weather:** each world runs a small simulation of its air (wind, temperature, humidity,
clouds, rain), shared by everyone in it. A world without air (orbit, `"weather": "none"`) runs none
and sends none: no readout, no wind, rain or fog. It sets how far you can see, the fog round you, the
clouds, rain or snow, and which way flames and water move. Three glyphs at the bottom left show
the time, the wind (an arrow turned as seen from the camera) and the weather where you stand, with the minimap under them (`crates/vox-world/src/minimap.rs`: the loaded ground from above, players, characters and waypoints; north up, turning with the camera, or off). Change it: `world:weather:storm` (clear, haze, mist, fog, luminous, rain,
storm, windy, snow), `world:wind:8:270` (m/s, from the west), `world:humidity:0.9`,
`world:temperature:-3`.

**How worlds look:** a sky drawn by a shader (sun, clouds and stars on earth; bright light in
Limbo; dark fog and three veiled moons on the islands), the same sky lighting everything
softly and showing in glass, metal and water, sun or moon shadows, haze as far as the weather
lets you see, sunken mortar and cobbles (parallax), moving water, flickering flames, glowing
magma, and the nearest lamps and fires lighting what's around them. On earth the time of day can
change: `world:time:18.5`, or `world:time:auto` for a day every 24 minutes; `world:clouds:0.7`.
A level chooses its own sky, time, weather, camera, block bar and portals in a `"world"`
object. Quality **high** for shadows, bloom and the volume of fog.

## Draw distance and the far field (client)

The client draws full detail out to its profile's distance (128 m on the desktop, 64 m in a
browser, 32 m on a phone) and the far terrain beyond it as coarser mesh rings built from far tiles
the world sends. `--detail desktop|browser|mobile` picks a profile. These tune it (flags, or the
`VOX_FAR_<KEY>` environment variable; the flag wins):

| flag | meaning | desktop / browser / mobile |
| --- | --- | --- |
| `--far-view_m <m>` | draw distance: full detail out to this far, 16 to 256 (the haze ends at the last ring) | 128 / 64 / 32 |
| `--far-far 0\|1` | keep and draw far tiles | on / on / on |
| `--far-march 0\|1` | ray-march the far field instead of the rings (needs HDR) | off / off / off |
| `--far-march_m <m>` | farthest the march reaches (held to full detail x 2^rings) | 1024 / 512 / 0 |
| `--far-march_steps <n>` | most steps per ray | 160 / 96 / 0 |
| `--far-footprint_px <px>` | a march node stops refining under this many pixels | 1 / 1.5 / 2 |
| `--far-tree_mb <mb>` | the march's tree buffer, at most 96 | 64 / 16 / 0 |
| `--far-far_depth <1-9>` | finest far cell: 9 is 0.5 m, 6 is 4 m | 9 / 8 / 6 |
| `--far-far_kbps <kbps>` | far tile budget | 4000 / 768 / 384 |
| `--far-far_mb <mb>` | memory kept for far tiles | 64 / 16 / 8 |
| `--far-far_ambient <0-4>` | scales the march's ambient light so far terrain matches the rings | 0.5 / 0.5 / 0.5 |
| `--far-haze 0\|1` | the old haze over the planet, thickening from the camera out; off, the air is clear and fog closes in over the far field's last 40 per cent only | off / off / off |

The fog ends where the last ring ends (`view_m` x 2^rings, as the world granted them: 2048 m on the
desktop, which asks for four rings, 512 m in a browser, which asks for three), or at 1.5 times
`view_m` with the far field off, so the haze stops where the drawn terrain stops. A world grants at
most four rings unless its server says otherwise (`--view-rings`). Storms and blizzards shorten the
view after that cap, and real fog in the air (the weather's visibility) still closes in.

The march is off everywhere because the rings measured cheaper on an integrated GPU; the numbers,
how to repeat them (`tools/dev/far_bench.sh`) and what is not yet measured are in
[far-bench-2026-11-28.md](../design/far-bench-2026-11-28.md).

## Other world and host flags

These exist and are not covered above (`bins/vox-server/src/flags.rs`, `main.rs`;
`bins/vox-host/src/main.rs`):

- **Caps:** `--max-players <n>` (default 100) and `--max-watchers <n>` (default 200) a world; a world takes up to `max_watchers + max_players`
  watchers, since a crossing being prepared watches its destination first (ADR 0004).
  Every pose goes to every player in the world today, so a world is unlikely to serve 100;
  see `knowledge/status/player-capacity-estimate.md`.
- **Snapshots:** every 300 s and on shutdown, into `<db>.snapshots/`, kept a week.
  `--snapshot-every <secs>`, `--snapshots <dir>`, `--no-snapshots`, `--oxen [path]` (or `VOX_OXEN`)
  to keep them as Oxen commits. With the world stopped: `--list-snapshots`,
  `--restore <id|latest>`, `--restore-at <unix time>`; a restore is itself a snapshot, so it can be
  undone. vox.fail runs `--no-snapshots`: there, Litestream's copy in R2 is the history.
- **Testing and tools:** `--trust-moves` (positions taken unchecked; test and automation worlds),
  `--props <folder>` (default `data/props`), `--blocks <file>`, `--link-base <url>` (where
  neighbouring worlds dial). `VOX_WEATHER_PRESTEP=<secs>` (default 120, held to 0 to 3600) is how long
  the air is run before anyone arrives; a test knob for shots of a weather already under way.
- **vox-host:** `--data <dir>` (default `.`); dungeon copies: `--instance-idle <minutes>` (5),
  `--instances-most <n>` (50), `--instance-players <n>` (8).
- **The far view:** a flag can also be written `--far-<key>=<value>`. Values are held in range:
  `march_steps` at most 256, `far_kbps` 16 to 8000, `far_mb` 1 to 256. The server offers
  `view_radius_m` 128 and 3 rings, with no flag.
- **The client:** `VOX_TOKEN` in place of `--token`, `--watch` (look on without playing),
  `--wear`.
- **Directory limits:** 500 friends, 20 groups or parties each, 32 editors a world.
