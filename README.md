# Vox

Vox is a shared world made of blocks that you join from a link. Make a block character, walk
through doorways between worlds, build with other people, and take on a quest together. The same
game runs on the desktop and in a browser tab.

**Play it at [vox.fail](https://vox.fail).**

![Lanternford, the walled city on the planet Home, seen from above](docs/screenshots/above.png)

The latest version is **0.10.1** ([release notes](docs/releases/0.10.1.md)). Vox is in alpha:
expect rough edges.

## What you can do

- **Build together.** 160 base blocks, a quarter of a metre each, with slabs, stairs, fences, doors
  and lamps. Levers and wire carry charge, water flows, fire spreads and snow settles.
- **Explore planets.** Home is a generated planet with mountains, rivers, forests, weather and
  wildlife. Ember, Lumen, the Moon, the Dark Sea and an orbital station are a doorway away.
- **Visit Lanternford.** Home's first place is a walled city a kilometre across: a square, a cathedral, a keep,
  an academy for newcomers, an inn, a harbour, sixteen shops and guild halls, and people to talk to and trade with.
- **Take a quest.** The Warden in Lantern Square sends you into a generated crypt. Fight its monsters and
  the Crypt Lord in real time, pick up loot, and come back to be paid.
- **Be someone.** 71 characters, from cats to dwarves, elves and giants, with outfits, hats and things to hold that any of them can wear.
- **Play with friends.** Nearby and party voice, friends, groups, raid parties and invite links.
- **Make your own worlds.** Edit a running world in the browser, script it in Luau, add content
  packs, and link worlds with doorways.

![The Planet Gate on the station, with Lanternford on its far side](docs/screenshots/gate.png)

![The pier over the Dark Sea](docs/screenshots/sea.png)

![A doorway among the floating islands on Ember](docs/screenshots/islands.png)

This repository also holds **Vox Stream**, a desktop app that moves a block character with your voice
for live streams ([manual](docs/avatar/manual.md)).

## Play

### In the browser

1. Open [vox.fail](https://vox.fail) in a browser with WebGPU (current Chrome, Edge, Safari or
   Firefox).
2. Sign in with Steam or Discord if they are offered, or make an account with a name and password.
3. Make your character and press **Play**.

### On the desktop

Download the Vox launcher for Windows, macOS or Linux from [vox.fail](https://vox.fail), sign in, and
press **Play**. It installs the game and keeps it up to date ([help](docs/help/launcher.md)).

### First steps

You start in Limbo, a white waiting place. Press Space after five seconds to go to Lanternford, on the planet Home.

| To | Press |
| --- | --- |
| Walk | W, A, S, D, or left click on the ground |
| Zoom, turn the view | Mouse wheel, Q and R |
| Change the view (above, first person, behind) | F5 |
| Place, remove a block (from above) | Right click, Shift + right click |
| Open the blocks, the journal, the menu | E, J, Esc |
| Fight, in the crypt (from above) | Z for combat mode, then left click and 1 to 6 |

Controllers work too. All the keys are in [Controls](docs/help/controls.md).

**The quest.** Talk to the Warden, who stands a few steps from you in Lantern Square, and ask for work.
Then follow the marker to the doorway east of the Station Gate. You can go alone or with a raid party, which you make on the
**Friends and raids** page of vox.fail.

More help: [getting started](docs/help/getting-started.md), [building](docs/help/building.md),
[worlds](docs/help/worlds.md), [FAQ](docs/help/faq.md),
[troubleshooting](docs/help/troubleshooting.md).

## Run it yourself

With Rust installed, this builds the game and runs the worlds on your machine:

```bash
git clone https://github.com/machineink/vox.git && cd vox
tools/dev/play-local.sh --name Sam
```

The first build takes several minutes. Linux needs a few system packages first
([development guide](docs/development.md#set-up)). Local play has no accounts, so the crypt is closed.

To host worlds for other people, see [running worlds](docs/vox/README.md) and
[deploying](deploy/README.md) (a container image, a Helm chart, systemd units, or Cloudflare).

## How it is made

| Part | Technology |
| --- | --- |
| Game, desktop and browser | Rust, [Bevy](https://bevy.org) 0.20, WebGPU; WebAssembly in the browser |
| World servers | Rust, Tokio and Axum; WebSockets with a compact binary protocol; SQLite |
| World scripts | Luau, sandboxed on the server |
| Accounts and economy | Rust and SQLite; signed tokens and single-use tickets between worlds |
| Website and editor | TypeScript, React 19, Mantine 9, Bun |
| Launcher | Tauri |
| Hosting of vox.fail | Cloudflare Workers, Containers and R2 |

The game and the servers share one set of rules (`crates/vox-core`). Your game predicts your moves and
edits at once, and the server has the last word on both. Each world runs on its own thread, starts when
someone arrives, and stops when it is empty.

## Develop

```bash
cargo build --workspace
cargo test --workspace
bun install && (cd apps/site && bun run build)
```

- [Development guide](docs/development.md): setup, commands, tests, where everything is, and how to
  send a change.
- [AGENTS.md](AGENTS.md): the full layout and the conventions, for people and AI agents.
- [Design documents](docs/design) and [decision records](docs/decisions/README.md): how the parts work,
  and why.
- [Release notes](docs/releases): every version.

## Known limits

- One quest and one fighting dungeon so far, and players cannot fight each other.
- vox.fail lets 24 players into a world at a time.
- Browser speed on phones and weak graphics chips has not been measured.

Found a bug or have an idea? Open an [issue](https://github.com/machineink/vox/issues). Report security
problems privately, as [SECURITY.md](SECURITY.md) says.
