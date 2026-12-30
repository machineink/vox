---
type: System
id: creator-platform
title: Workspaces, listings and releases
description: "The directory's model for teams and published content: URNs, workspaces, listings, ratings, releases, reviews, entitlements, sessions and invites."
tags:
  - directory
  - platform
  - accounts
  - moderation
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/urn.rs#L1-L11"
    title: URNs
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/workspaces.rs#L1-L22"
    title: Workspaces and roles
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/listings.rs#L1-L30"
    title: Listings, visibility and rating
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/releases.rs#L1-L28"
    title: Releases
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/reviews.rs#L1-L18"
    title: Review queue
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/entitlements.rs#L1-L22"
    title: Entitlements
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/sessions.rs#L1-L22"
    title: Sessions
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/invites.rs#L1-L22"
    title: Invite links
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L212-L361"
    title: What is built and open
  - id: s10
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args
    title: Production host flags
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/release.rs#L46-L50"
    title: Pinning needs a releases folder
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L9-L13"
    title: Third-party clients
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/src/tools.rs#L22-L71"
    title: MCP tools
  - id: s14
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/urn.rs#L136-L186"
    title: Which types the resolver answers for
  - id: s15
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/sessions.rs#L36-L36"
    title: Longest session
links:
  - rel: derived-from
    to: adr-0012-workspaces-roles-and-visibility
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: adr-0013-entitlements-and-sessions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: adr-0014-ratings-and-agentic-moderation
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: derived-from
    to: adr-0010-urns-for-every-resource
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: implements
  - rel: part-of
    to: vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: content-pack-delivery
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: oauth-server
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: partly-built
---

# Pieces

| Piece | As built |
| --- | --- |
| URN | `urn:vox:<type>:<id>`, random and permanent; `GET /urn/<urn>` shows users, crews, structures, packs, listings, releases and worlds to those who may see them; other types always get 404 |
| Workspace | Owns worlds, packs, structures and listings. Every account has a personal one |
| Roles | `owner`, `admin`, `content_manager`, `builder`; they combine and imply nothing; one owner always remains |
| Listing | A `world`, `pack` or `structure` with visibility (`internal`, `private`, `public`) and rating |
| Release | A numbered version naming content by hash |

[^s1][^s2][^s3][^s4][^s14]

# Ratings and releases

A questionnaire gives a rating: `everyone`, `13_plus`, `16_plus` or `18_plus`. Signed-out people see only `everyone`. `18_plus` is hidden from non-members until age checks exist.[^s3]

Release states are `draft`, `in_review`, `live`, `held` and `withdrawn`. A submitted release cannot change. Unless `hold_releases` is on, it goes live at once. A `review_agent` account can file findings that pass, fail or flag an item; the agent itself does not exist in the repository.[^s4][^s5][^s9]

# Entitlements

Grants cover `world.launch`, `world.join`, `world.fork` and `sessions.concurrent`. While `free_content` is on, the default, everyone may launch and join. Nothing is sold.[^s6]

# Sessions and invites

A content manager pins a world snapshot to a draft. A session is a private copy of a live release, up to 4 hours, joined by ticket only.[^s7][^s15] Invite links (`/i/<token>`) let someone into a workspace, a group or a session; only a hash is stored.[^s8]

The production host flags have no `--releases` folder and no snapshots, so pinning, and so sessions from releases, does not work on vox.fail as deployed. The design says pins wait on R2.[^s9][^s10][^s11]

# Not built

Raid dungeons on sessions, the MCP creation tools and MCP app, forking, and payments.[^s9] Third-party OAuth clients are built but off by default, and stay off until the security review.[^s9][^s12]

An [MCP server](../programs/vox-mcp.md) is built, with five read tools and one that deletes a person's own support bundle.[^s13]

[^s1]: [URNs](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/urn.rs#L1-L11)
[^s2]: [Workspaces and roles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/workspaces.rs#L1-L22)
[^s3]: [Listings, visibility and rating](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/listings.rs#L1-L30)
[^s4]: [Releases](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/releases.rs#L1-L28)
[^s5]: [Review queue](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/reviews.rs#L1-L18)
[^s6]: [Entitlements](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/entitlements.rs#L1-L22)
[^s7]: [Sessions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/sessions.rs#L1-L22)
[^s8]: [Invite links](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/invites.rs#L1-L22)
[^s9]: [What is built and open](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-build.md#L212-L361)
[^s10]: [Production host flags](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/host.args)
[^s11]: [Pinning needs a releases folder](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-host/src/release.rs#L46-L50)
[^s12]: [Third-party clients](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/oauth.rs#L9-L13)
[^s13]: [MCP tools](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-mcp/src/tools.rs#L22-L71)
[^s14]: [Which types the resolver answers for](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/urn.rs#L136-L186)
[^s15]: [Longest session](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/sessions.rs#L36-L36)

## Related

- implements: [ADR 0012: Workspaces, roles and visibility](../decisions/adr-0012-workspaces-roles-and-visibility.md)
- implements: [ADR 0013: Entitlements and sessions](../decisions/adr-0013-entitlements-and-sessions.md)
- implements: [ADR 0014: Ratings and agentic moderation](../decisions/adr-0014-ratings-and-agentic-moderation.md)
- implements: [ADR 0010: URNs for every resource](../decisions/adr-0010-urns-for-every-resource.md)
- part-of: [vox-directory](../programs/vox-directory.md)
- relates-to: [Pack delivery](content-pack-delivery.md)
- relates-to: [OAuth 2.1 server](../protocols/oauth-server.md)
