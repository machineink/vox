# ADR 0013: Entitlements as plumbing, and worlds launched as private copies

- **Status:** proposed
- **Date:** 2026-12-06
- **Decider:** the owner

## Context

People will launch worlds or join running ones according to what they are entitled to. In
alpha and beta everything is free, but later creators will offer content, free or paid, and
others will fork and build on it.

## Decision

1. **Entitlements** are grants held by an account or a workspace: a string with an optional
   scope (`world.launch:<listing urn>`, `world.join:<listing urn>`, `world.fork:<listing urn>`,
   `sessions.concurrent:3`), a source (free, admin, promo, later stores) and a time window.
2. **Plumbing first.** Free defaults grant launch and join on every live listing during alpha and
   beta, but `may()` checks grants on every launch and join from the first day. Turning on paid
   or creator content later is data, not code. Products and forks have their tables and fields
   reserved now.
3. **Launching** makes a private copy of a template release, started from its snapshot, as raid
   dungeons are today; it costs only what its players change. A session's visibility is crew,
   friends or invite. Forking a world comes later, gated by `world.fork`.
4. **Joining** checks visibility, capacity and entitlement, then issues the single-use signed
   ticket worlds already accept.

## Considered

- **No entitlement checks until money is involved.** The checks then arrive late and touch every
  path. Rejected.
- **Persistent, owned worlds at launch.** Wanted later with forking; private copies come first.

## Consequences

- `instances` generalises into `world_sessions`.
- Payment sources (stores, Stripe, Steam) are a later decision.
