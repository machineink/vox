---
type: Risk
id: risk-vox-stream-downloads-refused
title: The edge Worker refuses Vox Stream's downloads
description: The launcher looks for Vox Stream under /dl/stream/, but the edge Worker's list of allowed download names has no stream/ entry, so those requests would get 404.
tags:
  - vox-stream
  - downloads
  - launcher
  - edge
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
stale_after: 2027-02-28
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L485-L537"
    title: The names /dl/ may serve and how long they are cached
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/release/dl_publish.py#L283-L284"
    title: Vox Stream's files are published under stream/
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/dl.rs#L1335-L1342"
    title: The launcher's test asks for /dl/stream/
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/steam/stream-release.txt
    title: The stream release the Steam upload names
links:
  - rel: relates-to
    to: download-channel
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: relates-to
    to: launcher-system
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: threatens
  - rel: relates-to
    to: vox-stream
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: edge-worker
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-severity: medium
---

# What could happen

The first published Vox Stream release would not install from the launcher on vox.fail.

# Evidence

- The publisher puts the index and manifests under `stream/`.[^s2]
- The launcher asks for `/dl/stream/index.json` and `/dl/stream/v/<version>/<platform>.json`.[^s3]
- The Worker serves a key only if it matches a pattern in `DL_KEYS`. No pattern allows `stream/`.[^s1]

This comes from reading the code; nobody has asked the live site.

# What limits it

No Vox Stream release exists yet: the repository has no `stream-v*` tag. The Steam upload also names one that is not published.[^s4]

# What would close it

Add the `stream/` names to `DL_KEYS`, and `stream/index.json` and `stream/index.json.sig` to `DL_SHORT` (otherwise the index is served as immutable for a year), with a Worker test, before the first `stream-v*` tag.[^s1]

[^s1]: [The names /dl/ may serve and how long they are cached](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L485-L537)
[^s2]: [Vox Stream's files are published under stream/](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/release/dl_publish.py#L283-L284)
[^s3]: [The launcher's test asks for /dl/stream/](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/dl.rs#L1335-L1342)
[^s4]: [The stream release the Steam upload names](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/steam/stream-release.txt)

## Related

- threatens: [Launcher downloads (/dl/)](../services/download-channel.md)
- threatens: [Launcher](../systems/launcher-system.md)
- relates-to: [Vox Stream (vox-stream)](../programs/vox-stream.md)
- relates-to: [Edge Worker (apps/edge)](../apps/edge-worker.md)
