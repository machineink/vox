---
type: Decision
title: "Decision (proposed): The Engine Is the Product, Realms Own Play, Planets of Earth Size"
description: "The owner's 2026-12-19 vision: the project is a self-hostable engine for a top-down or first-person action MORPG played like a MUD; accounts are OIDC providers, realms (one deployment, one or more worlds) own characters and all progression, realms federate by identity, signed packs and portals; planets are Earth size or larger, generated, bakeable, with placed cities and campaigns; vox.fail is one realm (ADRs 0023, 0024; epic vox-1eg)."
tags: [decision, proposed, vision, engine, realms, identity, oidc, federation, planet, combat, quests, campaigns]
generated: { by: agent/mcp, at: "2026-12-20T03:04:04Z" }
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
- Planets: `i64` map coordinates, hierarchical generation, regions (default 8 x 8 tiles) as the server unit, ground per zone from the client, the server or a bake, a bake tool, placed templates, city-states as territory, the cylinder shape kept.
- Combat: one core with abilities as data carrying both real-time and turn-based timing; warrior, ranged, magic and stealth; WebSocket kept, latency hidden by design.
- Campaigns: stage graphs of baked and generated stages with checkpoints. Quests: a closed grammar, realm-side progress.
- Frozen (kept buildable): orbit fall, station, far march, ADR 0021 probes.

## Open (realms-and-identity.md section 9)
Combat and PvP defaults, characters per account, the client-generation spike, regions, shape, vox.directory as a public provider, vox.fail's issuers, the repository split, the frozen list, the first milestone.

# Related Concepts
- [Engine and Rendering Audit (2026-12-19): A Top-down MORPG Built Like a MUD](../status/engine-rendering-audit-2026-12-19.md): The audit and measurements that started the conversation.
- [The Product Family: vox.pet First, Then vox.haus, vox.fail and vox.directory](../project/product-family.md): The products this vision reframes: vox.fail becomes one realm.
