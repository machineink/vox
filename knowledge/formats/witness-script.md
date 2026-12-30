---
type: Data Format
id: witness-script
title: Witness script
description: "A .witness file is a line-per-command script that drives the real client: teleport, walk, cross doorways, talk, fight, wait, check and take screenshots, with an exit code."
tags:
  - data-format
  - testing
  - witness
  - scripts
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/witness.rs#L1-L6"
    title: Grammar basics
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/witness.rs#L29-L40"
    title: Limits
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/witness.rs#L174-L294"
    title: Commands
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/witness.rs#L296-L331"
    title: Conditions
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/witness/play.rs#L25-L105"
    title: Play commands and conditions
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/witness.md#L325-L371"
    title: Running it, witness and player mode
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/witness.md#L434-L456"
    title: Arrival and exit codes
  - id: s8
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/witness/m1.witness
    title: The quest script
  - id: s9
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/witness/portal-loop.witness
    title: A doorway script
  - id: s10
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/witness.md#L17-L36"
    title: What a witness is
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/witness.md#L419-L421"
    title: url is set when a trip starts
links:
  - rel: supports
    to: accept-the-m1-quest
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: supports
    to: test-and-check-changes
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: term-witness
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: part-of
    to: vox-client
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# What it is

A script for `vox-client` that walks through the game and checks what happens. Examples are in `tools/witness/`.[^s1][^s8][^s9]

One command a line, `#` starts a comment, numbers are blocks and times are seconds.[^s1]

| Kind | Commands |
| --- | --- |
| Move | `goto`, `land`, `look`, `walk forward\|back\|left\|right s`, `travel <waypoint>` |
| Cross | `through <portal>`, `edge east\|west\|south\|north\|down` |
| Check | `wait s`, `until <cond> s`, `expect <cond>`, `shot <name>`, `fail <text>` |
| Play | `camera`, `talk`, `choose`, `goto_agent`, `goto_portal`, `goto_marker`, `fight <name> s`, `pickup` |

[^s3][^s5]

Conditions, each with an optional `not`: `ready`, `travelling`, `status`, `world`, `url`, `near x y z r`, `quest <id> step <step>` or `done`, `dialogue <text>`, `agent` or `portal <name> within <n>`, `bag [gained] <item> <n>`.[^s4][^s5]

## Limits

At most 1,000 steps, 10,000 lines and 512 bytes a line. `wait` and `until` run at most 600 s, `walk` 30 s.[^s2]

## Two modes

- **Witness** (`--witness --script <file> --out <dir>`): an account with extra reach that can only look.[^s10]
- **Player** (`--play-login <name>`): a normal signed-in player, needed for dungeons, combat and loot. Teleports need a world run with `--trust-moves`.

[^s6]

Exit code 0 means every check held, 1 one failed, 2 it could not sign in, connect or read the script.[^s7] It needs a display and a GPU.[^s6]

## Writing one

"Arrived" is `until ready`, `expect not travelling`, `expect status In`. Do not use `url`: it changes when a trip starts, not when it ends.[^s7][^s11]

For what the role may do, see [witness](../terms/term-witness.md).[^s6][^s10]

[^s1]: [Grammar basics](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/witness.rs#L1-L6)
[^s2]: [Limits](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/witness.rs#L29-L40)
[^s3]: [Commands](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/witness.rs#L174-L294)
[^s4]: [Conditions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/witness.rs#L296-L331)
[^s5]: [Play commands and conditions](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/witness/play.rs#L25-L105)
[^s6]: [Running it, witness and player mode](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/witness.md#L325-L371)
[^s7]: [Arrival and exit codes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/witness.md#L434-L456)
[^s8]: [The quest script](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/witness/m1.witness)
[^s9]: [A doorway script](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/witness/portal-loop.witness)
[^s10]: [What a witness is](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/witness.md#L17-L36)
[^s11]: [url is set when a trip starts](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/witness.md#L419-L421)

## Related

- supports: [Run the quest acceptance and the walk gate](../playbooks/accept-the-m1-quest.md)
- supports: [Test and check a change](../playbooks/test-and-check-changes.md)
- relates-to: [Witness](../terms/term-witness.md)
- part-of: [vox-client](../programs/vox-client.md)
