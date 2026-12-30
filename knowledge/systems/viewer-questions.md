---
type: System
id: viewer-questions
title: Viewer questions
description: Viewers record a question on Vox Stream's ask page; the streamer hears and approves it before it airs in the viewer's own voice. Covers limits, security controls and known weaknesses.
tags:
  - vox-stream
  - security
  - moderation
  - audience
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/mod.rs#L1-L11"
    title: The ask page
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/mod.rs#L118-L122"
    title: Listening address and workers
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/configure.rs#L165-L215"
    title: Settings and defaults
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/questions/mod.rs#L1-L18"
    title: Queue and moderation
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/questions/mod.rs#L94-L118"
    title: Limits
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/questions/queue.rs#L358-L470"
    title: Approval, finishing and bans
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/questions/queue.rs#L66-L84"
    title: Old entries dropped at start
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/guest/mod.rs#L1-L14"
    title: The guest on stage
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/http.rs#L11-L57"
    title: Headers and client address
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/routes.rs#L14-L24"
    title: Request rate limit
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/routes.rs#L160-L200"
    title: Upload checks
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/login.rs#L1-L45"
    title: Typed-name sign-in
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/installer/vox-stream.nsi#L115-L118"
    title: Installer firewall section
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L556"
    title: Review check on viewer text
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/control.rs#L362-L395"
    title: The control page's question rows
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/mod.rs#L40-L41"
    title: Session header and cap
  - id: s17
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/questions/mod.rs#L31"
    title: Hard ceiling on length
  - id: s18
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L420-L422"
    title: Voice is not changed or synthesised
links:
  - rel: part-of
    to: vox-stream
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: no-synthetic-voices
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-ask-page-forwarded-address
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: audience-interaction
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: avatar-control
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Flow

1. The page runs on its own port (7778), bound to 127.0.0.1. Viewers reach it through a tunnel. Nothing on it can drive the avatar.[^s1][^s2]
2. A viewer signs in with Twitch's device code (the name is read once and the token thrown away), or, when no Twitch client ID is set and `ask_names=true`, types a name, shown as unverified.[^s1][^s3][^s12]
3. They pick a character, record, listen and send. The question is New.[^s1][^s4]
4. The streamer must play it before Approve works. Only an approved question can air.[^s6]
5. On air, their character appears beside the host and speaks in their own recording.[^s8][^s4]

The queue is closed until opened (`ask_open`).[^s3]

# Limits

| limit | default |
| --- | --- |
| length | 1 to 30 s (hard ceiling 60 s)[^s17] |
| waiting per viewer | 1 |
| per viewer per stream (12 h window) | 3 |
| gap between sends | 60 s |
| waiting in the queue | 200 |

[^s5]

# Controls

- Strict content security policy, no framing, no caching, no referrer.[^s9] Sessions use a header, not cookies; at most 5,000.[^s16]
- Per address: 120 requests a minute, 6 uploads and 5 typed-name tries per 10 minutes. Uploads are size-checked before reading.[^s10][^s11][^s12]
- Bans cover the account, and the address for typed names. Twitch chat bans carry over. Blocked words flag transcripts and hide matching names.[^s4][^s6]
- A recording is deleted when done, skipped or banned. Entries older than 24 h are dropped when the app starts.[^s6][^s7]
- The voice is never changed or synthesised.[^s4][^s18]
- Text supplied by viewers must be put on a page with `textContent`, never `innerHTML`.[^s14] The control page's question rows do so today, but the project's review list still has this check open.[^s15][^s14]

# Known weaknesses

- For a local peer the app trusts `CF-Connecting-IP`, else the **first** `X-Forwarded-For` entry. Behind a proxy that only appends to that header, a viewer can choose their address and get round per-address limits and typed-name bans.[^s9] See [the risk](../risks/risk-ask-page-forwarded-address.md).
- The Windows installer still offers a firewall rule for port 7778 although the server listens only on 127.0.0.1.[^s13][^s2]

An older note said everything is dropped after 24 h. That check runs only at start.[^s7]

[^s1]: [The ask page](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/mod.rs#L1-L11)
[^s2]: [Listening address and workers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/mod.rs#L118-L122)
[^s3]: [Settings and defaults](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/app/configure.rs#L165-L215)
[^s4]: [Queue and moderation](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/questions/mod.rs#L1-L18)
[^s5]: [Limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/questions/mod.rs#L94-L118)
[^s6]: [Approval, finishing and bans](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/questions/queue.rs#L358-L470)
[^s7]: [Old entries dropped at start](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/questions/queue.rs#L66-L84)
[^s8]: [The guest on stage](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/guest/mod.rs#L1-L14)
[^s9]: [Headers and client address](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/http.rs#L11-L57)
[^s10]: [Request rate limit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/routes.rs#L14-L24)
[^s11]: [Upload checks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/routes.rs#L160-L200)
[^s12]: [Typed-name sign-in](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/login.rs#L1-L45)
[^s13]: [Installer firewall section](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/installer/vox-stream.nsi#L115-L118)
[^s14]: [Review check on viewer text](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L556)
[^s15]: [The control page's question rows](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/controls/control.rs#L362-L395)
[^s16]: [Session header and cap](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/ask/mod.rs#L40-L41)
[^s17]: [Hard ceiling on length](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-stream/src/audience/questions/mod.rs#L31)
[^s18]: [Voice is not changed or synthesised](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L420-L422)

## Related

- part-of: [Vox Stream (vox-stream)](../programs/vox-stream.md)
- relates-to: [No synthetic voices](../constraints/no-synthetic-voices.md)
- relates-to: [The ask page may trust a spoofed address](../risks/risk-ask-page-forwarded-address.md)
- relates-to: [Audience interaction](audience-interaction.md)
- relates-to: [Vox Stream control](avatar-control.md)
