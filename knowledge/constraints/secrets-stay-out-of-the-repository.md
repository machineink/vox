---
type: Constraint
id: secrets-stay-out-of-the-repository
title: Secrets stay out of the repository
description: "The repository is public: never commit secrets, keys or databases. Secrets live in environment files on servers or in Cloudflare and GitHub secret stores."
tags:
  - constraints
  - security
  - secrets
  - operations
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L520-L522"
    title: The rule in the agent instructions
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.gitignore
    title: Ignored files
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/cloudflare-setup.sh#L186-L243"
    title: How production secrets are set
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L220-L226"
    title: Secrets for GitHub Actions
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L526-L537"
    title: Pull requests the owner must merge
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/scrub.rs#L1-L19"
    title: Scrubbing of support bundles
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-handoff.md#L64-L71"
    title: Rules that name the repository as public
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L180"
    title: A placeholder in a real command
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L482-L485"
    title: Where the filled-in secrets file goes
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/edge-worker-offline-page.md#L26"
    title: "Old note: why CI's token is limited"
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/main.rs#L20-L21"
    title: What the world secret is for
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/main.rs#L49-L55"
    title: What the sign-in and report secrets are for
links:
  - rel: relates-to
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: deploy-vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: release-vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: github-actions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: support-and-crash-reports
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: merge-a-pull-request
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
---

# The rule

Do not commit `*.db`, `directory.key*` or anything like the files under `/etc/vox`. Secrets live in environment files on the server, never in the repository.[^s1] The repository is public, so write the names of variables, never their values. Errors and logs must not echo the OAuth client list or key text either.[^s7]

# Some of the names

| Variable | For |
| --- | --- |
| `VOX_DIRECTORY_KEY` | Signing sign-in tokens[^s3] |
| `VOX_WORLD_SECRET` | Worlds talking to the directory[^s1][^s3][^s11] |
| `VOX_DISCORD_CLIENT_SECRET`, `VOX_STEAM_KEY` | Sign-in providers[^s1][^s12] |
| `VOX_GITHUB_TOKEN` | Filing reports as issues[^s1][^s12] |
| `VOX_OAUTH_KEYS`, `VOX_MCP_SECRET`, `VOX_MAIL_TOKEN` | OAuth, the MCP server, mail[^s3] |
| `LITESTREAM_ACCESS_KEY_ID`, `LITESTREAM_SECRET_ACCESS_KEY` | Database replication to R2[^s3] |

For production, `deploy/cloudflare-setup.sh` stores these as Cloudflare secrets. It generates some, such as the world secret, when they are missing.[^s3] CI's Cloudflare token is held in the GitHub `production` environment.[^s4]

That token can edit the Worker and its routes, so whoever holds it could redirect all of vox.fail's traffic. That is why it lives only in `production`, which only `main` and `v*` tags may use; revoke it in the Cloudflare dashboard if it leaks.[^s4][^s10]

# What guards it

- `.gitignore` covers databases, `directory.key`, logs and `apps/edge/.env*`.[^s2] It does not cover `deploy/directory.env`, the template in the repository: copy it to `/etc/vox/directory.env` and fill in the copy, never the original.[^s2][^s9]
- A change to how secrets or tokens are made, stored, checked or passed must be merged by the owner, not by an agent.[^s5]
- Support bundles are scrubbed of tokens and `name=value` secrets on the player's machine before they are written.[^s6]

# How to follow it

1. Read the secret from the environment or a file outside the repository.[^s1]
2. Before committing, read the diff for keys, tokens, addresses and database files. The ignore list only catches known names.[^s2]
3. In docs and examples, use placeholders such as `<token>`.[^s8]

[^s1]: [The rule in the agent instructions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L520-L522)
[^s2]: [Ignored files](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.gitignore)
[^s3]: [How production secrets are set](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/cloudflare-setup.sh#L186-L243)
[^s4]: [Secrets for GitHub Actions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L220-L226)
[^s5]: [Pull requests the owner must merge](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L526-L537)
[^s6]: [Scrubbing of support bundles](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-support/src/scrub.rs#L1-L19)
[^s7]: [Rules that name the repository as public](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/vox-directory-handoff.md#L64-L71)
[^s8]: [A placeholder in a real command](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L180)
[^s9]: [Where the filled-in secrets file goes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L482-L485)
[^s10]: [Old note: why CI's token is limited](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/edge-worker-offline-page.md#L26)
[^s11]: [What the world secret is for](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/main.rs#L20-L21)
[^s12]: [What the sign-in and report secrets are for](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/main.rs#L49-L55)

## Related

- governs: [vox.fail production](../services/vox-fail.md)
- governs: [Deploy vox.fail](../playbooks/deploy-vox-fail.md)
- governs: [Release Vox](../playbooks/release-vox.md)
- governs: [GitHub Actions](../technologies/github-actions.md)
- governs: [Crash reports and support](../systems/support-and-crash-reports.md)
- governs: [Merge a pull request](../playbooks/merge-a-pull-request.md)
