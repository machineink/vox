---
type: Term
id: term-witness
title: Witness
description: A witness is a test character that can go anywhere in any world and only look. It is driven by a script and is nearly invisible to players.
tags:
  - term
  - testing
  - operations
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/witness.md#L16-L32"
    title: What a witness is and its rules
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/witness.md#L794-L810"
    title: What is built and the production run
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L18-L33"
    title: Its separate signed forms
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args#L55-L58"
    title: The witness account in production
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L493-L508"
    title: A witness gets no kill credit
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L63"
    title: What vox-bots is
links:
  - rel: relates-to
    to: witness-script
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-ticket
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: vox-client
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Definition

A **witness** is a signed-in account that the directory has marked as a witness. It can go to any place at once, on real servers. It cannot build, use, claim, earn, talk or be counted as a player. Others see a faint outline.[^s1]

# How it runs

`vox-client --witness --script <file>` drives it and writes a log, pictures and an exit code, so a long trip can be repeated by machine. Scripts are in `tools/witness/`.[^s1][^s2]

# Rules

- The server decides: a signed role from the directory, never the client's word.[^s1][^s3]
- It crosses worlds with real tickets; only the checks of where it stands are skipped.[^s1]
- Its token lasts 15 minutes.[^s3]

# In production

The account `witness-runner` is named in the directory's flags.[^s4] Three scripts passed against vox.fail on release 0.5.2 (2026-12-06).[^s2] That does not show that later features work there.

# Not the same as

A witness is not a bot: `vox-bots` makes guests for load tests.[^s6] It earns no kill credit.[^s5]

[^s1]: [What a witness is and its rules](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/witness.md#L16-L32)
[^s2]: [What is built and the production run](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/witness.md#L794-L810)
[^s3]: [Its separate signed forms](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/auth.rs#L18-L33)
[^s4]: [The witness account in production](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/deploy/docker/directory.args#L55-L58)
[^s5]: [A witness gets no kill credit](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/world/combat.rs#L493-L508)
[^s6]: [What vox-bots is](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L63)

## Related

- relates-to: [Witness script](../formats/witness-script.md)
- relates-to: [Ticket](term-ticket.md)
- relates-to: [vox-client](../programs/vox-client.md)
