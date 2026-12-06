# ADR 0017: Creating vox content with your own AI

- **Status:** proposed
- **Date:** 2026-12-06
- **Decider:** the owner
- **Builds on:** ADR 0015 (OAuth 2.1 and the vox MCP server)

## Context

People will want to make worlds, structures, props, scripts and packs with their own AI
assistant: a Claude account or another provider. Storing their AI credentials is risky, and
consumer AI plans generally reach other apps only through connectors such as MCP.

## Decision

1. **Their AI comes to vox first.** The vox MCP server gains creation tools: start a working copy
   from a template, build structures from recipes (`vox-graph`, `vox-art`), place props, write
   Luau triggers, assemble a pack, render a preview, submit a release. An MCP App shows the
   preview. The client signs in by OAuth 2.1 with scopes such as `vox:content.write` and
   `vox:content.release`, granted per workspace, and `may()` still applies builder and content
   manager rights. vox stores no AI credentials.
2. **vox calls their provider later.** For the in-site editor, a person may link a provider by
   its OAuth or an API key. Credentials are encrypted with a key from the platform's secret
   store, scoped to one account, revocable, and never shown again in full. One provider-neutral
   interface fronts every provider. What each provider's terms allow decides which links exist.
3. **AI-made content is ordinary content.** It lands in a workspace's working copy, carries an
   `ai_assisted` descriptor and its tool provenance, and passes ratings and the content review
   agent (ADR 0014). Rate limits per account and workspace cap submissions.

## Considered

- **Linking provider keys first.** Makes vox a custodian of keys and a payer of last resort for
  abuse. Deferred to the second step.
- **A built-in vox model.** Cost and moderation with no clear gain over people's own tools.

## Consequences

- Creation tools are API-first, so the site's editor and MCP clients share them.
- Credential storage, when it comes, needs its own security review.
