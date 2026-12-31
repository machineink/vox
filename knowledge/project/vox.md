---
type: Project
id: vox
title: Vox
description: Vox is a shared block world (browser and desktop, live at vox.fail) and Vox Stream (a desktop avatar app), built in one Rust workspace. Alpha, version 0.10.0.
tags:
  - project
  - overview
  - vox
  - vox-stream
generated:
  by: pi-agent/claude-opus-5-6
  at: 2026-12-31T18:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/33823069a7c5b338842ee1956c90a1480d4cb944/README.md#L1-L46"
    title: "What Vox is, what a player can do"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L27-L38"
    title: The two products
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/README.md#L88-L126"
    title: Technologies, shape of the system, known limits
  - id: s4
    resource: "https://github.com/machineink/vox/blob/33823069a7c5b338842ee1956c90a1480d4cb944/Cargo.toml#L1-L11"
    title: "Workspace members and version"
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L89-L96"
    title: Dependency rules
links:
  - rel: relates-to
    to: product-family
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: machine-ink
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: rust
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: bevy
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: repository-layout
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: current-state
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: history
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

Two products share one Cargo workspace.[^s2]

| Product | What it is |
| --- | --- |
| Vox | A shared world of quarter-metre blocks. You sign in, make a block character, walk through doorways between worlds, build with others and take on a quest. It runs on the desktop and in a browser with WebGPU, and is live at vox.fail.[^s1][^s2] |
| Vox Stream | A desktop app that moves a block character with your voice, for live streams.[^s1][^s2] |

The version is 0.10.0 and Vox is in alpha.[^s1][^s4]

## What the shared world has

Building with 160 base blocks, water, fire, snow and circuits; a generated planet (Home) with weather and wildlife; other worlds behind doorways; one quest with a generated crypt and real-time combat; 71 characters; voice chat, friends and raid parties; an editor, Luau scripts and content packs.[^s1]

Limits stated in the README: one quest and one fighting dungeon, no fighting between players, 24 players to a world on vox.fail, and browser speed on phones and weak graphics chips is not measured.[^s3]

## How it is made

| Part | Technology |
| --- | --- |
| Game, desktop and browser | Rust, Bevy 0.20, WebGPU; WebAssembly in the browser |
| World servers | Rust, Tokio and Axum, WebSockets, SQLite |
| World scripts | Luau, sandboxed on the server |
| Website and editor | TypeScript, React, Mantine, Bun |
| Launcher | Tauri |
| Hosting | Cloudflare Workers, Containers and R2 |

[^s3]

The game and the servers share one set of rules, `vox-core`, which has no Bevy. The client predicts your moves and edits, and the server has the last word. Each world runs on its own thread, starts when someone arrives and stops when empty.[^s3][^s5] Libraries are in `crates/`, programs in `bins/`, web apps in `apps/`.[^s5] See [Repository layout](repository-layout.md).

[^s1]: [What Vox is, what a player can do](https://github.com/machineink/vox/blob/33823069a7c5b338842ee1956c90a1480d4cb944/README.md#L1-L46)
[^s2]: [The two products](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L27-L38)
[^s3]: [Technologies, shape of the system, known limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/README.md#L88-L126)
[^s4]: [Workspace members and version](https://github.com/machineink/vox/blob/33823069a7c5b338842ee1956c90a1480d4cb944/Cargo.toml#L1-L11)
[^s5]: [Dependency rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L89-L96)

## Related

- relates-to: [The product family](product-family.md)
- relates-to: [Machine Ink](machine-ink.md)
- depends-on: [Rust and the Cargo workspace](../technologies/rust.md)
- depends-on: [Bevy 0.20.1](../technologies/bevy.md)
- relates-to: [Repository layout](repository-layout.md)
- relates-to: [Current state](../status/current-state.md)
- relates-to: [vox.fail production](../services/vox-fail.md)
- relates-to: [Project timeline](history.md)
