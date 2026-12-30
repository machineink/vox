---
type: Decision
id: adr-0017-creating-with-your-own-ai
title: "ADR 0017: Creating with your own AI"
description: "People would make vox content with their own AI: creation tools in the vox MCP server first, linked provider accounts later. The MCP server exists, but none of its tools create content."
tags:
  - decision
  - ai
  - mcp
  - content
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0017-creating-with-your-own-ai.md
    title: ADR 0017
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/src/tools.rs#L22-L75"
    title: The MCP server's tools
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L335-L361"
    title: Build state of the MCP server and what is left out
links:
  - rel: relates-to
    to: vox-mcp
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0015-oauth-authorization-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0014-ratings-and-agentic-moderation
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: creator-platform
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: proposed
---

# Decision

1. **Their AI comes to vox first.** The vox MCP server gains creation tools: a working copy from a template, structures, props, Luau triggers, packs, a preview and release submission. An MCP App shows the preview. Sign-in is OAuth with write and release scopes per workspace, and the usual rights still apply. vox stores no AI credentials.
2. **vox calls their provider later**, for an in-site editor: a linked ChatGPT plan (once OpenAI approves Machine Ink) or an API key, encrypted and revocable.
3. **AI-made content is ordinary content**, marked `ai_assisted`, rated and reviewed like any other.

The record says "proposed".[^s1]

# Why

People will want to create with their own assistant. Storing their AI credentials is risky, and consumer AI plans mostly reach other apps through connectors such as MCP. The record states that Anthropic's terms forbid third-party apps from using Claude plan sign-in. This note did not check any provider's terms.[^s1]

# Alternatives

Linking provider keys first, Claude plan sign-in, ChatGPT as a way to sign in to vox, and a built-in vox model were rejected or deferred.[^s1]

# Today

The [MCP server](../programs/vox-mcp.md) exists. Its tools cover the account, workspaces, listings and the person's support bundles. None creates content.[^s2]

Not built: the creation tools (task C7b), the MCP App preview and listing as a Claude connector or ChatGPT app (C7c), provider linking, and the `ai_assisted` descriptor.[^s3][^s2]

Provider terms change. The record asks for a review before each step ships.[^s1]

[^s1]: [ADR 0017](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0017-creating-with-your-own-ai.md)
[^s2]: [The MCP server's tools](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/src/tools.rs#L22-L75)
[^s3]: [Build state of the MCP server and what is left out](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L335-L361)

## Related

- relates-to: [vox-mcp](../programs/vox-mcp.md)
- relates-to: [ADR 0015: An OAuth 2.1 authorization server](adr-0015-oauth-authorization-server.md)
- relates-to: [ADR 0014: Ratings and agentic moderation](adr-0014-ratings-and-agentic-moderation.md)
- relates-to: [Workspaces, listings and releases](../systems/creator-platform.md)
