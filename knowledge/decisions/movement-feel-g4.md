---
type: Decision
title: "Decision: Movement Feel, Gait and One Planet Clock (0.5.6, G4)"
description: "G4 (0.5.6): walk 4.5, run 7.5, fly 9 (8 up) m/s, jump 0.9 m, ground acceleration 40 and deceleration 60 m/s^2, turn rate 25, milder cover/crown/biome slowdowns, all in client/feel.rs under the server's move check; the clip follows measured speed (Idle/Walk/Run/Fall at a pace); orbit takes the planet's clock over the tile below."
tags: [decision, movement, animation, clock, vox-world, g4]
generated: { by: agent/mcp, at: "2026-12-08T04:45:46Z" }
status: stable
---

# Movement feel, gait and one planet clock (G4)

Epic `vox-2xn`; notes `docs/releases/0.5.6.md`. The playtest found movement slow and like ice skating, no walk animation, and time jumping.

## Decisions
- **Numbers in one place**: `crates/vox-world/src/client/feel.rs`. Walk 4.5, run 7.5, fly 9 m/s sideways and 8 up, jump 0.9 m, turn rate 25/s; ground acceleration 40 and deceleration 60 m/s^2 (a third in the air; flight instant); cover slows to 0.9, crowns 0.6, a biome to 0.9 at most. The editor's flight stays 7 m/s.
- **Within the server's move check** (`vox_core::moves::MAX_SPEED` 11, `MAX_RISE` 9): defaults and the clamped `VOX_FEEL_*` overrides (desktop only) stay under them with the 1 m/s player push included; compile-time asserted.
- **Gait from measured speed**, not keys: Idle below 0.3 m/s, Walk to halfway between walk and run, then Run, each at a pace (clamped); Fall (or Jump) in the air until landing; `LocalAvatar.walking` keeps its old meaning for the avatar app.
- **One planet clock**: `outdoors::planet_clock`; on a tile it reads the player's column, and a world with `planet_below` (orbit) reads the column it hangs above. Tile edges never jumped (a 200th of a day per tile); the drop from orbit did. The day stays 24 minutes (owner, 2026-12-06).

## Related
- [The playtest's plan](playtest-2026-12-06-plan.md)
- [Loading work (G3)](loading-g3.md)
