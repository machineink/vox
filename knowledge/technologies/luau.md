---
type: Technology
id: luau
title: Luau (mlua)
description: World scripts are Luau, run through mlua on the world server only, in a sandbox with a memory limit, a point budget and a 2 ms share of each tick.
tags:
  - technology
  - scripting
  - sandbox
  - server
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L61"
    title: mlua with Luau
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/Cargo.toml#L22-L23"
    title: Only the world server depends on it
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/scripting.rs#L32-L84"
    title: Allowed globals, limits and points
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/scripting.rs#L12-L19"
    title: Budget and isolation
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/script_view.rs#L6"
    title: Tick budget
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/scripting.md#L17-L48"
    title: As built
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/scripting.md#L1-L30"
    title: Authors' guide
links:
  - rel: derived-from
    to: adr-0003-lua-triggers
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: scripting
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: network-input-is-untrusted
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

Luau is the scripting language of world triggers, embedded with `mlua` 0.12 (`luau` and `send` features). Only `vox-server` depends on it. Clients never run scripts.[^s1][^s2][^s7] The host API, events and rules are in [Scripting](../game/scripting.md).

# The sandbox

- An allow-list of globals. There is no `pcall` or `xpcall`.[^s3]
- Only `bit32`, `math`, `string` and `table`, trimmed: no `math.random`, no `string` pattern functions such as `gsub`.[^s3]
- Every reachable table is read only, and each trigger instance runs in its own frozen environment.[^s4]

# Limits

| Limit | Value |
| --- | --- |
| Memory, world VM | 8 MiB[^s3] |
| Memory, each pack's VM | 4 MiB[^s3] |
| Points per call | 20,000[^s3] |
| CPU time for all script calls in a tick | 2 ms[^s5] |

Points are charged at Luau's interrupts (function calls and loop back-edges), not per instruction. Host calls and the wrapped `string` and `table` functions also charge for their work.[^s3][^s4] Time is the world thread's CPU clock, so a stalled host spends none of a script's budget.[^s6]

# A gap to know

Luau reads the clock only at interrupt points, so a long call without loops can run far past 2 ms. The server answers with strikes and switches the trigger off. Even so, one trigger can stall the world thread for up to about 0.2 s twice, then about once an hour. With the most triggers allowed (512 owners), the design puts this at a burst of about 200 s once per world start, then under 3% of the thread. Overruns under 20 ms earn no strike, so a pack can keep roughly 17% of the thread without being switched off.[^s6]

The header comment of `scripting.rs` still says no world calls the VM. That is out of date: packs build VMs and the world keeps a script budget.[^s6][^s5]

[^s1]: [mlua with Luau](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L61)
[^s2]: [Only the world server depends on it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/Cargo.toml#L22-L23)
[^s3]: [Allowed globals, limits and points](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/scripting.rs#L32-L84)
[^s4]: [Budget and isolation](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/scripting.rs#L12-L19)
[^s5]: [Tick budget](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/script_view.rs#L6)
[^s6]: [As built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/scripting.md#L17-L48)
[^s7]: [Authors' guide](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/scripting.md#L1-L30)

## Related

- implements: [ADR 0003: Luau triggers run by the world server](../decisions/adr-0003-lua-triggers.md)
- relates-to: [Scripting (Luau triggers)](../game/scripting.md)
- part-of: [vox-server](../programs/vox-server.md)
- relates-to: [Everything from the network is untrusted](../constraints/network-input-is-untrusted.md)
