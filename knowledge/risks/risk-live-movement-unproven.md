---
type: Risk
id: risk-live-movement-unproven
title: Server movement is unproven on the live site
description: The server has decided player movement by default since 0.9.0, but it has only been tested on local machines, never by a signed-in person on the live site.
tags:
  - movement
  - networking
  - verification
  - production
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
stale_after: 2027-02-28
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L130-L137"
    title: The flag's default
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L213-L263"
    title: The real-client gate runs
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L36"
    title: Listed as unverified on vox.fail
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md#L33-L35"
    title: The fallback flag
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.3.md#L26-L30"
    title: Known issues at 0.9.3
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L1-L58"
    title: vox.fail's host flags
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/walk_gate.sh#L8-L9"
    title: The gate runs in shadow mode, with authority off
links:
  - rel: relates-to
    to: authoritative-movement
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: relates-to
    to: client-prediction
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: relates-to
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: references
    to: walk-gate-results
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-severity: medium
---

# What could happen

With the server deciding movement, a difference between its walk and the client's shows as the player being pulled back. A real network adds delay and loss that the local tests did not have, so live players could see corrections that the tests did not.[^s2]

# Evidence

- `--authoritative-moves` is on unless set to `off`. vox.fail's host flags do not set it, so it is on there.[^s1][^s6]
- The gate runs used a real desktop client with keys pressed by a script, on one machine. On 0.9.2, 10 runs in a row in shadow mode matched exactly.[^s2][^s7]
- With the server in charge, a signed-in client on 0.9.2 walked across worlds in 7 runs with no snap, worst 0.075 m. With 0.9.1 on one side or both, 3 of 4 runs had one snap; the logged one was 28 m.[^s2]
- Authoritative movement over a real network on vox.fail is listed as unverified.[^s3] There is no record of a signed-in player testing it on the live site.[^s3]
- At 0.9.3, players on a neighbouring planet tile can still nudge a player out of step (`vox-6p9`).[^s5]

# What limits it

`--authoritative-moves off` goes back to trusting checked positions. `--trust-moves` worlds, witnesses and guests in worlds without sign-in are not affected either way.[^s4]

# What would close it

A signed-in person plays on vox.fail for some minutes, over Home, into the crypt and across worlds, on a normal home connection, and sees no pull-backs. Record the result with the date and release. See [walk gate results](../measurements/walk-gate-results.md) for what has been measured.[^s2][^s3]

[^s1]: [The flag's default](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L130-L137)
[^s2]: [The real-client gate runs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L213-L263)
[^s3]: [Listed as unverified on vox.fail](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L36)
[^s4]: [The fallback flag](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md#L33-L35)
[^s5]: [Known issues at 0.9.3](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.3.md#L26-L30)
[^s6]: [vox.fail's host flags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L1-L58)
[^s7]: [The gate runs in shadow mode, with authority off](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/walk_gate.sh#L8-L9)

## Related

- threatens: [Server-authoritative movement](../systems/authoritative-movement.md)
- threatens: [Client prediction](../systems/client-prediction.md)
- threatens: [vox.fail production](../services/vox-fail.md)
- references: [Walk gate results](../measurements/walk-gate-results.md)
