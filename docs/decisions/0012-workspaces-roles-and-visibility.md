# ADR 0012: Workspaces, composable roles, and visibility

- **Status:** proposed
- **Date:** 2026-12-06
- **Decider:** the owner

## Context

Teams build worlds and content together and release them. Today ownership is per account
(`world_owners`, `world_editors`, structure grants), with no team and no shared rules for who may
do what.

## Decision

1. **Workspaces** are teams that own worlds, packs, structures and listings. Every account gets a
   personal workspace.
2. **Roles are composable.** A member holds any set of `owner`, `admin`, `content_manager` and
   `builder`; no role implies another, so an admin releases only if they also hold content
   manager. Permissions are the union of roles held, and code checks permissions, never role
   names, through one function, `may(account, action, target)`.
   - Owner: billing, transfer, delete; grants the owner role. A workspace always keeps one.
   - Admin: members, roles except owner, invites, settings.
   - Content manager: listings, visibility, ratings, releases (alone, without approval),
     featured releases.
   - Builder: edits working copies, uploads packs and structures.
   - Any member: plays, sees internal content.
3. **Visibility** of content is `internal` (the workspace's members), `private` (accounts and
   crews it is shared with) or `public` (everyone, signed out too).
4. **Releases:** teams edit working copies and release numbered versions; launches always use a
   release.

## Considered

- **Fixed role ladder** (admin includes content manager includes builder). Simple, but gives
  admins publishing rights they may not need. Rejected.
- **Per-resource ACLs only.** Too fine for teams to manage. Shares cover the private case.

## Consequences

- `world_owners`, `world_editors` and structure grants fold into workspace membership and
  shares.
- Every handler goes through `may()`, which also applies entitlements (ADR 0013) and ratings
  (ADR 0014).
