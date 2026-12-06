---
type: Decision
title: "Decision (proposed): vox.directory as the Platform (ADRs 0009-0017)"
description: "Nine proposed ADRs of 2026-12-06 make vox-directory the account and content platform for vox.fail and Machine Ink's other apps: it owns every account, lifelong URNs, passwordless sign-in, workspaces and roles, entitlements, ratings and moderation, an OAuth 2.1 server with an MCP server, portable hosting, and creating content with your own AI."
tags: [decision, proposed, vox-directory, accounts, urn, entitlements, oauth, mcp, moderation, platform]
generated: { by: agent/mcp, at: "2026-12-06T03:16:58Z" }
status: draft
---

# vox.directory as the Platform (ADRs 0009-0017, all proposed)

Source: `docs/decisions/0009` to `0017` (decider: the owner). Nothing is built. Summaries only; read the ADR before relying on a detail.

- **0009 vox.directory:** `bins/vox-directory` extended, pages in `apps/site`. It owns every account; vox.fail signs in through it with a one-time code. vox.fail's data is wiped before launch; sign-up gated by alpha codes.
- **0010 URNs:** every resource has a lifelong random `urn:vox:<type>:<id>` (user, workspace, crew, listing, release, world, session, pack, structure, entitlement, product; more as needed), used in APIs, tokens and logs; a registry with tombstones; a resolver at `vox.directory/urn/<urn>`. Integer keys never leave the database.
- **0011 Accounts and names:** Steam, Discord, Google, Apple and passkeys, no passwords; verified email; non-unique names with tags; rename waits that decay (supersedes `name-change.md`).
- **0012 Workspaces:** workspaces own content; composable roles checked through one `may()`; internal, private and public visibility.
- **0013 Entitlements and sessions:** entitlements checked from day one with free defaults; launching a world makes a private copy of a template release.
- **0014 Ratings and moderation:** content ratings with descriptors; 18+ locked until age verification; a content review agent; agentic moderation with human appeals.
- **0015 OAuth:** an OAuth 2.1 authorization server in vox-directory for apps, MCP clients and MCP Apps; short tokens whose subject is a URN.
- **0016 Hosting:** Cloudflare first with a thin Worker, portable to Kubernetes; Postgres later, prepared for now.
- **0017 Creating with your own AI:** creation tools in the vox MCP server first (recipes, props, Luau, packs, previews); linked providers later; AI-made content labelled `ai_assisted` and reviewed like any other.

## What it means for other products
The ADRs name no product but vox.fail; 0009 and 0015 speak of "Machine Ink's other apps". Shared accounts, URNs, entitlements and OAuth are the mechanism by which several products share people and content (see `project/product-family`). The 2026-12-05 audit suggests the sign-in token's missing audience be fixed in 0015's tokens rather than in today's `Claims`.

# Related Concepts
- [Identity, Sessions and Signed Launch Tokens](../architecture/identity-and-tokens.md): Today's sign-in and tokens, which ADRs 0011 and 0015 replace.
- [The Product Family: vox.pet First, Then vox.haus, vox.fail and vox.directory](../project/product-family.md): The products that would share these accounts and entitlements.
