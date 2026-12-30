# ADR 0020: One connected world: a world graph, portal kinds and instancing

- **Status:** proposed; opus gate GO WITH CHANGES applied (2026-12-08); awaiting the owner's choice of the first slice
- **Date:** 2026-12-08
- **Decider:** the owner
- **Design:** [one-world.md](../design/one-world.md)
- **Builds on:** [ADR 0004](0004-seamless-transitions.md) (make-before-break crossings),
  [ADR 0005](0005-traversing-servers.md) (neighbour links, the gateway),
  [ADR 0008](0008-the-planet-and-limbo.md) (the planet, Limbo),
  [ADR 0010](0010-urns-for-every-resource.md) (URNs)
- **Beads:** epic `vox-f44` (design `vox-f44.1`; typed link events `vox-f44.2`)

## Context

On 2026-12-06 the owner said they like the different areas but want them all in one world and
traversable, that the portal mechanic is important and must be fleshed out, and that instancing is
key.

Today the areas are Limbo, the planet `home` and its tiles, the islands, the dark sea, orbit and
the Crypt's instances. Each way between them is a separate mechanism ending in one call
(`send_on`) and one client step (`WorldClient::travel`): doorways with tickets, tile edges, the
way down from orbit, Limbo respawn and party instances. Each crossing opens a new connection, packs
can drop the carried scene, a stopped world holds you at the sill, a dungeon door cannot prepare,
addresses are ports and paths, the way down lands on one tile, and orbit's clock differed from the
planet's (fixed in 0.5.6: a world with `planet_below` takes the planet's clock). The playtest's stalls and
loops were traced and fixed in 0.5.3 (knowledge `decisions/playtest-plan-in-six-goals` and
`decisions/reconnect-and-hello-rules`). Instances exist only for raid parties and are not saved.

## Decision

1. **A world graph.** Every area is a node: a planet tile, a hand-built world, a template, or an
   instance. Every way between nodes is an edge with a kind. A place on a tile (the yard, a village)
   is not a node.
2. **Addresses name no host.** A node is `urn:vox:world:<id>` (ADR 0010), a tile adds `i,j`, an
   instance adds a random id. The directory resolves an address to a locator and signs it into the
   ticket. Clients dial only locators the directory gave. Levels keep their `url` fields, read first.
3. **Portal kinds** are linked doorway, one-way, edge, fall, instanced and summoned. They share one
   sequence (prepare, connect, cross with motion, fall back safely) and differ in who may use them,
   what the far side needs and what is shown while they open.
4. **Instancing is a policy on a template**: `scope` (party, player, shared with a cap, owner),
   `lifetime`, `empty_for`, `persist` (none, run, forever), `players` and `per_hour`. A copy is
   reserved when you near its door, so it can prepare. `Return` asks the directory for where you
   came from, and Limbo is the fallback.
5. **Crossings carry motion and frame only.** Inventory and health stay in the directory. Nodes
   that share a planet frame share a clock (done for orbit and `home`, 0.5.6).
6. **Seamlessness in three steps**, each built only when needed: (1) today's ticketed hand-off made
   invisible (the prepared watcher socket promoted to a player, no scene drop when packs match,
   early reservation); (2) one socket through the gateway (`gateway.md`); (3) far fields shared
   where space is continuous, and an echo only at a doorway.
7. **First slice: the owner's choice, after measuring a crossing** (bead 0, the witness
   portal-return, `Through` to `Ready`). Recommended: **orbital drop anywhere** (you pick the
   target tile; the server's `over_down` computes it from the pick; an hourly limit on newly made
   tiles per account; an ocean pick lands on the nearest land). It reuses the way down, the hold
   and tile waking, and needs no protocol change. Socket promotion (with typed link events,
   `vox-f44.2`) is the second slice, or the first if a crossing takes seconds. Instance policy
   follows.
8. **No protocol bump.** `Hello` exists; a promotion-aware client talking to an old server sees
   its socket close and redials, as it does today. Servers deploy first. A forced bump would make
   every 0.5.x client refuse until updated.

## Consequences

- **Good:** one mechanism for every crossing; instancing becomes data, not a dungeon special case;
  the same client work serves the gateway later; no host or port in a level.
- **Costs:** a promotion path on the server that must repeat the join's checks and move a watcher
  to a player slot (`connection.rs`, `join.rs`); a client that takes a second `Welcome` on one
  socket; per-account instance limits and reservation to
  keep spam in check; personal spaces need storage and restore work on vox.fail.
- **Risks:** reservation makes copies before anyone enters, so an unused one must expire quickly;
  a promoted watcher is a new way to join, so it is a new place for a ticket bug.
- **Open (owner):** the second slice (an instanced personal space, with `forever` persistence
  costed first); how freely you may choose a drop target; who may make summoned portals; whether a
  deploy ends a raid (true today, since `run` persistence is not built; build `run` before long
  dungeons). The note recommends an answer to each.

## Alternatives considered

| | Option | Verdict |
| --- | --- | --- |
| A | Keep separate mechanisms for doorways, edges, falls and dungeons | Rejected: each new area or kind repeats the seams. |
| B | One huge world with everything in it | Rejected, as in ADR 0004 option B and ADR 0008 option A: different skies and clocks, one server, positions that lose precision. |
| C | Go straight to the gateway | Deferred: it is the end state (ADR 0005), but it needs the envelope and a bump; step 1 is the same client work and ships alone with no bump. |
| D | Instances as a special case of party dungeons | Rejected: personal and shared copies would need a second mechanism. |
| E | Addresses by host and port | Rejected: they change with deployment, and the client would dial a name a level gave it. |
| F | A graph with policy data, reservation and a promoted socket | **Proposed.** |
