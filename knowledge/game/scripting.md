---
type: Game System
id: scripting
title: Scripting (Luau triggers)
description: Luau triggers run only on the world server, sandboxed, with point, time and memory budgets. Actions are checked against the trigger owner's rights before any applies.
tags:
  - scripting
  - server
  - packs
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/scripting.md#L1-L57"
    title: "Author guide: triggers, scripts, events"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/scripting.md#L59-L101"
    title: Limits, switch-off and law hooks
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/scripting.rs#L1-L27"
    title: The Luau VM
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/script_host.rs#L1-L12"
    title: Host API calls
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/trigger.rs#L248-L262"
    title: Authorities
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/scripting.md#L14-L45"
    title: What a hostile script can still cost
  - id: s7
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/scripting/vox.d.luau
    title: Host API types
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/edit_helpers.rs#L64-L81"
    title: Which edit changes a trigger's owner
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/owners.rs#L5-L17"
    title: Rechecking owners with the directory
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/scripts.rs#L574-L579"
    title: Script blocks do not count toward Authority
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/editor/ScriptsPanel.tsx#L1-L5"
    title: The Scripts panel
  - id: s12
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/editor/NewTrigger.tsx
    title: Trigger form
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/entity_edits.rs#L162-L189"
    title: Keeping an uploaded script
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/scripts.rs#L448-L464"
    title: A "no" switches triggers off
links:
  - rel: derived-from
    to: adr-0003-lua-triggers
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: depends-on
    to: luau
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: content-pack-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: relates-to
    to: content-pack-delivery
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: plots-and-land-rights
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# What it does

A trigger watches for an event and calls a Luau function. Events are entering or leaving a box, using a prop, a prop's state changing, a signal on a channel, a timer, and `vox.after`. Scripts run only on the world server; a client never runs them. Editors can write a script in the site editor's Scripts panel, which compiles it but does not run it, and attach it with the trigger form, which makes box and timer triggers only.[^s11][^s12] The help page still says there is no editor panel; that is out of date.[^s1]

Scripts come from a level's `<stem>.scripts/` folder, a content pack's `scripts/` folder, or an editor's upload.[^s1][^s13]

# Whose rights

| Trigger from | Rights |
| --- | --- |
| The world's level file | an editor's, never revoked |
| An editor who placed it | that account's editor rights |
| A pack | restricted |

[^s5]

Any change to a trigger except pausing it makes the changer its owner.[^s8] The world asks the directory about each owner every 60 s. A trigger with an owner runs only while the latest answer is a yes under 10 minutes old, and a "no" switches it off; a world with no directory runs them all.[^s9][^s14] Blocks a script places never count toward anyone's Authority.[^s10]

A pack trigger may only set the state of its own pack's props and show notices, within 16 m of the prop.[^s2] A call's actions are judged together; if one is refused, none applies.[^s1][^s4] The host API's types are in `data/scripting/vox.d.luau`.[^s7]

# Sandbox and budgets

Each instance runs in its own frozen environment with an allow-list of globals.[^s3]

| Budget | Value |
| --- | --- |
| Points a call | 20,000[^s2] |
| Time, all scripts | 2 ms a tick (CPU time)[^s2][^s6] |
| Memory | 8 MiB for the world, 4 MiB a pack, at most 4 script packs[^s2] |
| Actions a call | 32[^s2] |
| State | 32 keys, 4 KiB[^s2] |

A trigger is switched off after 5 failures in 60 seconds, or at once if it does not compile.[^s2]

# Law hooks

A world law can name a trigger as its hook. It answers allow, deny, warn, flag, fine or eject within 3 ms.[^s2]

# Known limits

A hostile script can still cost the world thread a lot. With 512 trigger owners the design puts the stalls at a burst of about 200 s once per world start, then under 3% of the thread. Overruns under 20 ms earn no strike, so a pack can keep roughly 17% of the thread without being switched off.[^s6]

A comment at the top of `scripting.rs` still says no world calls the VM. That is old: the design note records the script step in the world.[^s3][^s6]

[^s1]: [Author guide: triggers, scripts, events](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/scripting.md#L1-L57)
[^s2]: [Limits, switch-off and law hooks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/scripting.md#L59-L101)
[^s3]: [The Luau VM](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/scripting.rs#L1-L27)
[^s4]: [Host API calls](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/script_host.rs#L1-L12)
[^s5]: [Authorities](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/trigger.rs#L248-L262)
[^s6]: [What a hostile script can still cost](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/scripting.md#L14-L45)
[^s7]: [Host API types](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/scripting/vox.d.luau)
[^s8]: [Which edit changes a trigger's owner](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/edit_helpers.rs#L64-L81)
[^s9]: [Rechecking owners with the directory](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/owners.rs#L5-L17)
[^s10]: [Script blocks do not count toward Authority](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/scripts.rs#L574-L579)
[^s11]: [The Scripts panel](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/editor/ScriptsPanel.tsx#L1-L5)
[^s12]: [Trigger form](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/editor/NewTrigger.tsx)
[^s13]: [Keeping an uploaded script](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/entity_edits.rs#L162-L189)
[^s14]: [A "no" switches triggers off](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/scripts.rs#L448-L464)

## Related

- implements: [ADR 0003: Luau triggers run by the world server](../decisions/adr-0003-lua-triggers.md)
- uses: [Luau (mlua)](../technologies/luau.md)
- uses: [Content pack](../formats/content-pack-format.md)
- relates-to: [Pack delivery](../systems/content-pack-delivery.md)
- relates-to: [Plots and laws of a place](plots-and-land-rights.md)
- part-of: [vox-server](../programs/vox-server.md)
