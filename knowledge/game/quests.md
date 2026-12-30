---
type: Game System
id: quests
title: Quests
description: Quests are data checked at load. Each player's book is stored in the directory; the world server applies events and pays rewards. One quest exists, The Crypt's Heart.
tags:
  - quests
  - data
  - server
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/quest.rs#L1-L60"
    title: Quest grammar and caps
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/quests.json
    title: The shipped quest
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/quests.rs#L1-L38"
    title: Runtime, saving and payment
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/quests.rs#L85-L89"
    title: Quest set is compiled in
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/quests.rs#L1-L33"
    title: Directory storage
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/talk.rs#L327-L332"
    title: A reward fits whole or not at all
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/talk.rs#L419-L466"
    title: Claiming and paying
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/journal.rs#L1-L11"
    title: Tracker and journal
  - id: s9
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/campaigns-and-quests.md#L56-L96"
    title: The wider design
  - id: s10
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.3.md
    title: Fixes and known issue
  - id: s11
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/m1-outcome-2026-12-24.md#L15"
    title: M1 acceptance run
  - id: s12
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L36"
    title: What is unverified
  - id: s13
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/m1_accept.sh#L1-L27"
    title: The local acceptance rig
links:
  - rel: relates-to
    to: quest-crypt-heart
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: directory-service
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: agents
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: bag-and-items
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: combat
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: depends-on
    to: directory-world-api
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: speaks
x-vox-state: partly-built
---

# What a quest is

A quest is JSON with a giver, steps, and rewards. The reader in `vox-core` refuses unknown keys, long texts, counts past caps and quests that cannot be finished. A step's goal is `reach` (a world, optionally a place), `talk`, `kill`, `collect`, `deliver` or `objective`. Quests may declare their own items. A quest has at most 12 steps and a player at most 16 quests under way.[^s1]

The server compiles in `data/quests.json`.[^s4] It holds one quest, [The Crypt's Heart](../content/quest-crypt-heart.md): enter the generated crypt, defeat the Crypt Lord, leave, and hand the heart to the Warden. It pays 150 coins, a ring and the flag `crypt_cleared`.[^s2]

# Who keeps progress

The world server applies events. The directory only stores: one row per quest and a `_book` row of flags, at most 2,048 bytes each. So a planet and a party's dungeon copy share one book.[^s3][^s5] A world saves each change as it happens and uses compare-and-set versions. It reads the book again after a join and when a talk starts.[^s3][^s10] Guests and witnesses have no book.[^s3]

# Rules for rewards

- A reward is saved as paid before it is paid. It is never paid twice; a crash can lose it.[^s3]
- Coins and items must all fit in the bag. Otherwise the player is told and it waits.[^s6][^s7]
- Nothing is paid where the bag is not kept.[^s7]

# Showing it

A corner tracker shows the current step, markers appear on the minimap, and `J` opens the journal.[^s8]

# Checked

A script, `tools/dev/m1_accept.sh`, played every step of the quest with the real client on a local rig. It teleports between places, so walking the crypt is still a hand check.[^s11][^s13] No source records anyone playing it signed in on the live site; the crypt on vox.fail is listed as unverified.[^s12]

# Not built

Branches, failure, reputation, scripted goals, campaigns, generated quests and authoring panels are design only.[^s1][^s9] A step or two can still be lost, rarely, on arriving in a new world.[^s10]

[^s1]: [Quest grammar and caps](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-core/src/quest.rs#L1-L60)
[^s2]: [The shipped quest](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/quests.json)
[^s3]: [Runtime, saving and payment](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/quests.rs#L1-L38)
[^s4]: [Quest set is compiled in](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/quests.rs#L85-L89)
[^s5]: [Directory storage](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-directory/src/quests.rs#L1-L33)
[^s6]: [A reward fits whole or not at all](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/talk.rs#L327-L332)
[^s7]: [Claiming and paying](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-server/src/agents/talk.rs#L419-L466)
[^s8]: [Tracker and journal](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/journal.rs#L1-L11)
[^s9]: [The wider design](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/design/campaigns-and-quests.md#L56-L96)
[^s10]: [Fixes and known issue](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.9.3.md)
[^s11]: [M1 acceptance run](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/m1-outcome-2026-12-24.md#L15)
[^s12]: [What is unverified](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/status/current-state.md#L35-L36)
[^s13]: [The local acceptance rig](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/tools/dev/m1_accept.sh#L1-L27)

## Related

- relates-to: [The Crypt's Heart](../content/quest-crypt-heart.md)
- depends-on: [Directory service in production](../services/directory-service.md)
- depends-on: [Agents (people, animals and monsters)](agents.md)
- relates-to: [Bag and items](bag-and-items.md)
- relates-to: [Combat](combat.md)
- speaks: [Directory world API (/api/world/*)](../protocols/directory-world-api.md)
