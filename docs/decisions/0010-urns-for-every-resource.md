# ADR 0010: URNs for every resource

- **Status:** proposed
- **Date:** 2026-12-06
- **Decider:** the owner

## Context

Today resources are named by row ids (accounts, crews, plots), by names (worlds, accounts in
tokens) or by hashes (packs). Names change (ADR 0011 makes them non-unique), row ids are
guessable and tie references to one database, and external services will need ids that last.

## Decision

1. **Every individual resource has a URN** from the moment it is made, kept for life:
   `urn:vox:<type>:<id>`. Types start with `user`, `workspace`, `crew`, `listing`, `release`,
   `world`, `session`, `pack`, `structure`, `entitlement`, `product`; more are added as needed.
2. **The id is random** (128 bits, base32), never a row number or a name, so it survives renames,
   moves between workspaces and a change of database.
3. **URNs are the reference everywhere outside one table join**: API requests and responses,
   signed tokens (`sub` is the user's URN), the audit log, events, settings and calls between
   services. Integer keys remain only as private join keys inside the database and never leave
   it.
4. **A registry** (`urns`: urn, type, local id, created, tombstoned) records every URN. A
   deleted resource keeps a tombstone; a URN is never reused.
5. **A responder** at `GET https://vox.directory/urn/<urn>` resolves a URN for whoever may see
   the resource: a redirect to its page for browsers, a small public card as JSON otherwise.
   Unknown, deleted or hidden answers 404, so it reveals nothing about what exists.
6. **Secrets get no URN**: invite codes, alpha codes, tokens.

## Considered

- **Row ids in APIs.** Guessable, and tied to SQLite. Rejected.
- **Names or slugs as ids.** Break on rename. Rejected.
- **URNs as the database's own keys too.** Slower joins for no outside benefit. Left open; the
  registry makes a later switch possible.

## Consequences

- Token claims, API types and the site's client change from numeric ids to URN strings.
- The world servers' offline token check keeps working; the subject becomes a URN.
- External services can store a vox URN and resolve it later.
