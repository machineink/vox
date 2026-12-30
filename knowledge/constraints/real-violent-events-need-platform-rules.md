---
type: Constraint
id: real-violent-events-need-platform-rules
title: Settle platform rules before modelling real violent events
description: Before modelling the backlog January 6 Capitol world, settle what players do there and whether streaming it fits Twitch's and YouTube's rules on real violent events.
tags:
  - constraints
  - content
  - streaming
  - backlog
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L657-L661"
    title: The Capitol world backlog item
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/convention/hard-constraints.md#L28-L29"
    title: The owner's condition, as the old note records it
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/lead_manifest.json#L305-L470"
    title: The lead's Capitol story clips
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/lead_manifest.json#L319"
    title: A clip written as the level's opening beat
links:
  - rel: relates-to
    to: roadmap
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: no-poses-of-assaulting-police
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: no-real-likenesses
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
---

# The rule

A January 6 Capitol world is on the backlog and not started. Two questions should be settled before any modelling starts: what players do there, and whether streaming it fits Twitch's and YouTube's rules on real violent events.[^s1] An older note records that the owner wants the platform rules settled first.[^s2]

# Why

The world would show a real violent event, and Vox Stream users may broadcast what they see. The backlog item lists the platforms' rules as an open question.[^s1]

# Other rules that carry over

Invented characters only, with no likeness of any real person. No poses or gameplay of anyone assaulting police. Police animations are defensive only.[^s1]

# What already exists

The world does not. Some material for the theme does: the lead has clips such as "Flag rally", "Scale the scaffold", "Lectern heist", "Tear gas" and "Perp walk".[^s3] One clip note calls itself the opening beat of the Capitol level.[^s4] I found no record that the platform rules were checked for these clips.

# How to follow it

- Do not model the building, its props or its crowd until the owner has settled both questions.[^s1][^s2]
- If the work is picked up, write down what was checked on each platform and what the owner decided.[^s1]

[^s1]: [The Capitol world backlog item](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L657-L661)
[^s2]: [The owner's condition, as the old note records it](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/convention/hard-constraints.md#L28-L29)
[^s3]: [The lead's Capitol story clips](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/lead_manifest.json#L305-L470)
[^s4]: [A clip written as the level's opening beat](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/data/lead_manifest.json#L319)

## Related

- governs: [Roadmap](../status/roadmap.md)
- relates-to: [No poses of assaulting police](no-poses-of-assaulting-police.md)
- relates-to: [No likenesses of real people, no trademarked characters](no-real-likenesses.md)
