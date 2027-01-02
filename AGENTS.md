# AGENTS.md

Orientation for anyone (human or AI agent) working in this repository. Read this first; the
[README](README.md) says what Vox is and how to play it; [docs/development.md](docs/development.md) is the short guide to building it.

## Read this first (30 seconds)

1. **Find your work:** writers: your task message is your bead. Leads: `bd ready` lists unblocked
   beads; `bd show <id>` gives one bead's files and acceptance check. Do that bead and nothing
   else. No bead and no task message: ask. Writers never claim or close beads; the lead closes
   a bead after its review passes.
2. **Know your role:** haiku writes (code and prose, one bead, under 100k tokens of context);
   sonnet reviews. See [Models and subagents](#models-and-subagents).
3. **Stay in your files.** Touch only the files the bead names. Need another? Stop and ask.
4. **Never invent facts.** Key bindings, ports, flags and numbers come from code or data you
   read, not from memory.
5. **Prove it:** run the bead's acceptance command, report the real result.
6. **Hard stops:** (the full list is the "Hard constraints" bullet under "Task tracking and agent memory") no secrets, `*.db` or `directory.key*` in git; no edits to generated assets
   (`assets/models`, `apps/site/public/pkg`, `apps/site/dist`); no commits or pushes unless asked;
   do not read `knowledge/` with file tools (use the `akb` tools, see the end of this file).
7. **Merging:** you may merge your own pull request once its checks are green, except the kinds
   listed under [Merging pull requests](#merging-pull-requests); those wait for the owner.

Quick commands: `cargo check --workspace` (types), `cargo test --workspace` (tests),
`cd apps/site && bun run build` (pages), `tools/dev/check_links.sh` (markdown links), `bd ready` / `bd close <id> --reason "..."` (work).

## What this is

Two products share one Cargo workspace:

1. **Vox Stream** (`vox_stream`, in `bins/vox-stream/`): a Bevy 0.20 desktop app that
   drives block-style characters from a microphone, for streaming through OBS. Lip sync,
   reactions, a local HTTP control page, viewer questions, Twitch chat, optional
   Windows-only webcam output.
2. **Vox** (every other crate): a shared voxel build space. You sign in on a web page, make a
   character, and walk into worlds (Limbo, where you wait to spawn, then Lanternford, the walled city on the planet Home, the islands, the dark sea, orbit) that you can build in
   together. It runs on the desktop (`vox-client`) and in the browser (the same client built
   for WebAssembly). Live at https://vox.fail.

## Layout

| Path | Crate | Role |
| --- | --- | --- |
| `crates/vox-core/` | `vox-core` | Engine-free rules shared by everyone: blocks and chunks (`world`), voxel raycast (`ray`), walking physics (`body`), level files (`level`), the wire protocol (`wire`), sign-in tokens (`auth`: player tokens and tickets, and the witness's own `w1.`/`wt1.` ones), client-side prediction (`predict`), weather simulation (`weather`), who may use, copy and edit a structure (`entitle`), doorways (`portal`), crossings between worlds (`travel`, ADR 0004), world entities and who may change them (`entity`, `edit`), move checks (`moves`), triggers (`trigger`: the component, level and pack trigger JSON, the action checks), the reaction table's rows and checks (`reaction`, read from `data/reactions.json`), block shapes (`shape`, read from `data/shapes.json`), the circuit solver (`circuit`, `data/circuits.json`), signed packs: manifests, signing, trust and checks (`signed_pack`), content packs' block ids (`pack`), neighbour links' handshake (`neighbour`, ADR 0005), the addresses never fetched from (`netguard`: the SSRF guard shared by pack and metadata-document fetching), ground relief (`relief`), the planet's generator and weather (`planet`: the map, plates, erosion and rivers, climate, the ground at a block, chunks, places, the 0.5.0 features (landforms, arches, caves with carved ceilings, meandering rivers and lakes, `water_at`, and the legacy mask in `planet::features` that keeps older tiles' ground), and `planet::sky` the planet weather as a function behind `PlanetWeather`; ADR 0008), the quarter-metre conversion (`rescale`), pluggable world generators (`generator`: the `Generator` trait, base/structure/dress `Layers`, `Footprints`, the registry; the planet's pipeline is its layers in `planet::layers`), per-block state (`state`: char, snow, burning, wet, a plant's char), icicles' rule (`icicle`), grown plant shapes (`plants`), a box swept through the blocks (`sweep`), water's flow rules (`flow`: one integer pass over the awake cells), health and damage rules (`health`: half-hearts, falls, heat, breath), the ambient animals' places and gaits (`wildlife`), an atlas's generated ground (`terrain`: integer noise over map-wide coordinates, so tiles agree at their edges) and its biomes (`biome`: the table from `data/biomes.json`, the biome map, plant placement). **No Bevy here.** The far field: `octree` (256 m tiles of 0.5 m cells to 256 m, canonical encode/decode), `tree64` (the GPU's 64-tree and its CPU twin `cast_view`), indirect-light probes (`probes`: camera-centred cascades and their atlas slots, octahedral maps, the per-frame scheduler, and the CPU reference trace through the 64-tree; ADR 0021), value noise (`noise`: the lattice hash and smooth noise the weather and the fog share); the walk step client and server share (`movement`, `walk_shape`), position history for rewind (`history`), combat's rules (`combat`: abilities and kits from `data/abilities.json`, hit tests, projectiles), items, bags, gear and loot (`item`, `inventory`, `gear`, `loot`), quests (`quest`) and dialogue's quest and item conditions (`dialogue`), generated dungeons and their encounter plans (`generator::dungeon`, `generator::encounter`), and the fight, item and quest messages (`wire/`) |
| `crates/vox-world/` | `vox-world` | A world on screen, shared by the app and the client: block meshing and materials (`blocks`), server link, chunks, controls, camera (`client`), input actions, bindings, controller brands and button hints (`input/`), the pixel HUD (`hud`), the block and emote wheels (`wheel`, `emote`), menus with controller navigation (`menu`), sky and fog (`outdoors`), portals (`portals`), the biome round the camera (`biomes`) and the plants it grows (`plants`), photo materials: the texture arrays and the material index (`materials`), fetching and choosing signed pack files (`signed_packs`), the UI faces taken from packs (`ui_fonts`), Material Symbols icons by codepoint (`icons`), the sound of working blocks (`works_sound`), avatar pose streaming (`pose`, `proto`), file access that also works in the browser (`files`), ambience (`ambience`), world entities on screen (`entities`), water and lava (`fluid`; water's look, with depth colour, foam and flow, is `assets/shaders/water.wesl` and `detail`'s water profile), fire on burning blocks (`fire_draw`), ground cover drawn from a biome's list (`cover`), the ambient animals (`wildlife`), witnesses drawn as faint ghosts (`ghost`), icicles under snowy roofs (`icicles`), props (`props`), voice chat (`voice/`, with the microphone and speaker streams in `voice::cpal_io`), where a hat or held item sits on a character (`wardrobe`), one animation-graph builder (`clips`), the bevel pass for voxel models (`bevel`), the Vox folder and the log's shared sink (`appdir`), `files::find_root` (the folder holding `assets/`), `client::ws_scheme` (world URLs), the editor's in-world side: picking, ghosts, handles, undo and the page bridge (`editor/`). Far field on screen: `client::far` (tile store), `client::rings` and `client::far_rings` (mesh rings), `far_tree` and `far_march` (the ray-march pass, `assets/shaders/far_march.wgsl`), `detail` (device profiles, the `--far-*` tunables and `auto_level`, the step down of auto quality); the walk's fixed step and prediction (`client::predict_move`), combat mode (`combat`), its ability bar and target frame (`combat_hud`), damage numbers and shots (`combat_fx`), telegraphs on the ground (`telegraph`), the bag (`items`), drops on the ground (`drops`), what you carry down the screen's edge (`hud_strip`), talk panels (`talk`), the quest tracker and journal (`journal`) and the minimap (`minimap`) |
| `crates/vox-format/` | `vox-format` | The world format: zones (16 × 16 chunk columns, 128 m) as checked, zstd-compressed blobs named by their BLAKE3 hash (`zone`), regions (32 × 32 zones, 4 km) as hashed lists of their zones' hashes (`region`), a blob store and snapshots (manifests of region hashes, shared blobs, kept a week; `store`), in a folder or an Oxen repository with a commit per snapshot and history older than the week squashed (`oxen`, runs the `oxen` command line), props as one blob (`prop`), world folders (`level`: `world.ron` and zone blobs, read as untrusted input; native only), script blobs (`script`: Luau source named by hash). Decodes in wasm too (`ruzstd`); encoding is native. |
| `crates/vox-link/` | `vox-link` | A WebSocket kept open on its own thread, reconnecting with backoff; a `Dial` says where and how (world servers, the relay, and world-to-world neighbour links in `vox-server`). Desktop only. |
| `crates/vox-art/` | `vox-art` | Voxels in the project's style with no engine: scales, a sparse grid, the palette, a seeded RNG (`rng`), prop definitions and their checks (`prop`, `check`), the MagicaVoxel reader and palette import (`vox`, `import`), recipes (typed building operations, `recipe`), a GPU-free contact-sheet render (`render`), and world-scale builds as named block cells (`export`). Deterministic and wasm-safe. |
| `crates/vox-graph/` | `vox-graph` | The world graph: nodes (kind, detail, footprint, recipe, seed), links, constraints, and `expand` (a node to blocks through `vox-art`, at most 32,768); `entity` turns a world's node entity and palette into those, for the server's Build and the editor's preview alike. Wasm-safe. |
| `crates/vox-voice/` | `vox-voice` | Voice for world voice chat and Vox Stream, pure Rust with no engine and no dependencies, in eleven modules. The chat's codec: IMA ADPCM (`adpcm`), a linear resampler (`resample`), a jitter buffer (`jitter`), 20 ms packets behind a silence gate (`packet`), and the microphone's way to the wire, mono to 16 kHz to packets (`uplink`). The avatar's analysis: lip sync (`lipsync`), pitch and formants (`voice`), laugh and sing detection (`detect`), WAV files (`wav`, one hardened reader). Shared helpers: sample maths (`pcm`) and test signals (`synth`). Shared by `vox-world`, `vox-server` (tests) and `vox_stream`; its analysis tests run on real recordings in `testdata/real`; wasm-safe. |
| `crates/vox-dist/` | `vox-dist` | The launcher's downloads, no engine: the signed index and per-platform manifests (`index`, `manifest`), path rules (`path`), the object store and atomic install with rollback (`store`, `install`), pack.json checks (`pack`), and the `vox-dist` CLI CI uses (keygen, sign, verify, index). A product's index has its own base path (`/dl/` for Vox, `/dl/stream/` for Vox Stream, protocol 0). docs/design/launcher.md, docs/design/launcher-v2.md. |
| `crates/vox-settings/` | `vox-settings` | The player's settings files, no engine: `settings.toml` (graphics defaults under the flags, and the desktop client's `[display]`: window mode, frame limit, brightness; tables it does not know are kept on a rewrite), and the `controls.json` and `voice.json` formats, read leniently and written atomically. Used by `vox-world`, `vox-client` and the launcher; wasm-safe. |
| `crates/vox-support/` | `vox-support` | Support bundles, no engine: the manifest, crash record and run marker (`manifest`, `crash`), the scrubber that takes home folders, tokens and addresses out (`scrub`), the servers' crash records (`server`), and the capped zip builder and checked reader (`bundle`); `bundle` and `server` are native only. Used by `vox-client`, `vox-server`, `vox-host`, `vox-directory` and the launcher; the record and scrubber also build for wasm. docs/design/support-bundles.md. |
| `crates/vox-oauth/` | `vox-oauth` | Checks vox.directory's OAuth access tokens for the APIs they are for (ADR 0015): the JWKS (`Jwks`), the RFC 9068 JWT's header, Ed25519 signature, issuer, audience, expiry and scope (`Checker`), and `bearer` for the `Authorization` header. No engine, no I/O, no clock; wasm-safe. Depends on nothing of ours. |
| `bins/vox-client/` | `vox-client` | The player client: a thin Bevy app (`lib.rs`) around `vox-world`. Builds natively and to wasm32. Also the FPS counter, the portal sweep, watch mode (the front page's live view), measurement mode (`measure`, `VOX_FRAME_LOG`), and the studio intro (`intro`: Ink drop over the world at a desktop start, `--no-intro` to leave it out; the intro lab's harness and its shader effects, `intro::fx`; docs/design/studio-intro.md); the panic hook with crash records, the Send a report screen's work and `--support-bundle <out.zip>` (`applog`); the flags `--quality low|medium|high|auto`, `--bevel on|off` and `--camera first|behind|diablo`; and witness mode (`witness`, `witness_login`: `--witness`, `--witness-login <name>`, `--script <file>`, `--out <dir>`; docs/design/witness.md). `--kit <id>` picks a combat kit, and `--play-login <name>` runs a `--script` signed in as a player. |
| `bins/vox-server/` | `vox-server` | One world: a single thread owns the blocks, players and edit order (`world.rs` runs it; its parts are in `world/*.rs`, its tests in `world/tests/`; docs/design/modularization.md); WebSocket on `/ws` for players and watchers; SQLite persistence, with `vox-format` snapshots beside it (`<db>.snapshots/`) and restore (`snapshot`); relays voice (nearby and raid party, decided by the server). `far.rs` keeps far tiles and sends them with the chunks (`ToClient::FarTile`). Also: connections (`connection`), doorway states (`doors`), world entities (`entities`), streaming by view (`interest`), links to neighbouring worlds on `/link` (`neighbours`), the players across a planet tile's edge (`ghosts`), the edit rectangles a neighbour wants (`wants`), the edge air (`air`), props (`props`), the quarter-metre conversion (`rescale`); fire's rules and the scheduler's tick (`sim`), Luau triggers: the VM (`scripting`), the host API (`script_host`), the event index (`triggers`) and pack scripts (`packs`; docs/design/scripting.md); the reaction table run on an awake set after the circuits (`reactions`), working blocks (`works`), snow on tops (`snow`), wetness on tops (`wet`), burnt plants and scorched ground growing back (`decay`, `--decay off|on`), flowing water (`water`, `--water off|on`, `--water-cap`, `--water-changes`), health and damage in worlds whose settings say `"damage": true`, a box copied and pasted from a clipboard held per connection (`ToServer::Copy`, `Paste`), witnesses (`--witnesses`, `--no-witness`, `--max-witnesses`, `--witness-triggers`); which grown plants stand in a zone (`flora`); planet tiles (ADR 0008): ground generated on every open with places laid over it and only edits stored, neighbours' ground streamed past the bounds (borrowed chunks, far tiles built off the world thread), edits in the 32 m border margin over the neighbour link, the planet's weather forcing, lightning, catch-up on waking; Prepare by time and the way down from orbit (ADR 0004) The signed packs' folder and fetching (`signed_packs`: `--signed-packs <folder>`, default `<db>.signed-packs`; files it lacks are fetched over `https` only, with the address rules and redirects checked again; `--signed-packs-allow-loopback` for local play; `--signed-packs-official-key <hex>`); the server's panic record and `--support-bundle <out.zip>`; editors' script uploads (`PutScript`); promote (a watcher becomes a player on `ToServer::Promote`), the warm ring (`check_warm`), resume tokens (`resume`). Also in M1: the settings (`config`), the 25 Hz fast tick and world clock (`world/fast.rs`, `--fast-hz` 10 to 60), the server's walk (`world/walk.rs`, `--authoritative-moves off|on`, on by default, and `--shadow-walk off|on`, off by default), poses by interest (`world/replicate.rs`), the tick governor (`world/governor.rs`), combat (`agents/combat.rs`, `world/combat.rs`), bags, drops and loot (`inventory`, `drops`, `loot`), quests (`quests`), a generated dungeon's encounters (`world/encounters.rs`) and lone players at dungeon doorways (`--solo-dungeons`). |
| `bins/vox-host/` | `vox-host` | Many worlds in one process on one port, each a `vox-server` world routed by path (`/w/<id>/ws`, plus an alias such as its old port); `GET /` lists them. With `--idle-stop <minutes>` worlds start on their first connection and stop when unused (`--keep <id>` always runs). With `--instances` it makes raid parties' copies of dungeons (`data/levels/dungeons/*.json`) when the directory asks (`POST /api/host/instance`, world secret), thrown away when empty or done; with `--releases <folder>` it pins a world's snapshot for a release (`POST /api/host/release`) and starts sessions from it (`release.rs`, vox.directory C4). With `--atlas <name>=<w>x<h>[@seed]`, any tile `atlas-<name>-<i>-<j>` of a big map is a world, made (ground generated) on its first visit. Takes the same world flags (`vox_server::flags`). A `--world` whose folder has a planet generator (`data/worlds/home`) is a planet: tiles `atlas-<id>-<i>-<j>`, its id and port lead to the landing tile, the tiles made are listed in `<data>/atlas-<id>.db` (`--list-tiles`); one far-tile cache shared by a planet's tiles (`vox_server::far::FarCache`, 256 MB); `--support-bundle <out.zip>` and `GET /api/host/support-bundle` (`VOX_WORLD_SECRET`); warm leases (`warm.rs`: `POST /w/<id>/warm` starts a tile and leases it, `--warm-max <n>` caps the running tiles with no players, default 3); shards (`shard.rs`: `--shard <n> --shards <N>`, `--shard-region <R>` default 16, so a host holds only its shard's tiles, and `--shard-warm <base>` for a warm of another shard's tile). Its worlds share one bag database, `<data>/bags.db`. |
| `bins/vox-directory/` | `vox-directory` | Accounts (Steam, Discord, name and password), characters, authority and world currencies, plots, portals, raids, friends and groups, structures owned by workspaces and their entitlements (`structures`), token signing, the signed pack publisher list at `/api/signed-packs/publishers` (`--publishers <file>`), the site's Report / Suggest form filed as GitHub issues (`reports`, `VOX_GITHUB_TOKEN`), the support upload's admit (tying a signed-in sender's bundle to the account, with per-account caps), moderator checks and one-use grants for the owner's AI (`support`: `/api/support/admit`, `/may-read` and `/grant`, inside the container only); witnesses (`witness`: `--witness <name>`, `--witness-tile <id>`, `POST /api/witness/token`; `wt1.` tickets); URNs for accounts, crews, structures, packs and worlds and the `/urn/<urn>` responder (`urn`, ADR 0010); workspaces with composable roles and `may()` (`workspaces`, ADR 0012); passkeys (`passkeys`, ADR 0011, B3: webauthn-rs, off unless `--passkey-rp <host>` or `VOX_PASSKEY_RP`; sign-in with no name); verified email (`email`, ADR 0011, B2: `--mail-cloudflare` with `VOX_MAIL_FROM`, Cloudflare Email Service, or `--mail-webhook`; `VOX_MAIL_TOKEN`; `--mail-log`); name tags and the rename ladder (`names`, ADR 0011, B4); who may make an account (`gate`: the age gate, B6, `data/consent_ages.json`); alpha codes (`alpha`, B7: gate sign-up while the `alpha_gate` setting is on); site roles, settings and the audit log (`site`, B8: `--site-admin <name>`, `/admin`); entitlements as plumbing (`entitlements`, ADR 0013, C1: free while the `free_content` setting is on, admin grants and revokes); listings and their ratings (`listings`, ADR 0012 and 0014, C2: visibility, a questionnaire's rating, the viewer's age, 18+ locked); releases (`releases`, C3: numbered, frozen once submitted, rated at least as a world's packs, held for moderators while `hold_releases` is on); sessions of released worlds (`sessions`, C4: a release pinned to a world's snapshot on the host, launched as a private copy, joined with a ticket by the launcher, friends, crew or whom they invite); invite links (`invites`, C5: to a workspace, a crew or a session, hashed tokens with uses and an expiry, an alpha code carried in one, a session's taking you straight in); the content review agent's queue (`reviews`, C6: the `review_agent` site role files findings and routes releases; moderators decide with reasons at `/review`, kept as checklist cases); the OAuth 2.1 authorization server (`oauth`, ADR 0015: `--oauth-clients <file>`, `--oauth-resource <url>`, `--oauth-keys <file>`, or `VOX_OAUTH_CLIENTS`, `VOX_OAUTH_RESOURCES`, `VOX_OAUTH_KEYS`; third-party apps by metadata document with consent, `cimd`, off unless `--oauth-cimd-scope` or `VOX_OAUTH_CIMD_SCOPES`; token introspection for listed APIs, `oauth/introspect.rs`, `--oauth-introspect <file>` or `VOX_OAUTH_INTROSPECT`, and the same APIs' reads for a person, `oauth/reads.rs`: `POST /api/oauth/reads/{me,workspaces,listings}` with the API's secret and the person's token, which the vox MCP server uses); `--support-bundle <out.zip>`; serves the site and the game's files. Quest progress for world servers (`quests`: compare-and-set, `/api/world/quests`); `--solo-dungeons` (a lone account gets a party of one) and `--instances-per-hour <n>` (default 3). |
| `bins/vox-mcp/` | `vox-mcp` | The vox MCP server (ADR 0015 section 6, ADR 0017, C7): a person's own AI reads their vox account, workspaces and the listings they may see. A resource server: Streamable HTTP, JSON answers, no sessions (MCP 2026-07-28, and `initialize` for older clients; `rpc`), RFC 9728 metadata and 401/403 scope challenges (`auth`), tokens checked with `vox-oauth`, data from the directory's reads (`tools`), so a token goes back only to its issuer, never on; a person's own support bundles: list, read analysed, delete (`bundles`; scopes `vox:support.read`, `vox:support.delete`; the bytes through a one-use grant from the directory, shown to the Worker). `--resource`, `--issuer`, `--directory`, `--bundles`, `--listen`, `--allow-origin`, `VOX_MCP_SECRET`. Not yet deployed. |
| `bins/vox-relay/` | `vox-relay` | Lists live shows and relays traffic for Vox Stream's network shows. |
| `bins/vox-props/` | `vox-props` | Builds the accepted props (`data/props`: catalogue, VOXP blobs, palette, thumbnails) from the prop recipes in `source/props/`. Native tool. |
| `bins/vox-pack/` | `vox-pack` | Builds, lists, verifies and signs signed packs (`build`, `list`, `verify`, `sign`, `keygen`, `publishers sign`); `upload --dry-run` prints the R2 commands and runs none. Native tool. |
| `bins/vox-bots/` | `vox-bots` | A load tester: `--bots N` headless guests join a world (by default one it starts in the same process, with `trust_moves`), random-walk and send a 233-byte `Pose` at 30 Hz, and a table and CSV come out (received kbit/s and poses per bot, pose age p50 and p95, dropped bots, the world's `sim_ms`; with `--input shadow|authoritative` signed-in bots also walk a fixed course with `Input`, and the table adds `fast_ms_avg` and the walk's divergence, a load figure, not the gate for `--authoritative-moves`). Exit 0 only if no bot was dropped and the in-process world logged no warning. `tools/dev/loadtest.sh --players N --secs S` or `--sweep "16 30 50"`. Native tool. |
| `bins/vox-convert/` | `vox-convert` | Turns JSON levels into world folders (`vox-convert --all`: `data/levels/**` to `data/worlds/**`, each read back and compared; ADR 0008). Native tool. |
| `bins/vox-launcher/` | `vox-launcher` | The desktop launcher (Tauri 2), **its own Cargo workspace** (the root excludes it): installs and updates `vox-client` and Vox Stream from `/dl/` and `/dl/stream/` (`dl`, `products`), starts them and keeps their output (`game`); installations (`profiles`), the settings files (`settings`) and the avatar's allow-listed settings (`stream_settings`); the character editor's fetches and session cache (`character`: portraits and the 3D preview's files; the page's Character tab, with its three.js turntable, saves through `account`); sign-in with device credentials (`account`; with a code allowed on a phone, `account/pair.rs` against the directory's `pairing`; on Linux a 0600 file when the Secret Service cannot be reached, as in SteamOS Game Mode: `credfile`); Steam mode, from a `steam.json` beside it (`steam_mode`; the `steam` feature is off and not shipped); the AppImage's install into the home (`selfinstall`); Steam library art for a non-Steam shortcut to it, copied into empty grid slots at start (`steam_art`, images in `steam-art/` from `tools/assets/build_steam_art.py`). The page is `apps/launcher`. `cd bins/vox-launcher && cargo test` (needs `apps/launcher` built first). docs/design/launcher-v2.md. |
| `bins/vox-stream/` | `vox_stream` | Vox Stream (and its Windows installer). It re-exports blocks, weather and the world client from `vox-world`; the bevel pass is `vox-world::bevel` (the game draws it too: `vox-client --bevel on`, off by default); its `lighting` and `particles` stay its own. |
| `apps/site/` | (Bun) | The vox.fail pages: React 19, Mantine 9, built with Bun into `dist/`. `public/pkg/` is the wasm client (generated, ignored). See its README. |
| `apps/launcher/` | (Bun) | The launcher's page (React 19, Mantine 9, dark), bundled into `vox-launcher`: the rail (Vox, Vox Stream, Friends, Settings), the two games' pages, one Settings page, and controller navigation (`gamepad.ts`). `bun run build`, `bun test`. |
| `apps/edge/` | (Bun) | vox.fail's Cloudflare Worker: serves the site, runs the servers' container behind a Durable Object (`src/container.ts`), and shows an offline page when they can't start. It also serves the signed packs at `/packs/<hash>` from an R2 bucket. It routes `/w/<id>/` by shard (`VOX_SHARDS`, `shard_of`: `vox` for shard 0, `vox-<n>` for the others). Configured in `wrangler.jsonc`; deployed by `.github/workflows/release.yml`. See its README. |
| `data/` | | Game data: `blocks.json` (160 base blocks, plus hidden ones: sodden dirt and the eight water levels `water_1` to `water_8`), `materials.json` and `materials/sources.json` (148 CC0 materials), `shapes.json`, `works.json`, `circuits.json`, `reactions.json`, `packs/*.signed` (the official signed packs' manifests), `characters.json`, `wardrobe.json`, `levels/*.json` (limbo, yard, islands, sea, orbit; void, the old first world, kept for benchmarks) and `levels/dungeons/` (the Crypt), `worlds/` (the same levels as world folders, made by `vox-convert`; servers seed from these), `biomes.json`, `surfaces.json`, `props/` (the built props), `bare_heads.json`, `head_fit.json`, clip manifests, `scripting/vox.d.luau` (the host API's type definitions). M1: `abilities.json`, `items.json` and `items/` (item models), `gear.json`, `loot.json`, `quests.json`, `encounters.json`. |
| `assets/` | | Models, props, sets, sounds, fonts, shaders, block materials (`blocks/materials`, with `CREDITS.md`). |
| `deploy/` | | vox.fail on Cloudflare: `cloudflare-setup.sh` (zone, DNS, R2, secrets), and the container's start (`docker/start.sh`, `vox-supervise`, `litestream.yml`, the args files). Self-hosting: systemd units, a Cloudflare Tunnel config, the container image (`docker/Dockerfile`) and a Helm chart (`helm/vox`). The desktop client on Steam: one Steam app whose depots hold the launcher (the launch entry), `game/` and, on Windows and Linux, `avatar/` (`steam/stage_depot.sh`, `steam/stream-release.txt` naming the avatar release to ship), `steam/upload.sh` and `steam/README.md`. See `deploy/README.md`. |
| `tools/assets/` | | Python asset builders (models, sets, wardrobe, block tiles, block materials (`build_materials.py`), icons, levels), and the animal rigs (`build_fauna.py` with the `fauna/` package: the four-legged, two-legged and winged rigs, `test_fauna.py`). |
| `tools/dev/` | | `play-local.sh` (run everything locally), `build_web.sh` (the wasm client), `oxen_probe.sh` (the snapshot store against Oxen), `check_links.sh` (markdown links), `witness.sh` (runs a witness script from `tools/witness/` against local worlds, with `--directory` for the ticket path; docs/design/witness.md), `far_bench.sh` (far-field frame times), `litestream_probe.sh` and `container_probe.sh` (the container's start against a test bucket), `state_shots.sh` (the block-state scenes: burning leaves, char, snow, icicles, drawn by the real client into `/tmp/shots/`), `screenshots.sh` (the README's pictures, drawn by the real client into `docs/screenshots/`; run by hand when the look changes), `support_e2e.sh` (a crash, the Send a report screen, a bundle and its upload and moderator read, on one machine; needs a display), `support_fetch.sh` (reads a support bundle from the private bucket by its id), `appimage_smoke.sh` (starts the launcher's AppImage on a read-only root with the host's webkit and GTK libraries masked, under Xvfb, or inside the Steam Linux Runtime with `--sniper`; checks a window draws; docs/design/launcher-v2.md) `symbolicate.sh` (names a bundle's frames from the symbol store), and `shards.sh` (a witness script against two local shards, routed by `shard_proxy.ts` as the Worker routes; docs/design/crossings-and-shards.md). The `edge-walk` and `edge-run` witnesses in `tools/witness/` exercise the warm ring and a crossing. `loadtest.sh` (bots against a local world, a table of the cost), `m1_accept.sh` (the M1 quest walked as a player), `knowledge.sh` (installs akb and checks `knowledge/`), `walk_gate.sh` (the real-client gate of `--authoritative-moves`) and `topdown_bench.sh` (frame times from above). |
| `tools/ci/` | | `clippy_new.sh <base-ref>`: clippy on the lines a branch adds, read from cargo's JSON (the pull request gate's `rust` job); `--self-test` checks its parsers on canned text, no cargo. |
| `tools/test/` | | `visual_test.py`, `web_e2e.py`, `editor_e2e.py`, `eval_voice.py`. |
| `tools/review/` | | Avatar review: `render_sheet.mjs` (the close-up sheet, three.js), `ingame.py` (the in-game sheet, the app's snapshot mode), `avatar_pr.py` (check an avatar, write or check its pull request). See `docs/avatar/avatar-workflow.md`. |
| `docs/` | | `playtest/checklist.md` (what to try after each release since the 2026-12-06 playtest, with the witness scripts that cover it), `help/` (player help, also shown on the site), `vox/` (worlds), `avatar/` (the avatar manual), `design/` (design documents), `decisions/` (architecture decision records, numbered), `releases/` (release notes, one file per version). |
| `docs/dev/` | | `profiling.md`: the opt-in profiling builds (Tracy for `vox-client --features tracy`, tokio-console for the servers with `--features console`); neither is in a release. |
| `.pi/agents/` | | Project subagents: `vox-writer` (haiku) and `vox-reviewer` (sonnet). See [Models and subagents](#models-and-subagents). |
| `.pi/prompts/`, `.agents/skills/` | | Pi commands (`/new-avatar`, `/review-avatar`) and skills (`new-avatar`, `knowledge-base`). |
| `.beads/` | | The beads task database (`bd`). Never edit by hand. |
| `knowledge/` | | The knowledge base: notes with sources, made with akb. Use its tools, not file tools (see the end of this file). |
| `source/` | | `vox/`: MagicaVoxel sources for the characters and props; `props/`: prop recipes; `packs/`: an example content pack, `crate-counter` (a pack-only prop and a Luau script). |
| `testdata/`, `demo/` | | Real recordings and visual-test references; demo material. |
| `.github/workflows/` | | CI: `ci.yml` on every pull request and push to `main` (the gate: `cargo test --workspace`, `cargo check` and the wasm32 client check, clippy warnings on the lines a pull request adds, the site and Worker tests and builds, markdown links, the knowledge base (`tools/dev/knowledge.sh check`), actionlint; branch protection should require its `gate` job), `edge.yml` (site build, Worker tests), `visual.yml`, `avatar-review.yml`, `avatar-request.yml` on pull requests; `release.yml`, `steam.yml` (the desktop game) and `servers.yml` (the self-hosting servers, x64 and arm64) on `v*` tags, which `tag.yml` makes when main's CI passes with a workspace version that has no tag yet (and then starts the three), `stream.yml` (vox-stream, Windows and Linux, and its signed `/dl/stream/` index on R2) on `stream-v*` tags, `launcher.yml` (the desktop launcher's installers and its updater files on R2) on `launcher-v*` tags; `steam.yml` also builds the launcher, stages the Steam depots and publishes the launcher's game downloads to R2 (`tools/release/dl_publish.py`); every release file is packed by `tools/release/pack.py`, listed in a cosign-signed SHA256SUMS and attested (`docs/help/verify-downloads.md`). |
| `package.json` | | The Bun workspace (`apps/*`). |

Dependency direction: `vox-art`, `vox-dist`, `vox-settings`, `vox-support` and `vox-oauth` depend on nothing of ours (not `vox-core`: no cycle; `vox-support` uses it only as a dev-dependency for its tests); `vox-format` and `vox-graph` use
`vox-core` and `vox-art`; `vox-core` uses `vox-art` (the shapes of grown plants are part of the rules the server and clients share: `plants`, `sweep`); `vox-core` <- `vox-world` <- `vox-client` and `vox_stream`
(`vox-world` also uses `vox-format`, `vox-art`, `vox-graph`, `vox-voice` and, native
only, `vox-link`); `vox-server` uses `vox-core`, `vox-format`, `vox-link` and, for props and Build,
`vox-art` and `vox-graph`; `vox-directory` depends on
`vox-core` (and through it `vox-art`) and `vox-oauth` (introspection checks tokens with it). `vox-mcp` uses `vox-oauth` (and `vox-directory` in its tests only). For the launcher and packs: `vox-format` (its native pack reader), `vox-world`, `vox-client`, `vox-server` and `vox-host` use `vox-dist`; `vox-world` and `vox-client` use `vox-settings`; `vox-directory` and `vox-host` use `vox-format`; the launcher (its own workspace) uses `vox-dist`, `vox-format`, `vox-settings` and `vox-support` by path; `vox-client`, `vox-server`, `vox-host` and `vox-directory` use `vox-support`. None of the shared crates but `vox-world` depends on Bevy.
Keep it that way: rules go in `vox-core`, rendering in `vox-world`. Rust libraries live in
`crates/`, Rust programs in `bins/`, Bun web apps in `apps/`.

## Commands

The root is a virtual workspace, so `cargo build` builds every crate; `-p <name>` builds one.
Shared dependency versions live once in the root `Cargo.toml` (`[workspace.dependencies]`);
members say `name.workspace = true`.

```bash
cargo build --workspace              # everything (first build compiles Bevy: ~5 min)
cargo check --workspace              # fast type check
cargo clippy --workspace             # lints (the tree has existing warnings; do not add new ones)
cargo test --workspace               # tests; Vox Stream's tests use testdata/real/

tools/dev/play-local.sh                  # local Limbo + Home (Lanternford) + islands + sea + orbit, then the client joins as a guest
tools/dev/play-local.sh --name Sam --model models/dog.glb

cargo run --release -p vox-server -- --listen 127.0.0.1:7780 --db limbo.db     # one world
cargo run --release -p vox-server -- --db limbo.db --oxen                       # snapshots as Oxen commits (oxen on the PATH, or --oxen <path>)
cargo run --release -p vox-server -- --db limbo.db --fire off --fire-cap 256 --snow off   # fire and snow, on by default; --fire-cap 1 to 4096 cells a tick
cargo run --release -p vox-server -- --db limbo.db --list-snapshots             # (world closed) its snapshots
cargo run --release -p vox-server -- --db limbo.db --restore-at 1795700000      # back to a moment; undoable
cargo run --release -p vox-host -- --listen 127.0.0.1:7790 --world limbo@7780 --world home@7781   # several worlds, one port
cargo run --release -p vox-client -- --world ws://127.0.0.1:7780/ws --name Sam
cargo run --release -p vox-directory -- --listen 0.0.0.0:7700                 # accounts and pages
tools/dev/build_web.sh               # browser client into apps/site/public/pkg (wasm32 target + wasm-bindgen-cli)
bun install && (cd apps/site && bun run build)   # the pages into apps/site/dist
```

`tools/dev/play-local.sh` refuses to start if ports 7780 to 7784 are taken; clear a leftover with
`pkill vox-server`. Worlds save to `limbo.db`, `yard.db`, `islands.db`, `sea.db`, `orbit.db` in the repo root (git
ignores `*.db`).

## How the pieces talk

- **Client <-> world:** WebSocket, `vox_core::wire` messages (postcard). The server is
  authoritative: the client predicts its own edits (`vox-core::predict`) and the server confirms or
  refuses them with the same rules (`vox-core::world`).
- **Sign-in:** the directory signs a token (Ed25519) naming you and your character. World
  servers started with `--directory-key` verify it offline. Guests are allowed only when a
  world is started without a directory key. The client sends the token only to the host it
  started on, never to a portal destination on another host; going through a portal it sends a
  **ticket** instead (`vox-core::auth::Ticket`: one world, once, for a minute, with the arrival
  point).
- **Portals:** a level lists portals with a destination `url` (`":7781"` means the same host,
  that port; `"/w/7781/ws"` a path). Walking into one, the client sends `Through`; the world
  checks it's in the doorway (`vox-core::portal`), works out the arrival point, asks the
  directory for a ticket (`POST /api/world/travel`) and answers `Travel { url, ticket, arrive, motion, frame }` (the client sends `Through { portal, side, motion }`).
  The client then reconnects (`WorldClient::travel`) and says hello with the ticket; the world
  there admits each ticket once and starts the player at its arrival point. Without a directory
  (local play) the answer has no ticket. If the way can't be reached the client returns to the
  old world. A portal with `"url": "dungeon:<name>"` leads to the traveller's raid party's own
  instance of that dungeon: the directory (`--instances-at`) has the host make one if the party
  hasn't one open (at most three copies an hour, fresh copies of a gone one included), and gives
  tickets for it only to the party. A dungeon's level may name an objective (a place to
  reach); reaching it ends a raid on `dungeon:<name>` (`POST /api/world/objective`).
- **Atlases:** a big map is a grid of tiles, each an ordinary world 1,024 blocks (256 m) across
  (`vox-core::terrain`). Walking within a block of a tile's edge that leads on, the client sends
  `Through { portal: "edge:east" }`; the world sends you to the same place on the map just inside
  the next tile, by ticket like any portal. The directory needs the same `--atlas` to know the
  tiles.
- **World <-> world:** neighbouring worlds on one host keep a link on `/w/<id>/link`, each end
  proving it knows the world secret (`vox-core::neighbour`, `vox-server/src/neighbours.rs`; ADR
  0005 step 2). Edits in the margin cross it, and so do players' poses and voice near a planet's
  edge (shown as ghosts), the edit rectangles a neighbour wants past the margin, and the edge air
  (planet-edges.md). The edge refuses `/link` from outside.
- **Worlds -> directory:** each world reports who is present once a minute (authority, raids,
  plots) over localhost with `VOX_WORLD_SECRET`. Those endpoints (`/api/world/*`) must not be
  exposed publicly; the edge Worker refuses them (as does the self-hosting tunnel config).
- **Production:** vox.fail runs on Cloudflare. The edge Worker (`apps/edge`) serves the site and
  passes `/api/`, `/auth/` and `/w/` to one container (the directory and vox-host) behind a
  Durable Object. The container sleeps when idle, and Litestream keeps its SQLite databases in
  R2. Details: `deploy/README.md`, `docs/design/cloudflare-hosting.md`.

## Conventions

- Rust 2024 edition, Bevy 0.20 (0.20.1). Shaders are WESL (`assets/shaders/*.wesl`: `import …;`,
  `@if(…)`, `constants::MATERIAL_BIND_GROUP`), as Bevy 0.20 requires; the far-march pass alone is plain WGSL (`assets/shaders/far_march.wgsl`). The wire protocol is version 23 (`vox_core::wire::PROTOCOL`; 23 is the fifteen-joint characters, whose parts a pose names by number; 22 added `ToServer::Input` and `ToClient::Moved` for server-simulated movement, so older clients are refused; 21 added each player's look built by the server; 20 added `ToServer::Promote`, `ToClient::Resume` and `Hello`'s `resume`); messages appended within a version (M1's `Ability`, `Combat`, `Shots`, the bag, drops and `Quests`) need no bump, but clients must update. The links between worlds are at `LINK_PROTOCOL` 3. Positions in `vox-core` are in **blocks**; a block is
  `vox_core::BLOCK_M` (0.25 m), and sizes that are really metres are written as
  `in_blocks(metres)` (docs/design/block-scale.md).
- The client crate also compiles to **wasm32**. Do not use threads, blocking I/O, `std::time`
  clocks, or unchecked arithmetic on untrusted sizes in code shared with `vox-world` or
  `vox-core`: release builds on wasm32 wrap on overflow (`usize` is 32 bits).
- **Everything from the network is untrusted:** decode with checked arithmetic, reject
  non-finite floats, cap sizes. Everything the server accepts from a client is validated on the
  server (`vox-core::world` holds the rules).
- Mutex locks recover from poisoning (`lock().unwrap_or_else(|e| e.into_inner())`) so one
  panicking worker does not take the whole app down. Keep using that form.
- Vox Stream's local control page and settings file take text from a browser: strip control
  characters before writing to the settings file or to a network protocol (see `save_keys`
  and `Chat::connect`).
- SQL is always parameterised. No string-built queries.
- Log with `crate::note!` / `crate::problem!` (see `bins/vox-stream/src/app/applog.rs`, `crates/vox-world/src/files.rs`), not
  bare `println!`.
- Comments explain why, and every module starts with a `//!` doc saying what it is for.

## Models and subagents

Plans are written by the lead (a person or a larger model); work is split into beads small
enough for a haiku-class model; sonnet-class models review. The roles are pinned in
`.pi/agents/` (`vox-writer`, `vox-reviewer`); change a model there, not in prompts.

| Role | Model | Does | Must not |
| --- | --- | --- | --- |
| Lead | any | Plans, writes beads, picks files, launches subagents, decides, keeps `knowledge/`, closes beads | Hand a writer a vague task |
| `vox-writer` | haiku | Implements **one bead**: code or prose, in the named files | Explore the repo, touch other files, decide design, commit |
| `vox-reviewer` | sonnet | Reads the diff or prose, checks facts against code and data, reports `PASS` / `PASS WITH FIXES` / `FAIL` | Edit files, run shell commands |

Rules that keep haiku inside its limits:

- **One bead, one writer, one cwd.** Never run two writers on the same files at once.
- **Under 100k tokens of context.** A bead names at most about eight files to read and a few to
  change. Split a bead that needs more. Point at line ranges for big files; never at `assets/`,
  `target/`, `*.db`, `apps/site/dist` or `apps/site/public/pkg`.
- **Prose beads carry their sources.** List the files each claim must come from. Pages stay
  short (about one screen per topic) so one writer can finish one.
- **Every bead ends with a command.** Something that prints pass or fail: `cargo check -p <crate>`,
  `cargo test -p <crate> <name>`, `bun run build`, a `grep`, a link check.
- **Every writer bead gets a reviewer.** Sonnet reviews before the bead closes; fix `blocker`
  and `major` findings (a new writer run, or the lead) and re-review until `PASS`.
- **Escalate, do not guess.** A writer that needs a decision stops and reports it.

Launch (Pi subagents): `subagent({ agent: "vox-writer", task: <template below> })`, then
`subagent({ agent: "vox-reviewer", task: <review template> })`. Parallel writers are fine when
their `Files to change` do not overlap.

### Directed task template

Give a writer exactly this, filled in. Short and concrete beats long and general.

```text
Bead: vox-xxx.n  <title>
Goal: <one sentence, the outcome>
Files to read: <paths, with line ranges for big files>
Files to change: <paths; "new: path" for a new file>
Do:
  1. <concrete step>
  2. <concrete step>
Do not: <scope limits, e.g. "do not touch other docs", "no new dependencies">
Acceptance: <command to run> -> <expected result>
Report: what changed, the acceptance output, and anything you could not verify.
```

Review template for `vox-reviewer`:

```text
Bead: vox-xxx.n  <title>
Acceptance criteria: <copied from the bead>
Files changed: <paths>
Check against: <code and data files the claims come from>
Focus: <facts | correctness | security | conventions | lost content | links>
Report: verdict and findings with path:line evidence.
```

## Beads workflow

Beads (`bd`, prefix `vox`) are how work is planned and run. Do not keep plans only in chat.

```bash
bd ready                              # unblocked work
bd show vox-abc.2                     # one bead: description, acceptance, dependencies
bd update vox-abc.2 --claim           # take it (marks in progress)
bd close vox-abc.2 --reason "what was done and how it was checked"
bd create "Title" --parent vox-abc --silent -p 2 \
  -d "Files and steps" --acceptance "command -> result" --deps "vox-abc.1"
bd list                               # everything, as a tree
```

- **Plan as an epic with children.** One bead per haiku-sized piece of work, plus one review
  bead after each group of writer beads (dependency: the writers it reviews).
- **A bead says:** the files (read and change), the steps, and the acceptance command. If you
  could not hand it to `vox-writer` as the template above, it is too vague or too big. Split it.
- **Dependencies are real.** Use `--deps` so `bd ready` shows only what can start now.
- **User-facing bug or request?** It also needs a GitHub issue; put `gh-<n>` in `--external-ref`.
- **Claim before you start, close with a reason** that names the check you ran. Do not close a
  writer bead before its review passes.
- **Found something else?** Create a new bead (`--deps "discovered-from:<id>"`); do not widen the
  current one.
- `bd metrics off` keeps usage reporting off (already set in this clone).

## Avatars

A new avatar (an animal or creature on the shared block rig) follows the `new-avatar` skill
(`.agents/skills/new-avatar/SKILL.md`; `/new-avatar` in Pi) and is reviewed in the avatar pull
request format, which the avatar review bot checks. Requests come in as "New avatar" issues; the
avatar request bot builds them once a maintainer adds `avatar-go`. Everything is in
[docs/avatar/avatar-workflow.md](docs/avatar/avatar-workflow.md).

## Design documents

Proposals live in `docs/design/`. Read the relevant one before large changes:

- [world-scaling.md](docs/design/world-scaling.md) (partly built): 60 km worlds; zones and regions, generated terrain,
  streaming by view radius, simulation owners, zone and region hashes; browser and desktop budgets.
- [repo-structure.md](docs/design/repo-structure.md) (done): moving to `bins/`, `crates/` and `apps/`, folders
  and plugins inside Vox Stream and `vox-world`, and the step-by-step migration.
- [world-graph-and-art.md](docs/design/world-graph-and-art.md): levels as graphs of nodes
  refined in passes by a language model; recipes (typed building operations) interpreted by
  Rust into voxels in the project's style, native and wasm; the `vox-art` and `vox-graph` crates
  (built), `vox-library` and the `vox-forge` tool (not built).
- [world-format.md](docs/design/world-format.md) (phases 1 and 2 built): zones as compressed blobs, grouped in regions (blocks in
  run-length encoding + zstd, entities as Bevy `DynamicWorld` in RON or postcard),
  content-addressed snapshots, levels as files, the `vox-format` crate.
- [world-network.md](docs/design/world-network.md) (phases 1 to 4 built): many worlds; worlds by id with many per
  host, a world registry, server-driven portal travel with tickets, dungeon instances for raid
  parties, an atlas of tiled worlds; the rollout in phases.
- [bevy-ecosystem.md](docs/design/bevy-ecosystem.md): an analysis of 42 Bevy ecosystem crates
  (use directly, copy the pattern, watch or skip), the Bevy 0.20 upgrade (done), and what belongs
  in the world format and a pack.
- [props.md](docs/design/props.md) (partly built: the pipeline, placing, `light` and `motion`; no `use` yet): props (small authored objects with behaviours) as recipes or
  imported MagicaVoxel files, the checks and review pipeline, placing them in worlds, and a
  seventy-prop catalogue with a twelve-prop first wave.
- [world-editor.md](docs/design/world-editor.md): the world editor as built (vox.fail/edit):
  world entities (portals, spawn, objective, settings, props, graph nodes) edited live through
  server-checked messages, Basic mode for plot builders and Advanced for a world's owner and
  editors, the page and wasm bridge, undo, Build; its "As built" section lists what
  implementation settled.
- [world-editor-workshops.md](docs/design/world-editor-workshops.md): the editor's next step
  (proposed): workshops (worlds you own for building), whole operations (fill, replace, paste)
  checked by the server with undo, and saving as a level or a structure; public worlds change
  through workshops and review.
- [editor-camera-and-volumes.md](docs/design/editor-camera-and-volumes.md) (proposed): the
  editor's own orbit/plan camera (not the body; streaming follows its focus), a layer slice,
  and box fills up to 64³ blocks (`ToServer::Fill`, protocol 14) for editors anywhere and plot
  builders in their plots, undone like Build.
- [ground-relief.md](docs/design/ground-relief.md) (built): natural ground with generated dips of a few
  centimetres (a function of the world's seed, drawn in the block shader), and puddles that
  fill them from ground water the weather keeps.
- [controls-and-hud.md](docs/design/controls-and-hud.md): block-game controls on an action
  layer, gamepad out of the box with brand-matched button hints, HUD (wheels in place of a hotbar),
  menus with controller navigation; phases 1-4 built; server-side inventory and health not built.
- [block-scale.md](docs/design/block-scale.md) (built): quarter-metre blocks in every world, sizes
  written in metres (`vox_core::BLOCK_M`, `in_blocks`), the 25 km Void, and the one-time
  conversion of saved worlds and the directory.
- [world-block-size.md](docs/design/world-block-size.md) (proposed): block size per world (`vox_core::Scale`, 0.25 m or 0.5 m),
  and a planet of half-metre blocks; protocol 19, crossings converted through metres.
- [sky-station.md](docs/design/sky-station.md) (built, first slice): the Orbit world as a station crossing Home's sky
  (`planet.ron`'s `station`, `vox_core::planet::station`, `vox-world::outdoors::station`, drawn in `sky.wesl`), lit
  or in the planet's shadow, overhead as you fall from it; and the station built out: the Wheel, the South Spoke, a freighter.
- [clouds.md](docs/design/clouds.md) (built, first slice): the earth sky's marched, stylised cumulus deck, cirrus, dusk light,
  storm cells, thunderheads, client-side lightning, the `clouds` quality levels (0 flat to 3 high) and optional cloud shadows on the blocks.
- [scene-planets.md](docs/design/scene-planets.md) (built, first slice): the Islands, the Void and Orbit
  as planets: Ember (the islands over a caldera), Lumen (the Void on salt flats) and the Moon (under
  Orbit's lander); planet knobs `temp_offset_dc` and `biome_swap`, a planet folder's settings as its
  tiles' look, the `moon` sky.
- [chunk-streaming.md](docs/design/chunk-streaming.md) (partly built): paletted chunks, levels loaded straight
  into chunks, streaming by view radius, draw distance (64 m browser, 128 m desktop), a sparse
  voxel octree for far terrain (meshed rings, then a ray-marching prototype); how the reference block game and
  others do it.
- [biomes.md](docs/design/biomes.md): biomes (built): a seeded biome map in 4 m cells
  (`vox-core::biome`) plus areas owners paint in the editor (`BiomePaint`), each setting ground,
  procedurally grown trees and plants (`vox-art::grow`), the air's look and climate offsets,
  ambience and walking speed; `data/biomes.json`.
- [cloudflare-hosting.md](docs/design/cloudflare-hosting.md) (built): vox.fail on Cloudflare Containers: one
  container (directory and vox-host) behind the edge Worker as a Durable Object, sleeping when
  idle; SQLite kept, streamed to R2 by Litestream; the Worker serves the site; the server path retired.
- [crossings-and-shards.md](docs/design/crossings-and-shards.md) (being built, 2026-12-16): seamless
  crossings: a warm ring of tiles, the prepared socket promoted at a crossing (protocol 20), a world's
  resume token, and shards (`VOX_SHARDS`) with unlinked borders between shards.
- [gateway.md](docs/design/gateway.md) (superseded in part, 2026-12-16; the per-player gateway is not built): what was built instead
  (a promoted prepared socket, a world's resume token, shards; crossings-and-shards.md), and the
  first draft kept as record: the gateway holding each player's one connection (ADR 0005 step 3) in
  `vox-host`, a crossing as a slot swap over one socket, its resume tokens, cost per hop.
- [audit-2026-12-05.md](docs/design/audit-2026-12-05.md) (analysis): the code a week after the
  2026-11-28 audit, the look and its recommendations, and what a creature product (vox.pet) needs.
- The far field (built, release 0.2): [far-field-octree.md](docs/design/far-field-octree.md)
  (tiles and rings), [tree64.md](docs/design/tree64.md) (the GPU's 64-tree),
  [far-march-pass.md](docs/design/far-march-pass.md) (the ray-march pass),
  [far-bench-2026-11-28.md](docs/design/far-bench-2026-11-28.md) (why the march is off),
  [render-hot-path.md](docs/design/render-hot-path.md) (measured meshing costs).
- Light (parts 0 and 1 built: authored values, grading; part 2 designed): [light.md](docs/design/light.md) — part 0 the
  authored values (the dark worlds are filled brighter than a sunny afternoon), part 1 grading,
  part 2 a per-cell sky and block light field at protocol 18, with the bound that keeps it off the
  world thread; the oracle's review is
  [light-oracle-review-2026-12-04.md](docs/design/light-oracle-review-2026-12-04.md).
- The look (proposed, nothing built): [teardown-look-and-light.md](docs/design/teardown-look-and-light.md)
  (how close to Teardown we could get, in four tiers, with measured frame costs: the renderer is
  CPU-bound, so grading and light are cheap and finer voxels are not), and
  [natural-light-art-direction.md](docs/design/natural-light-art-direction.md) (the second
  opinion, from an art director: the dark worlds are filled brighter than a sunny afternoon, and
  that one number is first).
- [planet-graph.md](docs/design/planet-graph.md) (proposed, nothing built): the planet generator
  places sites (groups and members with roles, as world-graph `intent` nodes) from a per-world
  vocabulary, draws each role's stock recipe at once, and Claude refines them ahead of players into
  checked, reviewed recipes stored once per planet; the generator stays generic, the words are data.
  Weather: the local simulation runs only on tiles with players (Live / Coarse / Stopped), each tile
  under a regime the vocabulary picks for its area; sites read the formula's climate.
- [planet-settlements.md](docs/design/planet-settlements.md) (proposed, nothing built): a farm or hamlet on most land tiles, villages every few tiles, cabins and ruins, generated from the seed (plan, pad, recipes, stamped in the chunk pass), skipped on tiles with stored edits; the first step of planet-graph.md without a vocabulary or Claude.
- [vehicles.md](docs/design/vehicles.md) (proposed, ADR 0006): vehicles simulated by their driver.
- [modularization.md](docs/design/modularization.md) (built, G2): the file and lint rules (a 1,200-line ratchet in CI, tests beside modules, verbatim moves, `tracing` in the servers, `[workspace.lints]`, a pinned toolchain); `world.rs` split into `world/*.rs`; the client's pure `client/session.rs`.
- [voice-crate.md](docs/design/voice-crate.md) (built): one voice crate: `avatar-voice` rolled into `vox-voice`
  (its analysis modules, the shared `pcm` and `synth` helpers), the duplicates removed, and what was left alone.
- [ai-navigation.md](docs/design/ai-navigation.md) (proposed and stress-tested; N0 to N3 built in 0.5.0: a villager wanders the yard on Home's landing tile, agents on protocol 18):
  agents (NPCs and automata) moved by the server with the players' body rules; brains as JSON
  behaviour trees interpreted in `vox-core`, Luau only at the leaves; a two-level A\* tuned by data
  profiles (no Luau per node); nav links; dialogue and per-world memory as data; Luau allowed in
  signed packs (owner, 2026-12-05) with per-pack opt-ins for scripts, damage and live reload.
- [planet.md](docs/design/planet.md) (built, ADR 0008; Lanternford replaces the yard as its first place, a place wider than a tile that every tile it reaches lays): the yard becomes `home`, a generated
  planet of tiles wrapping east to west (generator layers, places, edits-only storage), the view
  across tile edges, planet weather with seasons and storms over local simulations, worlds as
  RON files, the Void renamed Limbo (the white place before you spawn), the fall landing on it.
- [humanoids.md](docs/design/humanoids.md) (partly built): the fifteen-joint rig every character is on, bodies of other
  proportions, and the races of SMAUG and other MUDs.
- [animals.md](docs/design/animals.md) (proposed): the first agents are animals: the reference
  block game's 21 land and amphibious animals by function, under our own looks (fliers and
  swimmers later); a four-legged rig, ambient brains, biome spawning, items and the inventory,
  interactions (breed, tame, lead, shear, milk, eggs) and riding; predators chase without damage.
- [world-generators.md](docs/design/world-generators.md) (steps 1 and 2 built): pluggable world generators: a `Generator` trait, a stack of base, structure and dress layers sharing footprints (`vox-core::generator`; the planet runs through it), a registry by name and `world.ron`'s `generator` (`planet`, `flat`, `void`); templates (folders of zone blobs, placements, ground policies, claims, scatter, the `place` generator, `data/templates/`); planned: dungeon, city, save-as-template; world rules as verbs, laws, presets and a Luau hook.
- [name-change.md](docs/design/name-change.md) (built): changing your name, with names held.
- [scripting.md](docs/design/scripting.md) (built, ADR 0003): server-only Luau triggers: the
  `Trigger` component and script blobs, the VM and its budgets, the host API, pack scripts, and
  its "As built" section. Authors: [docs/help/scripting.md](docs/help/scripting.md).
- [launcher.md](docs/design/launcher.md) (being built, ADR 0007): a Tauri desktop launcher (its own
  workspace) that installs and updates `vox-client` from R2 (`/dl/`, a signed index of
  content-addressed files), signs in with device credentials, keeps profiles, and installs
  resource and world-required content packs; owns `vox://`.
- [launcher-v2.md](docs/design/launcher-v2.md) (built, 2026-12-07): the launcher as the front door for
  Vox and Vox Stream: a rail of games, installations without graphics, one Settings page, Vox Stream
  installed from its own signed index, Friends and presence (off by default), Steam mode (the launcher
  is the Steam launch entry, one Steam app), the SteamOS AppImage; the owner's decisions, what differs
  from the plan, known gaps.
- [block-catalogue.md](docs/design/block-catalogue.md) (built, release 0.4.0): blocks matching the reference
  block game by function under our own names; CC0 photo textures (1 m across 4 x 4 blocks)
  pre-compressed per GPU format and size into texture arrays; shapes, working blocks, circuits,
  the `Charged` state and a reaction table (protocol 17); phases P1-P9.
- [signed-packs.md](docs/design/signed-packs.md) (built, release 0.4.0): every asset set as a signed,
  data-only pack (Ed25519, `vox-pack-v1`, BLAKE3-addressed files) that worlds name and any host
  serves; directory-listed publishers, the official key offline; the `vox-pack` tool; phases R1-R8.
- [support-bundles.md](docs/design/support-bundles.md) (built, release 0.4.0): a small zip a player can save or send after a crash
  (build, machine, backtrace, scrubbed log tails), for the desktop client, the browser, the launcher and
  the servers; private storage, never in the public issue; symbols; phases S1-S6.
- [witness.md](docs/design/witness.md) (built, 0.5.0): a privileged test character that can go anywhere, on production too,
  drawn to others as a faint hollow ghost; a script runner (`tools/dev/witness.sh`, `tools/witness/`) for the orbit fall and the portal loop.
- [health.md](docs/design/health.md) (built, 0.5.0): half-hearts kept by the world server, damage from fire, heat and falls,
  death sending you to Limbo, `ToClient::Health`; off unless a world's settings say `"damage": true`.
- [char-decay-and-far-state.md](docs/design/char-decay-and-far-state.md) (built, 0.5.0): burnt plants and scorched grass
  growing back (`--decay`), and char in far tiles (version 2 tiles under protocol 18).
- [copy-paste.md](docs/design/copy-paste.md) (built, 0.5.0): copy a box and paste it turned or mirrored, one job and one undo
  step, the clipboard on the server.
- [planet-edges.md](docs/design/planet-edges.md) (built, 0.5.0): players, voice, edits past the margin and weather across a
  planet tile's edge, over the neighbour link (`LINK_PROTOCOL` 3).
- [water.md](docs/design/water.md) (built, 0.5.0): water simulated by the server (`flow`, `water_1` to `water_8`) and drawn
  with depth, foam and flow.
- [vox-directory-build.md](docs/design/vox-directory-build.md) (being built): the vox.directory ADRs (0009-0017) as
  tasks: phases A and B (the OAuth 2.1 server, accounts, workspaces) mostly built; phase C (entitlements, listings, releases, sessions, invites, the review queue, the vox MCP server) being built: C1 to C4b, C5, C6 and C7a done.
- [vox-directory-handoff.md](docs/design/vox-directory-handoff.md): where the vox.directory build stands, the
  rules that came with it, and its beads (`bd import docs/design/vox-directory-beads.jsonl`, epics `vox-vdir` and `vox-vdc`).
- [procgen.md](docs/design/procgen.md) (built, 0.5.0): landforms, caves, meandering rivers and lakes, ground cover and
  wildlife on the planet (version 3; tiles made before keep their ground).
- [planet-tectonics.md](docs/design/planet-tectonics.md) (built, generator 4, off unless a `planet.ron` says `generator: 4`): plates with continental and oceanic crust, borders by relative motion (collisions, trenches, coastal ranges, island arcs, mid-ocean ridges, rifts, transforms), hotspot chains, and moisture carried by the prevailing winds with rain shadows; Home stays on generator 3.
- [load-performance.md](docs/design/load-performance.md) (built): loading a world measured on a fast desktop and made
  faster: mesh jobs off the main thread, sealed chunks skipped, server pacing by real bytes, the `high` detail
  profile and `--view-radius`; what is still slow.
- [waypoints.md](docs/design/waypoints.md) (built, first slice): fast travel within a world: waypoints found by walking to them, kept per account, a Travel screen at any found one, the trip checked by the server, the arrival held behind a veil until its ground streams in; six on the Islands, and on the planet Home a shrine in each land biome, found once for every tile and reached by ticket.
- [wearable-outfits.md](docs/design/wearable-outfits.md) (built, 2026-12-19): outfits as `body` wardrobe items cut per body shape (standard, wide, peanut; `data/body_fit.json`) from the cats' outfits (`tools/assets/build_outfits.py`), the cats as coats, one Character page in the launcher and on vox.fail (Who, Wardrobe, Inventory), the inventory as a loadout with the bag the worlds keep (`vox-server::bag`, `/api/host/bag/{account}`), Collections under Vox · Installations.
- [one-world.md](docs/design/one-world.md) (proposed, ADR 0020, nothing built): one connected world: areas as a graph with host-free addresses, portal kinds (linked, one-way, edge, fall, instanced, summoned), instancing as a policy on a template, seamlessness in three steps, and the first slice (the owner's choice: orbital drop anywhere recommended, socket promotion next).
- [m1-plan.md](docs/design/m1-plan.md) (the plan for M1, the first playable slice): built from it: the Warden's
  quest, a generated dungeon, melee and ranged fighting, loot. `--authoritative-moves` is on by default (its real-client gate:
  docs/design/load-test-2026-12-20.md).
- [combat.md](docs/design/combat.md) (the combat core built in M1; magic, turn-based, stealth and PvP proposed):
  abilities as data, hits decided by the server, the fast tick, the server's walk, what rewind does so far.
- [campaigns-and-quests.md](docs/design/campaigns-and-quests.md) (partly built in M1: quests as data, progress
  in the directory, rewards, dialogue conditions, the journal; campaigns and authoring not built).

Decisions that are hard to undo are in [docs/decisions](docs/decisions/README.md) (ADRs 0001-0024; 0003 is accepted and built, 0004 and 0008 built; 0020 one connected world, proposed; 0009-0017 are the proposed vox.directory platform: accounts, URNs, workspaces, entitlements, ratings, OAuth, hosting, creating with your own AI:
simulation in the octree, BSN scenes, Lua triggers, seamless transitions, traversing servers,
vehicles, the launcher's release key and `vox://`, the planet and Limbo; 0009-0017 vox.directory (proposed); 0018 agent brains as data, accepted, not built; 0019 first-party sites signing in through vox.directory, proposed, built in #129). 0004 and 0005 step 2 are partly in code (`vox-core::travel`, `vox-server/src/doors.rs`,
`neighbours.rs`).

## Known gaps (not yet done)

From the code review; none are regressions, but know they exist before relying on them:

- **Deferred to 0.3:** [docs/releases/0.2.0.md](docs/releases/0.2.0.md#known-gaps-and-deferred-to-03) lists what 0.2 left out (char decay, the `Wet` state kind, state in far tiles, damage to players, the binary-greedy mesher, and more).

- The world server checks moves (`vox-core::moves`: a distance budget at flying speed with room
  for lag, fast falls allowed, the spawn always reachable) and sends `Correct` back when a move
  is impossible; `--trust-moves` turns this off for test and automation worlds (the control
  page's `world:goto` teleports). A signed-in player starts at their ticket's arrival point,
  or at the spawn; guests (who get no tickets) and worlds without sign-in still take the first
  position after joining on trust.
- Sign-in hardening is in: Steam answers must be plain (no repeated `openid.*` keys) and signed
  over every field we read; password hashing runs at most four at a time; the relay limits shows
  and wrong codes per address (and wrong codes per show) and drops text from guests and viewers.
  Not yet: the day-long sign-in token is valid on any world (no audience in it); portal trips
  use tickets, which are good for one world only, once.
- Vox Stream's systems are plugins by pipeline (`app/plugins.rs`: `Setup`, `Frame`, `Motion`,
  `Network`, `WorldGlue`), not by folder: several chains run systems from different folders in
  a set order. Resources are built from the settings in `app/configure.rs`; `main()` is about
  60 lines. Check schedule changes with `tools/test/visual_test.py` (render references with the
  old build, `--update`, then compare the new one).
- Meshing runs as jobs (`client::chunks::ChunkJob`, `client::jobs`) on the async compute threads on
  the desktop and in place in the browser, nearest first and what the camera faces first; the frame
  only copies and uploads, within one budget shared with the far rings (8 ms desktop, 5 ms browser,
  3 ms mobile; `MeshBudget`). A chunk with no visible face (buried rock) gets no mesh
  (docs/design/load-performance.md). World faces use a packed 20-byte vertex (`blocks::ATTRIBUTE_BLOCK_SLOT`, the material slot,
  and `ATTRIBUTE_BLOCK_FACE`, unpacked by `assets/shaders/block_vertex.wesl`); neighbouring
  solid faces with the same tile and even light are merged (`mesh_cells(.., merge: true)`), and
  `assets/shaders/block.wesl` repeats the tile across them, sampling every texture with the
  unwrapped coordinates' derivatives (no seams). Anything drawn with `BlockMaterial` must use
  `into_packed_mesh`; chunk meshes live only on the GPU (`bounds()` gives their `Aabb`). Still:
  a one-block edit rebuilds its whole chunk; the weather step runs on a task pool natively (on the
  main thread in wasm), and fog bakes a few rows a frame on the main thread.
- Duplicated helpers: small integer hashes (`hash01` in the avatar's `settings.rs`, `hash3` in
  `vox-world::bevel`, `mix` in `vox-server::sim`), and xorshift generators written inline in
  many tests (e.g. `vox-core` `sweep`, `body`, `state`, `octree`; `vox-voice` `adpcm`;
  `vox-world` `far_march`). The shared ones: `vox_art::Rng` (the avatar's particles and
  bevel, the intro), `vox_core::noise` (value noise) and `blocks::insert_part` (the
  opaque, glass, water and flame child meshes).
- The 2026-11-28 audit (knowledge `measurements/audit-2026-11-28`, beads under `vox-6iq`, bugs #50-#58)
  found, among others: no workflow ran the Rust tests on a pull request (`ci.yml` now does; bead `vox-6iq.1.1`); every pose goes to
  every player in a world, so a world holds about 25-40 players (knowledge
  `measurements/player-capacity`, an estimate); Authority can be farmed by placing and breaking
  one block (#50); the editor's Basic portal limits disagree between world, directory and page
  (#51) and its undo can wedge (#52); no sky light or block light. Scaling and cost options are in
  knowledge `decisions/scale-production-in-steps`.
- The Linux webcam output does not exist: the `W` virtual camera is Windows-only (it writes
  OBS's DirectShow shared-memory queue). On Linux use OBS window capture and OBS's own
  virtual camera.

## Working here

- Make changes small and keep `cargo check --workspace` clean; run `cargo clippy` on what you
  touch.
- Do not edit generated or binary assets by hand (`assets/models`, `apps/site/public/pkg`, `apps/site/dist`); use the scripts
  in `tools/`.
- Do not commit `*.db`, `directory.key*`, or anything under `/etc/vox` equivalents. Secrets
  (`VOX_WORLD_SECRET`, `VOX_DISCORD_CLIENT_SECRET`, `VOX_STEAM_KEY`, `VOX_GITHUB_TOKEN`) live in environment files
  on the server, never in the repo.

## Merging pull requests

The owner's rule (2026-12-10) for agent sessions:

- You may merge your own pull request when every check is green. Never merge while a check is
  still running, and never with one failing.
- **Do not merge** a pull request that changes any of these. Open it, mark it ready for review,
  and stop; the owner reviews and merges it:
  - sign-in, auth or OAuth (for example `vox-core::auth`, `vox-oauth`, `vox-directory`'s
    accounts, passkeys and `oauth`, the launcher's `account`, `vox-mcp`'s `auth`);
  - secrets or tokens (how they are made, stored, checked or passed);
  - CI workflows (anything under `.github/`);
  - release tooling (`tools/release/`) and release pull requests (a version bump, release notes).
- Not sure whether a pull request is one of these? Treat it as one and leave it for the owner.

## Task tracking and agent memory

- **GitHub Issues** are for people: user-facing bugs, feature requests and questions. They are the
  public record of what should change and why. Never track a user-facing bug in beads only.
- **beads** (`bd`) is for agents: implementation tasks, dependencies and follow-ups. Put the
  GitHub issue in each bead (`gh-<n>`, `--external-ref`); work from `bd ready`; close with a
  reason. The workflow is in [Beads workflow](#beads-workflow). Install: `npm install -g @beads/bd`;
  set up once per clone with `bd init --non-interactive --prefix vox --skip-agents --skip-hooks`
  (this file is the agent instructions; do not let `bd init` rewrite it).
- **The knowledge base** (`knowledge/`, made with akb) is durable project knowledge: crates, services,
  systems, decisions, rules and status. Search it before large changes; record decisions in it when you finish.
- Hard constraints: no real-person likenesses (one owner's exception: Pub, who agreed) or trademarked characters; no synthetic voices
  (test and demo audio are real recordings); the medic's cross is green; no poses of assaulting
  police; sound effects are real CC0 recordings; stay on Bevy 0.20.1 (upgraded from 0.19.1 on the owner's say-so, 2026-11-27). See
  the `Constraint` notes in `knowledge/constraints/`.
- Before finishing code changes run `cargo test --workspace`, and
  `tools/dev/knowledge.sh check` when you touched `knowledge/`.
- A release updates `README.md` and `knowledge/` before its tag: the checklist is under
  "Releasing" in `deploy/README.md`.
- Done means: acceptance command passed, review passed, bead closed with a reason, decisions
  recorded in `knowledge/` (lead only).

<!-- BEGIN KNOWLEDGE BASE -->
## The knowledge base (`knowledge/`)

What Vox is, how it is built and why, as short notes with sources, made with
[akb](https://github.com/machineink/akb). Install it with `tools/dev/knowledge.sh install`. Use the `akb` MCP
server's tools (`okf_*`, `memory_*`, `sparql_query`) or the `akb` command; the `knowledge-base` skill
(`.agents/skills/knowledge-base/SKILL.md`) shows how.

- **Search first.** Before proposing architecture, a new dependency or a large change:
  `okf_search(query, limit=3)`, then `okf_get(id)` for the notes that matter. Do not read the folder with
  file tools.
- **Before editing a part of the code you do not know:** `tools/dev/knowledge.sh for <path>` lists the
  notes that cite it.
- **`Constraint` notes are rules.** Breaking one is a defect; stop and ask.
- **Writers do not change `knowledge/`.** The lead records decisions and updates notes the work made wrong.
- **Every claim has a source**, by commit. Write what the code does, not what a plan says, and say what is
  not measured. Never record a `human:` verification.
- **After any change** run `tools/dev/knowledge.sh refresh`, then `tools/dev/knowledge.sh check` (CI runs the
  check). No errors, no warnings but stale notes and moved files.
<!-- END KNOWLEDGE BASE -->
