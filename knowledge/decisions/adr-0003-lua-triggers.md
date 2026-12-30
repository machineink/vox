---
type: Decision
id: adr-0003-lua-triggers
title: "ADR 0003: Luau triggers run by the world server"
description: "ADR 0003, accepted and built: Luau triggers that only the world server runs, through a checked host API with budgets. The editor's script upload and trigger tool, once deferred, are built."
tags:
  - decision
  - adr
  - scripting
  - luau
  - triggers
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0003-lua-triggers.md#L1-L40"
    title: ADR 0003, status and context
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0003-lua-triggers.md#L42-L94"
    title: ADR 0003, decision
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0003-lua-triggers.md#L96-L146"
    title: Settled answers of 2026-12-02
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0003-lua-triggers.md#L148-L196"
    title: Options, consequences, as built
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/scripting.md#L12-L60"
    title: Where the build differs from the design
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/scripting.rs#L69-L84"
    title: VM memory limits and points per call
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/triggers.rs#L22-L39"
    title: Tick rate, queue caps and failure window
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/script_view.rs#L5-L16"
    title: Tick budget and trigger caps
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/entity_edits.rs#L162-L189"
    title: Storing an uploaded script
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/edits.rs#L260-L271"
    title: Only an editor keeps a script
  - id: s11
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/editor/ScriptsPanel.tsx
    title: Scripts panel
  - id: s12
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/editor/NewTrigger.tsx
    title: Trigger form
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/scripting.md#L14-L36"
    title: Where triggers come from and what they watch
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/scripting.md#L1003-L1010"
    title: "Oracle review, round 1: points charged for host and C work"
links:
  - rel: depends-on
    to: luau
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: relates-to
    to: scripting
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-editor
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: content-pack-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0002-bsn-scenes-rooms-and-openings
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

Worlds react through triggers scripted in Luau. Proposed 2026-11-28, accepted 2026-12-02, built 2026-12-03.[^s1]

- Scripts run only on the world server, never on a client.[^s2]
- Script blobs (at most 64 KiB, named by hash) and a `Trigger` entity are part of the world format.[^s2]
- Scripts act only through a host API. There is no file, network or wall clock access, and each action is checked with the trigger owner's rights.[^s2]
- World owners and editors write them. Plot builders get none.[^s3]
- Content packs may carry scripts. A pack trigger works only on its own pack's props, shows notices and keeps state.[^s3]

# Why

The server is already the authority, so a script's effects pass the same checks as a player's and nothing can fall out of step in a browser.[^s2] Luau was built to run untrusted code: it has a sandbox, interrupts and a memory limit.[^s1]

# Alternatives

Rejected: Lua 5.4 (no sandbox of its own), scripts on clients, and WebAssembly modules for now. `piccolo`, a pure Rust VM, is the fall-back if browser scripts are ever needed.[^s4]

# Today

Built.[^s4]

| Limit | Value |
| --- | --- |
| Memory | 8 MiB for the world's scripts, 4 MiB per script pack[^s6] |
| Work per call | 20,000 points[^s6] |
| CPU time per tick, all calls | 2 ms[^s8] |
| Triggers | 64 per zone, 256 per world, of them 64 timers[^s8] |
| Calls per script tick (10 per second) | 32[^s7] |
| Switch-off | 5 failures in 60 s, among other rules[^s7] |

Points, the CPU clock and the "too slow" strikes are refinements found in review. There is no `pcall`.[^s5][^s14]

The record's "As built" section says the editor panel is not built.[^s4] That is out of date. An editor can now upload a script, which the server compiles and keeps,[^s9][^s10] through a Scripts panel that does not run it[^s11] and attach it with a trigger form, which makes box and timer triggers only.[^s12]

A trigger can watch a box, prop, channel or timer. Prop triggers come from content packs and channel triggers from levels, and the form cannot change what they watch.[^s12][^s13] It cannot watch a room, because rooms are not built.[^s3] See [scripting](../game/scripting.md).

[^s1]: [ADR 0003, status and context](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0003-lua-triggers.md#L1-L40)
[^s2]: [ADR 0003, decision](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0003-lua-triggers.md#L42-L94)
[^s3]: [Settled answers of 2026-12-02](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0003-lua-triggers.md#L96-L146)
[^s4]: [Options, consequences, as built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0003-lua-triggers.md#L148-L196)
[^s5]: [Where the build differs from the design](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/scripting.md#L12-L60)
[^s6]: [VM memory limits and points per call](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/scripting.rs#L69-L84)
[^s7]: [Tick rate, queue caps and failure window](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/triggers.rs#L22-L39)
[^s8]: [Tick budget and trigger caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/script_view.rs#L5-L16)
[^s9]: [Storing an uploaded script](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/entity_edits.rs#L162-L189)
[^s10]: [Only an editor keeps a script](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/edits.rs#L260-L271)
[^s11]: [Scripts panel](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/editor/ScriptsPanel.tsx)
[^s12]: [Trigger form](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/editor/NewTrigger.tsx)
[^s13]: [Where triggers come from and what they watch](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/scripting.md#L14-L36)
[^s14]: [Oracle review, round 1: points charged for host and C work](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/scripting.md#L1003-L1010)

## Related

- uses: [Luau (mlua)](../technologies/luau.md)
- relates-to: [Scripting (Luau triggers)](../game/scripting.md)
- relates-to: [World editor](../game/world-editor.md)
- relates-to: [Content pack](../formats/content-pack-format.md)
- relates-to: [ADR 0002: BSN scenes, rooms and openings](adr-0002-bsn-scenes-rooms-and-openings.md)
