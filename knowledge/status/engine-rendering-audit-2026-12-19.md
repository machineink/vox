---
type: Analysis
title: "Engine and Rendering Audit (2026-12-19): A Top-down MORPG Built Like a MUD"
description: "An audit of main at c9a8c530 against a new direction (an action MORPG with a top-down or orbit camera, played like a MUD with player-made areas, shops and quests): the renderer is built for a first-person horizon, the far field and High's post stack are the measured costs, characters are the next wall, and the MORPG core (combat, inventory, quests, capacity) is missing; filed as epic vox-p2k."
tags: [status, audit, analysis, rendering, performance, camera, morpg, mud, recommendations, capacity]
generated: { by: agent/mcp, at: "2026-12-20T03:04:04Z" }
status: stable
stale_after: 2027-02-18
---

# Engine and rendering audit (2026-12-19)

Full text: `docs/design/audit-2026-12-19-engine-rendering.md`. Main at `c9a8c530` (0.8.5). Method: claude-fable-5-2 as rendering co-analyst (near field; far field, sky, shadows, post), a Sonnet gap analysis for the MORPG/MUD direction, a Sonnet architecture scout, the lead's measurements on a Radeon 890M (`status/topdown-frame-measurements-2026-12-19`), and the report assembled by Sonnet at high thinking. Nothing in the engine was changed.

## The direction
An action MORPG seen from above (top-down or orbit), more like a MUD: players make their own areas, shops and quests. See `project/product-family`.

## Findings
1. **The renderer is set up for a first-person eye that sees the horizon.** The top-down camera exists (`CamMode::Diablo`, zoom 4 to 45 m, tilt 38 to 62 degrees, `crates/vox-world/src/client/camera.rs:85-91`) but the default is first person (`client/mod.rs:577`). From above no ray reaches the horizon; nothing past about 52 m from the player is on screen.
2. **Far field (measured):** on the planet the rings cost half the Diablo frame (28.1 to 14.0 ms) while never on screen. Cheap fixes: a far plane fitted to the zoom, rings off for the top-down profile.
3. **Shadows and post (measured):** High's HDR, bloom, depth of field, grade and 4x MSAA cost about 14 ms per frame at 1080p on the iGPU; about 4 ms more does not scale with pixels (likely the three 2048-pixel cascades, `crates/vox-world/src/outdoors.rs:1982-1991`, the first of which, 0.1 to 7 m, a top-down camera never sees). The depth of field focuses at 12 m (`bins/vox-client/src/lib.rs:668-677`) and does nothing from above.
4. **Shared materials rewritten on timers** (cloud-shadow drift, `outdoors.rs:2618-2636`; Bevy 0.20.1 then re-extracts and re-specialises every mesh using it): real by reading, not visible in the A/B. A cheap fix, not first.
5. **Characters are the next wall (estimated):** each model is 39 to 44 separate meshes with no skin; unused face parts are hidden by zero scale and still submitted (`crates/vox-world/src/pose.rs:320-323`). Near-size oaks average 123,166 quads.
6. **The MORPG core is missing:** no combat (no ability or hit messages; agents have no health), no server inventory or items on the wire, no quests, client-trusted movement with a speed budget only. Strong MUD base: agents with behaviour trees, dialogue, NPC shops, laws and zones, Luau triggers, the editor, workspaces, listings and releases.
7. **Capacity:** poses still go to every player in a world (`bins/vox-server/src/world/message.rs:312`), all world logic shares one 100 ms tick on one thread, and there is no load tester (`status/player-capacity-estimate`).

## Recommended order (beads)
Epic **`vox-p2k`** (label `audit-2026-12-19`), item n is `vox-p2k.<n>`: measure first (frame-log columns for every pass, a committed top-down bench, a bot load tester), then the cheap top-down wins (far plane, Diablo as default, a top-down profile, cascades fitted to the zoom, env map filtered once, the post stack by tier, the material rewrites), then cheaper blocks and characters, a column-shaped view (protocol bump), plants, the mesher, one mesh per character, then the MORPG core (agent health, abilities with rewind, inventory and trade, quests, authoring panels, a tick governor). Related open beads: `vox-6iq.1.16`, `vox-6iq.1.17`, `vox-9qu`, `vox-21n.2`.

## Superseded in part (later the same day)
The owner kept and enlarged the planet (Earth size or larger) and reframed the project as an engine with realms: `decisions/engine-realms-and-planet-scale`, ADRs 0023 and 0024, epic `vox-1eg`. Only the orbit fall, the station, the far march and the probes are frozen; the far field is off in the top-down profile and replaced by a generated horizon in first person.

## Owner decisions flagged (not decided)
A column-shaped `View` (wire protocol bump), the character asset format (one rigid-skinned mesh), ADR 0021's probes depend on the far field a top-down world would drop, and freezing the orbit fall and the planet's far field for this product.

## Drift found
AGENTS.md says wire protocol 20; the code says 21 (`crates/vox-core/src/wire.rs:75`). `light_send_step` is called twice in a row in the tick (`bins/vox-server/src/world.rs:172-173`). A comment at `client/controls.rs:156` calls the Diablo camera the default.

# Related Concepts
- [Frame Times for the Top-down Camera, 2026-12-19 (Radeon 890M)](topdown-frame-measurements-2026-12-19.md): The measurements this audit's ranking rests on.
- [Project Audit (2026-12-05): A Week On, the Look, and What vox.pet Needs](project-audit-2026-12-05.md): The previous audit; its open graphics items (browser post stack, MSAA) recur here.
- [Player Capacity: An Estimate from the Code (2026-11-28)](player-capacity-estimate.md): The capacity estimate the MORPG gap analysis re-confirmed.
- [The Product Family: vox.pet First, Then vox.haus, vox.fail and vox.directory](../project/product-family.md): The product direction the audit was judged against.
- [Orbit Fall Frame Log, 2026-12-09: Rings Missing Above 512 m, 11,500 Ring Entities](orbit-fall-capture-2026-12-09.md): The earlier ring-entity capture; the top-down camera pays for rings it cannot see.
- [Decision (proposed): The Engine Is the Product, Realms Own Play, Planets of Earth Size](../decisions/engine-realms-and-planet-scale.md): The vision that supersedes this audit's freeze list in part.
