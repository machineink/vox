---
type: Decision
id: authoritative-moves-on-by-default
title: The server decides movement by default
description: Since 0.9.0 the world server works out where each signed-in player is from their key presses. --authoritative-moves off goes back to checked client positions.
tags:
  - movement
  - server
  - authority
  - release-0-9
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md#L30-L36"
    title: "0.9.0: on by default"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L35-L49"
    title: The flag and what stays open
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/walk.rs#L182-L186"
    title: Who the server owns
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L408-L412"
    title: The gate reading the owner accepted
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.2.md#L20-L29"
    title: "0.9.2: seen to move, and the walk gate"
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args
    title: The production host flags
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.3.md#L26-L30"
    title: Open issues in 0.9.3
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L40"
    title: Movement on vox.fail is listed as unverified
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L52"
    title: Built off by default, on since 2026-12-25
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L241-L243"
    title: The walk gate readings
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L1-L5"
    title: vox-host takes the same world flags
links:
  - rel: relates-to
    to: authoritative-movement
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: client-prediction
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: walk-gate-results
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-live-movement-unproven
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: accept-the-m1-quest
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

`vox-server` and `vox-host` run with `--authoritative-moves` on unless told otherwise. The server steps each player's body from their input, and corrects a client that disagrees.[^s1][^s2][^s11]

`--authoritative-moves off` is the fallback: it goes back to trusting checked positions.[^s1]

Not affected: `--trust-moves` worlds, witnesses, and guests in worlds with no sign-in.[^s1][^s3]

# Why

Where a player is decides what they may do with plots and portals, so the server should say it, not the client.[^s2] It was built off by default and turned on 2026-12-25.[^s4][^s9] The walk gate (server and client within 5 cm) had passed 14 runs of 18, the rest reading 5.3 to 5.4 cm, and the owner accepted that reading.[^s4][^s10]

# Today

- Since 0.9.2 the gate passed 10 runs in a row on Home, walked by a script.[^s5][^s4]
- A player moves only while their game sends whole, new poses.[^s5]
- Open: a step or two can be lost on arriving, players on the next planet tile can push you out of step, and a changed client can walk with a character of no size.[^s7]
- The production host flags do not turn it off.[^s6] There is no record of a check with a signed-in player on the live site.[^s8]

The M1 quest acceptance run uses `--trust-moves`, so it does not test this.[^s4]

[^s1]: [0.9.0: on by default](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md#L30-L36)
[^s2]: [The flag and what stays open](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L35-L49)
[^s3]: [Who the server owns](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/walk.rs#L182-L186)
[^s4]: [The gate reading the owner accepted](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L408-L412)
[^s5]: [0.9.2: seen to move, and the walk gate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.2.md#L20-L29)
[^s6]: [The production host flags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args)
[^s7]: [Open issues in 0.9.3](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.3.md#L26-L30)
[^s8]: [Movement on vox.fail is listed as unverified](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L40)
[^s9]: [Built off by default, on since 2026-12-25](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L52)
[^s10]: [The walk gate readings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L241-L243)
[^s11]: [vox-host takes the same world flags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/main.rs#L1-L5)

## Related

- relates-to: [Server-authoritative movement](../systems/authoritative-movement.md)
- relates-to: [Client prediction](../systems/client-prediction.md)
- relates-to: [Walk gate results](../measurements/walk-gate-results.md)
- relates-to: [Server movement is unproven on the live site](../risks/risk-live-movement-unproven.md)
- relates-to: [Run the quest acceptance and the walk gate](../playbooks/accept-the-m1-quest.md)
