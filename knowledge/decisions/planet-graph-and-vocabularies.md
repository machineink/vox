---
type: Decision
title: "Decision: a planet graph of generated sites, per-world vocabularies, weather by presence, refinement by Claude"
description: "The planet generator places sites with roles from a per-world vocabulary, drawn at once from stock recipes and refined by Claude ahead of players; local weather simulates only on tiles with players, under a regime the vocabulary picks per area."
tags: [decision, proposed, planet, world-graph, generation, claude, vocabulary, weather]
generated: { by: agent/mcp, at: "2026-12-05T12:40:44Z" }
status: draft
---

Decided with the owner on 2026-12-05 (bead `vox-d7v`). Design: `docs/design/planet-graph.md` (proposed, nothing built).

## Decisions

- **Planet graph.** The planet generator emits world-graph nodes: groups (settlements) and members with roles, at `intent` detail, as a pure function of the seed, the planet map and the world's vocabulary. Never stored.
- **Roles, not kinds.** A blacksmith is `role: "smithy"` on a node of kind `house`; `vox_graph::Kind` stays the shape vocabulary.
- **The generator is generic; the words are data.** `vox-core` knows only terrain needs (a closed, append-only list), group structure, sizes and scores. Each world names a vocabulary file (group types, roles, needs, climate bands, stock recipes, `about` and `style` text for Claude). It can come in a signed pack. A tile records the vocabulary's content hash, so editing it changes only tiles made afterwards.
- **Stock recipes** from the vocabulary draw every marker at once; a world never waits for a model.
- **Claude refines ahead of players** in `vox-forge` (background, never on a world thread), reusing library recipes first; output is checked like a player's Build, reviewed by a person at first, then stored once per planet (`atlas-<id>.db`) and expanded locally by everyone.
- **Roles are gameplay facts** in `vox-core`, known before any art is refined.
- **Weather by presence.** The planet formula covers everywhere at no running cost. A tile's local simulation runs only while players are in it (Live); a running tile with no players (kept, watched, idle grace) does one coarse `catch_up` a minute (Coarse); a stopped world catches up on open, as now. 60-second hysteresis; lightning only in Live. Watchers do not count as presence.
- **Regimes per area.** A closed, append-only list of weather models (`standard` = today's physics, others later); a regime is a model plus clamped numbers; the world's vocabulary maps areas (biome tag, group type) to regimes, one per tile; neighbouring tiles with different regimes meet on the formula at their open edges.
- **Sites read climate.** `sites::plan` samples the formula over a year (48 reads) for a climatology; needs gain `snowy`, `wet`, `dry`, `windy`, `stormy`; roles may have stock variants by climate; Claude gets the climatology.

## Choices the design makes (owner may change)

- Buildings go only on nearly flat ground, on a foundation, with the air above the floor cleared; `planet::column` and `planet::VERSION` are untouched.
- A group lies inside one tile, at least 32 m from its edges.
- Recipe-less container nodes (village) may span a tile (`MAX_CONTAINER_SIDE`, 1,024 blocks); building nodes keep `MAX_SIDE` 64.
- Edited (stored) chunks win; a refinement over an edited footprint is applied only as an undoable Build.
- Weather by presence (phase W1) needs no sites and is the first thing to build.
