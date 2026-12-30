---
type: Protocol
id: vox-links
title: vox:// links
description: The vox:// scheme is owned by the desktop launcher and only finishes a sign-in it started; the client still reads vox://login links given on its command line.
tags:
  - protocol
  - launcher
  - auth
  - security
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0007-launcher-updates-and-links.md
    title: ADR 0007
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/account.rs#L1-L14"
    title: Launcher sign-in
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/account.rs#L174-L192"
    title: Which links give a code
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/lib.rs#L1262-L1276"
    title: Link handling and logging
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/tauri.conf.json#L50-L56"
    title: Declared scheme
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/launch.rs#L1-L46"
    title: Client side
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/steam/README.md#L470-L488"
    title: Registration by platform
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/home/SignedIn.tsx#L120-L123"
    title: The site makes no login link
links:
  - rel: derived-from
    to: adr-0007-launcher-updates-and-links
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: part-of
    to: vox-launcher
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: launch-tokens-and-tickets
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

`vox://` is the desktop link scheme. The [launcher](../programs/vox-launcher.md) is the only app that declares it.[^s1][^s5]

# What is accepted

| Who | Link | Effect |
| --- | --- | --- |
| Launcher | `vox://login/cb?code=…&state=…` | Finishes the pending sign-in, only if `state` matches the one it issued |
| Launcher | Any other `vox://` link | Brings the window forward, nothing else |
| Client, by command line | `vox://login/<code>` or `vox://login?token=<code>` | Signs in with that launch token for this start only |

[^s3][^s4][^s6]

The launcher's sign-in normally returns to a listener on 127.0.0.1. The `vox://login/cb` link is a second way for the same one-time code to arrive, traded with a PKCE verifier.[^s2] There are no links for joining a world or anything else today.[^s3][^s6]

# Safety

The client does not save a code that came by link, because any web page can open one.[^s6] The launcher logs only the link's scheme and host.[^s4] When the launcher starts the game it passes the token in `VOX_TOKEN` with `VOX_TOKEN_NOSAVE=1`, not by link.[^s1][^s6] The site no longer makes `vox://login` links.[^s8]

# Where it is registered

The Windows setup and the `.deb` register the scheme when installed. An AppImage registers it when the player chooses "Install on this computer". The Steam depots register nothing. macOS delivery has not been checked on a Mac.[^s7]

[^s1]: [ADR 0007](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0007-launcher-updates-and-links.md)
[^s2]: [Launcher sign-in](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/account.rs#L1-L14)
[^s3]: [Which links give a code](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/account.rs#L174-L192)
[^s4]: [Link handling and logging](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/src/lib.rs#L1262-L1276)
[^s5]: [Declared scheme](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-launcher/tauri.conf.json#L50-L56)
[^s6]: [Client side](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/launch.rs#L1-L46)
[^s7]: [Registration by platform](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/steam/README.md#L470-L488)
[^s8]: [The site makes no login link](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/home/SignedIn.tsx#L120-L123)

## Related

- implements: [ADR 0007: The launcher's release key and vox://](../decisions/adr-0007-launcher-updates-and-links.md)
- part-of: [vox-launcher](../programs/vox-launcher.md)
- relates-to: [Launch tokens and tickets](launch-tokens-and-tickets.md)
