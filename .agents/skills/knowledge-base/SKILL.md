---
name: knowledge-base
description: Search, read and change Vox's knowledge base (knowledge/, made with akb). Use before proposing architecture, a dependency or a large change, when asked why something is the way it is, and when recording a decision, a risk, a measurement or a change of state.
---

# The knowledge base

`knowledge/` holds short notes on what Vox is, how it is built and why. Each note is a Markdown file with a
type, a stable id, sources and typed links. It is an AI-XF Level 3 bundle: the [akb](https://github.com/machineink/akb)
tool writes, checks and queries it. The types and relations are defined in `knowledge/ontology/vox.ttl`.

Install: `tools/dev/knowledge.sh install` (builds akb at the pinned commit; needs Rust). The MCP server is in
`.mcp.json`. Its tools are named `okf_*`, `memory_*`, `aixf_*`, `sparql_query` and `ontology_*`: OKF is the file
format akb reads.

## Find something

| I want | MCP tool | Command |
| --- | --- | --- |
| Notes about a topic | `okf_search(query, limit=3)` | `akb search knowledge --query "<words>" --limit 3` |
| One note | `okf_get(id)` | `akb show knowledge <id>` |
| What points at a note | `okf_backlinks(id)` | `akb backlinks knowledge <id>` |
| Notes that cite a file or folder | | `tools/dev/knowledge.sh for bins/vox-host` |
| Every note of a type | `okf_list(type="Constraint")` | `akb search knowledge --type Constraint` |
| An exact question | `sparql_query(query)` | `akb sparql knowledge "<query>"` |

Search first, read the descriptions, then open only what matters. Do not read the folder with file tools.
Trust the code over a note, and fix the note.

Questions that need the graph (`x-vox-rel` is the exact relation, `rel` the general one):

```sparql
# what each production service runs
SELECT ?service ?program WHERE {
  ?s okf:id ?service ; aixf:links ?l . ?l okfx:x-vox-rel "runs" ; aixf:to ?program }

# decisions that are only proposed
SELECT ?id ?title WHERE { ?d okf:conceptType "Decision" ; okf:id ?id ; dcterms:title ?title ; okfx:x-vox-state "proposed" }
```

## The types

Code: Crate, Program, Web App, Service, System, Technology. Interfaces: Protocol, Data Format, Pack. Game: Game
System, World, Planet, Dungeon, Quest, Character, Catalogue, Term. Rules: Decision, Constraint, Playbook. State:
Project, Milestone, Status Report, Risk, Measurement, Audit, Event, Organization.

- `Decision`, `System`, `Game System` and `Milestone` carry `x-vox-state`: proposed, accepted, partly-built, built,
  superseded or archived.
- `Risk` carries `x-vox-severity`: high, medium or low.
- `Status Report`, `Milestone` and `Risk` carry `stale_after`, a date to look again.

## Change something

Only the lead changes notes; writers report what is out of date.

- **Is it worth a note?** Yes for a decision with its reasons, a rule, a risk, a measurement, or a change to
  what a note says. No for plans in progress (beads), user bugs (GitHub issues) and what the code already
  says plainly.
- **Search first** and update the note that exists. `memory_update(id, content=...)` replaces the body,
  `append=true` adds to it, and both move `generated.at`.
- **A new note:** `okf_write_concept(path, markdown)`, with the full file. Copy the shape of a note of the same type.
  The path is `<folder>/<id>.md`, and the id never changes afterwards.
- **A replaced decision:** write the new one, then `memory_forget(id=<old>, successor=<new>, reason=...)`. Files are never
  deleted. Set the old note's `x-vox-state` to `superseded`.
- **Two notes disagree** and the code does not settle it: `memory_contradict(a, b, note)` and tell the owner.

Rules for what you write:

- Every claim cites a source: `[^s1]` in the text, an entry in `sources`, and the footnote. Sources are GitHub links that name
  the commit you read (`https://github.com/machineink/vox/blob/<sha>/<path>#L10-L20`).
- Say what the code does. "Designed" is not "built", and "not measured" is worth writing.
- Each link has an AI-XF `rel` and, where one fits, an `x-vox-rel` from the ontology, and is repeated under
  `## Related` at the end of the note:

  ```yaml
  links:
    - rel: depends-on
      to: vox-host
      x-vox-rel: runs
      by: pi-agent/<model>
      at: 2026-12-30T16:00:00Z
  ```
- `generated.by` is you (`pi-agent/<model>`). Never add a `human:` verification: only a person can.
- No secrets or private addresses. The repository is public.
- Plain English, short sentences, diagrams in Mermaid.

Then:

```bash
tools/dev/knowledge.sh refresh   # vocabularies, indexes, ontology exports, manifest
tools/dev/knowledge.sh check     # what CI runs
```

To add a type or a relation, edit `knowledge/ontology/vox.ttl`, map a new type with
`akb ontology map knowledge "<Type>" vox:<Class>`, and run both commands.
