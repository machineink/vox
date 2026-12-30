---
type: Decision
id: adr-0014-ratings-and-agentic-moderation
title: "ADR 0014: Ratings and agentic moderation"
description: Age ratings for listings and releases, a locked 18+ level, a content review agent and agentic moderation with human appeals. Ratings and the review queue are built; the agent, moderation and appeals are not.
tags:
  - decision
  - moderation
  - ratings
  - directory
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0014-ratings-and-agentic-moderation.md
    title: ADR 0014
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/listings.rs#L85-L151"
    title: Questionnaire, rating table and age ceiling
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/listings.rs#L1-L33"
    title: Listings and who sees them
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/releases.rs#L1-L28"
    title: Releases and their ratings
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/reviews.rs#L1-L19"
    title: The review agent's queue
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L318-L334"
    title: Build state of C6
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/site.rs#L40-L40"
    title: The hold_releases setting's default
links:
  - rel: part-of
    to: vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: creator-platform
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0013-entitlements-and-sessions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: real-violent-events-need-platform-rules
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Decision

- Every listing and release is rated `everyone`, `13_plus`, `16_plus` or `18_plus`, with descriptors. A world takes the highest rating of its packs.[^s1]
- 18+ content is kept but locked until reliable age verification exists.[^s1]
- A content review agent checks releases, packs and listings against a versioned checklist. Clean goes live, flagged goes to a moderator, clear fails go back with reasons. It may hold and label, not delete.[^s1]
- Agents also moderate reports, names, profiles and chat, with every action audited. Humans hear appeals, possibly trusted community moderators, who would see cases pseudonymised.[^s1]

The record still says "proposed".[^s1]

# Why

Players and teams make content, the minimum age is 13 and the EU is in scope. Moderation has to scale without a staff team. GDPR requires that a person can review a solely automated decision with real effect.[^s1]

# Alternatives

Self-declared ratings only (easy to get wrong or game) and external rating bodies for all content (built for app stores, not every release) were rejected.[^s1]

# Today

Built:

- A questionnaire gives the rating. The thresholds are marked as a first cut for the owner to tune: realistic violence or intense scares give 16+, graphic violence 18+, mild scares or crude humour 13+.[^s2]
- Signed out, people see `everyone` only. Signed in, the ceiling follows the birth month, and an account without one counts as 13. Members see all their workspace's listings, 18+ included.[^s2][^s3]
- A submitted release is raised to the highest rating among its packs' live releases.[^s4]
- The directory side of the review agent: an account with the `review_agent` role reads a queue and files findings. Moderators decide with reasons, and decisions are kept as test cases.[^s5][^s6]

Not built or not in the repository: the agent itself (model provider, EU data processing agreement and checklist text are the owner's), agent moderation of reports, names, profiles and chat, the appeal path, and pseudonymised moderator views.[^s5][^s1] Until an agent runs, a submitted release goes live at once unless the site setting `hold_releases` is on (off by default).[^s4][^s6][^s7]

[^s1]: [ADR 0014](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0014-ratings-and-agentic-moderation.md)
[^s2]: [Questionnaire, rating table and age ceiling](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/listings.rs#L85-L151)
[^s3]: [Listings and who sees them](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/listings.rs#L1-L33)
[^s4]: [Releases and their ratings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/releases.rs#L1-L28)
[^s5]: [The review agent's queue](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/reviews.rs#L1-L19)
[^s6]: [Build state of C6](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L318-L334)
[^s7]: [The hold_releases setting's default](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/site.rs#L40-L40)

## Related

- part-of: [vox-directory](../programs/vox-directory.md)
- relates-to: [Workspaces, listings and releases](../systems/creator-platform.md)
- relates-to: [ADR 0013: Entitlements and sessions](adr-0013-entitlements-and-sessions.md)
- relates-to: [Settle platform rules before modelling real violent events](../constraints/real-violent-events-need-platform-rules.md)
