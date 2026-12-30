---
type: Risk
id: risk-player-caps-unmeasured
title: Production player caps are estimates
description: vox.fail caps each world at 24 players and 20 watchers, numbers estimated from the code; load tests since were on one development machine, never on the production container.
tags:
  - performance
  - capacity
  - production
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
stale_after: 2027-02-28
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L13-L37"
    title: The warm budget and the caps
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L15-L27"
    title: The machine of the first load test
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L208-L211"
    title: What the later test did not measure
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container.ts#L30-L35"
    title: The container's size
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L253-L262"
    title: Memory measured in production and what happens to a hung container
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L105-L106"
    title: Bots and server share one process
links:
  - rel: relates-to
    to: world-host-service
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: relates-to
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: relates-to
    to: player-capacity
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-severity: medium
---

# What could happen

The caps may be too high: a busy world could slow the tick, run the container out of memory or make it miss health checks. Or they may be too low and turn players away for no reason. Nobody knows which.[^s1][^s3]

# Evidence

- The host runs with `--max-players 24` and `--max-watchers 20`. The file says they are an estimate from the code, and that a load test should replace them.[^s1]
- Load tests were run later with bots: see [player capacity](../measurements/player-capacity.md). They ran on one 24-thread machine with bots and server in one process. They did not cover more than one world or a real network.[^s2][^s3][^s6]
- Production is a Cloudflare `standard-1` container with 4 GiB and half a vCPU.[^s4][^s5] One planet tile holds about 1 GB with a player on it.[^s1]

# What limits it

- At most 3 empty worlds are kept warm.[^s1]
- A container that stops answering is replaced, after it is given time to save.[^s5]

# What would close it

Run the bot load test against the production container size, or a test container of the same size, with several busy worlds. Then set the caps from the result and update the comment in the args files.[^s1][^s4]

[^s1]: [The warm budget and the caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L13-L37)
[^s2]: [The machine of the first load test](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L15-L27)
[^s3]: [What the later test did not measure](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L208-L211)
[^s4]: [The container's size](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/container.ts#L30-L35)
[^s5]: [Memory measured in production and what happens to a hung container](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/cloudflare-hosting.md#L253-L262)
[^s6]: [Bots and server share one process](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L105-L106)

## Related

- threatens: [World host service in production](../services/world-host-service.md)
- threatens: [vox.fail production](../services/vox-fail.md)
- relates-to: [Player capacity with bots](../measurements/player-capacity.md)
