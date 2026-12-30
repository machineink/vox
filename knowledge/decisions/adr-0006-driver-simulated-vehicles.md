---
type: Decision
id: adr-0006-driver-simulated-vehicles
title: "ADR 0006: Vehicles simulated by their driver"
description: "ADR 0006, proposed and not built: the driver's client would run a car's physics while the world owns and checks cars. Only the Fastback's two prop recipes exist."
tags:
  - decision
  - adr
  - vehicles
  - physics
  - authority
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0006-driver-simulated-vehicles.md#L1-L18"
    title: ADR 0006, status and context
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0006-driver-simulated-vehicles.md#L20-L32"
    title: ADR 0006, decision
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0006-driver-simulated-vehicles.md#L34-L52"
    title: ADR 0006, rationale and consequences
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/source/props/fastback_body.json
    title: Fastback body recipe
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/source/props/fastback_wheel.json
    title: Fastback wheel recipe
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vehicles.md#L1-L36"
    title: Vehicle design
  - id: s7
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml
    title: Workspace dependencies
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L128-L137"
    title: Server-decided movement is the default
links:
  - rel: relates-to
    to: vehicles
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: fastback-likeness-exception
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: no-real-likenesses
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: amends
x-vox-state: proposed
---

# Decision

Dated 2026-11-28, status proposed.[^s1]

1. The driver's client runs the car's rigid body physics with `avian3d`. Other clients interpolate the poses.[^s2]
2. The world owns the cars: which exist, who drives each, and the last good state. It checks each pose against a vehicle move budget and sense checks, resets on failure, and refuses building from a seated player.[^s2]
3. Cars are world entities with their own messages, not a flag on the player pose.[^s2]
4. The first car follows the shape of a real production car, with every name, badge and logo removed, and is called the Fastback. This is the owner's exception to the likeness constraint.[^s2]

# Why

Server physics would add a heavy tick to the single world thread, plus prediction and reconciliation of rigid bodies. Running it on the driver matches how players already move. A distance budget alone would make a car a speed hack, so the extra checks remove what a cheat would gain.[^s3]

Accepted costs: a modified client can drive impossibly within the budget, and two driven cars cannot push each other.[^s3]

# Today

Not built. The workspace has no physics dependency.[^s7] The design is also still proposed.[^s6] The two Fastback prop recipes exist.[^s4][^s5]

The record says the legal exposure is accepted by the owner, not removed, and that the exception is not to be taken as a precedent for characters.[^s3] The look lives only in the two recipes, so it can be redrawn without touching code.[^s6] See [the exception](fastback-likeness-exception.md).

One thing has changed since the record was written. It says clients report their own positions and the server checks them with a distance budget.[^s1] The server now decides movement by default.[^s8] A vehicle built on the old split should be checked against [authoritative movement](../systems/authoritative-movement.md) first.

[^s1]: [ADR 0006, status and context](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0006-driver-simulated-vehicles.md#L1-L18)
[^s2]: [ADR 0006, decision](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0006-driver-simulated-vehicles.md#L20-L32)
[^s3]: [ADR 0006, rationale and consequences](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0006-driver-simulated-vehicles.md#L34-L52)
[^s4]: [Fastback body recipe](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/source/props/fastback_body.json)
[^s5]: [Fastback wheel recipe](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/source/props/fastback_wheel.json)
[^s6]: [Vehicle design](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vehicles.md#L1-L36)
[^s7]: [Workspace dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml)
[^s8]: [Server-decided movement is the default](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/flags.rs#L128-L137)

## Related

- relates-to: [Vehicles](../game/vehicles.md)
- relates-to: [The Fastback follows a real car's shape](fastback-likeness-exception.md)
- amends: [No likenesses of real people, no trademarked characters](../constraints/no-real-likenesses.md)
