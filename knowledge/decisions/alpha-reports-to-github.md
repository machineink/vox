---
type: Decision
id: alpha-reports-to-github
title: Closed alpha banner and reports as GitHub issues
description: Every site page shows a closed-alpha banner and a Report / Suggest form; the directory files each report as an issue on the project's GitHub repository.
tags:
  - alpha
  - site
  - reports
  - github
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/alpha-reports-to-github.md
    title: "Old note: decision and reasons"
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/report/alpha.ts#L1-L45"
    title: Banner wording, switch and dismissal
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/components/Shell.tsx#L30-L51"
    title: Banner and button on every page
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/reports.rs#L1-L85"
    title: What is accepted and where it goes
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/reports.rs#L287-L332"
    title: Rate limits
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/reports.rs#L334-L424"
    title: Filing the issue
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/report/context.ts#L89-L233"
    title: Context sent, secrets removed
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/components/ReportDialog.tsx#L75-L162"
    title: The form's defaults and attachments
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/main.rs#L209-L211"
    title: The token and repository variables
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/reports.rs#L283-L283"
    title: The two labels on an issue
links:
  - rel: part-of
    to: site
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: support-bundles-stay-private
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: support-and-crash-reports
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

For the closed alpha, every page of the site shows a banner saying this is a test environment and data may be wiped. A button on every page opens a form for a bug, an idea, a new avatar or a new prop. The directory files it as a GitHub issue, so no GitHub account is needed.[^s1][^s2][^s3][^s4]

# Why

Friends and family who test mostly have no GitHub account. The directory already holds sessions and visitor addresses, so per-account limits are easy there.[^s1]

# Today

- One constant, `ALPHA`, holds the wording and the switch. A dismissed banner returns in the next browser session.[^s2]
- `POST /api/report` needs `VOX_GITHUB_TOKEN`. Without it the answer is 503. `VOX_GITHUB_REPO` changes the repository from `machineink/vox`.[^s4][^s6][^s9]
- Kinds and fields come from fixed lists. The title is at most 120 characters, the description 4,000, each field 2,000 and the whole 8,000. Control and reordering characters are removed, and the reporter's text goes inside code fences.[^s4]
- Issues get the labels `alpha` and the kind. If GitHub refuses the labels, the issue is filed without them.[^s6][^s10]
- A hidden field catches simple bots: nothing is filed.[^s6]
- The page adds its address (secret-looking values removed), browser, screen, time, build, world, position and recent errors.[^s7]
- No account id or address is written. The name is added only if the reporter agrees. The older note calls this opt-in, but the form has it ticked by default.[^s1][^s4][^s8]
- Browser diagnostics are attached only when ticked. A report can name a [private support bundle](support-bundles-stay-private.md) by its id.[^s8]

The limits are kept in memory by the directory.[^s5]

| Sender | Per hour | Per day |
| --- | --- | --- |
| Guest, per address | 3 | 10 |
| Account | 5 | 20 |
| Signed-in address | 10 | 30 |
| Everyone | 60 | 200[^s5] |

[^s1]: [Old note: decision and reasons](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/alpha-reports-to-github.md)
[^s2]: [Banner wording, switch and dismissal](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/report/alpha.ts#L1-L45)
[^s3]: [Banner and button on every page](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/components/Shell.tsx#L30-L51)
[^s4]: [What is accepted and where it goes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/reports.rs#L1-L85)
[^s5]: [Rate limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/reports.rs#L287-L332)
[^s6]: [Filing the issue](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/reports.rs#L334-L424)
[^s7]: [Context sent, secrets removed](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/report/context.ts#L89-L233)
[^s8]: [The form's defaults and attachments](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/site/src/components/ReportDialog.tsx#L75-L162)
[^s9]: [The token and repository variables](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/main.rs#L209-L211)
[^s10]: [The two labels on an issue](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/reports.rs#L283-L283)

## Related

- part-of: [vox.fail site (apps/site)](../apps/site.md)
- relates-to: [vox-directory](../programs/vox-directory.md)
- relates-to: [Support bundles stay private](support-bundles-stay-private.md)
- relates-to: [Crash reports and support](../systems/support-and-crash-reports.md)
