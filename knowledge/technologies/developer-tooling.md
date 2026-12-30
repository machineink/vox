---
type: Technology
id: developer-tooling
title: Developer and agent tooling
description: Agents here use beads for tasks, akb for the knowledge base (it replaced okf), Pi role files for writers and reviewers, and an MCP server entry in .mcp.json.
tags:
  - technology
  - agents
  - tooling
  - beads
  - mcp
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L192-L220"
    title: Roles and rules for subagents
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L250-L274"
    title: Beads workflow
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L539-L547"
    title: Issues and beads
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.pi/agents/vox-writer.md#L1-L14"
    title: Writer role
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.pi/agents/vox-reviewer.md#L1-L14"
    title: Reviewer role
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.pi/agents/vox-writer-sonnet.md#L1-L14"
    title: M1 exception writer
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.pi/agents/vox-reviewer-opus.md#L1-L14"
    title: M1 exception reviewer
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.beads/config.yaml
    title: Beads sync remote
  - id: s10
    resource: https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/tools/dev/knowledge.sh
    title: The knowledge base's commands
  - id: s11
    resource: https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/.agents/skills/knowledge-base/SKILL.md
    title: The knowledge-base skill
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/avatar-request.yml#L49-L60"
    title: Pi in CI
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L82"
    title: The beads folder
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/avatar-request.yml#L101-L109"
    title: The avatar build runs Pi
links:
  - rel: depends-on
    to: akb
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: uses
  - rel: relates-to
    to: track-work
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: small-models-write-larger-review
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: merge-a-pull-request
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: github-actions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Tasks

beads (`bd`, prefix `vox`) holds agent tasks and their dependencies. Its files are in `.beads/`, never edited by hand.[^s12][^s2] It is installed with `npm install -g @beads/bd`.[^s2][^s3] It syncs through the repository's GitHub remote.[^s8]

# Knowledge

[akb](akb.md) is the tool for `knowledge/`; it replaced okf. `tools/dev/knowledge.sh` installs it (`install`), rebuilds the generated files (`refresh`), runs the checks CI runs (`check`) and lists the notes that cite a path (`for <path>`).[^s10] The `knowledge-base` skill in `.agents/skills/` says how to search and write notes.[^s11]

# MCP

`.mcp.json` starts an `akb` MCP server over `knowledge/`. Read notes through it or the `akb` command, not by scanning the folder.[^s11] This dev server is not `vox-mcp`, the product's server for players' own AI.

# Pi roles

| Role file | Model | Does |
| --- | --- | --- |
| `vox-writer` | Haiku | One bead, in named files[^s1][^s4] |
| `vox-reviewer` | Sonnet | Read-only review against code[^s1][^s5] |
| `vox-writer-sonnet` | Sonnet | Code beads in M1[^s6] |
| `vox-reviewer-opus` | Opus | M1 reviews[^s7] |

The last two are M1 exceptions the owner asked for on 2026-12-19; `AGENTS.md` lists only the first two.[^s6][^s7][^s1] One bead has one writer, and every writer bead gets a reviewer.[^s1]

The avatar request workflow installs Pi in CI and runs the avatar build with it.[^s9][^s13]

[^s1]: [Roles and rules for subagents](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L192-L220)
[^s2]: [Beads workflow](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L250-L274)
[^s3]: [Issues and beads](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L539-L547)
[^s4]: [Writer role](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.pi/agents/vox-writer.md#L1-L14)
[^s5]: [Reviewer role](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.pi/agents/vox-reviewer.md#L1-L14)
[^s6]: [M1 exception writer](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.pi/agents/vox-writer-sonnet.md#L1-L14)
[^s7]: [M1 exception reviewer](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.pi/agents/vox-reviewer-opus.md#L1-L14)
[^s8]: [Beads sync remote](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.beads/config.yaml)
[^s10]: [The knowledge base's commands](https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/tools/dev/knowledge.sh)
[^s11]: [The knowledge-base skill](https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/.agents/skills/knowledge-base/SKILL.md)
[^s9]: [Pi in CI](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/avatar-request.yml#L49-L60)
[^s12]: [The beads folder](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L82)
[^s13]: [The avatar build runs Pi](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/avatar-request.yml#L101-L109)

## Related

- uses: [akb](akb.md)
- relates-to: [Track work](../playbooks/track-work.md)
- relates-to: [Small models write, larger ones review](../decisions/small-models-write-larger-review.md)
- relates-to: [Merge a pull request](../playbooks/merge-a-pull-request.md)
- relates-to: [GitHub Actions](github-actions.md)
