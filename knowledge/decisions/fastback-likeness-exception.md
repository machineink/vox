---
type: Decision
id: fastback-likeness-exception
title: The Fastback follows a real car's shape
description: On 2026-11-28 the owner allowed the first car to follow a real production car's shape, with no names or badges, as the Fastback. It is not a precedent. Driving is not built.
tags:
  - vehicles
  - likeness
  - trademark
  - owner-exception
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0006-driver-simulated-vehicles.md#L11-L33"
    title: "ADR 0006: the exception"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vehicles.md#L21-L36"
    title: The exception and how risk is kept small
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0006-driver-simulated-vehicles.md#L45-L53"
    title: The accepted risk
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/source/props/fastback_body.json
    title: The body recipe
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/source/props/fastback_wheel.json
    title: The wheel recipe
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vehicles.md#L1-L6"
    title: The vehicle design's status
links:
  - rel: relates-to
    to: no-real-likenesses
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: amends
  - rel: part-of
    to: adr-0006-driver-simulated-vehicles
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vehicles
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: prop-catalogue
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: accepted
---

# Decision

The first vehicle follows the shape of a real production car (ADR 0006 names the model), with every name, badge and logo removed. This is an exception to the rule against trademarked designs.[^s1]

- It is called the **Fastback** everywhere: ids, HUD, help, file names, commits and pull requests. The maker's names are never used.[^s2]
- The model carries no marks: plain grille, plain wheel caps, no side lettering.[^s2]
- It is for this one car. The ADR asks that it be recorded so it is not taken as a precedent for characters.[^s3]

# Why

The owner wanted the car to look like one he had photographed.[^s1] He chose this knowing the shape is the maker's trade dress and that vox.fail is public. The legal exposure is accepted, not removed.[^s2][^s3]

To keep the choice cheap to undo, the look lives only in two prop recipes, so it can be redrawn without changing code.[^s1]

# Today

The body and wheel recipes are in the repository.[^s4][^s5] Driving is not built: the vehicle design is still marked proposed, and no vehicle code was found in `crates/` or `bins/` at commit 790d02c0.[^s6] The design text calls the recipes `car_body.json` and `car_wheel.json`; the files are `fastback_body.json` and `fastback_wheel.json`.[^s2][^s4][^s5]

[^s1]: [ADR 0006: the exception](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0006-driver-simulated-vehicles.md#L11-L33)
[^s2]: [The exception and how risk is kept small](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vehicles.md#L21-L36)
[^s3]: [The accepted risk](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0006-driver-simulated-vehicles.md#L45-L53)
[^s4]: [The body recipe](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/source/props/fastback_body.json)
[^s5]: [The wheel recipe](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/source/props/fastback_wheel.json)
[^s6]: [The vehicle design's status](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vehicles.md#L1-L6)

## Related

- amends: [No likenesses of real people, no trademarked characters](../constraints/no-real-likenesses.md)
- part-of: [ADR 0006: Vehicles simulated by their driver](adr-0006-driver-simulated-vehicles.md)
- relates-to: [Vehicles](../game/vehicles.md)
- relates-to: [Props catalogue](../content/prop-catalogue.md)
