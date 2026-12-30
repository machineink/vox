---
type: Playbook
id: track-work
title: Track work
description: GitHub issues record what people want, beads (bd) holds agent tasks and dependencies, and the knowledge base (akb) keeps what should survive; link them with gh- numbers.
tags:
  - playbook
  - process
  - beads
  - knowledge
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L539-L547"
    title: Issues and beads
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L250-L274"
    title: Beads commands and rules
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L556-L559"
    title: Release and done
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L52-L60"
    title: Site reports become issues
  - id: s5
    resource: "https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/.agents/skills/knowledge-base/SKILL.md#L54-L58"
    title: What is worth a note, and who writes it
  - id: s6
    resource: "https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/.agents/skills/knowledge-base/SKILL.md#L87-L92"
    title: Refresh and check
links:
  - rel: relates-to
    to: developer-tooling
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: merge-a-pull-request
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: release-vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: alpha-reports-to-github
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Which tracker

| Tool | For |
| --- | --- |
| GitHub issues | Bugs, feature requests and questions from people; the public record. A user-facing bug is never only in beads[^s1] |
| beads (`bd`) | Implementation tasks, dependencies, follow-ups[^s1] |
| `knowledge/` (akb) | Decisions, rules, risks, measurements and state that should outlast a session[^s5] |

The site's Report / Suggest form also files issues.[^s4]

# Steps

1. For a user-facing change, open or find the issue.[^s1]
2. Create beads with `gh-<n>` as the external reference. Big work is an epic with one child per small piece, plus review beads, with real dependencies.[^s1][^s2]
3. Take work from `bd ready`, then `bd update <id> --claim`.[^s2]
4. Found something else? Create a new bead with `--deps "discovered-from:<id>"`; do not widen the current one.[^s2]
5. Close with `bd close <id> --reason "what was done and how it was checked"`. Not before review passes.[^s2]
6. The lead records decisions in `knowledge/`; writers report what is out of date.[^s5] Then run `tools/dev/knowledge.sh check`.[^s6] A release updates `knowledge/` and `README.md` first.[^s3]

# Commands

```bash
bd ready
bd show vox-abc.2
bd create "Title" --parent vox-abc --silent -p 2 -d "Files and steps" --acceptance "command -> result"
```

[^s2]

Set up once per clone: `bd init --non-interactive --prefix vox --skip-agents --skip-hooks`.[^s1]

[^s1]: [Issues and beads](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L539-L547)
[^s2]: [Beads commands and rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L250-L274)
[^s3]: [Release and done](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L556-L559)
[^s4]: [Site reports become issues](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L52-L60)
[^s5]: [What is worth a note, and who writes it](https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/.agents/skills/knowledge-base/SKILL.md#L54-L58)
[^s6]: [Refresh and check](https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/.agents/skills/knowledge-base/SKILL.md#L87-L92)

## Related

- relates-to: [Developer and agent tooling](../technologies/developer-tooling.md)
- relates-to: [Merge a pull request](merge-a-pull-request.md)
- relates-to: [Release Vox](release-vox.md)
- relates-to: [Closed alpha banner and reports as GitHub issues](../decisions/alpha-reports-to-github.md)
