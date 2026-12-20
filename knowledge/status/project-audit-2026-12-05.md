---
type: Analysis
title: "Project Audit (2026-12-05): A Week On, the Look, and What vox.pet Needs"
description: "A code-read audit of main at f3912f87 (0.4.3): the pull-request gate and three bugs fixed, the code doubled with practice lagging (13k-line world.rs, no lint or supply-chain policy, blind servers), a flat picture on a nearly idle GPU, and no creature of any kind; recommendations are for after release 0.5.0, filed as epic vox-21n."
tags: [status, audit, analysis, engineering, rendering, shaders, light, characters, vox-pet, recommendations]
generated: { by: agent/mcp, at: "2026-12-20T01:04:54Z" }
status: draft
stale_after: 2027-02-04
---

# Project Audit (2026-12-05)

Full text: `docs/design/audit-2026-12-05.md`. `main` at `f3912f87`, release 0.4.3. Method: three read-only reviews (rendering and shaders, engineering practice, characters and the vox.directory ADRs); the lead re-read the items marked **(checked)** and looked at the committed pictures. Nothing was built, run or profiled; frame times are quoted from the repository's own documents. Follows `status/project-audit-2026-11-28`.

**vox.pet** was confirmed by the owner the same day as one creature you keep and care for, browser and phone first; vox.haus is still an assumption. See `project/product-family`.

## When, and the work (beads)
The owner's direction (2026-12-05): these recommendations are for **after the next release**, 0.5.0 (light part 2, bead `vox-lo1.22`). Filed as epic **`vox-21n`** (20 beads, label `audit-2026-12-05`), every one blocked on `vox-lo1.22`. Findings the 2026-11-28 audit already filed stay under `vox-6iq`; notes were added to `vox-6iq.1.9`, `.1.11`, `.1.12`, `.3.2`, `.3.3`, `.3.9`, and `vox-6iq.3.5` and `.3.8` were closed as already done.

| Order | What | Beads |
| --- | --- | --- |
| 1 | The vox.pet design, and phone measurements | `vox-21n.9`, `.13` |
| 2 | Prepass, screen-space occlusion, a new resolve, measured; then water | `vox-21n.1`, `.6` |
| 3 | Wind, cloud shadows, grass tint | `vox-21n.3`, `.4`, `.7` |
| 4 | Spikes: the stage in `vox-world`, a client light field in a room, voxels not meshes | `vox-21n.10`, `.11`, `.12` |
| 5 | The creature as a URN resource; a pet's clip set | `vox-21n.14`, `.15` |
| 6 | Practice: `world.rs` tests out, then lints, supply chain, logs, health | `vox-21n.18`; `vox-6iq.1.5`, `.1.7`, `.1.9`, `.1.10`, `.1.12` |
| Later | Shell fur and eyes, traced light in a room, moon phases, restore drill, layout table | `vox-21n.16`, `.17`, `.8`, `.19`, `.20` |

Small fixes: `vox-21n.2` (no MSAA at Low and mobile), `vox-21n.5` (lava by flag). Two that touch nothing light part 2 touches went in their own pull request at once: anisotropic filtering on the material arrays and the browser post-stack comments.

## Verdict
- **Engineering:** the gate exists and three bugs are fixed; the code doubled in a week (99k to 199k lines of Rust, 530 commits) and the practice round it did not.
- **Graphics:** good materials and right authored values on top of light that nothing occludes; the renderer is CPU-bound with the GPU nearly idle, and little has moved to the GPU.
- **Characters:** the strongest asset, best lit only in the desktop avatar app; every animal is a person-shaped biped.
- **vox.pet:** there is no creature (no self-moving entity, needs, touch or persistence; Luau cannot move anything).

## Since 2026-11-28
- **Fixed:** Rust gate on pull requests (`.github/workflows/ci.yml`); authority farm #50, portal limits #51, undo wedge #52; panic hooks in server, host, directory; the per-face string hash; the BINDLESS-only resample; `i32` chunk distance.
- **Partly:** far shimmer (arrays with full mips, but plain trilinear samplers, `crates/vox-world/src/materials.rs:180` **(checked)**); wetness and shelter; decoder tests.
- **Open:** lint policy, `deny.toml`, Dependabot, toolchain pin; health and metrics routes; token audience; 755 packages with 52 duplicated names; sky and block light (light part 2, designed); the near/far handover; forests ending at 64 m; no browser environment map; two full mesh budgets; parallax at every distance; lava by colour ratio; the hand-copied `View`.
- **Worse:** `bins/vox-server/src/world.rs` is 13,069 lines (about 5,600 before its tests) **(checked)**; 136 bare prints in the three servers.
- **Housekeeping:** P0 `vox-lo1.24` (re-sign `vox.signed`; main red until then); `vox-l14` delivered by `dc2a511d` but unclosed.

## New graphics findings
1. The browser runs HDR, bloom, grade and defocus though the comments said it does not: the gate is `>= Medium` and wasm defaults to Medium (`bins/vox-client/src/lib.rs:208`, `:586-590`) **(checked)**.
2. No anisotropic filtering on the material arrays; the legacy atlas has 8x **(checked)**.
3. Far rings pay the whole block shader (parallax, relief) and cast shadows.
4. A charged red block may meet the lava test `e.r > 3.5 * e.g` (`assets/shaders/block.wesl:284-287`, `:421`) (inference).
5. 4x MSAA at every level, since no `Msaa` is set; it rules out Bevy's screen-space occlusion.
6. Fog components re-inserted every frame; auto quality never steps back up; volumetric fog unjittered.

Absent (grepped): screen-space occlusion, temporal or post anti-aliasing, contact shadows, depth prepass, `VisibilityRange`, light probes, water refraction and shore foam, wind sway, cloud shadows, moon phases, edit particles, rim light or outline on characters in worlds.

## Recommendations for the look
The fact to design round: islands 14.4 ms a frame, GPU opaque pass 1.9 ms (`docs/design/teardown-look-and-light.md`). Add GPU or baked work, not main-thread work.
- **Small:** 8x anisotropy on arrays; parallax and relief by distance with a plain ring material; MSAA off at Low and mobile; lava and pool tops by flag; mutate fog instead of re-inserting.
- **Next:** trade MSAA for a depth prepass, screen-space occlusion and a temporal or SMAA resolve (then water depth colour, refraction, foam, a dithered handover), measured native and WebGPU; wind sway in `block_vertex.wesl`; cloud shadows from the weather's cloud field; tree impostors past 64 m; a biome tint to break flat grass.

## Outside the box
1. **vox.pet as the place the expensive look is affordable:** in an 8 to 16 m room the light field runs whole on the client, cascades are the avatar app's, and the far field's voxel ray traversal (`tree64`, `far_march.wgsl`) can be tried as a near-field light pass. Room, house, world is then one renderer at three bounds.
2. **A stop-motion miniature:** stepped clips, per-voxel wobble and bevels already exist; add tilt-shift, a soft warm key and grain.
3. **Ship voxels, not meshes:** characters are code-built yet ship as 3 to 4 MB `.glb` (213 MB); mesh and bevel on the device with wasm-safe `vox-art`.
4. **The pet as the account's passport:** a URN resource (ADR 0010) with entitlements (ADR 0013) that travels between products.
5. **A coat you want to touch:** shell fur on `hair` surfaces, tracking eyes, rim light, squash and stretch from the jiggle springs.
6. **A window on the owner's real weather and time** (`planet::sky`), with moon phases.
7. **It can hear you:** `avatar-voice` laugh and sing detection, no new analysis.
8. **Postcards** rendered on the server with the snapshot modes.
9. **One stage:** move the studio look from `bins/vox-avatar/src/scene/` into `vox-world` as a render profile.

## vox.pet gaps, in blocking order
A creature entity; a four-legged body (all 35 animals use the 10-joint person rig); a touch loop; state that lasts; reach (55.6 MB wasm, WebGPU only, no phone measurement); tone (half the 124 shared clips are streamer satire and combat).

## Not covered
Whether tests pass today; anything played or profiled; the site and editor pages; the launcher; accessibility; the animals and navigation designs, which were not on the audited branch.

# Related Concepts
- [Project Audit (2026-11-28): Engineering Practice, Gameplay, Graphics and the Editor](project-audit-2026-11-28.md): The earlier audit whose findings this one re-checks, item by item.
- [World Lighting and Post-Processing As Built (vox-client, 0.4.3)](../architecture/world-lighting-and-post.md): The lighting model as built, which the graphics findings and recommendations are measured against.
- [The Product Family: vox.pet First, Then vox.haus, vox.fail and vox.directory](../project/product-family.md): The products the recommendations are framed for.
- [Render Hot Path: Measured Meshing Costs and Follow-ups (2026-11-27)](render-hot-path.md): The measured meshing costs behind the rule that new work should be GPU or baked work.
- [Decision: The Cat Family (25 Cats, Shared Cat Props and Emotes)](../decisions/cat-family.md): The cat family is the nearest thing to pet content the audit found.
- [Decision (proposed): vox.directory as the Platform (ADRs 0009-0017)](../decisions/vox-directory-platform.md): URNs and entitlements are the mechanism suggested for a creature that travels between products.
- [Engine and Rendering Audit (2026-12-19): A Top-down MORPG Built Like a MUD](engine-rendering-audit-2026-12-19.md): The follow-up audit (2026-12-19) for the top-down MORPG direction.
