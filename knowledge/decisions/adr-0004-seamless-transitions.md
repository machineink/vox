---
type: Decision
id: adr-0004-seamless-transitions
title: "ADR 0004: Seamless transitions"
description: "ADR 0004, built: crossings between worlds connect before they leave, doorways show whether the way is open, and a fall from orbit lands on the planet. The orbit fall was later archived by decision."
tags:
  - decision
  - adr
  - travel
  - crossings
  - orbit
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0004-seamless-transitions.md#L1-L40"
    title: ADR 0004, status and context
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0004-seamless-transitions.md#L42-L83"
    title: Make before break
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0004-seamless-transitions.md#L85-L108"
    title: As built
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0004-seamless-transitions.md#L110-L143"
    title: Orbit to sea
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0004-seamless-transitions.md#L145-L181"
    title: Doorway states
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0004-seamless-transitions.md#L183-L199"
    title: Playtest and options
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L512-L516"
    title: Promote
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/travel.rs#L153-L165"
    title: The descent's numbers
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0024-planet-scale.md#L75-L81"
    title: The orbit fall archived
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L55-L55"
    title: The orbit world is still hosted
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/doors.rs#L1-L40"
    title: Who decides a doorway's state
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L70-L72"
    title: Protocol 20
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/travel.rs#L122-L133"
    title: Restriction reasons in the protocol
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/doors.rs#L91-L130"
    title: The reasons the server sets
links:
  - rel: relates-to
    to: world-crossings
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0005-traversing-servers
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0008-the-planet-and-limbo
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0024-planet-scale
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: orbit-station
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

Dated 2026-11-28.[^s1]

1. **Make before break.** For every crossing, the server prepares early (by time, not distance), the client connects and streams the far side, crosses with velocity and facing, and waits instead of showing a blank frame if the far side is not ready.[^s2]
2. **Orbit to surface.** Orbit compresses 250 km down to 2 km of altitude into 8 km of fall. An `edge:down` crossing then hands over to the surface world's tall sky.[^s4]
3. **Falling is a per-world setting**, shared by client and server.[^s4]
4. **Doorways show their destination's state**: open, waking, unlinked, restricted or unknown, each differing in colour and motion.[^s5]

# Why

The owner asked for falling from orbit with no doorway and no loading screen. Until then a crossing dropped one connection before opening the next, and carried no velocity. A real fall from 250 km would take over an hour, so the fall had to be designed.[^s1]

# Alternatives

Rejected: keeping the gap, one world 250 km tall, and a cutscene. Three stacked worlds were kept as a variant.[^s6]

# Today

The record's status line still says proposed.[^s1] The code is built:

- A prepared link is a watcher with no ticket, sent about 3 s ahead. The client keeps it for 20 s.[^s3]
- Since protocol 20 the client promotes that socket to a player instead of closing it and dialling again.[^s7][^s12]
- The world server decides doorway states from what it and its host know, or what the directory says.[^s11]
- A doorway cannot yet show that its destination is full. The protocol has the state,[^s13] but no server code sets it; the server sets only the sign-in and party restrictions.[^s14]
- The descent is 32,000 blocks (8 km).[^s8] The fall was playtested locally on 2026-12-02.[^s6]

Two later changes:

- [ADR 0008](adr-0008-the-planet-and-limbo.md): the fall lands on the planet `home`, not in the sea.[^s1]
- [ADR 0024](adr-0024-planet-scale.md) (2026-12-19) archives the orbit fall and station as a research track.[^s9] The move has not happened: the descent code is still in `vox-core`[^s8] and the orbit world is still in the host's world list.[^s10] The make-before-break crossing is not part of that archive.[^s9]

[^s1]: [ADR 0004, status and context](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0004-seamless-transitions.md#L1-L40)
[^s2]: [Make before break](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0004-seamless-transitions.md#L42-L83)
[^s3]: [As built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0004-seamless-transitions.md#L85-L108)
[^s4]: [Orbit to sea](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0004-seamless-transitions.md#L110-L143)
[^s5]: [Doorway states](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0004-seamless-transitions.md#L145-L181)
[^s6]: [Playtest and options](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0004-seamless-transitions.md#L183-L199)
[^s7]: [Promote](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L512-L516)
[^s8]: [The descent's numbers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/travel.rs#L153-L165)
[^s9]: [The orbit fall archived](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0024-planet-scale.md#L75-L81)
[^s10]: [The orbit world is still hosted](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args#L55-L55)
[^s11]: [Who decides a doorway's state](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/doors.rs#L1-L40)
[^s12]: [Protocol 20](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/wire.rs#L70-L72)
[^s13]: [Restriction reasons in the protocol](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/travel.rs#L122-L133)
[^s14]: [The reasons the server sets](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/doors.rs#L91-L130)

## Related

- relates-to: [World crossings](../systems/world-crossings.md)
- relates-to: [ADR 0005: Traversing servers without seams](adr-0005-traversing-servers.md)
- relates-to: [ADR 0008: The planet, Limbo, and worlds as files](adr-0008-the-planet-and-limbo.md)
- relates-to: [ADR 0024: Planet scale](adr-0024-planet-scale.md)
- relates-to: [Orbit](../worlds/orbit-station.md)
