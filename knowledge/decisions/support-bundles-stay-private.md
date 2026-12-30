---
type: Decision
id: support-bundles-stay-private
title: Support bundles stay private
description: Crash and log bundles are scrubbed on the player's machine, sent only by the launcher when the player asks, and kept at most 30 days in a private R2 bucket. Public reports carry only an id.
tags:
  - support
  - privacy
  - crash-reports
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/support-bundles.md#L13-L34"
    title: The four rules
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/support-bundles.md#L688-L710"
    title: Account-tied bundles, 2026-12-17
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.8.4.md
    title: Reports go from the launcher only
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/privacy.md#L31-L63"
    title: What is removed, when it is sent, who reads it
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/support.rs#L1-L33"
    title: Admission, moderator reads and limits
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L605-L610"
    title: The private bucket
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/cloudflare-setup.sh#L175-L180"
    title: The 30-day rule
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/support-bundles.md
    title: Old note
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/support-bundles.md#L315-L319"
    title: The design ruled out always send
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/support.rs#L104-L135"
    title: An account's caps
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L43"
    title: The bucket's name
links:
  - rel: relates-to
    to: support-and-crash-reports
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: support-bundle-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-support
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: alpha-reports-to-github
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-mcp
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

A support bundle is a small zip of facts about a crash or a session. The design's rules: the player says yes before anything leaves the machine; the bundle holds only named fields and files; it is private and never put in a public issue; and it is small, with no executable content.[^s1]

# Why

A bundle holds logs and machine facts, and reports are public GitHub issues. So the issue gets the id only.[^s1][^s8]

# Today

- The game sends nothing and has no Send a report screen (0.8.4). The launcher sends, when the player presses Send a report now, or turns on "Send reports automatically" or a one-off performance capture. Both settings are off by default.[^s3][^s4]
- Automatic sending does not show the bundle first. The player can save a copy to read.[^s4] The design had said there would be no "always send" setting.[^s9]
- Home folder, tokens, secrets, addresses and Steam ids are scrubbed. The help page says it cannot catch every name.[^s4]
- The Worker stores the bundle in the private bucket `vox-support` and serves it only after the directory allows it.[^s5][^s6][^s11] A bucket rule deletes it after 30 days.[^s7]
- Moderators can read bundles. A bundle sent while signed in is also tied to the account: its owner's AI may list, read and delete it through [vox-mcp](../programs/vox-mcp.md). One account keeps at most 20 bundles and 24 MiB; the oldest are dropped first.[^s2][^s5][^s10]
- Deleting an account does not yet delete its bundles.[^s2]

| Sender | Per hour | Per day |
| --- | --- | --- |
| Guest, per address | 2 | 5 |
| Account | 5 | 10 |
| Everyone | 40 | 100[^s5] |

A bundle is at most 2 MiB.[^s5]

Older notes said nothing is sent until the player has read it and pressed Send, and that no account id is stored. Neither holds now.[^s8][^s2][^s4]

[^s1]: [The four rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/support-bundles.md#L13-L34)
[^s2]: [Account-tied bundles, 2026-12-17](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/support-bundles.md#L688-L710)
[^s3]: [Reports go from the launcher only](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.8.4.md)
[^s4]: [What is removed, when it is sent, who reads it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/privacy.md#L31-L63)
[^s5]: [Admission, moderator reads and limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/support.rs#L1-L33)
[^s6]: [The private bucket](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L605-L610)
[^s7]: [The 30-day rule](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/cloudflare-setup.sh#L175-L180)
[^s8]: [Old note](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/support-bundles.md)
[^s9]: [The design ruled out always send](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/support-bundles.md#L315-L319)
[^s10]: [An account's caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/support.rs#L104-L135)
[^s11]: [The bucket's name](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L43)

## Related

- relates-to: [Crash reports and support](../systems/support-and-crash-reports.md)
- relates-to: [Support bundle](../formats/support-bundle-format.md)
- relates-to: [vox-support](../crates/vox-support.md)
- relates-to: [Closed alpha banner and reports as GitHub issues](alpha-reports-to-github.md)
- relates-to: [vox-mcp](../programs/vox-mcp.md)
