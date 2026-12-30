---
type: Game System
id: vehicles
title: Vehicles
description: Not built. A drivable Fastback car is designed, with physics run by the driver and checked by the server. Only its body and wheel prop recipes exist.
tags:
  - vehicles
  - props
  - design
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0006-driver-simulated-vehicles.md
    title: ADR 0006, proposed
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vehicles.md#L1-L30"
    title: Design of the first car
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/props/catalogue.json
    title: The Fastback's two props
  - id: s4
    resource: https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/source/props
    title: Prop recipes
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.lock
    title: No physics crate
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/entity.rs#L291-L306"
    title: World components
links:
  - rel: derived-from
    to: adr-0006-driver-simulated-vehicles
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: fastback-likeness-exception
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: props
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: authoritative-movement
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: proposed
---

# State

You cannot drive anything in Vox. What exists is the car's look: two props, the Fastback body and wheel, in the accepted catalogue and as recipes.[^s3][^s4] There is no physics crate in the workspace,[^s5] and no car among the world's entity kinds.[^s6]

# The proposal

| Part | Plan |
| --- | --- |
| First car | one Fastback in the yard, one driver, no passengers[^s2] |
| Physics | `avian3d` rigid body, run only by the driver's client[^s1] |
| Server | owns which cars exist and who drives; checks poses against a vehicle budget, solid blocks, flight and bounds; resets a bad car[^s1] |
| While seated | no building or plot actions[^s1] |
| Wire | cars are entities with their own messages and a new protocol number[^s1][^s2] |

The reason: physics on the single server thread would be heavy and hard to reconcile. A budget alone would make a car a speed hack, hence the extra checks and the building ban.[^s1]

# Known trade-offs

A changed client could drive impossibly within the checks, and two cars cannot push each other.[^s1]

# The look

The car follows a real model's shape with every name, badge and logo removed. The owner accepted this as an [exception](../decisions/fastback-likeness-exception.md) to the rule against trademarked designs.[^s1][^s2]

[^s1]: [ADR 0006, proposed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0006-driver-simulated-vehicles.md)
[^s2]: [Design of the first car](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vehicles.md#L1-L30)
[^s3]: [The Fastback's two props](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/props/catalogue.json)
[^s4]: [Prop recipes](https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/source/props)
[^s5]: [No physics crate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.lock)
[^s6]: [World components](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/entity.rs#L291-L306)

## Related

- implements: [ADR 0006: Vehicles simulated by their driver](../decisions/adr-0006-driver-simulated-vehicles.md)
- relates-to: [The Fastback follows a real car's shape](../decisions/fastback-likeness-exception.md)
- relates-to: [Props](props.md)
- relates-to: [Server-authoritative movement](../systems/authoritative-movement.md)
