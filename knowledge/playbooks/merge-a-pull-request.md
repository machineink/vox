---
type: Playbook
id: merge-a-pull-request
title: Merge a pull request
description: Agents may merge their own pull request when every check is green, except changes to sign-in, secrets, CI or releases, which the owner reviews and merges.
tags:
  - playbook
  - process
  - review
  - security
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L524-L537"
    title: The owner's merge rule
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L212-L239"
    title: The gate
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L461-L469"
    title: Branch protection is the owner's to set
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/tag.yml#L1-L7"
    title: A version bump is a release
links:
  - rel: relates-to
    to: test-and-check-changes
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: github-actions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: release-vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: secrets-stay-out-of-the-repository
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: developer-tooling
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# The rule

The owner's rule of 2026-12-10 for agent sessions.[^s1]

# Steps

1. Look at the change against the list below.
2. If it is on the list, or you are not sure: open the pull request, mark it ready for review, and stop.[^s1]
3. Otherwise wait for every check to finish. Never merge while one is running or failing.[^s1]
4. When all are green you may merge your own pull request.[^s1]

# Owner only

- Sign-in, auth or OAuth: `vox-core::auth`, `vox-oauth`, the directory's accounts, passkeys and `oauth`, the launcher's `account`, `vox-mcp`'s `auth`.[^s1]
- Secrets or tokens: how they are made, stored, checked or passed.[^s1]
- CI workflows: anything under `.github/`.[^s1]
- Release tooling (`tools/release/`) and release pull requests (a version bump, release notes).[^s1]

# Watch out

The `gate` job passes only when the four CI jobs passed.[^s2] Making it a required check is a repository setting; the repository cannot set it itself, so do not assume GitHub will stop a bad merge.[^s3]

A version bump ships: merging it tags and deploys.[^s4]

[^s1]: [The owner's merge rule](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L524-L537)
[^s2]: [The gate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/ci.yml#L212-L239)
[^s3]: [Branch protection is the owner's to set](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/README.md#L461-L469)
[^s4]: [A version bump is a release](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/.github/workflows/tag.yml#L1-L7)

## Related

- relates-to: [Test and check a change](test-and-check-changes.md)
- relates-to: [GitHub Actions](../technologies/github-actions.md)
- relates-to: [Release Vox](release-vox.md)
- relates-to: [Secrets stay out of the repository](../constraints/secrets-stay-out-of-the-repository.md)
- relates-to: [Developer and agent tooling](../technologies/developer-tooling.md)
