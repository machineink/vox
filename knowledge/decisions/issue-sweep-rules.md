---
type: Decision
id: issue-sweep-rules
title: Rules from the open-issue sweep
description: "Rules settled while working the open GitHub issues on 2026-11-29: portal sizes and charges, net-block Authority, draft-then-publish releases, Steam ticket sign-in and ring-water swell."
tags:
  - editor
  - economy
  - release
  - steam
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/issue-sweep-2026-11-29.md
    title: "Old note: the rules"
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/issue-triage-2026-11-29.md
    title: The triage table
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L22-L36"
    title: Basic portal limits
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/edit_helpers.rs#L103-L118"
    title: The purchase key
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/entity_edits.rs#L254-L259"
    title: A retry is charged once
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/edit_helpers.rs#L127-L176"
    title: Net blocks and the debt
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L51-L59"
    title: Earning limits
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/release/publish.sh#L1-L27"
    title: Draft then publish
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/tickets.rs#L1-L34"
    title: Steam ticket sign-in
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/shaders/water.wesl#L32-L39"
    title: Swell fade
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/stream.yml#L27-L29"
    title: Today's stream tags
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/editor/undo.rs#L496-L512"
    title: Refused undo steps
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1000-L1009"
    title: A portal removed within a minute is refunded
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/tickets.rs#L240-L266"
    title: The app id check and the sign-in limit
links:
  - rel: relates-to
    to: world-editor
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: economy-and-authority
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: authority-is-not-transferable
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: signed-release-downloads
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: identity-and-accounts
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

| Area | Rule |
| --- | --- |
| Portals | A basic builder's portal is 2 to 4 m wide and 3 to 8 m tall, one set of numbers for world, directory and page[^s3] |
| Portal charges | One purchase key from world, account, edit id and body, not the connection, so a retry is charged once[^s4][^s5] |
| Authority | Only net new blocks count, and minutes count only when the player moved. A debt from breaking stays until paid off, capped at 4,800[^s6][^s7] |
| Editor undo | A refused undo or redo is kept only if the refusal may pass later; otherwise the step is dropped[^s12] |
| Releases | A release is made as a draft, filled, then published[^s8] |
| Steam tickets | Each ticket works once, the app id is checked, and 30 sign-ins per Steam account per window[^s9][^s14] |
| Water | The swell fades out with distance, so the flat far-field water continues without a step[^s10] |

# Why

The sweep fixed reported or code-read faults: a portal charged twice on retry, Authority farmed by placing and breaking or standing idle, and release files refused by an already published release.[^s2]

# Today

The rules above are in the code.[^s3][^s4][^s6][^s9] Two things moved on:[^s1]

- The stream app's tags were then `avatar-v*`. They are now `stream-v*`.[^s1][^s11]
- The old note marked the Steam ticket flow as not checked against real Steam. No later check is recorded.[^s1]

Undoing a paid portal does not always refund it: only within a minute of placing it.[^s2][^s13]

[^s1]: [Old note: the rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/issue-sweep-2026-11-29.md)
[^s2]: [The triage table](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/issue-triage-2026-11-29.md)
[^s3]: [Basic portal limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/edit.rs#L22-L36)
[^s4]: [The purchase key](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/edit_helpers.rs#L103-L118)
[^s5]: [A retry is charged once](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/entity_edits.rs#L254-L259)
[^s6]: [Net blocks and the debt](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/edit_helpers.rs#L127-L176)
[^s7]: [Earning limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L51-L59)
[^s8]: [Draft then publish](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/release/publish.sh#L1-L27)
[^s9]: [Steam ticket sign-in](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/tickets.rs#L1-L34)
[^s10]: [Swell fade](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/shaders/water.wesl#L32-L39)
[^s11]: [Today's stream tags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/stream.yml#L27-L29)
[^s12]: [Refused undo steps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/editor/undo.rs#L496-L512)
[^s13]: [A portal removed within a minute is refunded](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/game.rs#L1000-L1009)
[^s14]: [The app id check and the sign-in limit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/tickets.rs#L240-L266)

## Related

- relates-to: [World editor](../game/world-editor.md)
- relates-to: [Authority, currencies and the ledger](../game/economy-and-authority.md)
- relates-to: [Authority cannot be sent](authority-is-not-transferable.md)
- relates-to: [Release downloads are packed reproducibly and signed](signed-release-downloads.md)
- relates-to: [Identity and accounts](../systems/identity-and-accounts.md)
