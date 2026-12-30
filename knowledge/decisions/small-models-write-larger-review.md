---
type: Decision
id: small-models-write-larger-review
title: Small models write, larger ones review
description: "Agent work is split into small tasks: a Haiku-class writer does one, a Sonnet-class reviewer checks it read-only. M1 code work had an exception with larger models."
tags:
  - agents
  - process
  - review
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/haiku-writes-sonnet-reviews.md
    title: "Old note: decision and reasons"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L192-L220"
    title: Models and subagents today
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.pi/agents/vox-writer.md
    title: The writer
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.pi/agents/vox-reviewer.md
    title: The reviewer
  - id: s5
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.pi/agents/vox-writer-sonnet.md
    title: The M1 code writer
  - id: s6
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.pi/agents/vox-reviewer-opus.md
    title: The M1 reviewer
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L264-L271"
    title: Beads and closing after review
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L35-L35"
    title: The workspace's Bevy version
links:
  - rel: relates-to
    to: developer-tooling
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: track-work
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: merge-a-pull-request
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: accepted
---

# Decision

A lead, a person or a larger model, plans the work as beads. A writer on a Haiku-class model does exactly one bead. A reviewer on a Sonnet-class model checks it read-only and answers `PASS`, `PASS WITH FIXES` or `FAIL`. The lead fixes blocker and major findings, then closes the bead.[^s1][^s2][^s7]

# Why

Small models are fast and cheap but drift on vague or large tasks. Narrow tasks and a stronger, independent reviewer keep the work accurate. In the first run the reviewer caught errors the writers had copied from their sources.[^s1]

# Today

- One bead, one writer. A bead names at most about eight files to read, stays under 100k tokens of context and ends with a command that passes or fails.[^s2]
- A writer does not commit, close beads or decide design. It stops and asks.[^s2][^s3]
- The reviewer runs no shell commands and edits nothing.[^s2][^s4]
- Models are pinned in `.pi/agents/`; change them there.[^s2]
- **Exception for M1 (owner, 2026-12-19):** `vox-writer-sonnet` wrote code beads and `vox-reviewer-opus` reviewed.[^s5][^s6]
- `vox-writer.md` still tells the writer to use Bevy 0.19. The workspace is on 0.20.1, so that line is wrong.[^s3][^s8]

See [tracking work](../playbooks/track-work.md).[^s7]

[^s1]: [Old note: decision and reasons](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/haiku-writes-sonnet-reviews.md)
[^s2]: [Models and subagents today](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L192-L220)
[^s3]: [The writer](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.pi/agents/vox-writer.md)
[^s4]: [The reviewer](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.pi/agents/vox-reviewer.md)
[^s5]: [The M1 code writer](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.pi/agents/vox-writer-sonnet.md)
[^s6]: [The M1 reviewer](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.pi/agents/vox-reviewer-opus.md)
[^s7]: [Beads and closing after review](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L264-L271)
[^s8]: [The workspace's Bevy version](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/Cargo.toml#L35-L35)

## Related

- relates-to: [Developer and agent tooling](../technologies/developer-tooling.md)
- relates-to: [Track work](../playbooks/track-work.md)
- relates-to: [Merge a pull request](../playbooks/merge-a-pull-request.md)
