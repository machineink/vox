---
type: Term
id: product-family
title: The product family
description: "The names vox.fail, vox.directory, vox.pet, vox.haus and Vox Stream: which exist in this repository, which live elsewhere, and which are only an idea."
tags:
  - term
  - products
  - vox-fail
  - vox-directory
  - vox-pet
  - vox-haus
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L27-L38"
    title: Vox Stream and Vox
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/audit-2026-12-05.md#L16-L20"
    title: What vox.pet and vox.haus are
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0009-vox-directory.md#L10-L27"
    title: vox.directory
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0019-first-party-sites-sign-in-through-vox-directory.md#L10-L22"
    title: The issuer and vox.pet
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L24-L29"
    title: Both hosts are routed to one Worker
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args#L11-L18"
    title: The public address is still vox.fail
  - id: s7
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/project/product-family.md
    title: The owner's words of 2026-12-05 and 2026-12-19
links:
  - rel: relates-to
    to: vox
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0009-vox-directory
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: adr-0019-first-party-sign-in
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-fail
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-stream
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: machine-ink
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# The names

| Name | What it is | Does it exist? |
| --- | --- | --- |
| vox.fail | The shared block worlds and the site | Yes, built and live[^s1] |
| Vox Stream | The desktop voice-driven avatar app | Code is in this repository; older notes call it Vox Avatar[^s1][^s7] |
| vox.directory | Accounts and content for every product: `bins/vox-directory`, extended | The code serves vox.fail today; the move to its own domain is not finished[^s3][^s4][^s6] |
| vox.pet | One creature you keep and care for, browser and phone first | Not in this repository. Named as a first-party app outside it[^s2][^s3][^s4] |
| vox.haus | Perhaps a home you build around the creature | Idea only; the meaning is an assumption[^s2] |

## vox.directory today

The edge Worker is routed for both `vox.fail/*` and `vox.directory/*`, to the same container.[^s5] The directory's public address, and so its token issuer, is still `https://vox.fail`.[^s6] ADR 0019, written before the second route existed, says the domain was not routed yet.[^s4] I did not check what the live domain answers.

## vox.pet and vox.haus

The owner named vox.pet as the first launch on 2026-12-05 and said it would feed people into vox.haus and beyond.[^s7] An audit the same day records that neither name appeared anywhere in the repository then, that the owner confirmed what vox.pet is, and that the description of vox.haus was the audit's own guess.[^s2] Do not invent what vox.haus is, or what carries over between products. Ask the owner.

On 2026-12-19 the owner described an action MORPG "more like a MUD" without saying how it relates to vox.pet or vox.haus.[^s7]

[^s1]: [Vox Stream and Vox](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L27-L38)
[^s2]: [What vox.pet and vox.haus are](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/audit-2026-12-05.md#L16-L20)
[^s3]: [vox.directory](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0009-vox-directory.md#L10-L27)
[^s4]: [The issuer and vox.pet](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/decisions/0019-first-party-sites-sign-in-through-vox-directory.md#L10-L22)
[^s5]: [Both hosts are routed to one Worker](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/apps/edge/wrangler.jsonc#L24-L29)
[^s6]: [The public address is still vox.fail](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args#L11-L18)
[^s7]: [The owner's words of 2026-12-05 and 2026-12-19](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/project/product-family.md)

## Related

- relates-to: [Vox](vox.md)
- relates-to: [ADR 0009: vox.directory, built on vox-directory](../decisions/adr-0009-vox-directory.md)
- relates-to: [ADR 0019: First-party sites sign in through vox.directory](../decisions/adr-0019-first-party-sign-in.md)
- relates-to: [vox.fail production](../services/vox-fail.md)
- relates-to: [Vox Stream (vox-stream)](../programs/vox-stream.md)
- relates-to: [Machine Ink](machine-ink.md)
