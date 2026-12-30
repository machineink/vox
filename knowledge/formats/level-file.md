---
type: Data Format
id: level-file
title: Level file (JSON)
description: A level is a JSON file of boxes and single blocks by name, plus world settings, doorways and agents. Hand-built worlds are authored here and converted to world folders.
tags:
  - data-format
  - levels
  - worlds
  - json
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/level.rs#L1-L41"
    title: File shape
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/level.rs#L52-L213"
    title: Entities and settings from the world object
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/level.rs#L223-L244"
    title: Box and bounds limits
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/level.rs#L246-L350"
    title: apply, load and fill
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/world.rs#L323-L328"
    title: Default bounds
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/src/main.rs#L1-L24"
    title: Converter
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/blocks.rs#L754-L767"
    title: Client reads JSON levels
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/levels/yard.json#L1-L13"
    title: An example level
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L69-L107"
    title: Which seed wins
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/portals.rs#L395-L402"
    title: A portal echo loads a level
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_void.py#L22-L25"
    title: Builder of the Void
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_islands.py#L19-L22"
    title: Builder of the islands
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_sea.py#L14-L17"
    title: Builder of the sea
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_orbit.py#L30-L33"
    title: Builder of the orbit station
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_limbo.py#L11-L14"
    title: Builder of Limbo
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_moon_base.py#L13-L16"
    title: Builder of the moon base
  - id: s17
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_waypoint_shrines.py#L75-L83"
    title: Builder of the waypoint shrines
  - id: s18
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/levels/void.json#L9-L9"
    title: A level with camera settings
  - id: s19
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_void.py#L162-L162"
    title: The void builder calls rescale
  - id: s20
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_islands.py#L612-L612"
    title: The islands builder calls rescale
  - id: s21
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_sea.py#L246-L246"
    title: The sea builder calls rescale
  - id: s22
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_orbit.py#L509-L509"
    title: The orbit builder calls rescale
  - id: s23
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_limbo.py#L52-L52"
    title: The limbo builder calls rescale
  - id: s24
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_moon_base.py#L104-L104"
    title: The moon_base builder calls rescale
links:
  - rel: supports
    to: world-folder
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: world-editor
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: block-catalogue
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: relates-to
    to: adr-0008-the-planet-and-limbo
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

A level file (`data/levels/*.json`) describes a hand-built world: boxes of blocks and single blocks by name. It is read by `vox_core::level`.[^s1]

```json
{ "name": "yard", "boxes": [ { "block": "grass", "from": [-20,-1,-20], "to": [20,-1,20] } ],
  "blocks": [ [0, 0, 0, "stone"] ] }
```

[^s1]

| Key | Meaning |
| --- | --- |
| `name`, `about` | Text about the level |
| `bounds` | `{"lo", "hi"}` in blocks, `hi` exclusive. Without it: 1,024 x 256 x 1,024 blocks |
| `boxes` | `block`, `from`, `to`, and optionally `hollow`, `thick`, `round` |
| `blocks` | `[x, y, z, name]` |
| `world` | Sky, time, camera and other settings, plus the lists below |

[^s1][^s5][^s8][^s18]

## The world object

`portals`, `objective`, `painted_biomes`, `triggers`, `agents` and `waypoints` become entities. Every other key becomes the world's Settings entity. There is no spawn: the server works one out from the ground.[^s2]

## Rules

- Later boxes overwrite earlier ones. `"air"` clears.[^s1]
- Every block name is checked before anything is put, so a bad level puts nothing. A box longer than 200 m corner to corner is refused.[^s3][^s4]
- A world is filled without a map of every block: `fill` uses `apply`, clipped to the world's bounds, and writes straight into chunks. `load` does build a map, for tests and small levels.[^s4]
- A level's scripts are in `<stem>.scripts/` and its agents in `<stem>.agents/` beside the JSON.[^s6]

## Where it goes

`vox-convert --all` turns every level into a [world folder](world-folder.md) under `data/worlds/`. The host seeds from the folder when one exists, else from the JSON.[^s6][^s9] The client still reads the JSON levels, for what a doorway shows.[^s7][^s10] So after editing a level, run the converter too.[^s6][^s7]

## Generated levels

`void`, `islands`, `sea`, `orbit`, `limbo`, `moon_base` and the `way_*` shrines are written by `tools/assets/build_*.py`. Change the builder, because a hand edit to the JSON is lost at the next build.[^s11][^s12][^s13][^s14][^s15][^s16][^s17] The builders for the first six draw in half-metre units and call `rescale(level, 2)` before writing.[^s11][^s12][^s13][^s14][^s15][^s16][^s19][^s20][^s21][^s22][^s23][^s24]

[^s1]: [File shape](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/level.rs#L1-L41)
[^s2]: [Entities and settings from the world object](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/level.rs#L52-L213)
[^s3]: [Box and bounds limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/level.rs#L223-L244)
[^s4]: [apply, load and fill](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/level.rs#L246-L350)
[^s5]: [Default bounds](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/world.rs#L323-L328)
[^s6]: [Converter](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-convert/src/main.rs#L1-L24)
[^s7]: [Client reads JSON levels](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/blocks.rs#L754-L767)
[^s8]: [An example level](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/levels/yard.json#L1-L13)
[^s9]: [Which seed wins](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/lib.rs#L69-L107)
[^s10]: [A portal echo loads a level](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/portals.rs#L395-L402)
[^s11]: [Builder of the Void](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_void.py#L22-L25)
[^s12]: [Builder of the islands](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_islands.py#L19-L22)
[^s13]: [Builder of the sea](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_sea.py#L14-L17)
[^s14]: [Builder of the orbit station](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_orbit.py#L30-L33)
[^s15]: [Builder of Limbo](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_limbo.py#L11-L14)
[^s16]: [Builder of the moon base](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_moon_base.py#L13-L16)
[^s17]: [Builder of the waypoint shrines](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_waypoint_shrines.py#L75-L83)
[^s18]: [A level with camera settings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/levels/void.json#L9-L9)
[^s19]: [The void builder calls rescale](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_void.py#L162-L162)
[^s20]: [The islands builder calls rescale](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_islands.py#L612-L612)
[^s21]: [The sea builder calls rescale](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_sea.py#L246-L246)
[^s22]: [The orbit builder calls rescale](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_orbit.py#L509-L509)
[^s23]: [The limbo builder calls rescale](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_limbo.py#L52-L52)
[^s24]: [The moon_base builder calls rescale](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/assets/build_moon_base.py#L104-L104)

## Related

- supports: [World folder (world.ron)](world-folder.md)
- supports: [World editor](../game/world-editor.md)
- uses: [Blocks](../content/block-catalogue.md)
- relates-to: [ADR 0008: The planet, Limbo, and worlds as files](../decisions/adr-0008-the-planet-and-limbo.md)
