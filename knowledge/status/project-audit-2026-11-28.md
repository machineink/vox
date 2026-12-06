---
type: Analysis
title: "Project Audit (2026-11-28): Engineering Practice, Gameplay, Graphics and the Editor"
description: "A code-read audit of the v0.2 branch: no Rust gate on pull requests, a creative builder with no game layer yet, flat lighting and far-texture shimmer, and an editor with sound server checks but real bugs and no block operations; with ranked recommendations."
tags: [status, audit, analysis, engineering, ci, gameplay, rendering, editor, recommendations]
generated: { by: agent/mcp, at: "2026-12-06T03:16:56Z" }
status: draft
stale_after: 2027-01-28
---

# Project Audit (2026-11-28)

Branch `v0.2` at `5651e13`, with uncommitted far-field and block-state work in the tree. Method: four read-only reviews (graphics, editor, gameplay, engineering practice) reading code and design documents, plus one `cargo clippy --workspace --all-targets` run. Nothing was built for timing, played or profiled, so costs are read from code unless a number is quoted from the repository's own measurements. Items marked **(checked)** were re-read by the lead; the rest rest on one reviewer's reading and its `path:line`. Line numbers will drift.

## The work (beads)
Filed 2026-11-28 as epic `vox-6iq` (61 beads, label `audit-2026-11-28`): `vox-6iq.1` engineering practice (15), `vox-6iq.2` gameplay (10), `vox-6iq.3` graphics (15), `vox-6iq.4` editor (16). Start with the P1s: the pull-request gate (`vox-6iq.1.1` to `.1.3`), the authority farm (`vox-6iq.2.1`), and the editor's portal-limit, undo and charge bugs (`vox-6iq.4.1` to `.4.4`). Beads titled "Design:" end in a design document and child beads, not code. The user-facing bugs have GitHub issues #50 to #58 (the authority farm #50; editor portal limits #51, undo wedge #52, redo charge #53, retry charge #54, Build undo #55, presence #56, stale forms #57; water swell #58), each on its bead as `gh-<n>`. Added afterwards: pose interest and a bot load test (`vox-6iq.1.16` to `.1.18`, see `status/player-capacity-estimate`) and two game-mode designs (`vox-6iq.2.11`, `.2.12`, see `project/game-mode-ideas`); A fifth area followed, scaling production (`vox-6iq.5`, 15 beads, see `architecture/production-scaling-plan`); 81 beads in all.

## Verdict in four lines
- **Engineering:** the code is careful (panic-free server paths, capped decoders, parameterised SQL); the process around it is not: no pull request runs the Rust tests, and a tag deploys to production untested.
- **Gameplay:** a creative-mode builder with a land-claim economy and no game layer. Nothing can be lost, nothing is scarce, and the one dungeon is an empty hall.
- **Graphics:** a rich block shader on top of flat lighting. Interiors are not dark, far textures shimmer, and the near/far handover pops.
- **Editor:** the server side is sound; the page misleads in several places, three bugs touch money or wedge undo, and there are no block operations at all.

## Engineering practice
Size: 99,026 lines of Rust; `vox-world` 25.5k, `vox_avatar` 23.8k, `vox-server` 13.4k, `vox-core` 12.6k. `bins/vox-server/src/world.rs` is 2,537 lines with about 2,400 of non-test code.

**Good, keep doing:** zero `.unwrap()` outside tests in the servers and the wire, auth, octree and tree64 decoders; `unsafe` only in the avatar app's Windows code; decoders cap counts and use checked arithmetic before allocating; SQL parameterised; Argon2 with a semaphore of four and a dummy hash for unknown names; the edge Worker refuses `/api/world/`, `/api/host/` and `/w/<id>/link`; strict TypeScript; integration tests over real sockets; `--locked` release builds; no `todo!`, TODO or FIXME anywhere.

**Missing:**
- **No Rust gate on pull requests (checked).** Only `edge.yml` (site build, edge tests), `visual.yml` (avatar pictures) and `avatar-review.yml` run on a PR. The only `cargo test` in CI is `windows.yml:18`, `-p vox_avatar`, on tags. `release.yml` builds and deploys without tests. No wasm32 check, no clippy, no fmt, no link check. The site's own typecheck and seven test files never run in CI.
- **No lint policy.** No `[workspace.lints]`, rustfmt.toml, clippy.toml, deny.toml, rust-toolchain file, Dependabot or cargo audit. Clippy today: no errors, about 130 distinct warnings (68 collapsible `if`, 24 complex types), 67 in `vox_avatar` and 33 in `vox-world` **(checked)**.
- **No fuzzing** of the hand-written decoders of untrusted bytes (`octree::Tile::decode`, tree64, `Zone::decode`, wire).
- **Observability:** 67 bare `eprintln!` in `vox-server` and `vox-host` (the log macros exist only in the avatar app and `vox-world`), no health route, no metrics, no panic hook, no scheduled restore drill. `vox-relay` has no graceful shutdown.
- **Token audience (checked):** `Claims` (`crates/vox-core/src/auth.rs:41`) has no audience; tickets do.
- **Dependencies:** 739 packages, 52 crates at more than one version (tungstenite three times; the workspace pins `tungstenite 0.27` beside `tokio-tungstenite 0.30`).
- **Thin tests:** `vox-link` none; `vox-host` 8; `vox_avatar` 83 for 23.8k lines; no React component or hook tests.
- **Duplicated helpers:** four xorshift generators in shipping code though `vox-art::rng` exists; value noise in `vox-core::weather` and `vox-world::outdoors`; integer noise in `relief.rs` and `terrain.rs`.

**Recommended, in order:** (1) `ci.yml` on pull requests: `cargo test --workspace --locked` with a cache, S. (2) `cargo check -p vox-client --target wasm32-unknown-unknown` in the same job, S. (3) site typecheck and tests in `edge.yml`, S. (4) `[workspace.lints]` with `clippy::unwrap_used = "deny"` for the server crates (already at zero), then a clippy job, then `-D warnings` once the backlog is cleared, M. (5) `deny.toml`, advisories job, Dependabot, pinned toolchain, S. (6) one cargo-fuzz target for `Tile::decode`, then the others, M. (7) a log macro pair for the servers and `GET /healthz` on host and directory, M. (8) split `world.rs` by message family; optional `aud` in `Claims`, M to L.

## Gameplay
**What is real (server-enforced):** block edits (bounds, palette, 8 m reach, plots, prop blocking, rate limit); a movement distance budget; authority (25 on sign-up, 1 per 10 minutes present, 1 per 200 blocks placed, 60 a day; spent on a plot 20, portal 30, world currency 100, raid 10); plots, portal tickets, voice audience, snapshots.

**Thin:** a world raid is a co-presence timer (two party members for ten one-minute reports). The Crypt, the one dungeon, is an open hall with the objective about 7.5 m from the arrival point, won by one member, with flying and building allowed. World currencies can be minted and sent but spent on nothing. Props run only `light` and `motion`, on the client.

**Only designed:** health, damage, block inventory, respawn; prop `seat`, `door`, `switch`, `readable`, `sound`, `marker` (the wire has no use message); fire, snow and plant collision (`docs/design/block-state.md`).

**Gaps:** no challenge, scarcity, risk, creatures, crafting, block logic, swimming, ladders or in-game tutorial. Water and fire are walk-through decoration. Weather and day/night are visual only. Nothing helps a player find other people's builds. Outside plots any signed-in player can break anything.

**Authority is farmable (checked):** `bins/vox-server/src/world.rs:2142` counts every non-air placement, so placing and breaking one block earns; idling earns 6 an hour.

**Feel:** walk 3.2 m/s, run 6, fly 7, jump 0.7 m, automatic 0.525 m step-up. No coyote time, jump buffering, variable jump or acceleration. Held build repeat is about 4.5 blocks a second against a server allowance of 20; a 1 m cube is 64 quarter-metre clicks. No place or break sound and no particles, though `assets/sounds` holds pop, thud and knock **(checked: `vox-world` loads none)**. The Diablo-style camera with click-to-walk is distinctive and worth keeping.

**Recommended.**
- *First ten minutes (all S):* place and break sound with a small puff; 0.1 s coyote time and jump buffering in `controls.rs`; drag-to-place lines and planes and a 4 × 4 × 4 "metre brush" (the biggest feel fix at this block size); a three-step first-run sequence in the Void that pays for the first plot; count net new cells and pay presence only for a pose that moved.
- *Reasons to return (build these three, each M):* (1) a prop `use` action with `seat`, `door`, `switch`, `readable`, because every later system needs it; (2) visits as the economy: a guestbook and visitor count per plot, the owner earns per distinct visitor arriving by portal, replacing idle income and giving portals and world coins a purpose; (3) real dungeon objectives: multi-stage switch and marker chains needing two players, flight and building off in instances, a timed trophy.
- *Survival health and inventory are deliberately ranked below these:* a large system that competes head-on with Minecraft and adds nothing to the link-in-a-browser pitch.
- *Larger bets (L):* player-authored dungeons (a workshop saved as an instance template; the owner earns when parties clear it); stream raids (a Block Avatar streamer opens a portal, viewers arrive as a party, chat or recorded viewer questions vote on modifiers; real voices only); daily graph-generated expeditions on a seeded atlas tile; weather with stakes once block state lands.

## Graphics
**Today:** Bevy forward PBR, one sun or moon with three shadow cascades to 70 m **(checked)**, ambient plus a CPU-built sky cube as environment map on desktop only, 12 pooled point lights without shadows. Baked light is corner ambient occlusion only, one block of reach; there is no sky light or block light **(checked: none in `vox-core` or `vox-world`)**. TonyMcMapface, HDR and bloom at Medium and up, default 4x MSAA, no depth prepass. Tiles are 128 px in a padded atlas with five mips **(checked: `blocks.rs:31-36`)**. The block shader does parallax (14 steps), normal maps, relief and puddles. Water is alpha-blended and unmerged.

**Weaknesses, most visible first:**
1. Interiors are not dark: caves and rooms get full ambient, lamp light passes through walls, nothing is shadowed past 70 m.
2. Far textures shimmer: the mip chain stops at 8 px a tile, about 30 to 40 m at 1080p (reviewer's arithmetic) against a 128 m view; 8x anisotropy can bleed past the 8 px pad (inference).
3. The handover to far rings pops: a hard cut, cell size doubles, the surface drops 0.1 m a level; sea swell goes flat at the handover (inference from `water.wesl:98-101`).
4. Forests end at 64 m (40 m in the browser) while terrain continues.
5. Rain and wetness ignore shelter: one global wetness uniform, rain with no occlusion.
6. The browser has no environment map, so mirror-smooth water reflects nothing.
7. Performance: `remesh` and `far_rings` each spend the whole `mesh_budget_ms` **(checked: `client/chunks.rs:27`, `client/far_rings.rs:376`)**, so up to 16 ms desktop and 10 ms browser on the main thread; a string hash per visible face (`blocks.rs:622`); parallax and relief run at every distance and on far rings; textures sampled twice; the environment cube is rebuilt on the CPU every six seconds; sea water is 1.1 M faces and 288 MB (measured, `status/render-hot-path`).
8. Correctness: absolute world-metre vertices with no floating origin; `remesh` sums squared chunk distance in `i32` (`client/chunks.rs:22`) where `far_rings` uses saturating `i64`.
9. Fragile shader spots: the seam-free resample compiles only without `BINDLESS` (`block.wesl:208`); lava is detected by `emissive.r > 3.5 * g`; pool tops by the fractional part of world y; `far_march.wgsl` hand-copies Bevy's `View` struct, which a Bevy upgrade can break silently.

**Recommended, in order:** (1) bake sky light and block light into the vertex (nine free bits in the face word; agree the bits with release 0.2's mood bits, `vox-q6h.12`): the largest visual gain, no GPU cost, and it gates rain and puddles indoors, L. (2) a 2D texture array with full mips in place of the atlas: ends shimmer and bleed and deletes the pad and double-sample code, M. (3) cut parallax and relief by distance and give rings a plain variant, S. (4) chunk-local vertices with a per-chunk transform: a floating origin, smaller positions, and a dithered handover through `VisibilityRange`, M to L. (5) water packed, merged coarser, no CPU copy (`vox-cti.28`), with a vertex flag for swell, M. All five work on WebGPU. Cheap extras: one shared mesh budget, a tile-rect table by block id, try `DepthPrepass` and measure, mutate `DistanceFog` instead of re-inserting it, spread the environment-cube rebuild. Bigger: off-thread meshing on native with a binary greedy mesher (`vox-cti.29`), tree impostors in the rings.

## Editor
**Can do:** one block a click within 8 m; place portals and props by ghost and form, with move, turn and resize handles; position spawn, objective, nodes and biome paint by typed coordinates; node recipes as raw JSON; entity undo (100 steps) and Build undo (8 per connection); free-fly camera.

**Cannot do:** box select, fill, replace, copy and paste, mirror, brushes, line and plane tools, measuring, layers, a structure library, sculpting, a history view, or see other editors. Block edits are not undoable.

**Server side is sound:** every Put, Remove and Build goes through `judge` with the role from the directory, fail-closed; stale `expect` refused; values and caps checked. No Basic-to-Advanced escalation was found.

**Bugs:**
1. **Basic portal size limits disagree (checked).** The world allows 4 to 8 by 6 to 16 blocks (`crates/vox-core/src/edit.rs:348`); the directory and the page allow 8 to 16 by 12 to 32 (`bins/vox-directory/src/game.rs:602`, `apps/site/src/features/editor/state.ts:285`). Only width 8 and height 12 to 16 pass all three. The world's numbers look like half-metre-era values that missed the quarter-metre conversion (inference).
2. **Undo wedges (checked in code).** `editor/undo.rs:214-225` pushes back any refused undo that is not `Changed`; a permanent refusal (not yours, blocked) then blocks every older step.
3. **Redo of a Basic portal charges again** (inference: redo is a fresh Create and removal refunds nothing).
4. **A retry after reconnect can double-charge:** the idempotency key includes the connection (the code's own comment says so, `world.rs:1250-1258`).
5. **Build undo is fragile:** lost on reconnect, and wrong where two builds overlap.

**Page problems:** presence is never sent (`Event::Here` is defined and never emitted **(checked)**), so the header always reads "0 here" and there is no offline state; forms go stale after your own drag, so the next Apply is refused as "Changed by someone else"; picking reaches 100 m and a drag 32 m but the server requires 8 m; entity moves are not predicted; the ghost always judges as an Editor with no plots, so Basic users learn "not yours" only after filling the form; no keyboard shortcuts, controller or touch; Remove and Build have no confirm; the entity list is up to 500 unfiltered buttons.

**Code:** `state.ts` is 1,007 lines with about fifteen limits hand-copied from `vox-core` (the cause of bug 1); `EditorPage.tsx` holds 23 `useState` calls; five inspectors repeat the same boilerplate; `ghost.rs` has two near-duplicate systems.

**Recommended, in order:** (1) fix the money and undo bugs: one source for limits (in `vox-core`, generated into TypeScript), drop an undo step on a permanent refusal, no charge on redo, S. (2) make the page truthful: presence and link state, undo depth, forms re-synced when a row's sequence changes, role and plots across the bridge so ghosts and drags preview the real rules, Ctrl+Z/Y, Delete, Esc, M. (3) block operations on existing worlds: box select, then Fill and Replace with server undo, plus single-block undo, M to L. (4) handles and picking for spawn, objective, node and paint, with predicted moves, M. (5) workshops hosting, export and structures, L.

**On the workshops proposal:** the direction is right, the order is not, and the document is stale (it predates the built editor: proposes protocol 9 where the wire is at 12, and a text `command()` and `ToServer::Settings` that were superseded). Rewrite it against the as-built editor; fill and paste should not wait on workshop worlds.

## If only five things get done
1. A pull-request gate: workspace tests, wasm32 check, site typecheck and tests.
2. The editor's portal-limit, undo-wedge and double-charge bugs, and the authority farm.
3. Build feel: place and break sound, jump forgiveness, drag-to-place and a metre brush.
4. Baked sky light and block light, with the texture array straight after.
5. Prop `use` (door, switch, seat, readable), then visits as the economy.

## Not covered
The avatar app beyond lint counts and CI; whether the test suite passes today; browser frame times (unmeasured, `vox-2go.6`, `vox-cti.1`); accessibility; the live site.

Related: `status/render-hot-path`, `status/roadmap`, `status/risks-and-open-issues`, `architecture/controls-and-hud-design`, `architecture/world-editor-design`, `technologies/bounding-volume-hierarchy`.

# Related Concepts
- [Render Hot Path: Measured Meshing Costs and Follow-ups (2026-11-27)](render-hot-path.md): The measured meshing and water costs the graphics findings build on.
- [Design (proposed): The World Editor on the Web](../architecture/world-editor-design.md): The editor as designed and built, which the audit's editor bugs and recommendations are measured against.
- [Design (phases 1-4 built): Block-Game Controls, HUD and Menus](../architecture/controls-and-hud-design.md): Health and inventory are designed there but not built; the audit ranks prop use and visits ahead of them.
- [Player Capacity: An Estimate from the Code (2026-11-28)](player-capacity-estimate.md): How many players a world holds as built, and why pose relay is the limit.
- [Game Modes Only This Project Could Do (Ideas, 2026-11-28)](../project/game-mode-ideas.md): Ten game modes that build on what only this project has, following the audit's gameplay findings.
- [Project Audit (2026-12-05): A Week On, the Look, and What vox.pet Needs](project-audit-2026-12-05.md): The follow-up a week later: what was fixed, what is open, what got worse.
