---
type: Decision
title: "Decision (built): the 0.5.0 features and how they were decided"
description: "0.5.0 (protocol 18; first planned as 0.4.3): witness test character, water simulation and drawing, procedural generation on the planet, health and damage, char decay and far-tile state, copy and paste, planet edges, the voice crate merge; owner delegated open questions to each design's own proposal."
tags: [decision, release, 0.5.0, witness, water, procgen, health, planet-edges, voice]
generated: { by: agent/mcp, at: "2026-12-06T03:32:30Z" }
status: stable
---

# Decision (built): the 0.5.0 features

The owner asked (2026-12-04/05) for one release carrying everything open: the witness, the orbit-fall and portal-loop fixes, water, procedural generation, the four 0.5 designs, and (later) rolling avatar-voice into vox-voice. Each was designed (sonnet), reviewed to PASS, split into haiku-sized beads, each bead written by vox-writer (haiku), reviewed by vox-reviewer (sonnet) and committed separately; lanes ran in separate git worktrees and were merged into one release branch.

## Decisions
- **Protocol 18 for everything.** The witness took 18 (ToClient::Ghost 26); later messages are appended and pinned: ToServer Copy 17, Paste 18; ToClient Health 27, CopyDone 28, Elsewhere 29. Water needs no message (flow travels as Edits under WATER_PLAYER = u32::MAX - 5). 0.4.x clients must update.
- **Open questions in the 0.5 designs** were answered with each design's own proposal (owner's instruction: build as the docs specify); where a doc had no position the lead chose and labelled it (health.md, char-decay decision 6: no far wet look).
- **Water** (docs/design/water.md): levels are block ids water_1..water_8, the source is `water`; integer flow in vox-core::flow, one cell down a pass, no pressure rule; players place water_8 only; generated sea and lakes stay inert until an edit; the open-time rebuild reads only edited chunks on a planet tile (it took 80-120 s before). Drawing: depth colour and opacity per vertex, waves, foam, ring water flat deep, a Detail::water quality level (far key `water`, also in the launcher).
- **Procedural generation** (docs/design/procgen.md): planet version 3 with Params switches; legacy tiles keep version 2 ground (only the landing tile 39,154 was ever kept in production); landforms, steep rock, arches and alcoves, a cave lattice with mouths (TAIL 36, mouths near water rejected), lakes and meandering rivers from the drainage graph, ground cover drawn, client-side deterministic wildlife (six species, original voxel creatures).
- **Witness** (docs/design/witness.md): w1./wt1. credentials, faint ghost, scripts via tools/dev/witness.sh (--directory, --start <world>, the `land` step). It found the portal loop (arrival behind the return doorway: the client now steps out and latches the doorway) and the hello race (a held crossing sent Pose/View before Hello: now gated). The production orbit-fall report was not reproduced locally.
- **Voice crate** (docs/design/voice-crate.md): avatar-voice merged into vox-voice; shared pcm helpers (mean, downmix, rms, level_db, i16/f32 conversions) and a synth module replace copies.

## Consequences
- The official vox pack is version 5 (data changed); its head pointer is uploaded at deploy.
- A planet tile's home.db is not in the R2 backup (no vox/home prefix in vox-data): planet edits may not survive a container restart - to investigate.

# Related Concepts
- [Decision (built): The Planet, Limbo, and Worlds as Files (ADR 0008)](the-planet-and-limbo.md): 0.5.0 builds procedural generation, planet edges and water on the planet this decision made; players now spawn in the yard
- [Voice Analysis and Lip Sync](../architecture/voice-and-lipsync.md): the voice analysis moved from avatar-voice into vox-voice in this release
