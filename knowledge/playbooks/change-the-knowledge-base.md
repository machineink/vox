---
type: Playbook
id: change-the-knowledge-base
title: Change the knowledge base
description: "How to add or correct a note: search first, write with akb, cite a commit, then refresh the generated files and run the same check as CI."
tags:
  - playbook
  - knowledge-base
  - process
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/.agents/skills/knowledge-base/SKILL.md
    title: The skill with the tools and rules
  - id: s2
    resource: https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/tools/dev/knowledge.sh
    title: The refresh and check commands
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
    to: release-vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Steps

Only the lead changes notes. A writer reports what is out of date.[^s1]

1. Search for the note that already covers it: `okf_search` over MCP, or `akb search knowledge --query "<words>"`. For a file you changed, run `tools/dev/knowledge.sh for <path>`.[^s1][^s2]
2. Change that note with `memory_update`. Write a new one with `okf_write_concept` only when none fits.[^s1]
3. Cite each claim with a GitHub link that names the commit you read. Say what the code does, and what has not been measured.[^s1]
4. Give each link a `rel`, an `x-vox-rel` where one fits, and a line under "Related".[^s1]
5. When a decision is replaced, write the new note and retire the old one with `memory_forget`. Files are never deleted. Set the old note's `x-vox-state` to `superseded`.[^s1]
6. Rebuild the vocabularies, indexes and exports, then check:

```bash
tools/dev/knowledge.sh refresh
tools/dev/knowledge.sh check
```

# How to tell it worked

The check prints `knowledge ok` and the number of notes. It fails on any error or warning from akb, a level below 3, a type with no class, a link that does not fit the ontology, or generated files that are out of date. Notes past their review date and cited files that have moved are shown as warnings only.[^s2]

[^s1]: [The skill with the tools and rules](https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/.agents/skills/knowledge-base/SKILL.md)
[^s2]: [The refresh and check commands](https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/tools/dev/knowledge.sh)

## Related

- uses: [akb](../technologies/akb.md)
- relates-to: [Track work](track-work.md)
- relates-to: [Release Vox](release-vox.md)
