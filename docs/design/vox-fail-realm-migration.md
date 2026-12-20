# vox.fail as a realm: moving its accounts (runbook outline, proposed)

Status: proposed, 2026-12-19. An operator task for one realm, not engine design. Decision:
[ADR 0023](../decisions/0023-engine-realms-and-identity.md); design:
[realms-and-identity.md](realms-and-identity.md).

## Shape after the move

- vox.directory runs in **identity** mode: today's accounts, passkeys, Steam and Discord links,
  names and email, served as an OIDC provider.
- vox.fail runs in **realm** mode, trusting vox.directory as an issuer: today's characters,
  wardrobe, currencies, plots, raids, friends, workspaces and listings, each realm account linked
  to the `(iss, sub)` of its vox.directory account.
- Both stay in one container until there is a reason to split them.

## Steps

1. **Freeze:** snapshot every database (Litestream restore point; world snapshots).
2. **Issue subjects:** give every existing account a stable OIDC `sub` (its URN, ADR 0010).
3. **Split rows:** copy the realm columns and tables into the realm schema, keyed by realm
   account; link each realm account to `(https://vox.directory, sub)`.
4. **Switch sign-in:** vox.fail's pages sign in through the OIDC flow (ADR 0019's session clients
   still apply); world tickets name the realm.
5. **Check:** a witness run (orbit-fall excluded; portal-loop, smoke, a dungeon instance) as an
   existing account and as a new one; counts of characters, currencies and plots match before and after.
6. **Rollback:** restore step 1's point; the old binary reads it unchanged.

Every step touches sign-in or tokens: owner review before merging, and a dated maintenance window.
