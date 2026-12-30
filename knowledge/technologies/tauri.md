---
type: Technology
id: tauri
title: Tauri
description: The desktop launcher is a Tauri 2 app in its own Cargo workspace; its page is apps/launcher and only listed Rust commands are reachable from it.
tags:
  - technology
  - tauri
  - launcher
  - desktop
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/Cargo.toml#L1-L53"
    title: Package, workspace and plugins
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/lib.rs#L1-L10"
    title: The shell
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/capabilities/default.json
    title: Page permissions
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/tauri.conf.json#L17-L63"
    title: Content policy, bundles, updater
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/launcher.yml#L1-L31"
    title: Launcher release workflow
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/launcher/build.ts#L1-L6"
    title: Page build
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/credfile.rs#L1-L14"
    title: The credential file on Linux
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/build.rs#L1-L69"
    title: Commands that get a permission
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/lib.rs#L1840-L1900"
    title: The command handlers
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/tauri.conf.json#L6-L8"
    title: The page folder
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/launcher.yml#L194-L206"
    title: The updater key replaces the placeholder
links:
  - rel: derived-from
    to: launcher-is-the-front-door
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: adr-0007-launcher-updates-and-links
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: relates-to
    to: vox-launcher
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: launcher-page
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: bun-and-web-stack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

`bins/vox-launcher` uses Tauri 2: a Rust shell with one window that shows a web page. It installs, updates and starts the game. It has its own Cargo workspace and version, so root `cargo` commands skip it.[^s1][^s2]

# Plugins used

Updater, opener, dialog, deep link and single instance. The device credential goes in the OS keychain through `keyring`, or on Linux without a reachable keyring into a file only the player can read.[^s1][^s7]

# Keep the page boxed in

The page may call only the commands listed in `capabilities/default.json`. No plugin has a page permission: updater, browser, file dialog, deep link and downloads are called from Rust, so the page does not reach the network itself.[^s2][^s3] The content security policy allows scripts from the app only.[^s4] A new command goes in three places: the handler list in `lib.rs`, the command list in `build.rs`, and an `allow-` entry in the capabilities file. It needs no plugin permission.[^s9][^s8][^s3]

# Build and ship

The page is built into `apps/launcher/dist` first; Tauri reads it at compile time.[^s6][^s10] Bundle targets are NSIS, dmg, AppImage and deb.[^s4] A `launcher-v*` tag runs `launcher.yml`, and Tauri signs the updater files with its own key.[^s5] The updater reads `https://vox.fail/dl/launcher/latest.json`; the public key in `tauri.conf.json` is a placeholder that the workflow replaces.[^s4][^s11] It registers the `vox://` scheme.[^s4]

Windows builds are not code-signed. See [the risk](../risks/risk-unsigned-windows-builds.md).[^s5]

[^s1]: [Package, workspace and plugins](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/Cargo.toml#L1-L53)
[^s2]: [The shell](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/lib.rs#L1-L10)
[^s3]: [Page permissions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/capabilities/default.json)
[^s4]: [Content policy, bundles, updater](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/tauri.conf.json#L17-L63)
[^s5]: [Launcher release workflow](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/launcher.yml#L1-L31)
[^s6]: [Page build](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/launcher/build.ts#L1-L6)
[^s7]: [The credential file on Linux](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/credfile.rs#L1-L14)
[^s8]: [Commands that get a permission](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/build.rs#L1-L69)
[^s9]: [The command handlers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/lib.rs#L1840-L1900)
[^s10]: [The page folder](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/tauri.conf.json#L6-L8)
[^s11]: [The updater key replaces the placeholder](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/launcher.yml#L194-L206)

## Related

- implements: [The launcher is the one front door](../decisions/launcher-is-the-front-door.md)
- implements: [ADR 0007: The launcher's release key and vox://](../decisions/adr-0007-launcher-updates-and-links.md)
- relates-to: [vox-launcher](../programs/vox-launcher.md)
- relates-to: [Launcher page (apps/launcher)](../apps/launcher-page.md)
- relates-to: [Bun and the web stack](bun-and-web-stack.md)
