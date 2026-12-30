---
type: Decision
id: release-0-5-0-features
title: What release 0.5.0 took on
description: Release 0.5.0 took on health, flowing water, a richer generated planet, copy and paste, planet edges, the first agent, the witness test character and a voice crate merge, on protocol 18.
tags:
  - release
  - planning
  - protocol
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.0.md
    title: "0.5.0 release notes"
  - id: s2
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/release-0-4-3-features.md
    title: "Old note: what the owner asked and how it was decided"
  - id: s3
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.1.md#L1-L12"
    title: "0.5.1 brings the light field"
links:
  - rel: relates-to
    to: history
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: health-and-damage
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: water
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: planet-generator
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
  - rel: relates-to
    to: risk-planet-edits-not-backed-up
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
x-vox-state: built
---

# Decision

The owner asked on 2026-12-04 and 05 for one release with everything open. It was first planned as 0.4.3. Each part was designed, reviewed, split into small tasks and committed one by one.[^s2]

| Part | In 0.5.0[^s1] |
| --- | --- |
| Health | Ten hearts in worlds that turn damage on |
| Water | Falls, spreads and levels out; seas never run dry |
| Planet | Sharper landforms, caves, rivers, lakes, ground cover, wildlife |
| Editor | Copy and paste of blocks |
| Planet edges | See and hear players across a tile's edge |
| Burnt ground | Plants regrow; far rings show char |
| Agents | One villager in the yard |
| Witness | A test character that can go anywhere and only look |
| Voice | The `avatar-voice` crate merged into `vox-voice` |

Protocol 18 covered all of it, so 0.4.x clients had to update.[^s1]

The owner had said to build as the designs specify. Where a design had an open question, its own proposal was taken; where it had none, the lead chose and labelled the choice.[^s2]

# Why

One release was to carry the witness, the fixes for the orbit fall and the portal loop, water, procedural generation and the four 0.5 designs.[^s2]

# Today

The sky and block light field was not in 0.5.0. It came in 0.5.1.[^s1][^s3]

The release notes listed gaps at the time, among them an orbit fall that stuck on vox.fail and could not be reproduced, and no wet look on far ground.[^s1] An old note also flagged that planet tile databases might not be in the backup.[^s2] See [the risk note](../risks/risk-planet-edits-not-backed-up.md).[^s2]

[^s1]: [0.5.0 release notes](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.0.md)
[^s2]: [Old note: what the owner asked and how it was decided](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/knowledge/decisions/release-0-4-3-features.md)
[^s3]: [0.5.1 brings the light field](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/releases/0.5.1.md#L1-L12)

## Related

- relates-to: [Project timeline](../project/history.md)
- relates-to: [Health and damage](../game/health-and-damage.md)
- relates-to: [Water](../game/water.md)
- relates-to: [Planet generator](../systems/planet-generator.md)
- relates-to: [Planet edits may not be backed up](../risks/risk-planet-edits-not-backed-up.md)
