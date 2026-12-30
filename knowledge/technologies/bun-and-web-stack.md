---
type: Technology
id: bun-and-web-stack
title: Bun and the web stack
description: The web apps (site, edge Worker, launcher page) are a Bun workspace with TypeScript 7, React 19 and Mantine 9; the site and launcher add three.js.
tags:
  - technology
  - bun
  - typescript
  - react
  - web
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/package.json
    title: The Bun workspace
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/package.json
    title: Site dependencies
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/launcher/package.json
    title: Launcher page dependencies
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/package.json
    title: Worker dependencies
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/build.ts#L1-L12"
    title: Site build
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/launcher/build.ts#L1-L14"
    title: Launcher page build
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L89-L131"
    title: CI for the web apps
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/Dockerfile#L52-L62"
    title: Site build in the image
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/build.ts#L69-L77"
    title: Bundling with Bun
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/build.ts#L1-L4"
    title: The Worker ships the built site
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/offline.tsx#L1-L10"
    title: The offline page
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/Dockerfile#L13"
    title: Bun version in the image
links:
  - rel: relates-to
    to: site
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: edge-worker
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: launcher-page
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

Bun is the package manager, bundler and test runner for the web apps. The root `package.json` makes `apps/*` one workspace with `build`, `typecheck` and `test` scripts.[^s1][^s2][^s9]

| App | Stack |
| --- | --- |
| `apps/site` | React 19, Mantine 9, three.js, react-markdown, TypeScript 7[^s2] |
| `apps/launcher` | React 19, Mantine 9, `@tauri-apps/api`, three.js[^s3] |
| `apps/edge` | TypeScript, wrangler 4; React and Mantine for the offline page[^s4][^s11] |

# Building

The site builds with `bun run build` into `apps/site/dist`, one HTML entry per page; the directory or the Worker serves it.[^s5][^s10] The launcher page builds into `apps/launcher/dist`, which the Tauri app reads at compile time.[^s6]

```bash
bun install
(cd apps/site && bun run typecheck && bun test && bun run build)
```

CI runs typecheck, tests and build for each app with Bun 1.4.5, the same version the Dockerfile uses.[^s7][^s8][^s12]

[^s1]: [The Bun workspace](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/package.json)
[^s2]: [Site dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/package.json)
[^s3]: [Launcher page dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/launcher/package.json)
[^s4]: [Worker dependencies](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/package.json)
[^s5]: [Site build](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/build.ts#L1-L12)
[^s6]: [Launcher page build](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/launcher/build.ts#L1-L14)
[^s7]: [CI for the web apps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L89-L131)
[^s8]: [Site build in the image](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/Dockerfile#L52-L62)
[^s9]: [Bundling with Bun](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/build.ts#L69-L77)
[^s10]: [The Worker ships the built site](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/build.ts#L1-L4)
[^s11]: [The offline page](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/src/offline.tsx#L1-L10)
[^s12]: [Bun version in the image](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/Dockerfile#L13)

## Related

- relates-to: [vox.fail site (apps/site)](../apps/site.md)
- relates-to: [Edge Worker (apps/edge)](../apps/edge-worker.md)
- relates-to: [Launcher page (apps/launcher)](../apps/launcher-page.md)
- relates-to: [vox-directory](../programs/vox-directory.md)
