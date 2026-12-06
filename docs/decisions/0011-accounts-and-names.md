# ADR 0011: Sign-in providers, verified email, and names with tags

- **Status:** proposed
- **Date:** 2026-12-06
- **Decider:** the owner
- **Supersedes:** the decisions in [name-change.md](../design/name-change.md) (unique names, held
  names, one change every 30 days)

## Context

Accounts sign in with Steam, Discord, or a name and password, and names are unique. Players
should be able to call themselves what they like, sign in the way they already do, and recover an
account when a provider is lost.

## Decision

1. **Providers:** Steam, Discord, Google, Apple and passkeys, several linked to one account.
   Linking happens while signed in; a provider already linked to another account is refused,
   never merged. The last sign-in method cannot be unlinked. **No password sign-in.**
2. **Verified email:** every account verifies an address with a one-time link before it can
   play, invite or publish (taken from Google or Apple when they vouch for it; Apple's private
   relay is accepted). Used only for verification, recovery and security notices.
3. **Names are not unique.** Each account also has a tag, shown as `Sam#0420`; `(lower(name),
   tag)` is unique. Tags start at 4 digits and widen for a name whose 4-digit tags are mostly
   taken. A rename keeps the tag if it is free under the new name, otherwise draws a new one.
   Nothing uses names for identity; that is the URN's job (ADR 0010).
4. **Renames:** the first name is free. Each later change waits by level, 7, 14, 30 then 90 days,
   and raises the level by one (capped at 90 days). The level drops one step after each quiet
   stretch as long as its own wait, so 90 days without a change takes you from 90 back to 30.
   Changing only capitals is always free.
5. **Age:** a neutral age gate at sign-up; under 13 is refused without saying why. Child
   accounts made by a verified parent come later.

## Considered

- **Unique names with held names** (today). Fights over names, and holds needed to stop
  impersonation. Tags make both unnecessary.
- **Keeping passwords.** More to secure and reset, and passkeys and five providers cover it.

## Consequences

- `held_names` and the unique index on `accounts.name` go; `tag`, `rename_level`,
  `renamed_at`, `email`, `email_verified_at` and `birth_month` arrive.
- A transactional email service with an EU data processing agreement is needed.
- In the EU the age for consent-based processing is 13 to 16 by country, so the gate may need a
  per-country minimum; to be checked before the EU opens.
