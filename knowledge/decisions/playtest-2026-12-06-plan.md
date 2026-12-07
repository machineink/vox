---
type: Decision
title: "Decision: The 2026-12-06 Playtest's Plan in Six Goals (G1-G6)"
description: "The owner's Windows playtest of 0.5.2 became six ordered goals: G1 unblock and observe (built), G2 structure (world.rs split, session state machine, tracing, lints), G3 loading performance, G4 feel, G5 settlements, G6 one connected world with portals and instancing; plus the owner's decisions taken on the way."
tags: [decision, plan, playtest, goals, tracing, portals, instancing, settlements]
generated: { by: agent/mcp, at: "2026-12-07T01:46:58Z" }
status: stable
---

# The 2026-12-06 playtest's plan

The owner played 0.5.2 on Windows 11 (9800X3D, 32 GB, RTX 5080). Liked: the new shaders and light, clouds and weather, villager, deer, frogs, bird, flowers and trees. Problems: drops and stutter in the yard, lag and late shadows on block edits, slow popping loads in flight, the 'say hello first' loop on a second portal return, frozen respawns, slow 'ice skating' movement, no walk animation, fast time, unexplained moves back. The sonnet architect and the opus oracle reviewed the plan; the oracle advised splitting it.

## Goals (beads epics)
| Goal | What | Epic |
| --- | --- | --- |
| G1 | Unblock and observe: the reconnect rules (`decisions/reconnect-and-hello-rules`), the server's no-hello line, perf.json in support bundles, a Windows client zip on every PR | `vox-hdn` (built, PR #132) |
| G2 | Structure: world.rs tests out (`vox-21n.18`), crossing/stream/light/far splits, client session state machine, tracing, workspace lints, a file-size ratchet | `vox-wn9` |
| G3 | Loading performance: meshing off the main thread, one remesh per edit, stream budget and order, fades and far trees, overlay, Tracy, tokio-console | `vox-0br` |
| G4 | Feel: movement speeds and acceleration, walk animation from ground speed, clock jumps | `vox-2xn` |
| G5 | Settlements generated on the planet, and the old structures' scale | `vox-2gt` |
| G6 | One connected world: portal technology and instancing (design first) | `vox-f44` |
| Later | Coordinates and teleport, orbital drop anywhere, drag building, prefab parts, HUD weather glyphs, map, pixel hearts | `vox-ubp` |

## Owner's decisions (2026-12-06)
- Split into ordered goals; a targeted fix for the reconnect loop first, the state-machine refactor after (G2).
- One PR per goal, one commit per bead; nothing merged or tagged by agents. Fixed Windows builds reach the playtester as the PR's CI artifact (`.github/workflows/pr-windows.yml`).
- `tracing` becomes the servers' logging base (G2); Tracy and tokio-console stay opt-in features, never in production.
- Teleport: everyone may, behind a per-world `"teleport": true`, on for the planet during playtests.
- The planet day stays 24 minutes (`day_s` 1440).
- Buildings are generated (G5): a small settlement or farm on most land tiles, villages every few tiles, scattered ruins and cabins. Prefab parts stay a bead.
- All areas (Limbo, the planet, islands, sea, orbit, dungeons) should be one traversable world; portal technology is a core mechanic and instancing is key (G6).
- `vox-lo1.22` closed (0.5.x shipped) so the audit beads unblock; `vox-lo1.18` (light batching) stays open.
- Models: haiku (high) writes code and scripts, sonnet (high) reviews and designs, the opus oracle at gates; lighter test runs (filtered per bead, the workspace once per goal).

## Related

- [The client's reconnect and Hello rules](reconnect-and-hello-rules.md): what G1 built.
- [Project audit 2026-12-05](../status/project-audit-2026-12-05.md): the practice findings G2 follows.
- [Current state](../status/current-state.md)
