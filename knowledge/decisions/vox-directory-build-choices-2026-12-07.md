---
type: Decision
title: "vox.directory build: the choices made while building A9-A10 and B2-B9"
description: "Interpretations and defaults chosen while implementing the vox.directory epic (third-party OAuth clients, site roles, alpha codes, URNs, workspaces, age gate, tags, email, identity linking), and what was left for the owner."
tags: [decision, vox-directory, oauth, accounts, urn, workspaces]
generated: { by: agent/mcp, at: "2026-12-07T23:59:16Z" }
status: stable
---

# Choices made building vox.directory (2026-12-07)

Source of truth: docs/design/vox-directory-build.md (per task) and the ADRs 0009-0019. This note keeps the judgement calls.

## Third-party apps (A10, A9b)
- Client ID Metadata Documents are fetched by `bins/vox-directory/src/cimd.rs` under the SSRF guard `vox_core::netguard` (moved out of vox-server and vox-world, one copy). Every resolved address is checked; the request is pinned to them (reqwest `resolve_to_addrs`); no redirect is followed (stricter than "re-check redirects"); 5 KiB, 5 s.
- Off by default: `--oauth-cimd-scope` / `VOX_OAUTH_CIMD_SCOPES` name the most a third party may ask for. Do not set in production before A11 (external review).
- Consent is stored per (account, client id) and tied to the redirect origin, so an app that moves its redirect asks again. The token endpoint fetches nothing.
- A7 (introspection) not built: it adds a per-resource secret, so the bead asks the owner first.

## Gates on a new account (B6, B7, B2)
- One place, `gate.rs`: age first, then the alpha code, inside the transaction that makes the account. Refusal for age says nothing about why; opaque cookie `vox_gate`; a missing month is asked for again (no lockout). Unknown country (behind the proxy) gets the strictest age. `data/consent_ages.json` has NO EU entries: the owner fills them after a legal check.
- Alpha quota counts owners of workspaces that are not their personal one. Policy gap: anyone can make a workspace, so with the gate on every account can issue up to the quota.
- Email: a code, not the ADR's link; sent in the background and answered identically for a taken address (code recorded with an unmatchable hash).

## URNs and workspaces (B5, B9)
- Registry keyed by `key` text; a tombstone releases the key because SQLite reuses row ids. Existing databases are rebuilt in place keeping every URN.
- A workspace's maker holds all four roles (somebody must add the first member); an owner without admin only gives/takes owner. Members are added without accepting (gap until Phase C invites).

## Names (B4)
- Tags exist and ride along; the rename ladder (7/14/30/90) is coded as pure functions but NOT enforced. The ADR's drop sentence reads two ways; `names.rs` takes the reading under which the ladder can be climbed (quiet time beyond the wait drops a level). The owner confirms before it replaces the 30-day wait.

## Owner-gated, left open
B1a (which Cloudflare account holds the vox.directory zone), the B1c release and tag, Worker secrets for Discord/Steam, A7 endpoint protection, A11 review, B3.2 Google/Apple (credentials, RS256 dependency), B3.3 passkeys (dependency), B9.3 folding old ownership into workspaces, retiring passwords with the data wipe.

## Related
- [vox.directory as the Platform (ADRs 0009-0017)](vox-directory-platform.md): the proposal this builds.
- [vox-directory](../architecture/vox-directory.md): the service.
