---
type: Status
title: Current State of main (as of 2026-12-16)
description: "A dated snapshot of main (2026-12-16, release 0.8.0 prepared): maturity, metrics, what ships, what is unverified and what waits on the owner."
tags: [status, snapshot, main]
generated: { by: agent/mcp, at: "2026-12-16T15:04:53Z" }
status: stable
stale_after: 2026-12-26
---

# Current State of `main` (2026-12-16, release 0.8.0 prepared)

**Scope**: `main` at the 0.6.0 release. The repository is `machineink/vox`. Tags: `v0.4.0` (on eb87879), `v0.4.1`, `v0.4.2`, `v0.4.3`, `v0.5.0`, `v0.5.1`, `v0.5.2`, `v0.5.3`, `v0.5.4`, `v0.5.5`, `v0.5.6`, `v0.5.7`, `v0.6.0`; `launcher-v0.1.0` is published, and `launcher-v0.2.0` (Launcher v2: the rail of games, one Settings page with Haze, Vox Avatar from its own index, Friends, controllers, the SteamOS AppImage) is released with 0.6.0.

## Maturity
Releases `v0.2.0`, `v0.2.1`, `v0.3.0`, `v0.4.0` to `v0.4.3`, `v0.5.0` to `v0.5.7`, `v0.6.0`. vox.fail runs on Cloudflare (Worker, one container behind a Durable Object, R2). The launcher ships on its own `launcher-v*` tag; its downloads and updates are served from R2 at `vox.fail/dl/`.

## Metrics (2026-12-07)
| Measure | Value |
| --- | --- |
| Tests | `cargo test --workspace` 4,002 pass, 0 fail (the G1 branch, PR #132, 2026-12-06); `vox-launcher` 108; the edge's support tests 36; at v0.5.2: site 288, edge 99, launcher page 43 |
| Protocol | 20 (19: binding block size, 0.7.0; 20: `Promote`, `Resume`, `Hello.resume`, 0.8.0); neighbour link 3 |
| Container | `standard-1` (4 GiB) |
| Official pack | `vox` version 5, id `cfd1cf89…` |
| R2 buckets | `vox-packs`, `vox-dl`, `vox-originals`, `vox-support` (30-day rule), `vox-symbols`, `vox-data` |

## What 0.5.0 adds
Health and damage (the Dark Sea), water that flows and is drawn by depth, procedural generation on the planet (landforms, caves, rivers and lakes, ground cover, client-side wildlife; planet version 3, the landing tile kept on version 2), copy and paste in the editor, planet edges (players, voice, weather and builds across a tile's edge), char decay and char on far tiles, the light's first two parts (authored values, exposure, grade, bloom on emissives, palette; the sky and block light field landed after the tag and ships in 0.5.1, `decisions/light-in-parts`), the first agent (a villager in the yard: agents N0 to N3), the witness (a test character, account `witness-runner` on vox.fail, harness `tools/dev/witness.sh`), the voice crate merge (`avatar-voice` into `vox-voice`). Fixes: the portal loop, the hello gate on held crossings, crossings that wait for a waking world (one of the three orbit-fall faults; the other two were fixed in 0.5.1 and 0.5.2), and players spawn in the yard instead of orbit. Notes: `docs/releases/0.5.0.md`; the decisions in `decisions/release-0-4-3-features` (the 0.5.0 features, first planned as 0.4.3).

## What 0.4.x added
0.4.0: the block catalogue, signed and content packs, Lua triggers, the planet with a shared far-tile cache, Limbo, the launcher, support bundles (`decisions/support-bundles`), Vox Avatar. 0.4.1 and 0.4.2: the two outage fixes (bigger container, the circuit tick, `MALLOC_ARENA_MAX=2`). 0.4.3: the worlds are saved again when the container stops.

## What 0.5.1 and 0.5.2 add
0.5.1: the light (sky and block light per cell; lamps light their rooms, sealed places are dark), and saved worlds take their level's later settings and portals (`level_hash`), so orbit's way down and Limbo's yard spawn reached vox.fail. 0.5.2: a join sends the nearest 400 chunks and streams the rest, so joining the planet on a slow link no longer loops on Reconnecting. The witness's production run (W6) passed on 0.5.2: orbit-fall, portal-loop and smoke against vox.fail as `witness-runner`. Notes: `docs/releases/0.5.1.md`, `docs/releases/0.5.2.md`.

## What 0.5.3 adds
The 2026-12-06 playtest's first goal (G1, epic `vox-hdn`, PR #132): the client's reconnect and Hello rules end the "say hello first" loop after portal trips and respawns (`decisions/reconnect-and-hello-rules`), a world that never says Ready is rejoined or left, refused moves are explained, the server logs why a socket ended without a Hello, and support bundles carry `perf.json`, an hour of the game's performance and session record (`decisions/support-bundles`). Every pull request builds a Windows client zip. Also: vox.directory session clients (ADR 0019), signing-key rotation and the Apps page. The plan for what follows is `decisions/playtest-2026-12-06-plan` (goals G2 to G6). Notes: `docs/releases/0.5.3.md`.

## What 0.5.4 adds
Structure only (G2, epic `vox-wn9`): `world.rs` split from 17,731 to 446 lines into `world/*.rs`, the client's connection rules in a pure `client/session.rs`, the servers' logs through `tracing`, `[workspace.lints]`, a 1,200-line file ratchet in CI and a pinned toolchain (`decisions/modularization-rules`). Notes: `docs/releases/0.5.4.md`.

## What 0.5.5 adds
Loading (G3, epic `vox-0br`, `decisions/loading-g3`): the view leads a flight, an edit's light is relit and sent first, plants crossfade and reach 96 m on the desktop, an F3 overlay, server stream stats and `/healthz`, opt-in Tracy and tokio-console, `tools/dev/perf_bench.sh`. Notes: `docs/releases/0.5.5.md`.

## What 0.5.6 adds
Feel (G4, epic `vox-2xn`, `decisions/movement-feel-g4`): faster movement with grip, quicker turns, the camera steering, milder slowdowns, a walk/run/fall clip at the pace you move, one planet clock from orbit down. Notes: `docs/releases/0.5.6.md`.

## What 0.5.7 adds
Settlements (G5, epic `vox-2gt`, `decisions/planet-settlements-g5`): farmsteads, cabins and ruins generated on level pads across the planet's new tiles (tiles made before are skipped), and the yard's door raised to 2 m. Notes: `docs/releases/0.5.7.md`.

## What 0.6.0 adds
vox.directory phase B and C pieces: passkeys (B3, webauthn-rs, off without `--passkey-rp`), worlds and structures in workspaces (B9.3, B9.3b, folded once from the old owner and editor tables), entitlements (C1, free while `free_content` is on), listings and ratings (C2), releases (C3, `hold_releases`), the content review queue and `/review` (C6), token introspection (A7) and `oauth/reads`, verification mail through Cloudflare Email Service, the `vox-mcp` read tools (C7a), pinned world releases on `vox-host` (C4a) and sessions launched and joined from them through the directory (C4b) with a `/sessions` page, invite links to a workspace, crew or session with QR codes (C5, `/i/<token>`), and vox.directory served by the same Worker. Releases tag themselves (`tag.yml`) and the Worker's secrets come from the `production` environment. In the game: thermal convection (cumulus, drifting shade, showers; `architecture/weather-simulation`) and the `vox_hud` performance overlay on F3, which replaces 0.5.5's text overlay and the frame counter (`decisions/perf-overlay-vox-hud`). Clear air over the planet with a Haze setting, four far rings on the desktop (2 km, `--view-rings` 4 by default) the far rings holding the ground during a fall until its chunks are meshed, planned over the ground's heights so the land shows from about 1,650 m, with the planet's map kept below you until they are built (`decisions/clear-air-and-four-rings`, `status/orbit-fall-capture-2026-12-09`; known: vox-9qu, the ring count; vox-7xh, full detail after a landing). Design only: one connected world (ADR 0020, proposed). Notes: `docs/releases/0.6.0.md`.

## What 0.7.x and 0.8.0 add
0.7.0 and 0.7.1: scenes as planets (Ember, Lumen, the Moon), waypoint shrines, the first animals, blueprints, block size per world (protocol 19), the station in Home's sky, sky glyphs, a minimap, taming (notes: `docs/releases/0.7.0.md`, `0.7.1.md`). 0.8.0 (release PR open, 2026-12-16): seamless crossings (a warm ring of neighbour tiles, crossings promoted on the prepared socket, a world's resume token; protocol 20; `decisions/seamless-crossings-and-shards`), shards across containers (built, off: `VOX_SHARDS=1`), the menus, site and launcher in the navy and amber look with travel to a planet from the Worlds menu, marched clouds with storms and lightning, gamepad build mode, waypoints and a spawn choice on every planet, world generators steps 1 to 3b. Notes: `docs/releases/0.8.0.md`. Production behaviour change with 0.8.0: neighbour tiles are started while a player is within 64 m of an edge, and empty tiles past three stop after 30 s unused.

## Unverified
- 0.8.0's crossing and wake timings on vox.fail (measured locally only; `docs/design/crossings-and-shards.md`).
- Shards on Cloudflare (tested locally through `tools/dev/shards.sh`); a container reaching `https://vox.fail` for `POST /w/<id>/warm`.
- The `vox_hud` overlay in vox-client was checked by build and tests only, not on screen.
- The clear air, the Haze switch, the falling handover and the map held below you were measured with the frame log, not looked at on screen. The launcher's Haze switch ships with the launcher's next tag (0.1.0 drops the key).
- Sessions on vox.fail wait on release pins kept in R2 (the container runs `--no-snapshots` on a disk that doesn't last).
- The second portal return with signed packs loading is covered by unit tests only; it was not reproduced locally.
- No backup of the planet tile's database was found in R2 `vox-data`: planet edits may not survive a restart.
- A planet tile's memory is not bounded; the larger container is the stopgap.
- Texture memory and frame time measured on one integrated GPU only.

## Waiting on the owner
Steamworks and signing items as in `status/roadmap`.

# Related Concepts
- [The performance overlay is vox_hud, a separate crate](../decisions/perf-overlay-vox-hud.md): 0.6.0 ships the vox_hud performance overlay
- [Clear Air Over the Planet, a Haze Setting, and Four Far Rings](../decisions/clear-air-and-four-rings.md): 0.6.0 ships the clear air, the Haze setting and four far rings
