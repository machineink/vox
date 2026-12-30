---
type: Decision
id: player-help-in-one-place
title: Player help is Markdown in docs/help
description: Player help is written once as Markdown in docs/help; the site's /help page bundles those files as text at build time. One page, the editor's, is missing from the site's list.
tags:
  - docs
  - site
  - help
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/player-help-single-source.md
    title: "Old note: decision and reasons"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/help/pages.ts#L1-L55"
    title: The pages the site bundles
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/help/HelpPage.tsx#L24-L48"
    title: How links are rewritten
  - id: s4
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/README.md
    title: The contents page
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/check_links.sh#L1-L13"
    title: The link check
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L156-L157"
    title: CI runs the link check
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/help/HelpPage.tsx#L16-L22"
    title: The URL hash picks the page
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/help/HelpPage.tsx#L60-L70"
    title: The page follows the hash
links:
  - rel: relates-to
    to: site
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: repository-layout
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: test-and-check-changes
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

Player help lives once, as Markdown in `docs/help/`. The site's `/help` page imports those files as text when it is built, so it keeps no copy.[^s1][^s2]

# Why

With one source, the repository and the website cannot drift apart. Pages were kept to about a screen so that one small writer task could own one page.[^s1]

# Today

- To change help, edit the Markdown. A new page also needs an import and an entry in `pages.ts`.[^s2]
- The page shown is chosen by the URL hash, for example `#controls`.[^s7][^s8]
- A link between help pages becomes a hash. Another relative link goes to the file on GitHub. Only http, https and mailto links survive otherwise.[^s3]
- CI checks that relative links in the help, the README and `AGENTS.md` point at files that exist.[^s5][^s6]
- There are more pages than the older note's nine.[^s1][^s4]
- **Gap:** `docs/help/editor.md` is in the contents page but not in `pages.ts`, so the site does not render it. Its link goes to GitHub instead.[^s4][^s2][^s3]

[^s1]: [Old note: decision and reasons](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/player-help-single-source.md)
[^s2]: [The pages the site bundles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/help/pages.ts#L1-L55)
[^s3]: [How links are rewritten](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/help/HelpPage.tsx#L24-L48)
[^s4]: [The contents page](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/help/README.md)
[^s5]: [The link check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/check_links.sh#L1-L13)
[^s6]: [CI runs the link check](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L156-L157)
[^s7]: [The URL hash picks the page](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/help/HelpPage.tsx#L16-L22)
[^s8]: [The page follows the hash](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/features/help/HelpPage.tsx#L60-L70)

## Related

- relates-to: [vox.fail site (apps/site)](../apps/site.md)
- relates-to: [Repository layout](../project/repository-layout.md)
- relates-to: [Test and check a change](../playbooks/test-and-check-changes.md)
