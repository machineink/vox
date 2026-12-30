---
type: Risk
id: risk-ask-page-forwarded-address
title: The ask page may trust a spoofed address
description: Vox Stream's viewer question page trusts the first X-Forwarded-For entry from a local proxy, so behind a non-Cloudflare tunnel a viewer can fake an address and dodge rate limits.
tags:
  - security
  - vox-stream
  - rate-limits
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
stale_after: 2027-03-31
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/http.rs#L41-L55"
    title: How the page picks the viewer's address
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/routes.rs#L15-L23"
    title: The overall per-address limit
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/login.rs#L10-L20"
    title: The per-address limit on name sign-in
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/mod.rs#L1-L15"
    title: The page listens on localhost behind a tunnel
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/lib.rs#L108-L122"
    title: The relay takes the last entry
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L522-L535"
    title: The directory takes the last entry
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/routes.rs#L194-L198"
    title: The per-address limit on uploads
links:
  - rel: relates-to
    to: viewer-questions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: relates-to
    to: audience-interaction
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
x-vox-severity: low
---

# What could happen

When a request comes from the local machine, the page takes `CF-Connecting-IP`, else the **first** entry of `X-Forwarded-For`, as the viewer's address.[^s1] A proxy that appends to that header leaves the viewer's own value first. A viewer who sends a new made-up address each time gets a fresh rate limit each time.[^s1][^s2][^s3] Those limits cover all requests, name sign-ins and uploads.[^s2][^s3][^s7]

# Where it stands

Rechecked at 0.9.3: still true.[^s1] The relay and the directory take the last entry, and only when told they are behind a proxy.[^s5][^s6]

# What limits it

- The page listens on localhost. Viewers reach it only through a tunnel the streamer starts. The suggested one is `cloudflared`.[^s4]
- Behind Cloudflare, `CF-Connecting-IP` is read first, so the forwarded list is not used.[^s1]
- A header value that is not an IP address is ignored.[^s1]

The code trusts either header from any local proxy. A proxy that passes a viewer's own `CF-Connecting-IP` through would be fooled too; this is from reading the code and was not tested.[^s1]

# What would close it

Take the last `X-Forwarded-For` entry, as the relay and the directory do.[^s1][^s5]

[^s1]: [How the page picks the viewer's address](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/http.rs#L41-L55)
[^s2]: [The overall per-address limit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/routes.rs#L15-L23)
[^s3]: [The per-address limit on name sign-in](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/login.rs#L10-L20)
[^s4]: [The page listens on localhost behind a tunnel](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/mod.rs#L1-L15)
[^s5]: [The relay takes the last entry](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-relay/src/lib.rs#L108-L122)
[^s6]: [The directory takes the last entry](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L522-L535)
[^s7]: [The per-address limit on uploads](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/routes.rs#L194-L198)

## Related

- threatens: [Viewer questions](../systems/viewer-questions.md)
- threatens: [Audience interaction](../systems/audience-interaction.md)
