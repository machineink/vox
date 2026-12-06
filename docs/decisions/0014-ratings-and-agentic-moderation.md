# ADR 0014: Content ratings and agentic moderation

- **Status:** proposed
- **Date:** 2026-12-06
- **Decider:** the owner

## Context

Content is made by players and teams, the minimum age is 13, and the EU is in scope. Moderation
must scale without a staff team, and content must reach only people old enough for it.

## Decision

1. **Ratings:** every listing and release is `everyone`, `13_plus`, `16_plus` or `18_plus`, with
   descriptors (violence, scary, crude humour, user chat, user-made content, scripts). The
   content manager sets them by a questionnaire at release. A world takes the highest rating of
   its packs; a session its release's. `may()` hides and blocks content above the viewer's age;
   signed-out visitors see `everyone` only.
2. **18+ content is allowed but locked** (hidden and not launchable) until reliable age
   verification exists. How to verify is a later decision.
3. **A content review agent** checks every release, pack and listing against a versioned
   checklist for its claimed rating, and the checklists above it. It reads text, scripts, assets
   and screenshots rendered by the game, labels findings with confidence and evidence (position,
   asset hash, script line, screenshot), and routes: clean goes live, flagged goes to a
   moderator, clear fails return to the content manager with reasons. It may hold and label, not
   delete. Moderator decisions become test cases for checklist changes.
4. **Moderation is agentic**: agents act on reports, names, profiles and chat through the same
   checked API, with their own role and every action audited. Each action gives a statement of
   reasons and an appeal.
5. **Humans hear appeals.** Possibly trusted community moderators, who see cases pseudonymised
   (Player A, Player B, and only the reported content); only staff can re-identify.

## Considered

- **Self-declared ratings only.** Easy to get wrong or game. The agent checks them.
- **External rating bodies (IARC) for all content.** Built for stores, not for every world
  release. Store ratings stay for the apps only.

## Consequences

- GDPR gives a right to human review of solely automated decisions with real effect, so appeals
  must reach a person.
- The AI provider used for review needs an EU data processing agreement.
- Pseudonymised data is still personal data; moderators accept a volunteer agreement.
