---
type: Decision
title: "Decision (proposed): One Connected World, Portal Kinds and Instancing (ADR 0020, G6)"
description: "Proposed (ADR 0020, docs/design/one-world.md): every area is a node of one world graph with host-free addresses; crossings are portal kinds (linked, one-way, edge, fall, instanced, summoned) with one shape; instancing is a policy on a template; seamlessness in three steps; no protocol bump; the first slice is the owner's choice, orbital drop anywhere recommended after measuring a crossing."
tags: [decision, proposed, portals, instancing, travel, g6, adr-0020]
generated: { by: agent/mcp, at: "2026-12-08T10:59:44Z" }
status: draft
---

# One connected world (proposed)

Note `docs/design/one-world.md`, ADR `docs/decisions/0020-one-world-portals-and-instances.md`, epic `vox-f44`. Owner (2026-12-06): all areas in one traversable world; portal technology is a core mechanic; instancing is key. Opus gate GO WITH CHANGES applied.

## Proposed
- **Graph**: nodes are planet tiles, hand-built worlds, templates and instances; places (the yard, settlements) are not nodes. Addresses `urn:vox:world:<id>` (ADR 0010), resolved by the directory into a ticket's locator; today's `url` fields keep working.
- **Portal kinds**: linked, one-way, edge, fall, instanced (party, player, shared with cap), summoned; each runs prepare, connect, cross with motion, fall back safely; motion and frame carried, not inventory.
- **Instancing as a policy on a template**: scope, lifetime, empty_for, persist (none/run/forever), players, per_hour; the host keeps `most`. A `Return` crossing asks the directory for the way back; Limbo is the fallback.
- **Seamlessness in steps**: (1) today's reconnect made invisible (promote the prepared watcher socket with Hello and the ticket: no protocol bump, falls back to a redial), (2) one connection through the gateway, (3) shared far fields only where space is continuous.
- **Already settled elsewhere**: the stalls and loops (fixed 0.5.3, `decisions/reconnect-and-hello-rules`); the clock on the drop (fixed 0.5.6, `decisions/movement-feel-g4`).
- **First slice: the owner's choice.** Measure a crossing first; recommended: orbital drop anywhere (station console pick, hourly limit on new tiles, ocean picks land on the nearest land). Socket promotion second, or first if a crossing takes seconds.

## Related
- [The playtest's plan](playtest-2026-12-06-plan.md)
- [Settlements (G5)](planet-settlements-g5.md)
