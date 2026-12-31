---
type: Event
id: history
title: Project timeline
description: Dated milestones and releases, from the first commit on 2026-11-25 to release 0.10.0 on 2026-12-31. Release dates are those of the git tags.
tags:
  - event
  - history
  - releases
  - timeline
generated:
  by: pi-agent/claude-opus-5-6
  at: 2026-12-31T18:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/project/history.md
    title: The first commits and early names
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/tag.yml#L1-L20"
    title: How release tags are made
  - id: s3
    resource: https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases
    title: Release notes, one file per version
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/verify-downloads.md#L28-L36"
    title: The repository's move
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/playtest-2026-12-06-plan.md
    title: The Windows playtest
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/witness.md#L803-L810"
    title: The first scripted runs against vox.fail
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L1-L19"
    title: The first milestone's dates
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md#L1-L30"
    title: M1 released
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.4.0.md#L323-L326"
    title: launcher-v0.1.0 has been published
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0023-engine-realms-and-identity.md#L18"
    title: The owner's direction of 2026-12-19
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.8.5.md#L28"
    title: Vox Avatar renamed Vox Stream
  - id: s90
    resource: "https://github.com/machineink/vox/blob/33823069a7c5b338842ee1956c90a1480d4cb944/docs/releases/0.10.0.md"
    title: 0.10.0 release notes
links:
  - rel: part-of
    to: vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: m1-first-playable-slice
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: current-state
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: release-vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Timeline

Release dates below are the dates of the git tags (`git for-each-ref refs/tags` shows them); the notes carry no dates. Each version's content is in `docs/releases/`. Since 2026-12-08 a tag is made when CI passes on main with a new version.[^s2][^s3]

| Date | What |
| --- | --- |
| 2026-11-25 | First commit, a snapshot of the older Block Avatar app; the shared world starts the same day, first called "warren", then Vox; the domain becomes vox.fail[^s1] |
| 2026-11-27 | Tags `v0.1.0` to `v0.1.2` (no release notes)[^s3] |
| 2026-11-29 to 12-01 | 0.2.0, 0.2.1 (block state, fire, snow); 0.3.0 (editor camera and fills)[^s3] |
| 2026-12-03 | First launcher tag, `launcher-v0.1.0`[^s3][^s9] |
| 2026-12-04 | 0.4.0 to 0.4.2 (new blocks, the planet, fixes after two outages); the repository moves to `machineink/vox`[^s3][^s4] |
| 2026-12-06 | 0.5.0 to 0.5.3; the owner playtests 0.5.2 on Windows; witness scripts pass against vox.fail[^s3][^s5][^s6] |
| 2026-12-07 to 08 | 0.5.4 to 0.5.7 (server split, loading, movement, settlements)[^s3] |
| 2026-12-10 to 11 | 0.6.0, 0.6.1 (vox.directory workspaces, releases, sessions, invites)[^s3] |
| 2026-12-13 | 0.7.0, 0.7.1 (more planets, building, the station)[^s3] |
| 2026-12-16 to 20 | 0.8.0 to 0.8.6 (crossings, shards, clouds, reports, MCP server, outfits)[^s3] |
| 2026-12-19 | The owner sets the engine direction; M1 is planned[^s7][^s10] |
| 2026-12-24 | M1 built[^s7] |
| 2026-12-27 | 0.9.0 (first quest, protocol 22) and 0.9.1 (solo crypt)[^s3][^s8] |
| 2026-12-29 | 0.9.2 and 0.9.3 (fixes)[^s3] |
| 2026-12-31 | 0.10.0 (the humanoid rig, the races, social emotes, protocol 23)[^s90] |

0.4.3 has release notes but no `v0.4.3` tag. This checkout has no `stream-v*` tag, and I found no record of a [Vox Stream](../programs/vox-stream.md) release from this repository.[^s3]

# Names

"warren" became Vox. The streaming app went from Block Avatar to Vox Avatar, and is now Vox Stream.[^s1][^s3][^s11]

[^s1]: [The first commits and early names](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/project/history.md)
[^s2]: [How release tags are made](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/tag.yml#L1-L20)
[^s3]: [Release notes, one file per version](https://github.com/machineink/vox/tree/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases)
[^s4]: [The repository's move](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/verify-downloads.md#L28-L36)
[^s5]: [The Windows playtest](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/playtest-2026-12-06-plan.md)
[^s6]: [The first scripted runs against vox.fail](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/witness.md#L803-L810)
[^s7]: [The first milestone's dates](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/m1-plan.md#L1-L19)
[^s8]: [M1 released](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.0.md#L1-L30)
[^s9]: [launcher-v0.1.0 has been published](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.4.0.md#L323-L326)
[^s10]: [The owner's direction of 2026-12-19](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0023-engine-realms-and-identity.md#L18)
[^s11]: [Vox Avatar renamed Vox Stream](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.8.5.md#L28)
[^s90]: [0.10.0 release notes](https://github.com/machineink/vox/blob/33823069a7c5b338842ee1956c90a1480d4cb944/docs/releases/0.10.0.md)

## Related

- part-of: [Vox](vox.md)
- relates-to: [M1: the first playable slice](../status/m1-first-playable-slice.md)
- relates-to: [Current state](../status/current-state.md)
- relates-to: [Release Vox](../playbooks/release-vox.md)
