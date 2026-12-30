---
type: Technology
id: akb
title: akb
description: "The tool that writes, checks and queries this knowledge base: OKF and AI-XF files, a domain ontology, SPARQL, SHACL and an MCP server. Built from a pinned commit."
tags:
  - technology
  - tooling
  - knowledge-base
  - mcp
  - ontology
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/tools/dev/knowledge.sh
    title: The commands this repository uses
  - id: s2
    resource: https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/tools/dev/akb.rev
    title: The pinned commit
  - id: s3
    resource: https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/.agents/skills/knowledge-base/SKILL.md
    title: How agents use it
  - id: s4
    resource: https://github.com/machineink/akb
    title: akb's own repository
links:
  - rel: relates-to
    to: developer-tooling
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: change-the-knowledge-base
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: machine-ink
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

akb is Machine Ink's knowledge base tool, written in Rust.[^s4] It reads and writes OKF (Markdown notes with YAML at the top) and AI-XF, which adds stable ids and typed links. It checks them, turns them into RDF for SPARQL and SHACL, and serves them to agents over MCP.[^s4]

It replaced the `okf` tool here on 2026-12-30.

# How Vox uses it

- `tools/dev/knowledge.sh install` builds it at the commit in `tools/dev/akb.rev`. CI builds the same commit and caches it ([ci.yml at fcf3f919](https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/.github/workflows/ci.yml#L155-L170)).[^s1][^s2]
- `.mcp.json` starts its MCP server. The tools are named `okf_*`, `memory_*`, `aixf_*`, `sparql_query` and `ontology_*`.[^s3]
- The classes and relations of this bundle are in `knowledge/ontology/vox.ttl`.[^s3]
- Each link carries a standard AI-XF `rel`, and the exact Vox relation goes in `x-vox-rel`.[^s3]

# Limits met here

- It had no published binaries on 2026-12-30, so it is built from source, as a comment in the CI workflow says ([ci.yml at fcf3f919](https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/.github/workflows/ci.yml#L155-L170)).[^s1]
- It has no command to find the notes for a file. `tools/dev/knowledge.sh for <path>` does that from the cited sources.[^s1]

[^s1]: [The commands this repository uses](https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/tools/dev/knowledge.sh)
[^s2]: [The pinned commit](https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/tools/dev/akb.rev)
[^s3]: [How agents use it](https://github.com/machineink/vox/blob/fcf3f9196273eee80a6a877aec229470ddebaf90/.agents/skills/knowledge-base/SKILL.md)
[^s4]: [akb's own repository](https://github.com/machineink/akb)

## Related

- relates-to: [Developer and agent tooling](developer-tooling.md)
- relates-to: [Change the knowledge base](../playbooks/change-the-knowledge-base.md)
- relates-to: [Machine Ink](../project/machine-ink.md)
