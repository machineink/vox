# ADR 0009: vox.directory, built on vox-directory

- **Status:** proposed
- **Date:** 2026-12-06
- **Decider:** the owner

## Context

Vox needs a home for people rather than worlds: accounts, teams, friends, crews, invites, a
catalogue of content, and the button that launches or joins a world. It also needs one sign-in
for Machine Ink's other apps, the first of which is a first-party app outside this repository.

`bins/vox-directory` already holds accounts (Steam, Discord, name and password), characters,
friends, crews and crew invites, packs, structures and their grants, raid instances, and the
signed tokens worlds check offline. vox.fail serves it today.

## Decision

1. **vox.directory is `bins/vox-directory`, extended**, with its pages in `apps/site` and its
   edge in `apps/edge`. No second service and no second source of truth for accounts.
2. **vox.directory owns every account.** vox.fail stays the game: it signs in through
   vox.directory with a one-time code (the launcher's code flow) and runs featured world
   releases anyone can join.
3. **vox.fail's data is wiped before launch.** Nothing is migrated: no accounts, names, held
   names, passwords, currencies or plots.
4. **Sign-up is gated by alpha codes.** Codes are stored hashed, with uses, expiry and an issuer.
   Machine Ink staff issue them without limit; workspace owners issue up to a monthly quota (a
   site setting, 5 to start). An invite link may carry one. Signing in is never gated, and
   anyone, signed in or not, can browse public content.
5. **Site roles and settings.** `site_admin`, `staff` and `moderator` are site-wide roles,
   separate from workspace roles. Site admins edit settings (the alpha gate, quotas, invite
   limits) at `/admin`; every change goes to the audit log.

## Considered

- **A new service beside vox-directory.** Two databases of people, and every feature asks the
  other one who someone is. Rejected.
- **A managed identity product.** Moves accounts out of the code worlds already trust, for
  features we mostly have. Rejected.
- **Migrating vox.fail's accounts.** Unique names, held names and passwords would all need
  special cases for an alpha with few players. Rejected for a clean start.

## Consequences

- vox-directory grows from a game backend into the platform's identity and catalogue service;
  its modules split by area (workspaces, invites, catalogue, entitlements, sessions, OAuth).
- Everything in ADRs 0010 to 0016 builds on this one.
- The first alpha targets 50 users; one directory container is ample.
