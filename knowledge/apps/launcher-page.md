---
type: Web App
id: launcher-page
title: Launcher page (apps/launcher)
description: "The launcher's window: a React and Mantine page built with Bun, which talks only to the Rust commands of the Tauri app and makes no network requests."
tags:
  - launcher
  - web
  - ui
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/launcher/README.md
    title: Build, commands and events
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/launcher/src/App.tsx#L1-L8"
    title: Pages of the window
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/launcher/src/api.ts#L1-L6"
    title: The only calls into Rust
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/tauri.conf.json
    title: Content security policy and frontend folder
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/launcher/build.ts#L1-L57"
    title: What the build does
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/launcher/package.json
    title: Libraries and scripts
  - id: s7
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/capabilities/default.json
    title: Allowed commands
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/build.rs#L1-L69"
    title: Commands that get a permission
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/lib.rs#L1840-L1900"
    title: The command handlers
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/launcher/src/Diagnostics.tsx#L1-L5"
    title: The Diagnostics page
links:
  - rel: part-of
    to: vox-launcher
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: tauri
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: bun-and-web-stack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: relates-to
    to: launcher-system
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is for

The page the [launcher](../programs/vox-launcher.md) shows. It is built with Bun, React 19 and Mantine 9, and uses three.js for the character preview.[^s1][^s6][^s5]

# Pages

| Rail item | Content |
| --- | --- |
| Vox | Play, Installations (profiles and Collections), patch notes |
| Stream | Vox Stream |
| Character | the character editor |
| Crews | friends and crews |
| Editor | a placeholder, not built |
| Diagnostics | crash records and reports |
| Settings | graphics, controls, voice, packs, account, launcher updates and storage |

[^s2][^s1][^s10]

Pages stay mounted, so a running game keeps its output.[^s2]

# Rules

- It calls only Tauri commands, through `src/api.ts`, and listens to events from Rust.[^s3][^s1]
- It makes no network requests. Updates, sign-in, release notes and downloads run in Rust.[^s1] The content security policy allows no remote source.[^s4]
- It has no plugin permissions. The capability file lists each allowed command. A new command needs an `allow-` entry there and a place in the command lists in `build.rs` and `lib.rs`.[^s7][^s8][^s9]
- The device credential never reaches the page.[^s1]

The README's command list is shorter than the capability file, which also covers Vox Stream, collections, diagnostics, friends and self-install.[^s1][^s7]

# Building

```bash
cd apps/launcher && bun run build   # writes dist/
bun run typecheck && bun test
```

Build the page before the Rust app, which reads `dist/` at compile time.[^s1][^s4] The build copies the repository's fonts into `dist/fonts/` and the yard screenshot as the Vox page's picture.[^s5]

[^s1]: [Build, commands and events](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/launcher/README.md)
[^s2]: [Pages of the window](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/launcher/src/App.tsx#L1-L8)
[^s3]: [The only calls into Rust](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/launcher/src/api.ts#L1-L6)
[^s4]: [Content security policy and frontend folder](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/tauri.conf.json)
[^s5]: [What the build does](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/launcher/build.ts#L1-L57)
[^s6]: [Libraries and scripts](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/launcher/package.json)
[^s7]: [Allowed commands](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/capabilities/default.json)
[^s8]: [Commands that get a permission](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/build.rs#L1-L69)
[^s9]: [The command handlers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/lib.rs#L1840-L1900)
[^s10]: [The Diagnostics page](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/launcher/src/Diagnostics.tsx#L1-L5)

## Related

- part-of: [vox-launcher](../programs/vox-launcher.md)
- uses: [Tauri](../technologies/tauri.md)
- uses: [Bun and the web stack](../technologies/bun-and-web-stack.md)
- relates-to: [Launcher](../systems/launcher-system.md)
