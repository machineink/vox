---
type: Data Format
id: support-bundle-format
title: Support bundle
description: "A support bundle is one zip of at most 2 MiB with fixed entry names: manifest, summary, logs, crash records and performance files, scrubbed of names, tokens and addresses."
tags:
  - data-format
  - support
  - privacy
  - crash
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/bundle.rs#L17-L55"
    title: Caps and entry names
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/bundle.rs#L57-L96"
    title: What a bundle is built from
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/bundle.rs#L336-L350"
    title: Allowed names
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/scrub.rs#L99-L129"
    title: Scrub order
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/scrub.rs#L298-L312"
    title: Token, Steam id and hex shapes
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/support-bundle.md
    title: The contract page
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/support.ts#L6-L26"
    title: The Worker's caps and names
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/server.rs#L1-L7"
    title: A server's bundle
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/game.rs#L313-L344"
    title: The launcher's bundle
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/support.rs#L11-L43"
    title: Admission, ownership and send limits
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/support.rs#L115-L157"
    title: Per-account retention
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/cloudflare-setup.sh#L175-L180"
    title: Bucket lifecycle
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/journal.rs#L36-L50"
    title: Journal caps
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/applog.rs#L318-L352"
    title: The client's own bundle command
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/bundle.rs#L4-L5"
    title: Deflate and one fixed time
  - id: s16
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/scrub.rs#L91-L91"
    title: The token pattern
links:
  - rel: part-of
    to: vox-support
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: support-and-crash-reports
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: derived-from
    to: support-bundles-stay-private
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: r2-storage
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

A zip that a player saves or sends so a crash or a slow run can be debugged. Entries are deflate only with one fixed time, so the same input gives the same bytes.[^s1][^s6][^s15]

| Entry | Cap unpacked | Holds |
| --- | --- | --- |
| `manifest.json` | 16 KiB | Build, machine, how the last run ended. Always present |
| `summary.txt` | 8 KiB | The same for a person |
| `log.txt`, `log.prev.txt` | 256 KiB each | Ends of the game logs |
| `crash/<time>.json` | 64 KiB, newest three | Crash records |
| `perf.json` | 256 KiB | Session performance record |
| `capture.json` | 64 KiB | A timed capture |
| `journal.jsonl` | 4 MiB | Where the capture's time went; only with a capture |
| `flags.txt` | 8 KiB | A server's flags; only a server's bundle |

[^s1][^s2][^s6][^s13]

Whole bundle: 2 MiB as a file, 8 MiB unpacked, 16 entries. When it is too big, parts are dropped; the manifest and newest crash record never are.[^s1][^s2] Any other name is refused.[^s3]

## Scrubbing

Texts have control characters and URL queries removed, home, Vox and temp folders replaced, URL user names and world hosts removed, secret `name=value` pairs, `v1.` and `t1.` tokens, 17-digit Steam ids, long hex runs and IP addresses removed.[^s4][^s5][^s16] The token shape rule matches only `v1.` and `t1.`, not the witness's `w1.` and `wt1.` tokens; those are caught only as a named or bearer value.[^s5][^s16]

## Who makes it

The launcher builds a player's bundle from the game's folder. Its manifest gives version `unknown` and protocol 0.[^s9] `vox-client --support-bundle <file>` writes one by hand, with the client's build information.[^s14] A server's bundle has the build, machine, flags and crash records, and never reads a database.[^s8]

## Sending and keeping

`POST /api/support` answers an id (`S-` and eight characters). A guest may send 2 an hour and 5 a day, an account 5 and 10, everyone together 40 and 100. A signed-in sender's bundle is tied to the account.[^s10][^s6] An account keeps at most 20 bundles and 24 MiB, and the bucket deletes all bundles after 30 days.[^s11][^s12] The contract page still says retention is not built; the code and setup script have it.[^s6][^s11]

## A mismatch

The Worker's list of names has no `flags.txt`, so it would refuse to upload a server's bundle, which the Rust reader accepts.[^s7][^s3]

[^s1]: [Caps and entry names](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/bundle.rs#L17-L55)
[^s2]: [What a bundle is built from](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/bundle.rs#L57-L96)
[^s3]: [Allowed names](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/bundle.rs#L336-L350)
[^s4]: [Scrub order](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/scrub.rs#L99-L129)
[^s5]: [Token, Steam id and hex shapes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/scrub.rs#L298-L312)
[^s6]: [The contract page](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/support-bundle.md)
[^s7]: [The Worker's caps and names](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/support.ts#L6-L26)
[^s8]: [A server's bundle](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/server.rs#L1-L7)
[^s9]: [The launcher's bundle](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/game.rs#L313-L344)
[^s10]: [Admission, ownership and send limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/support.rs#L11-L43)
[^s11]: [Per-account retention](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/support.rs#L115-L157)
[^s12]: [Bucket lifecycle](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/cloudflare-setup.sh#L175-L180)
[^s13]: [Journal caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/journal.rs#L36-L50)
[^s14]: [The client's own bundle command](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/applog.rs#L318-L352)
[^s15]: [Deflate and one fixed time](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/bundle.rs#L4-L5)
[^s16]: [The token pattern](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/scrub.rs#L91-L91)

## Related

- part-of: [vox-support](../crates/vox-support.md)
- supports: [Crash reports and support](../systems/support-and-crash-reports.md)
- implements: [Support bundles stay private](../decisions/support-bundles-stay-private.md)
- relates-to: [R2 buckets](../services/r2-storage.md)
