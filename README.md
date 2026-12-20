# Vox

A shared world made of blocks that you walk into from a link. Sign in, make a block character,
and step into worlds you build together. The same game runs on the desktop and in a browser tab,
so the person you send the link to is standing next to you seconds later. It is live at
https://vox.fail.

This repository also holds **Vox Stream**, an app that turns your voice into a moving block
character for live streams. It uses the same characters and blocks, so a stream's audience can
follow the streamer into a world.

![Through the station's Planet Gate, the yard on the planet below](docs/screenshots/gate.png)

## Why Vox

Building together in a world of blocks is one of the largest audiences in games, and two closed
platforms own it: Roblox has reported 123 million daily users, and Microsoft has counted 155 million
monthly players of its best-known block game. Both ask for an install and an account before anyone can join. Vox goes after
the moment before that: someone shares a link, often during a live stream, and the viewer is in
the world in a browser tab, building next to the person who sent it. There is room for new block
worlds too: Hytale passed a million players in the first days of an unfinished early access.
([Sources](#sources).)

## What makes it different

**One game, desktop and browser.** The game is written in Rust with the Bevy engine and built
both as a desktop program and for the browser, from the same code. The rules of the world live in
one place that the game and the servers share. The browser version isn't a cut-down port: a link
opens the real game.

**Worlds joined by doorways.** A doorway shows the world on the other side. Walking through
hands you to that world's server with a ticket that works once. Raid parties get their own copy
of a dungeon, and big maps are made of generated tiles whose edges lead on to the next tile. You
can also step off the orbital station and fall all the way down onto the planet Home, with no
loading screen: the next world is prepared before you reach it.

![The pier's fires over the Dark Sea's swell](docs/screenshots/sea.png)

**Worlds that feel alive.** The server runs the weather (fog, rain, wind, and cumulus that
sunny ground builds into showers) and sends it to every player. The sea rolls in swells under a gale, and natural ground dips a few centimetres
here and there. Home is a whole generated planet: continents, mountain ranges with arches, caves,
rivers that wind to the sea and lakes, with fifteen kinds of land from meadow and jungle to desert, alpine snow, ice caps and deep ocean, each
with its own ground, plants, ground cover, wildlife, air and sounds. Its weather has seasons, storms, blizzards and
lightning, and you can see the next stretch of land, and the people on it, before you cross onto it. The stormy sea holds a steady 60
frames a second on a laptop's built-in graphics in the desktop game.

Trees have solid trunks, and their crowns and ground cover slow you. A fire block lights the wood
beside it, fire spreads through leaves and logs and burns trees down to charred trunks, and rain
puts it out. Burnt plants grow back in time. Snow settles on the ground, the leaves and the roofs, and
icicles hang under snowy roof edges. Water runs downhill, spreads and fills a ditch beside the sea. In a world
that turns damage on (the Dark Sea does), you have hearts: fire, hot blocks and long falls hurt, and death sends
you to Limbo.

![Home's generated land round the yard: meadow, oak and birch](docs/screenshots/home.png)

![A doorway among the floating islands](docs/screenshots/islands.png)

**Small blocks, long views.** A block is a quarter of a metre, so builds can have detail. Near
you the world is drawn block by block, out to 128 m on the desktop and 64 m in the browser.
Beyond that a simpler copy of the land carries on into the distance, drawn as rings of coarser
mesh (or, as an option that is off by default, ray-marched): out to 2 km on the desktop and 512 m
in the browser, through clear air that fades only at the far edge.

**Blocks with photo textures, and blocks that work.** There are 160 base blocks (plus hidden ones: sodden dirt and the eight levels of flowing water) in groups: natural, stone, wood, ores, sixteen colours of cloth, stucco and clay,
glass, and working blocks. Their looks come from 148 CC0 photo materials with their own normals,
roughness and glow, in texture arrays sized to the device: 512 px on the desktop, 256 in the
browser, 128 on mobile. Many blocks come as slabs, stairs, fences, walls, panes, carpets, doors
and trapdoors. Levers, buttons, pressure plates, doors and lamps work, and wire carries charge
between them on the server. Magma and water make obsidian or basalt, heat melts snow and ice, and wet blocks
put out fire. A pack of art and block data is a signed file that a world names and any host can
serve ([help: blocks and circuits](docs/help/blocks-and-circuits.md)).

**Worlds that act, and packs a world requires.** A world can run Luau scripts on its server:
a trigger watches a box, a prop, a channel or a timer and reacts, like the altar in the Crypt. A
world can also require content packs that add blocks, props and scripts, and the game fetches
what you lack before you join ([help: scripting](docs/help/scripting.md)). Editors write and
keep scripts, and place triggers, in the editor's Scripts panel.

**A launcher for the desktop games.** The Vox launcher installs, updates and starts Vox and Vox Stream,
signs you in through your browser, keeps installations (channel, start world, packs; graphics, controls
and voice are shared settings) and has a Friends page. On Steam it is the launch entry
([help: the launcher](docs/help/launcher.md)).

**Reports after a crash.** If the game stops, the launcher offers to save or send a support bundle. You
see what is in the bundle first, and nothing is sent unless you press Send. Or turn on **Send reports
automatically** in the launcher's Settings (Updates & storage): the launcher then sends the error and
performance report each time the game stops, without asking ([privacy: support bundles](docs/help/privacy.md)).

**The server decides, and costs nothing when empty.** The server puts every edit in order. Your
game shows your own edits at once using the same rules, and the server corrects a move that
isn't possible. Many worlds share one program: a world starts when its first visitor arrives and
stops when the last one leaves. Worlds check who you are without calling home, so they can run
anywhere.

**History you can go back through.** A world is saved in pieces 128 m across, grouped into
areas about 4 km across. A snapshot is taken every five minutes and shares everything that did
not change. The last week is kept, so a world can be rolled back to any moment in it. A build has
an owner, with separate rights to use it, copy it and change it.

![A character at home in the yard](docs/screenshots/yard.png)

**An editor in the browser.** At vox.fail/edit you change a running world in place: add
doorways and props, paint the kind of land, set where people arrive, and undo. The editor has its
own camera (orbit, pan, zoom, a top-down plan view) and a layer slice to see inside buildings, and
builds with boxes: fill, hollow, walls, replace or clear up to 16 m a side in one step, or paint
with 1 to 4 m brushes. The server checks every change, and what you may do depends on whether you
own a plot or the whole world.

**Voice where you stand.** Talk to whoever is nearby (voices fade with distance and come from
where the speaker is) or to your raid party anywhere. The world's server passes voices on, at
about 76 kbit/s each. Only real voices: no made-up voices and no voice changers.

![The planet Home from just below the orbital station, 250 km up](docs/screenshots/orbit.png)

![Falling from the station, 2 km above Home's coast](docs/screenshots/fall.png)

**Vox Stream, for streams.** A desktop app that moves a block character from your microphone
(lip sync, laughter and singing, reactions), takes Twitch chat and recorded questions from
viewers, and shows in OBS. The characters are the same ones that walk in Vox worlds.

<img src="testdata/visual/ref/studio_dog.png" alt="A Vox Stream character in the studio" width="320">

The pictures are made by the game itself: `tools/dev/screenshots.sh` starts each world (the
planet, Limbo and the station together on one `vox-host`, the way vox.fail runs them) and has the
real game draw it from a set view into `docs/screenshots/`. Run it when
the look of the game changes and commit the pictures with that change. (The Vox Stream picture
is a visual-test reference, refreshed with `tools/test/visual_test.py --update`.)

## Where it stands

The latest version is 0.8.6 ([release notes](docs/releases/0.8.6.md)), a patch: outfits any character can wear, cut to their body, the cats as coats, one Character page on vox.fail with your inventory and bag, and trade with villagers; 0.8.5 ([release notes](docs/releases/0.8.5.md)), a patch that puts the vox MCP server in production so your own AI can read and delete your support reports, and adds NPC travellers and companion orders; 0.8.4 ([release notes](docs/releases/0.8.4.md)), a patch: a Steam Deck window at its panel's size, reports sent only from the launcher with your account, and a Diagnostics page; 0.8.3 ([release notes](docs/releases/0.8.3.md)), a patch that puts the machine and its memory in a report's journal and adds a one-line step to the F3 overlay; 0.8.2 ([release notes](docs/releases/0.8.2.md)), a patch that adds a performance journal to captures and reports; 0.8.1 ([release notes](docs/releases/0.8.1.md)), a patch: trips to a planet from the Worlds menu, building under your feet, a lighter Steam Deck and automatic performance capture; 0.8.0 ([release notes](docs/releases/0.8.0.md)): seamless crossings (neighbour tiles warmed ahead, the prepared connection kept, resume after a drop, shards off by default), new navy and amber menus with travel to a planet from Worlds, marched clouds with storms and lightning, a gamepad build mode and pluggable world generators, with protocol 20; 0.7.1 ([release notes](docs/releases/0.7.1.md)): the station in Home's sky and built out, sky glyphs, a minimap and pixel hearts, and taming the yard's animals; 0.7.0 ([release notes](docs/releases/0.7.0.md)): three scenes become planets (Ember, Lumen and the Moon), waypoint shrines across Home, the first animals, blueprints and drag-building, and block size per world with protocol 19; 0.6.1 ([release notes](docs/releases/0.6.1.md)) is a deploy-fix patch for 0.6.0; [0.6.0 release notes](docs/releases/0.6.0.md): clear air and a 2 km view on the desktop, steadier ground when falling from orbit, cumulus and showers in the weather, a new F3 performance overlay, vox.directory's workspaces, passkeys, listings, releases, sessions, invite links and review queue, and releases that tag themselves; 0.5.7 ([release notes](docs/releases/0.5.7.md)) is buildings across the planet (farmsteads, cabins and ruins) and a taller yard door; 0.5.6 ([release notes](docs/releases/0.5.6.md)) is movement that feels right (faster, with grip, a walk and run at your pace, one clock from orbit down); 0.5.5 ([release notes](docs/releases/0.5.5.md)) is loading work (the view leads a flight, an edit's shadow at once, trees that fade, an F3 overlay, server stats); 0.5.4 ([release notes](docs/releases/0.5.4.md)) is a structural release (the world server split into modules, logs through tracing, CI file and lint rules); 0.5.3 ([release notes](docs/releases/0.5.3.md)) ends the "say hello first" loop after portal trips and respawns and puts a performance record in support reports; 0.5.2 ([release notes](docs/releases/0.5.2.md)) fixes joining the planet on a slow connection; 0.5.1 ([release notes](docs/releases/0.5.1.md)), which brings 0.5.0's way down from orbit and yard spawn to vox.fail; 0.5.0 ([release notes](docs/releases/0.5.0.md)) is the feature release; 0.4.1 ([release notes](docs/releases/0.4.1.md)), 0.4.2 ([release notes](docs/releases/0.4.2.md)) and 0.4.3 ([release notes](docs/releases/0.4.3.md)) fix 0.4.0's first days on vox.fail; 0.4.0 ([release notes](docs/releases/0.4.0.md)) brought the photo-textured
blocks with circuits, the planet Home and Limbo, the launcher, scripting, content packs and support bundles. Earlier:
[0.3.0](docs/releases/0.3.0.md), [0.2.1](docs/releases/0.2.1.md) and [0.2.0](docs/releases/0.2.0.md); each lists what changes for
players, server runners and developers. Tagging a version builds the desktop game for Windows and Linux and deploys vox.fail.

![Limbo, the white place where you wait before you spawn](docs/screenshots/limbo.png)

**What you can do today.** Visit Limbo, where you wait before you spawn; the yard, the first place on the planet Home;
the floating islands on the planet Ember; the Void's circle on the planet Lumen; the Moon; the Dark Sea; and the station in orbit, the Hub. The Crypt, a dungeon for
raid parties, is entered from its gate on the planet near the yard. If you host worlds yourself you can also
run large generated maps. Build with others, claim a
plot, open doorways to other worlds, add friends, form groups and raid parties, and talk by
voice. Sign in with Steam, Discord, or a name and password. Playing earns Authority, which pays
for plots and doorways.

**What isn't there yet.**

- **Goals.** Vox is a place to build, not yet a game with something to win or lose. There is no
  health, nothing to collect and nothing that fights back, and the one dungeon is a short walk.
- **Things you can use.** Doors, gates, levers, buttons, pressure plates and lamps work. A prop
  can be used only where a world's script watches it; seats and signs are designed, not built.
- **Copy and paste.** The editor fills, hollows and replaces boxes; copying, pasting, turning and
  mirroring a box are planned.
- **Crowds.** A world should be comfortable with a few dozen players at once. That is an
  estimate from the code; nobody has tested it with a real crowd.
- **Browser tests in CI.** Every pull request runs the tests, the browser build check and the
  site's checks; the browser end-to-end tests (`tools/test/*_e2e.py`) are still run by hand.

Known bugs are in [GitHub Issues](https://github.com/machineink/vox/issues).

## Quick start: walk around in Vox

```bash
tools/dev/play-local.sh                                    # five local worlds, then the game in Limbo
tools/dev/play-local.sh --name Sam --model models/dog.glb  # your name and character
```

That builds in release mode (the first build compiles Bevy and takes several minutes), starts
Limbo, the yard, the islands, the Dark Sea and orbit on your machine with guests allowed, and
opens the game in Limbo. In Limbo you wait before you spawn: after 5 seconds press Jump, or wait
a minute. Click to look round, WASD to walk, left click breaks, right click
places, 1 to 9 or the mouse wheel for the quick blocks, E for every block, hold B for emotes, Esc for the menu (its Worlds screen travels to a planet). A
controller works too, with its own button hints. Walk into a doorway to cross to another world.
If a port is taken by a leftover server, `pkill vox-server`.

## What's here

| Folder | What |
| --- | --- |
| `crates/vox-core` | The rules every part shares, with no game engine: blocks and chunks, edits, raycasts, walking, levels, the messages between game and server, sign-in tokens, weather, block shapes, circuits, reactions between blocks, signed packs, script triggers, generated ground and its kinds of land, the far view's data |
| `crates/vox-world` | A world on screen (Bevy): drawing blocks near and far (photo materials), sky, doorways, signed packs, the link to the server, input, the on-screen display, menus, voice, the editor's in-world side |
| `crates/vox-format` | How a world is saved: compressed pieces named by their contents, grouped into areas; snapshots kept a week, in a folder or in Oxen |
| `crates/vox-art`, `crates/vox-graph` | Building things from recipes with no game engine: props, plants and structures; a world laid out as a graph of parts that expand into blocks |
| `crates/vox-voice` | Voice chat's sound coding and packets; Vox Stream's voice analysis (lip sync, laughter, singing) |
| `crates/vox-link` | A connection between servers that reconnects by itself |
| `bins/vox-client` | The game, on the desktop and (as WebAssembly) in the browser |
| `bins/vox-server` | One world's server |
| `bins/vox-host` | Many worlds in one program, started when needed; raid parties' dungeon copies; generated map tiles |
| `bins/vox-directory` | Accounts, characters, the economy, and what the web pages ask for |
| `bins/vox-relay` | Passes network shows along for Vox Stream |
| `bins/vox-props` | Builds the accepted props from their recipes |
| `bins/vox-launcher`, `apps/launcher` | The desktop launcher (Tauri; its own Cargo workspace) and its page: installs and updates Vox and Vox Stream, signs in, keeps installations, shows friends |
| `crates/vox-dist`, `crates/vox-settings` | The launcher's downloads and installs, with no game engine; the player's settings files |
| `crates/vox-support` | Support bundles: the crash record, the scrubber and the capped zip, with no game engine |
| `bins/vox-pack` | Builds, signs and checks signed packs; prints the upload commands (it never uploads) |
| `bins/vox-stream` | Vox Stream, the streaming app |
| `apps/site` | The vox.fail pages (React, Mantine, Bun), including the editor |
| `apps/edge` | vox.fail's front door on Cloudflare: serves the pages and wakes the servers when someone needs them |
| `assets/`, `data/` | Models, props, sets, sounds, fonts, shaders, block materials; blocks, shapes, working blocks, circuits, reactions, signed packs, characters, wardrobe, kinds of land, plants, levels |
| `tools/assets`, `tools/dev`, `tools/test`, `tools/review` | Asset builders; dev scripts (local play, the browser build, this page's pictures); test drivers; avatar review |
| `deploy/` | vox.fail on Cloudflare; files for hosting it yourself (systemd, a container image, a Helm chart); the desktop game on Steam (`deploy/steam`) |
| `docs/` | `help/` (player help), `vox/` (playing and running worlds), `avatar/` (Vox Stream's manual), `design/` (design documents), `decisions/` (decision records), `screenshots/` (the pictures above) |

## Building

```bash
cargo build --workspace          # every Rust crate (a bare `cargo build` does too)
cargo test --workspace
bun install                      # the web apps' dependencies
(cd apps/site && bun run build)  # the pages, into apps/site/dist
tools/dev/build_web.sh           # the browser game, into apps/site/public/pkg
tools/dev/screenshots.sh         # this page's pictures, into docs/screenshots
```

On Linux, install the audio, input and Wayland headers first:
`sudo apt install libasound2-dev libudev-dev libwayland-dev` (Debian and Ubuntu) or
`sudo pacman -S alsa-lib systemd-libs wayland` (Arch).

## How we track work

Bugs, requests and questions go in
[GitHub Issues](https://github.com/machineink/vox/issues). How tasks are split up for
contributors and AI agents, and where the project's long-term notes are kept, is in
[AGENTS.md](AGENTS.md).

## Read next

- [docs/help](docs/help/README.md): player help: getting started, controls, building, the
  editor, worlds, voice, accounts, troubleshooting, FAQ. Also on the site at /help.
- [docs/vox](docs/vox/README.md): running worlds, the directory, signing in, Authority, plots,
  doorways, raids.
- [docs/avatar/manual.md](docs/avatar/manual.md): Vox Stream, the streaming app.
- [deploy/README.md](deploy/README.md): how vox.fail is deployed.
- [docs/design](docs/design): the larger plans: big worlds, how worlds are saved, worlds joined
  by doorways, the far view, kinds of land, props, the editor, controls, hosting.
- [docs/decisions](docs/decisions/README.md): decisions that are hard to undo, and why they were
  made.
- [docs/releases](docs/releases): release notes, latest [0.6.1](docs/releases/0.6.1.md), then [0.6.0](docs/releases/0.6.0.md), then [0.5.7](docs/releases/0.5.7.md), [0.5.6](docs/releases/0.5.6.md), [0.5.5](docs/releases/0.5.5.md), [0.5.4](docs/releases/0.5.4.md), [0.5.3](docs/releases/0.5.3.md), [0.5.2](docs/releases/0.5.2.md), [0.5.1](docs/releases/0.5.1.md), [0.5.0](docs/releases/0.5.0.md), [0.4.3](docs/releases/0.4.3.md), [0.4.2](docs/releases/0.4.2.md), [0.4.1](docs/releases/0.4.1.md), [0.4.0](docs/releases/0.4.0.md), [0.3.0](docs/releases/0.3.0.md), [0.2.1](docs/releases/0.2.1.md) and [0.2.0](docs/releases/0.2.0.md).
- [AGENTS.md](AGENTS.md): for contributors and AI agents: layout, commands, conventions.

## Sources

Market figures come from third parties and vary by method.

- Roblox's users and bookings: [Nasdaq, earnings call highlights](https://www.nasdaq.com/articles/roblox-q2-earnings-call-highlights).
- The 155 million monthly players of Microsoft's block game, as counted by Microsoft: DemandSage's statistics page for that game (demandsage.com).
- Hytale's early access: [Notebookcheck, over a million players](https://www.notebookcheck.net/Hytale-s-Early-Access-surges-past-1-Million-players-as-19-99-sandbox-RPG-returns-from-the-brink.1206095.0.html); [Massively Overpowered, the early access launch](https://massivelyop.com/2026/01/13/hytale-has-officially-opened-its-early-access-to-hungry-pixel-mmo-players-today/).
