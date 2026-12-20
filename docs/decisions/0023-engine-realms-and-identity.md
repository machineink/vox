# ADR 0023: The engine is the product; accounts are OIDC providers, realms own play

- **Status:** proposed
- **Date:** 2026-12-19
- **Decider:** the owner
- **Design:** [realms-and-identity.md](../design/realms-and-identity.md)
- **Amends:** [0009](0009-vox-directory.md) (vox.directory owns every account),
  [0015](0015-oauth-authorization-server.md) (OAuth 2.1 only),
  [0016](0016-portable-hosting-and-postgres.md) (hosting),
  [0019](0019-first-party-sites-sign-in-through-vox-directory.md) (first-party sign-in)
- **Related:** [0024](0024-planet-scale.md) (planets), [0020](0020-one-world-portals-and-instances.md)
  (world graph, instances), [0010](0010-urns-for-every-resource.md) (URNs)
- **Context:** [audit-2026-12-19-engine-rendering.md](../design/audit-2026-12-19-engine-rendering.md)

## Context

Until now the repository has described one product: vox.fail, with vox.directory as the home of
every account (ADR 0009). The owner's direction (2026-12-19) changes the vision:

- The project is an **engine**: a self-hostable realm server and its clients, for an action
  MORPG seen from above (top-down or orbit camera, first person as well), played like a MUD,
  where people make their own areas, shops, quests and campaigns.
- People should be able to **run it themselves**. Worlds are federated.
- **vox.fail is one realm** built on the engine: the reference deployment, not the engine.

The pieces exist in the code: a directory that signs tokens and tickets (Ed25519), world servers
that check them offline, `vox-host` running many worlds in one process, signed packs as
portable content, an OAuth 2.1 authorization server with a JWKS (ADR 0015). What is missing is
a line between who you are and what you have.

## Decision

1. **The engine is the product.** Everything specific to vox.fail (Home's seed and settings, the
   official pack's choices, the Cloudflare Worker and container, Steam and Discord sign-in, the
   alpha gate, its listings and moderation policy) is realm data or deployment configuration.
   The engine ships mechanisms and the defaults of a fresh realm. A starter realm is packaged
   with it.

2. **Three layers.**

   | Layer | Is | Owns |
   | --- | --- | --- |
   | **Account** | An OpenID Connect provider: who you are | identity, sign-in, a stable subject (`iss`, `sub`) |
   | **Realm** | One deployment under one operator; trusts a list of OIDC issuers | characters, inventory, items, currency, skills, quests, reputation, checkpoints, plots, friends and presence inside it, its rules and balance |
   | **World** | A place in a realm: a planet (its tiles, regions, shards), a standalone world, an instance, a campaign stage | blocks, entities, world-scope state |

   A realm may hold several worlds. A realm is the boundary of one server deployment.

3. **Accounts are OIDC.** `vox-directory` gains an OpenID Connect provider (discovery at
   `/.well-known/openid-configuration`, ID tokens, `userinfo`, the `openid` scope) on top of
   ADR 0015's keys. It wraps the sign-ins it has (passkeys, passwords where allowed, Steam,
   Discord). It is one provider among many: a realm may trust Google, Keycloak, Authentik or
   any conforming issuer instead.

4. **Realms identify people by `(iss, sub)`**, never by email or name. A realm account links one
   or more `(iss, sub)` pairs (adding one needs a fresh sign-in with an already linked one).
   Characters belong to the realm account.

5. **Realms trust an explicit list of issuers** by default (vox.fail starts with vox.directory,
   Google, Apple and others; the owner, 2026-12-19), with sign-up limits per issuer. A realm
   that trusts any issuer cannot make a ban stick. Bans are by realm account, optionally by issuer.

6. **World servers never see OIDC tokens.** The realm signs short-lived tickets for its worlds as
   now (`vox-core::auth`, Ed25519, checked offline: one world, once, with an expiry and an
   arrival point). Tickets name the realm. Every hop uses a world-bound ticket; the day-long token
   with no audience is retired from world sign-in.

7. **Progression is per realm and originates there.** Nothing a character has crosses to another
   realm by default. A realm may publish stats (level, achievements, rankings) as documents signed
   with the realm's key and named by URN (ADR 0010). A signature proves which realm said it,
   nothing more: published stats are claims, never imported power.

8. **Federation is between realms and is about places and content, not power.**
   - Identity: any realm may trust any issuer it chooses.
   - Content: signed packs, as built, are how cities, campaigns, rulesets and looks move between
     realms. A realm imports a pack; it never trusts another realm's server.
   - Links: a portal to another realm is a federated link. The traveller signs in there with their
     own identity and gets a fresh character (or a guest one), as that realm decides.
   - Optional realm-to-realm agreements (a sister realm accepting characters) come later, as an
     explicit, revocable trust link. Off by default; nothing depends on it.

9. **One binary for a small operator.** A realm runs as one container or one systemd unit:
   `vox-directory` in realm mode (with or without its own identity provider) and `vox-host`,
   SQLite, optional Litestream to any S3-compatible store. Postgres stays optional and later
   (ADR 0016). No Kubernetes is needed to run a realm.

## Consequences

- `vox-directory` splits into two modes in one binary: **identity** (accounts, OIDC) and
  **realm** (characters and everything in the right column above, worlds, tickets, listings).
  vox.fail runs both; a self-hoster may run realm mode alone.
- ADR 0009's "vox.directory owns every account" becomes "vox.directory is an identity provider,
  and vox.fail is a realm that trusts it". ADR 0019's session clients still apply to first-party
  sites of a realm.
- Characters, wardrobe and friends move from global to per realm. A realm may offer to import a
  look from a published character elsewhere (policy, off by default).
- Every change here touches sign-in, tokens or secrets, so by AGENTS.md's merge rule each pull
  request waits for the owner's review.
- vox.fail's existing accounts move to this shape by a runbook
  ([vox-fail-realm-migration.md](../design/vox-fail-realm-migration.md)); that is an operator task
  of one realm, not engine design.
- The repository will separate engine from realm: realm content and deployment under something
  like `realms/vox.fail/`. A separate epic, after this is accepted.

## Alternatives considered

- **One global account with global characters (ADR 0009 as written).** Simple for one operator;
  impossible to federate safely, since any self-hosted server could mint power for everyone.
- **Federated economy between realms.** The usual failure of federated games: one hostile or
  careless operator floods the rest. Left to explicit, later, revocable agreements.
- **Accept any OIDC issuer.** Bans become meaningless; rejected as a default.
- **World servers checking OIDC tokens themselves.** Every world would call out to identity
  providers on the hot path; tickets already solve it offline.

## Open questions for the owner

See [realms-and-identity.md](../design/realms-and-identity.md), "Questions for the owner".
