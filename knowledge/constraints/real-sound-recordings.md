---
type: Constraint
id: real-sound-recordings
title: Sound effects are real CC0 recordings
description: Sound effects and ambience are real CC0 recordings, only trimmed, faded, looped and levelled. No synthesised sounds; each file is credited in the sounds README.
tags:
  - constraints
  - audio
  - licensing
  - assets
generated:
  by: pi-agent/claude-sonnet-5-6
  at: 2026-12-30T16:00:00Z
status: stable
sources:
  - id: s1
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L553"
    title: Hard constraints
  - id: s2
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L59"
    title: The owner's wording
  - id: s3
    resource: https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/sounds/README.md
    title: Sources and credits of every sound
  - id: s4
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/intro/mod.rs#L23-L24"
    title: The intro's sound cues
  - id: s5
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/ambience.rs#L1-L13"
    title: Biome ambience
  - id: s6
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/works_sound.rs#L1-L13"
    title: Sounds of working blocks
  - id: s7
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L623-L628"
    title: Vox Stream effects and user replacements
  - id: s8
    resource: "https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/testdata/real/README.md#L6-L11"
    title: Licences of the test recordings
links:
  - rel: relates-to
    to: biomes
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: avatar-runtime
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: studio-intro-drawn-live
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: circuits-and-reactions
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
  - rel: relates-to
    to: prop-catalogue
    by: pi-agent/claude-sonnet-5-6
    at: 2026-12-30T16:00:00Z
    x-vox-rel: governs
---

# The rule

Sound effects are real recordings released as CC0 (public domain). They are only trimmed and levelled.[^s1][^s2]

The files that ship come from the ESC-50 dataset, using only clips whose Freesound originals are CC0.[^s3] Effects are also faded. Ambience loops are 5 s clips crossfaded into seamless 4.4 s loops and levelled, with nothing else changed.[^s3]

# Who uses them

| User | Sounds |
| --- | --- |
| Vox Stream | Splats, pops, knocks, applause, fireworks[^s7] |
| Studio intro | Files from `assets/sounds/` only; no synthesised sound[^s4] |
| Worlds, biomes | Loops in `assets/sounds/ambience/`[^s5] |
| Worlds, working blocks | Doors, levers, buttons, plates[^s6] |

# Exceptions

A Vox Stream user may replace any effect with their own WAV file of the same name. That is their file, not one the project ships.[^s3][^s7]

The rule covers effects. Recordings used only by tests have their own licences; see [No synthetic voices](no-synthetic-voices.md).[^s8]

# How to add a sound

1. Find a real recording whose original is CC0, and check that on its source page.[^s3]
2. Only trim, fade and level it (and loop it if it is ambience).[^s2][^s3]
3. Put the WAV in `assets/sounds/` or `assets/sounds/ambience/`.[^s3]
4. Add a row to `assets/sounds/README.md` with the use, the original, its ID and author.[^s3]

[^s1]: [Hard constraints](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/AGENTS.md#L550-L553)
[^s2]: [The owner's wording](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/PROJECT.md#L59)
[^s3]: [Sources and credits of every sound](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/assets/sounds/README.md)
[^s4]: [The intro's sound cues](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/bins/vox-client/src/intro/mod.rs#L23-L24)
[^s5]: [Biome ambience](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/ambience.rs#L1-L13)
[^s6]: [Sounds of working blocks](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/crates/vox-world/src/works_sound.rs#L1-L13)
[^s7]: [Vox Stream effects and user replacements](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/docs/avatar/manual.md#L623-L628)
[^s8]: [Licences of the test recordings](https://github.com/machineink/vox/blob/790d02c0d2bc08ca76983663abfefeadf74a093d/testdata/real/README.md#L6-L11)

## Related

- governs: [Biomes](../game/biomes.md)
- governs: [Vox Stream runtime](../systems/avatar-runtime.md)
- governs: [The studio intro is drawn live](../decisions/studio-intro-drawn-live.md)
- governs: [Circuits and reactions](../game/circuits-and-reactions.md)
- governs: [Props catalogue](../content/prop-catalogue.md)
