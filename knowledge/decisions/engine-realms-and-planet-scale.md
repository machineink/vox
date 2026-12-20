---
type: Decision
title: "Decision (proposed): The Engine Is the Product, Realms Own Play, Planets of Earth Size"
description: "The owner's 2026-12-19 vision and answers: the project is a self-hostable engine for a top-down or first-person action MORPG played like a MUD; accounts are OIDC providers, realms own characters and progression and federate by identity, packs and portals; planets are cube-sphere globes of Earth size or larger, generated, bakeable, with placed cities and campaigns; the orbit fall and far march are archived; vox.fail is one realm (ADRs 0023, 0024; epic vox-1eg)."
tags: [decision, proposed, vision, engine, realms, identity, oidc, federation, planet, combat, quests, campaigns]
generated: { by: agent/mcp, at: "2026-12-20T05:54:43Z" }
status: stable
---

# The engine is the product; realms own play; planets of Earth size (proposed, 2026-12-19)

Records: `docs/decisions/0023-engine-realms-and-identity.md`, `docs/decisions/0024-planet-scale.md`. Designs: `docs/design/realms-and-identity.md`, `planet-scale.md`, `campaigns-and-quests.md`, `combat.md`, `vox-fail-realm-migration.md`. Beads: epic `vox-1eg` (phases), render work `vox-p2k`.

## What the owner said (2026-12-19)
- An action MORPG with a top-down or orbit camera (first person too), more like a MUD: people make areas, shops, quests.
- People should run it themselves; federated worlds. Stay within the technologies in use.
- The orbit fall is a demo. Dungeon instances and open worlds are the product. Planets Earth size or larger, procedurally generated, with the option to pregenerate whole worlds or parts, and to drop in cities, city-states, raid campaigns and checkpoints, generating the rest on the fly.
- Support everything; each operator decides what to use.
- An account is an OIDC provider that signs into a realm; a realm may hold several worlds and is the boundary of one deployment; a realm has characters, inventory, items; published stats originate from the realm.
- vox.fail's accounts and deployment are one realm, an example, not the engine.

## Decided (proposed until the owner accepts the ADRs)
- Layers: account (OIDC, `(iss, sub)`), realm (characters and all progression, trusts a list of issuers), world (a place in a realm). World servers sign in by realm-signed tickets only.
- Progression never crosses realms by default; published stats are realm-signed claims.
- One binary per small realm: vox-directory (identity and/or realm mode) and vox-host, SQLite, optional Litestream.
- Planets: `i64` map coordinates, hierarchical generation, regions (default 8 x 8 tiles) as the server unit, ground per zone from the client, the server or a bake, a bake tool, placed templates, city-states as territory, a true globe: a cube-sphere with (face, i, j) tiles, flat tiles with local down, rotated crossings at face edges (bead vox-1eg.14); cylinders kept only for planets already made.
- Combat: one core with abilities as data carrying both real-time and turn-based timing; warrior, ranged, magic and stealth; WebSocket kept, latency hidden by design.
- Campaigns: stage graphs of baked and generated stages with checkpoints. Quests: a closed grammar, realm-side progress.
- Archived out of the mainline engine as a research track for gameplay ideas: orbit fall, station, far march and the 64-tree's GPU use, ADR 0021's probes (bead vox-1eg.13).

## The owner's answers (2026-12-19)
1. Combat: real time in open worlds; turn-based per world, instance or campaign stage.
2. PvP: zones both ways, opt-in and opt-out; off by default (bead vox-1eg.15).
3. Characters: several per realm account, operator cap, default 4.
4. Client-side ground: run the spike, adopt if it holds.
5. Regions of 8 x 8 tiles per world thread; channels for hot regions.
6. Shape: a true globe (cube-sphere), not the cylinder.
7. vox.directory: a public identity provider for any realm.
8. vox.fail trusts vox.directory, Google, Apple and others from the start.
9. Repository split under realms/vox.fail/, its own epic after the ADRs are accepted.
10. Orbit fall, station, far march, probes: archived out of the mainline engine; research track.
11. First milestone: one realm, a generated planet, the top-down camera, one generated dungeon, real-time melee and ranged, items and loot, one quest chain.

# Related Concepts
- [M1 Plan (2026-12-20): The First Playable Slice as Beads](../status/m1-plan-2026-12-20.md): M1, the first milestone, planned as epic vox-1eg.16.
