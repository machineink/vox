---
type: Game System
id: waypoints
title: Waypoints
description: Named places you find by walking within 4 m, then travel between from the pause menu, on one world or across a planet's tiles. One free trip is allowed just after arriving.
tags:
  - travel
  - server
  - worlds
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/waypoints.md#L1-L32"
    title: Player behaviour
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/waypoints.md#L33-L58"
    title: How it works
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/waypoints.md#L59-L79"
    title: Choosing where to spawn
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/waypoints.rs#L214-L257"
    title: The checked trip
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/waypoints.md#L93-L154"
    title: On the planet
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/waypoints.md#L166-L171"
    title: Not built
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/travel.rs#L207"
    title: Spawn jump time
links:
  - rel: relates-to
    to: world-crossings
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: planet-home
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: limbo
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: hud-and-menus
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# For a player

Walking within 4 m of a waypoint finds it. Standing at one you found, the pause menu has **Travel**: up to nine others, nearest first, with a map. A trip veils the screen and holds you until the ground has loaded, at most 10 s. A "?" points to the nearest unfound one within 200 m.[^s1][^s2]

Found waypoints are kept per account. A guest's last only while in that world.[^s1]

# The server decides

You must stand at a waypoint you found (or use the free trip), have found the destination, and be alive. A refused trip gets no answer. A trip resets the move check and fall, so it is not fall damage.[^s4][^s2]

# Where to spawn

After any arrival you get one free trip from anywhere, within 15 s. From Limbo you choose a planet, then a found waypoint.[^s3][^s7]

# Planets

Each tile is its own world. Found names are also kept in the planet's database, so a waypoint found on one tile is a destination from all of them; the trip to another tile goes by ticket, like a portal. Home has a shrine in each land biome the generator makes there (not ash wastes or beach), and Ember, Lumen and the Moon have shrines round their landings.[^s5]

# Not built

Travel between worlds that are not tiles of one planet, costs or cooldowns, party travel, more than nine on the map, and a waypoint tool in the web editor. Only editors place them.[^s6][^s2]

[^s1]: [Player behaviour](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/waypoints.md#L1-L32)
[^s2]: [How it works](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/waypoints.md#L33-L58)
[^s3]: [Choosing where to spawn](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/waypoints.md#L59-L79)
[^s4]: [The checked trip](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/waypoints.rs#L214-L257)
[^s5]: [On the planet](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/waypoints.md#L93-L154)
[^s6]: [Not built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/waypoints.md#L166-L171)
[^s7]: [Spawn jump time](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/travel.rs#L207)

## Related

- relates-to: [World crossings](../systems/world-crossings.md)
- relates-to: [Home](../worlds/planet-home.md)
- relates-to: [Limbo](../worlds/limbo.md)
- relates-to: [HUD and menus](../systems/hud-and-menus.md)
- part-of: [vox-server](../programs/vox-server.md)
