---
type: Crate
id: vox-support
title: vox-support
description: Crash records, the run marker, the performance record and journal, the secret scrubber and the capped support bundle zip, used by clients, launcher and servers.
tags:
  - crate
  - support
  - crash
  - privacy
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/lib.rs#L1-L21"
    title: Module list
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/crash.rs#L1-L33"
    title: Crash records and the run marker
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/scrub.rs#L1-L7"
    title: The scrubber
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/server.rs#L1-L7"
    title: The servers' side
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/Cargo.toml
    title: Dependencies
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/bundle.rs#L1-L30"
    title: The zip
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/journal.rs#L1-L12"
    title: The performance journal
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L89-L96"
    title: Who uses it
  - id: s9
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/build.rs
    title: The commit in a server's bundle
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/Cargo.toml#L14-L16"
    title: The MCP server uses it
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/manifest.rs#L1-L2"
    title: What the manifest records
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/scrub.rs#L98-L110"
    title: The scrubbing rules
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/bundle.rs#L168-L187"
    title: The bundle scrubs each text
links:
  - rel: supports
    to: support-bundle-format
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: support-and-crash-reports
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

`vox-support` holds the parts of crash reporting that need no engine. It depends on no other Vox crate (`vox-core` only in tests). The record and scrubber code also builds for wasm; the zip code and the server side are native only.[^s1][^s5]

| Module | Holds |
| --- | --- |
| `manifest` | Which build made a bundle, on what machine, and how the last run ended |
| `crash` | The crash record and the run marker |
| `scrub` | Removes home folders, tokens and addresses from text |
| `perf`, `capture`, `journal` | The session record, a timed capture and where its frame time went |
| `bundle` | The zip writer and checked reader, with caps |
| `server` | A server's panic hook and bundle |

[^s1][^s7][^s11][^s12]

## How crashes are caught

A panic writes a record into `crash/`. A run that dies without a panic leaves `run.json` behind; the next start turns it into a record if its process is gone. A record is at most 64 KiB.[^s2]

A server keeps no run marker and no log file, so its bundle holds the build, the machine, the command line with secrets removed and the crash records. It never reads a database.[^s4] The build commit comes from `VOX_BUILD` or `GITHUB_SHA`.[^s9]

## Rules

The scrubber runs on the player's machine before anything is written, so a bug in it leaks data; each rule has its own test.[^s3] Do not add a new text to a bundle without passing it through the scrubber.[^s3][^s6][^s13]

## Who uses it

The client, launcher, world server, host, directory and MCP server.[^s8][^s10] See [the bundle format](../formats/support-bundle-format.md).[^s6]

[^s1]: [Module list](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/lib.rs#L1-L21)
[^s2]: [Crash records and the run marker](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/crash.rs#L1-L33)
[^s3]: [The scrubber](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/scrub.rs#L1-L7)
[^s4]: [The servers' side](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/server.rs#L1-L7)
[^s5]: [Dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/Cargo.toml)
[^s6]: [The zip](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/bundle.rs#L1-L30)
[^s7]: [The performance journal](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/journal.rs#L1-L12)
[^s8]: [Who uses it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L89-L96)
[^s9]: [The commit in a server's bundle](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/build.rs)
[^s10]: [The MCP server uses it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/Cargo.toml#L14-L16)
[^s11]: [What the manifest records](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/manifest.rs#L1-L2)
[^s12]: [The scrubbing rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/scrub.rs#L98-L110)
[^s13]: [The bundle scrubs each text](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/bundle.rs#L168-L187)

## Related

- supports: [Support bundle](../formats/support-bundle-format.md)
- supports: [Crash reports and support](../systems/support-and-crash-reports.md)
- part-of: [Vox](../project/vox.md)
