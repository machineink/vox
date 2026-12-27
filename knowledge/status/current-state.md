---
type: Status
title: Current State of main (as of 2026-12-27)
description: "A dated snapshot of main (2026-12-27, release 0.9.0 prepared, launcher 0.3.7 released): maturity, metrics, what ships, what is unverified and what waits on the owner."
tags: [status, snapshot, main]
generated: { by: agent/cli, at: "2026-12-27T13:16:23Z" }
status: stable
stale_after: 2027-01-10
---

# Current State of `main` (2026-12-27, release 0.9.0 prepared)

**Scope**: `main` at the 0.9.0 release pull request. The repository is `machineink/vox`. Game tags run to `v0.8.6`; `launcher-v0.3.7` is released.

## What 0.9.0 adds
M1, the first playable slice ([M1 as built](m1-outcome-2026-12-24.md)): the Warden's quest, a generated crypt, real-time combat from above, loot, one bag per account in `bags.db`. Also foliage with leaf cards, FSR 1, an FSR 2-style upscaler, DLSS and vsync frame generation, merged fires, wind-driven sea, rubble. `--authoritative-moves` is on by default. Dungeons on vox.fail are for raid parties (a party of one will do); `--solo-dungeons` is off there. Notes: `docs/releases/0.9.0.md`.

## Metrics
| Measure | Value |
| --- | --- |
| Protocol | 22; neighbour link 3 |
| Official pack | `vox` version 13, id `38174668…`; files and manifest on R2, the head pointer still at version 8 until the release |
| Launcher | 0.3.7 |
| R2 buckets | `vox-packs`, `vox-dl`, `vox-originals`, `vox-support` (30-day rule), `vox-symbols`, `vox-data` |

## Earlier releases
Summaries of 0.4.x to 0.8.6 are in their release notes (`docs/releases/`). The README no longer lists them.

## Unverified
- 0.9.0 on vox.fail: authoritative movement and the crypt over a real network, and DLSS on an RTX card.
- The bag routes on vox.fail (tested locally against a real directory and host only).
- 0.8.0's crossing and wake timings on vox.fail (measured locally only).
- Shards on Cloudflare (tested locally through `tools/dev/shards.sh`).
- No backup of the planet tile's database was found in R2 `vox-data`: planet edits (and bags) may not survive a restart.

## Next
- The dark band on Home's horizon from ground level (bead `vox-yl1`).
- Authoritative movement's open work: `vox-1eg.17`, `vox-1eg.18`.
- The belt and the held tool in the game (bead `vox-ybi.23`).

# Related Concepts
- [Wearable outfits](../decisions/wearable-outfits.md): what 0.8.6 and launcher 0.3.6 ship
