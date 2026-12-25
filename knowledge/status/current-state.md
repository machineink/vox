---
type: Status
title: Current State of main (as of 2026-12-20)
description: "A dated snapshot of main (2026-12-20, release 0.8.6 prepared, launcher 0.3.6 released): maturity, metrics, what ships, what is unverified and what waits on the owner."
tags: [status, snapshot, main]
generated: { by: agent/mcp, at: "2026-12-25T05:44:23Z" }
status: stable
stale_after: 2027-01-03
---

# Current State of `main` (2026-12-20, release 0.8.6 prepared)

**Scope**: `main` at the 0.8.6 release pull request. The repository is `machineink/vox`. Game tags run to `v0.8.5`; `launcher-v0.3.6` is released (2026-12-20: the Character page with outfits, Collections in Installations, the Inventory tab built but off until the directory takes the launcher's credential on `/api/inventory`).

## What 0.8.6 adds
Wearable outfits (`decisions/wearable-outfits`, `docs/design/wearable-outfits.md`): the cats' 24 outfits as `body` wardrobe items cut per body shape (standard, wide, peanut; `data/body_fit.json`), the cats as coats with a one-time migration of former cat accounts, one Character page on vox.fail (Who, Wardrobe, Inventory) with the bag the worlds keep (`vox-server::bag`, `/api/host/bag/{account}`), villager trade and crop blocks, 80 items. Protocol stays 21. Official pack `vox` version 8 (id `8932829d…`), uploaded to R2. Notes: `docs/releases/0.8.6.md`.

## Metrics
| Measure | Value |
| --- | --- |
| Protocol | 21 (21: the server builds each player's look, ADR 0022); neighbour link 3 |
| Official pack | `vox` version 8, id `8932829d…` (with M1, not released yet: version 12, id `44fc595e…`, and protocol 22; [M1 as built](m1-outcome-2026-12-24.md)) |
| Launcher | 0.3.6 |
| R2 buckets | `vox-packs`, `vox-dl`, `vox-originals`, `vox-support` (30-day rule), `vox-symbols`, `vox-data` |

## Earlier releases
Summaries of 0.4.x to 0.8.5 are in their release notes (`docs/releases/`) and the README's release list.

## Unverified
- The bag routes on vox.fail (tested locally against a real directory and host only).
- 0.8.0's crossing and wake timings on vox.fail (measured locally only).
- Shards on Cloudflare (tested locally through `tools/dev/shards.sh`).
- No backup of the planet tile's database was found in R2 `vox-data`: planet edits (and bags) may not survive a restart.

## Next
- A launcher with `INVENTORY_TAB` on, once 0.8.6 is live on vox.fail.
- The belt and the held tool in the game (bead `vox-ybi.23`).

# Related Concepts
- [Wearable outfits](../decisions/wearable-outfits.md): what 0.8.6 and launcher 0.3.6 ship
