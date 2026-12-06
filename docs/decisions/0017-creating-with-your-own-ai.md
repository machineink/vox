# ADR 0017: Creating vox content with your own AI

- **Status:** proposed
- **Date:** 2026-12-06
- **Decider:** the owner
- **Builds on:** ADR 0015 (OAuth 2.1 and the vox MCP server)

## Context

People will want to make worlds, structures, props, scripts and packs with their own AI
assistant, mainly a Claude or ChatGPT account. Storing their AI credentials is risky, and
consumer AI plans mostly reach other apps only through connectors such as MCP:

- Since February 2026 Anthropic's terms forbid third-party apps from using Claude plan sign-in
  (OAuth) to run models. A Claude plan can reach vox only as a connector the person adds in
  Claude. Otherwise vox needs an Anthropic API key.
- OpenAI offers Sign in with ChatGPT (OpenID Connect with PKCE). Any app can use it for
  identity. A hosted app must apply to OpenAI before it can bill model calls to a person's
  ChatGPT plan.
- ChatGPT runs MCP servers through its Apps SDK, so one vox MCP server serves both.

## Decision

1. **Their AI comes to vox first.** The vox MCP server gains creation tools: start a working copy
   from a template, build structures from recipes (`vox-graph`, `vox-art`), place props, write
   Luau triggers, assemble a pack, render a preview, submit a release. An MCP App shows the
   preview. The client signs in by OAuth 2.1 with scopes such as `vox:content.write` and
   `vox:content.release`, granted per workspace, and `may()` still applies builder and content
   manager rights. vox stores no AI credentials. The same server is listed as a Claude
   connector and as a ChatGPT app.
2. **vox calls their provider later.** For the in-site editor, a person may link a provider:
   Sign in with ChatGPT with plan billing, once OpenAI accepts Machine Ink's application, or
   their own API key (Anthropic, OpenAI). Claude plans can't be linked this way. Credentials are encrypted with a key from the platform's secret
   store, scoped to one account, revocable, and never shown again in full. One provider-neutral
   interface fronts every provider. What each provider's terms allow decides which links exist.
3. **AI-made content is ordinary content.** It lands in a workspace's working copy, carries an
   `ai_assisted` descriptor and its tool provenance, and passes ratings and the content review
   agent (ADR 0014). Rate limits per account and workspace cap submissions.

## Considered

- **Linking provider keys first.** Makes vox a custodian of keys and a payer of last resort for
  abuse. Deferred to the second step.
- **Claude plan sign-in in vox.** Forbidden by Anthropic's terms for third-party apps.
- **ChatGPT as a vox sign-in provider.** Possible with the same OpenID Connect flow, but it adds
  an identity provider for no clear gain. A ChatGPT link is a linked provider, not a sign-in.
- **A built-in vox model.** Cost and moderation with no clear gain over people's own tools.

## Consequences

- Creation tools are API-first, so the site's editor and MCP clients share them.
- Credential storage, when it comes, needs its own security review.
- Plan billing through ChatGPT depends on OpenAI's approval and terms; API keys are the fallback.
- Provider terms change; review this ADR before each step ships.
