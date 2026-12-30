# Developing Vox

How to set up, build, test and change Vox. For what Vox is, see the [README](../README.md). The full
file-by-file layout and the conventions are in [AGENTS.md](../AGENTS.md).

## Set up

You need:

- **Rust**, through [rustup](https://rustup.rs). `rust-toolchain.toml` picks the version (1.100) and
  adds the browser target.
- **[Bun](https://bun.sh)** 1.4 for the website, the launcher's page and the Cloudflare Worker.
- **A GPU** with Vulkan, Metal or DirectX 12 to run the game.

On Linux, install the audio, input and window headers:

```bash
sudo apt install libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev   # Debian, Ubuntu
sudo pacman -S alsa-lib systemd-libs wayland libxkbcommon                     # Arch
```

## Run it locally

```bash
tools/dev/play-local.sh                                    # the worlds, then the game in Limbo
tools/dev/play-local.sh --name Sam --model models/dog.glb  # your name and character
```

This builds in release mode and starts one `vox-host` on port 7790 with Limbo, Home, Ember, Lumen, the
Moon, the town, the Dark Sea and orbit. Guests are let in and may edit. Worlds are saved in
`local-worlds/`. If the port is taken by a leftover host, run `pkill vox-host`.

There is no directory, so there are no accounts, parties or dungeons. To run the quest with an account,
use the acceptance rig, which needs a display:

```bash
tools/dev/m1_accept.sh tools/witness/m1.witness
```

One program at a time:

```bash
cargo run --release -p vox-server -- --listen 127.0.0.1:7780 --db limbo.db     # one world
cargo run --release -p vox-client -- --world ws://127.0.0.1:7780/ws --name Sam # the game
cargo run --release -p vox-directory -- --listen 127.0.0.1:7700                # accounts and pages
```

The flags of the servers are in [running worlds](vox/README.md).

## Build

```bash
cargo build --workspace          # every Rust crate
bun install                      # the web apps' dependencies
tools/dev/build_web.sh           # the browser game, into apps/site/public/pkg
(cd apps/site && bun run build)  # the website, into apps/site/dist
```

`build_web.sh` needs `wasm-bindgen-cli` at the version of the `wasm-bindgen` crate. The launcher
(`bins/vox-launcher`) is a Tauri app with its own Cargo workspace, so the commands above skip it.

## Test

```bash
cargo test --workspace                   # the Rust tests
cargo clippy --workspace                 # lints; do not add new warnings
bash tools/ci/file_budget.sh             # no source file over its line budget
tools/dev/check_links.sh                 # links in the README and the help pages
(cd apps/site && bun run typecheck && bun test)
```

CI runs these on every pull request, with the browser build check, a Windows client build and the visual
tests. The browser end-to-end tests (`tools/test/*_e2e.py`) are run by hand.

Checks with the real game, which need a display and a GPU:

| Script | What it checks |
| --- | --- |
| `tools/dev/witness.sh` | plays a script from `tools/witness/` against local worlds |
| `tools/dev/m1_accept.sh` | plays the Crypt quest as a signed-in player |
| `tools/dev/walk_gate.sh` | how closely the server's walk follows yours |
| `tools/dev/perf_bench.sh`, `topdown_bench.sh` | frame times |
| `tools/dev/loadtest.sh` | the cost of many players, with bots |

Profiling is in [dev/profiling.md](dev/profiling.md).

## Where things are

| Folder | What |
| --- | --- |
| `crates/vox-core` | The rules every part shares, with no engine: blocks, edits, movement, combat, quests, generated ground, the wire protocol |
| `crates/vox-world` | A world on screen (Bevy): drawing, sky, input, HUD, menus, prediction, voice, the editor's in-world side |
| `crates/vox-format` | World folders, chunks and snapshots on disk |
| `crates/vox-art`, `crates/vox-graph` | Props, plants and buildings made from recipes |
| `crates/vox-voice` | Voice coding, and the voice analysis behind Vox Stream |
| `crates/vox-link`, `vox-oauth`, `vox-dist`, `vox-settings`, `vox-support` | Links between servers, token checks, downloads, settings files, support bundles |
| `bins/vox-client` | The game |
| `bins/vox-server`, `bins/vox-host` | One world's server; many worlds in one program, with dungeon copies |
| `bins/vox-directory` | Accounts, characters, parties, the economy, tickets |
| `bins/vox-launcher`, `apps/launcher` | The desktop launcher and its page |
| `bins/vox-stream`, `bins/vox-relay` | Vox Stream, and its network relay |
| `bins/vox-mcp` | Lets your own AI read your Vox account |
| `bins/vox-pack`, `vox-props`, `vox-convert`, `vox-bots` | Tools: signed packs, props, level conversion, load tests |
| `apps/site`, `apps/edge` | The website and editor; vox.fail's Cloudflare Worker |
| `assets/`, `data/` | Models, sounds, shaders and materials; blocks, items, quests, characters and levels |
| `deploy/` | vox.fail, self-hosting and Steam |
| `tools/` | Asset builders, dev scripts, test drivers, CI and release tools |
| `docs/`, `knowledge/` | Documents for people; the knowledge base: notes with sources for people and agents, made with [akb](https://github.com/machineink/akb) (`tools/dev/knowledge.sh`) |

## Change something

1. Branch from `main`. Work is tracked in beads (`bd ready` shows what is open) and in
   [issues](https://github.com/machineink/vox/issues).
2. Keep the change small, with tests. New messages on the wire follow the protocol rules in
   `crates/vox-core/src/wire.rs`.
3. Run the tests above and open a pull request. Changes to sign-in, secrets, CI or releases are merged
   by the owner ([the rules](../AGENTS.md#merging-pull-requests)).

**Art and game data.** Files in the official pack (most of `assets/` and `data/`) are signed. A change to
them fails a test until the pack is built and signed again with `tools/assets/sign_official.sh`, which
needs the owner's key.

**Pictures.** `tools/dev/screenshots.sh` draws the pictures in `docs/screenshots/` with the real game. Run
it when the look changes, and look at the results before committing them.

## Release

A merged pull request that raises the version in `Cargo.toml` is the release: when CI passes on `main`,
the commit is tagged, vox.fail is deployed, and the desktop and server downloads are built. The checklist
is under [Releasing](../deploy/README.md#releasing).
