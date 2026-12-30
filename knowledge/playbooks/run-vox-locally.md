---
type: Playbook
id: run-vox-locally
title: Run Vox locally
description: Start the local worlds and the desktop client with tools/dev/play-local.sh, or run one program at a time; the script has no directory, so no accounts or dungeons.
tags:
  - playbook
  - development
  - local
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/development.md#L6-L48"
    title: Set up and running
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/play-local.sh
    title: The local script
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/development.md#L52-L57"
    title: Building the browser game and the site
links:
  - rel: relates-to
    to: vox-host
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-client
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: accept-the-m1-quest
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: test-and-check-changes
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Before you start

1. Install Rust through rustup (the repository pins the version) and, for web pages, Bun 1.4. A GPU with Vulkan, Metal or DirectX 12 runs the game.[^s1]
2. On Linux install the headers: `libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev` (Debian or Ubuntu).[^s1]

# Everything at once

```bash
tools/dev/play-local.sh
tools/dev/play-local.sh --name Sam --model models/dog.glb
```

The script builds `vox-host` and `vox-client` in release, starts one host on `127.0.0.1:7790` with Limbo, Home, Ember, Lumen, the Moon, the town, the Dark Sea and orbit, then joins Limbo. Guests may edit (`--editors-all`). Worlds are saved in `local-worlds/`. It stops the host when the client closes.[^s2]

If it says the port is in use, a host is left over: `pkill vox-host`.[^s2]

# One program at a time

```bash
cargo run --release -p vox-server -- --listen 127.0.0.1:7780 --db limbo.db
cargo run --release -p vox-client -- --world ws://127.0.0.1:7780/ws --name Sam
cargo run --release -p vox-directory -- --listen 127.0.0.1:7700
```

[^s1]

# The site

`tools/dev/build_web.sh` builds the browser game, then `bun install` and `(cd apps/site && bun run build)` build the pages. `play-local.sh` serves no site, so `/edit` is not started.[^s3][^s2]

# It worked if

The client opens in Limbo and a doorway takes you to another world. There is no directory, so there are no accounts, parties or dungeons; use [the quest rig](accept-the-m1-quest.md) for those.[^s1][^s2]

[^s1]: [Set up and running](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/development.md#L6-L48)
[^s2]: [The local script](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/play-local.sh)
[^s3]: [Building the browser game and the site](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/development.md#L52-L57)

## Related

- relates-to: [vox-host](../programs/vox-host.md)
- relates-to: [vox-client](../programs/vox-client.md)
- relates-to: [vox-directory](../programs/vox-directory.md)
- relates-to: [Run the quest acceptance and the walk gate](accept-the-m1-quest.md)
- relates-to: [Test and check a change](test-and-check-changes.md)
