---
type: System
id: support-and-crash-reports
title: Crash reports and support
description: A crash leaves a record on the player's machine; a scrubbed zip goes, only if the player chose it, through the edge Worker to a private R2 bucket for up to 30 days.
tags:
  - support
  - crashes
  - privacy
  - launcher
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/crash.rs#L1-L11"
    title: Crash records and the run marker
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/support-bundle.md
    title: The bundle's contract
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/privacy.md
    title: What is held, sent and kept
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/support.rs#L1-L34"
    title: Admission, limits and reads
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/support.ts#L1-L27"
    title: The Worker's zip check
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/cloudflare-setup.sh#L170-L183"
    title: Bucket lifecycle and symbol store
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/support-bundles.md#L436-L470"
    title: Symbols as built
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/support-bundles.md#L620-L660"
    title: Server bundles and symbol status
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/src/bundles.rs#L40-L85"
    title: Reading and deleting through MCP
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L605-L615"
    title: The support routes
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/support.rs#L104-L135"
    title: An account's caps
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/crash.rs#L79-L96"
    title: Crash record fields
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L43"
    title: Support bucket binding
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/menu.rs#L317-L319"
    title: No report from the browser
links:
  - rel: part-of
    to: product-family
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: derived-from
    to: support-bundles-stay-private
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: depends-on
    to: support-bundle-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: cloudflare
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: relates-to
    to: vox-support
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: r2-storage
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: launcher-system
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# From crash to bucket

1. A panic in the desktop client writes a crash record with the message and backtrace. A run that dies with no panic is found at the next start by its leftover `run.json`.[^s1][^s12]
2. The launcher builds one zip: manifest, log tails, up to three crash records and performance files, at most 2 MiB. Names, folders, tokens and addresses are scrubbed first.[^s2][^s3]
3. It is sent only if the player turned on automatic reports or capture, or pressed Send. The game itself sends nothing. Save a copy first to read it.[^s3]
4. `POST /api/support` reaches the edge Worker, which checks the zip against fixed entry names and caps.[^s5][^s10]
5. The directory admits it, gives an id like `S-ABCDEFGH` and limits how many a sender may post.[^s4]
6. The Worker keeps it in the private `vox-support` bucket, which expires objects after 30 days. A signed-in account keeps at most 20 bundles and 24 MiB; the oldest are dropped first.[^s4][^s6][^s11][^s13]

| sender | per hour | per day |
| --- | --- | --- |
| guest (by address) | 2 | 5 |
| signed-in account | 5 | 10 |
| everyone | 40 | 100 |

[^s4]

# Who can read it

Pack moderators and maintainers can.[^s3][^s4] A bundle sent while signed in is tied to the account, and that player's AI can list, read and delete it through the MCP server with a one-use grant.[^s4][^s9] It is never put in a public issue; only the id is.[^s3] Automatic reports are sent without showing the content first.[^s3]

# Servers and symbols

The servers write crash records too and build a bundle with `--support-bundle`, without log tails or database content.[^s8] Release builds keep debug symbols apart, in a private `vox-symbols` bucket, and `tools/dev/symbolicate.sh` reads the Linux ones.[^s7]

# Notes and limits

- The browser client makes no bundle. The site's Report form can attach diagnostics, and those are public.[^s3][^s14]
- `docs/support-bundle.md` still lists MCP reading as not built. The MCP code has it.[^s2][^s9]
- A tagged build's symbol upload had not been run when the design was written.[^s8]
- Whether an end-to-end report has worked on vox.fail was not checked.

[^s1]: [Crash records and the run marker](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/crash.rs#L1-L11)
[^s2]: [The bundle's contract](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/support-bundle.md)
[^s3]: [What is held, sent and kept](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/privacy.md)
[^s4]: [Admission, limits and reads](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/support.rs#L1-L34)
[^s5]: [The Worker's zip check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/support.ts#L1-L27)
[^s6]: [Bucket lifecycle and symbol store](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/cloudflare-setup.sh#L170-L183)
[^s7]: [Symbols as built](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/support-bundles.md#L436-L470)
[^s8]: [Server bundles and symbol status](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/support-bundles.md#L620-L660)
[^s9]: [Reading and deleting through MCP](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/src/bundles.rs#L40-L85)
[^s10]: [The support routes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L605-L615)
[^s11]: [An account's caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/support.rs#L104-L135)
[^s12]: [Crash record fields](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/crash.rs#L79-L96)
[^s13]: [Support bucket binding](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L43)
[^s14]: [No report from the browser](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/menu.rs#L317-L319)

## Related

- part-of: [The product family](../project/product-family.md)
- implements: [Support bundles stay private](../decisions/support-bundles-stay-private.md)
- uses: [Support bundle](../formats/support-bundle-format.md)
- uses: [Cloudflare](../technologies/cloudflare.md)
- relates-to: [vox-support](../crates/vox-support.md)
- relates-to: [R2 buckets](../services/r2-storage.md)
- relates-to: [Launcher](launcher-system.md)
