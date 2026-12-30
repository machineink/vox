---
type: Status
title: Current State of main (as of 2026-12-28)
description: "A dated snapshot of main (2026-12-29, 0.9.2 released, 0.9.3 prepared, launcher 0.3.7 released): maturity, metrics, what ships, what is unverified and what waits on the owner."
tags: [status, snapshot, main]
generated: { by: agent/cli, at: "2026-12-30T02:13:26Z" }
status: stable
stale_after: 2027-01-10
---

# Current State of `main` (2026-12-28, 0.9.2 released, 0.9.3 prepared)

**Scope**: `main` at the 0.9.3 release pull request. The repository is `machineink/vox`. Game tags run to `v0.9.2`; `launcher-v0.3.7` is released.

## What 0.9.0 adds
M1, the first playable slice ([M1 as built](m1-outcome-2026-12-24.md)): the Warden's quest, a generated crypt, real-time combat from above, loot, one bag per account in `bags.db`. Also foliage with leaf cards, FSR 1, an FSR 2-style upscaler, DLSS and vsync frame generation, merged fires, wind-driven sea, rubble. `--authoritative-moves` is on by default. Since 0.9.1 vox.fail runs `--solo-dungeons` (directory and hosts), so a signed-in player can enter a dungeon alone. Notes: `docs/releases/0.9.0.md`.

## What 0.9.2 fixes
Far terrain lit as open sky, not black (`vox-yl1`); a pose must be whole and newer to show a player, and one is sent before the avatar loads (`vox-1eg.17`); the client says what push it felt and the server walks with it, so the walk gate passes every run (`vox-1eg.18`).

## What 0.9.3 fixes
Portal echoes lit as open sky (`vox-c2u`); the step bank saves half a second for a player's first 5 s in a world (`vox-hhr`); a wind-up ends with its caster and a server knock-back is not held against the player (`vox-1eg.21`); a quest book is read again after a join and at a talk (`vox-1eg.24`).

## Metrics
| Measure | Value |
| --- | --- |
| Protocol | 22; neighbour link 3 |
| Official pack | `vox` version 13, id `38174668…`; on R2, and the head pointer names it |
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
- Authoritative movement's small leftovers: `vox-6p9`, `vox-06l`.
- M2, the cube-sphere globe: measure first (`vox-1eg.1`), then the spike (`vox-1eg.14`).
- The belt and the held tool in the game (bead `vox-ybi.23`).

# Related Concepts
- [Wearable outfits](../decisions/wearable-outfits.md): what 0.8.6 and launcher 0.3.6 ship
