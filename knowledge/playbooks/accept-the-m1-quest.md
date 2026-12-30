---
type: Playbook
id: accept-the-m1-quest
title: Run the quest acceptance and the walk gate
description: tools/dev/m1_accept.sh plays the Crypt quest as a signed-in player on a local rig, and walk_gate.sh measures how closely the server's walk follows a real client.
tags:
  - playbook
  - testing
  - quest
  - movement
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/m1_accept.sh#L1-L27"
    title: The acceptance rig
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/m1_accept.sh#L146-L159"
    title: Running the client
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/witness/m1.witness#L1-L8"
    title: The quest script
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/walk_gate.sh#L1-L17"
    title: The walk gate
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/walk_gate.sh#L96-L103"
    title: Pass rule
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/witness.sh#L1-L22"
    title: Witness runner
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L213-L229"
    title: Gate results on 0.9.2
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L36"
    title: Unverified on vox.fail
links:
  - rel: relates-to
    to: quest-crypt-heart
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: walk-gate-results
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: authoritative-movement
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: witness-script
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-live-movement-unproven
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# Quest acceptance

Needs a display and a GPU.[^s1]

1. Check the rig without a window: `tools/dev/m1_accept.sh --check`. It prints `m1 rig: ok`.[^s1]
2. Run the quest: `tools/dev/m1_accept.sh tools/witness/m1.witness [out-dir]`.[^s1][^s3]
3. It starts a directory (with `--solo-dungeons`) and a `vox-host` (with `--instances --trust-moves`), signs up a player `hero` with a fresh password and runs the client with that script.[^s1][^s3]
4. It worked if the script prints `exit 0`; read `witness.log` in the out folder, and the host, directory and client logs on failure.[^s2]

`--trust-moves` is on, so this run does not test move checks.[^s1]

# Walk gate

1. Run `tools/dev/walk_gate.sh` (add `WALK_GATE_WORLD=town` for stairs).[^s4]
2. Walk, run and jump for a minute or more. Do not fly, teleport or cross worlds. Close the client.[^s4]
3. It passes when the worst difference is below 0.05 m with no reseed. Exit 1 is a fail; exit 2 means nothing was measured or the script could not start (a taken port, a host that did not answer).[^s4][^s5]

On 0.9.2 it passed 10 of 10 runs, with keys pressed by a script on one machine.[^s7]

# Witness runs

`tools/dev/witness.sh [--directory] <script>` runs other scripts. Without `--directory`, tickets and sign-in are not exercised.[^s6]

Neither script tests the live site. No source records anyone playing the quest signed in on vox.fail; the crypt there is listed as unverified.[^s8]

[^s1]: [The acceptance rig](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/m1_accept.sh#L1-L27)
[^s2]: [Running the client](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/m1_accept.sh#L146-L159)
[^s3]: [The quest script](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/witness/m1.witness#L1-L8)
[^s4]: [The walk gate](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/walk_gate.sh#L1-L17)
[^s5]: [Pass rule](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/walk_gate.sh#L96-L103)
[^s6]: [Witness runner](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/witness.sh#L1-L22)
[^s7]: [Gate results on 0.9.2](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/load-test-2026-12-20.md#L213-L229)
[^s8]: [Unverified on vox.fail](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L36)

## Related

- relates-to: [The Crypt's Heart](../content/quest-crypt-heart.md)
- relates-to: [Walk gate results](../measurements/walk-gate-results.md)
- relates-to: [Server-authoritative movement](../systems/authoritative-movement.md)
- relates-to: [Witness script](../formats/witness-script.md)
- relates-to: [Server movement is unproven on the live site](../risks/risk-live-movement-unproven.md)
