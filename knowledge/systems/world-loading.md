---
type: System
id: world-loading
title: World loading and reconnecting
description: How the client connects, waits for Ready, redials with backoff and a resume token, veils far arrivals and reuses a prepared world, with the measured load times.
tags:
  - client
  - networking
  - loading
  - reconnect
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/session.rs#L1-L29"
    title: Session rules and timers
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/session.rs#L179-L285"
    title: Redial, Bye and no-Ready handling
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/receive.rs#L415-L440"
    title: What is sent when the link connects
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/resume.rs#L1-L18"
    title: The resume token
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/waypoints.rs#L15-L65"
    title: Arrival hold limits
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/waypoints.rs#L295-L365"
    title: Arrival hold and veil
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/prepared.rs#L11-L25"
    title: Prepared world limits
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L60-L115"
    title: Promoting the prepared socket and resume
  - id: s9
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-performance.md
    title: Load times, 2026-12-07
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L1075-L1095"
    title: Status told to the browser page
links:
  - rel: part-of
    to: vox-world
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: derived-from
    to: reconnect-and-hello-rules
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: depends-on
    to: world-wire-protocol
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
  - rel: relates-to
    to: world-crossings
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: chunk-streaming
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: content-pack-delivery
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Joining

When the link connects, the client first sends its view, then `Hello` (or `Watch`). Nothing else goes out before that.[^s3] The player is in once the world says Ready. The browser page is told each status change until then.[^s10]

# Lost links

| case | what the client does |
| --- | --- |
| link closes, or Bye "say hello first" or "the world is closing" | redials after 1, 2, 4, 8, 16 s; after five tries in a row it says why and stays |
| any other Bye (full, version mismatch, sign-in refusal, joined elsewhere) | shows the reason and does not retry |
| connected but no Ready for 30 s | joins again under the same cap, or turns a portal trip back |

A pause over 5 s, such as a hidden browser tab, restarts the Ready wait. The wait is also held while packs load.[^s1][^s2]

# Resume

A world sends signed-in players a resume token. On a redial of the same world the client sends it, with its sign-in token, and starts where it left off.[^s3][^s8] The token is signed by the world, names one world and one account, and lasts 300 s.[^s4]

# Arrivals and crossings

After a far trip the client holds your body and covers the screen with a veil until there is ground at your feet, for at most 10 s, then fades it over 0.4 s.[^s5][^s6] Near a doorway the client watches the next world early, keeping up to 8,192 chunks for 20 s. During a crossing it keeps you walking for up to 6 s.[^s7] At the crossing the same socket is promoted to a player connection, so chunks already sent are not sent again.[^s8] See [World crossings](world-crossings.md).

# Load times

Measured 2026-12-07 on a Ryzen 7 9800X3D and RTX 5080, server on the same machine, at Home's landing spot:[^s9]

| | before | after |
| --- | --- | --- |
| all chunks arrived | 23 s | 3 s |
| full detail meshed | 43 s | 5 s |
| far rings meshed | 48 s | 9 s |

Light still settled about a minute after the blocks. Nothing here measures loading over the internet or from vox.fail.[^s9]

[^s1]: [Session rules and timers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/session.rs#L1-L29)
[^s2]: [Redial, Bye and no-Ready handling](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/session.rs#L179-L285)
[^s3]: [What is sent when the link connects](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/receive.rs#L415-L440)
[^s4]: [The resume token](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/resume.rs#L1-L18)
[^s5]: [Arrival hold limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/waypoints.rs#L15-L65)
[^s6]: [Arrival hold and veil](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/waypoints.rs#L295-L365)
[^s7]: [Prepared world limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/client/prepared.rs#L11-L25)
[^s8]: [Promoting the prepared socket and resume](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/crossings-and-shards.md#L60-L115)
[^s9]: [Load times, 2026-12-07](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-performance.md)
[^s10]: [Status told to the browser page](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/lib.rs#L1075-L1095)

## Related

- part-of: [vox-world](../crates/vox-world.md)
- implements: [Reconnect and hello rules](../decisions/reconnect-and-hello-rules.md)
- speaks: [World wire protocol (version 22)](../protocols/world-wire-protocol.md)
- relates-to: [World crossings](world-crossings.md)
- relates-to: [Chunk streaming](chunk-streaming.md)
- relates-to: [Pack delivery](content-pack-delivery.md)
