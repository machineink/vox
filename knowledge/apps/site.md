---
type: Web App
id: site
title: vox.fail site (apps/site)
description: "The vox.fail pages in React and Mantine: sign-in, character, friends, help, account and admin pages, the world editor and the host of the browser client."
tags:
  - web
  - site
  - wasm
  - editor
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/README.md
    title: Commands, layout and notes
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/build.ts
    title: The build
  - id: s3
    resource: https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/pages
    title: One HTML entry per page
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/help/pages.ts#L1-L20"
    title: Help pages bundled from docs/help
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/game/wasm.ts#L1-L60"
    title: Loading the browser client
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/editor/EditorPage.tsx#L1-L4"
    title: The editor page
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/components/ReportDialog.tsx#L1-L4"
    title: Report form
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L476-L512"
    title: Page routes in the directory
  - id: s9
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/README.md
    title: Who serves the files on vox.fail
  - id: s10
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/build_web.sh
    title: Building the client
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/components/LiveWorld.tsx#L1-L32"
    title: "The front page's live view: when it starts and which world"
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/game/wasm.ts#L163-L177"
    title: Where the live view can run
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L77-L80"
    title: Paths passed to the servers
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/ports.ts#L6-L8"
    title: The MCP paths
links:
  - rel: depends-on
    to: bun-and-web-stack
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: webassembly-and-webgpu
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: depends-on
    to: vox-client
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: edge-worker
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: world-editor
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is for

The pages people see at vox.fail, built with Bun, React 19 and Mantine 9.[^s1] On vox.fail the [edge Worker](edge-worker.md) serves the files. Only `/api/`, `/auth/` (sign-in), `/w/` (world connections), `/mcp` and the OAuth metadata paths go to the servers.[^s9][^s13][^s14] A local [directory](../programs/vox-directory.md) can serve them with `--web apps/site/dist`.[^s1][^s8]

# Pages

Each file in `src/pages` is one URL.[^s2][^s3]

| Page | For |
| --- | --- |
| `/`, `/create`, `/friends`, `/help` | sign-in, character and inventory, friends and raids, help |
| `/play`, `/edit` | the game in the browser, the world editor |
| `/launcher`, `/pair` | signing in the launcher |
| `/oauth`, `/consent`, `/apps`, `/signed-in` | signing apps and sites in |
| `/workspaces`, `/sessions`, `/i/<token>`, `/review`, `/admin` | creators, invites, moderation |

[^s3][^s8][^s1] `/inventory` now redirects to a tab of `/create`.[^s1]

# The browser client

The wasm client is loaded at run time from `/pkg/vox_client.js`, not bundled.[^s5] Build it first with `tools/dev/build_web.sh`, then `bun run build`.[^s10][^s1] The front page's live view starts it in watch mode when a visitor clicks "Watch live" in a showing tab, on the first listed world that isn't Limbo (Limbo only if it is the only one).[^s11] It is not offered without WebGPU, with reduced motion or data saver, or on narrow screens.[^s12] `/edit?world=<id>` starts it in edit mode after asking the directory what the account may do.[^s6]

# Help and reports

Help pages are the Markdown in `docs/help`, imported as text when the site is bundled, so edit those files.[^s4] Any page can file a report or idea; the directory turns it into a GitHub issue.[^s7]

# Rules

The content security policy allows only the site's own scripts, so add no inline script (for example Mantine's `ColorSchemeScript`). The site is dark only. `/assets` and `/data` are not part of this build.[^s1] The README's layout section lists fewer features than `src` holds.[^s1][^s3]

[^s1]: [Commands, layout and notes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/README.md)
[^s2]: [The build](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/build.ts)
[^s3]: [One HTML entry per page](https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/pages)
[^s4]: [Help pages bundled from docs/help](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/help/pages.ts#L1-L20)
[^s5]: [Loading the browser client](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/game/wasm.ts#L1-L60)
[^s6]: [The editor page](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/editor/EditorPage.tsx#L1-L4)
[^s7]: [Report form](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/components/ReportDialog.tsx#L1-L4)
[^s8]: [Page routes in the directory](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/state.rs#L476-L512)
[^s9]: [Who serves the files on vox.fail](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/README.md)
[^s10]: [Building the client](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/build_web.sh)
[^s11]: [The front page's live view: when it starts and which world](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/components/LiveWorld.tsx#L1-L32)
[^s12]: [Where the live view can run](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/game/wasm.ts#L163-L177)
[^s13]: [Paths passed to the servers](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/worker.ts#L77-L80)
[^s14]: [The MCP paths](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/ports.ts#L6-L8)

## Related

- uses: [Bun and the web stack](../technologies/bun-and-web-stack.md)
- uses: [WebAssembly and WebGPU](../technologies/webassembly-and-webgpu.md)
- depends-on: [vox-client](../programs/vox-client.md)
- depends-on: [vox-directory](../programs/vox-directory.md)
- relates-to: [Edge Worker (apps/edge)](edge-worker.md)
- relates-to: [World editor](../game/world-editor.md)
