---
type: Status
title: Current State of main (as of 2026-11-26)
description: "A dated snapshot of main (2026-12-04, release 0.4.3): maturity, metrics, what ships, what is unverified and what waits on the owner."
tags: [status, snapshot, main]
generated: { by: agent/mcp, at: "2026-12-04T23:33:28Z" }
status: stable
stale_after: 2026-12-26
---

# Current State of `main` (2026-12-04, release 0.4.3)

**Scope**: `main` at the 0.4.3 release. The repository is `machineink/vox` (moved from `johnbellone/vox.fail` on 2026-12-04). Tags: `v0.4.0` (on eb87879), `v0.4.1`, `v0.4.2`, `v0.4.3`; `launcher-v0.1.0` is published.

## Maturity
Releases `v0.2.0`, `v0.2.1`, `v0.3.0`, `v0.4.0`, `v0.4.1`, `v0.4.2`, `v0.4.3`. vox.fail runs on Cloudflare (Worker, one container behind a Durable Object, R2). The launcher ships on its own `launcher-v*` tag; its downloads and updates are served from R2 at `vox.fail/dl/`.

## Metrics (2026-12-04)
| Measure | Value |
| --- | --- |
| Tests | `cargo test --workspace` 3,097 pass, 0 fail (0.4.0 branch); `vox-launcher` 108; site 277, edge 99, launcher page 43 |
| Protocol | 17 |
| Container | `standard-1` (4 GiB): a planet tile holds about 1 GB once a player is on it; `basic` (1 GiB) froze on 2026-12-04 |
| R2 buckets | `vox-packs`, `vox-dl` (index v0.4.0, launcher v0.1.0), `vox-originals`, `vox-support` (30-day rule), `vox-symbols`, `vox-data` |

## What 0.4.x adds
0.4.0: the block catalogue, signed and content packs, Lua triggers with the editor's Scripts panel, the planet with a shared far-tile cache, Limbo, the launcher, support bundles (`decisions/support-bundles`), Vox Avatar (renamed from Block Avatar). 0.4.1: the outage fix (bigger container; the Durable Object replaces hung servers), a quiet browser console, `/dl` live. 0.4.2: the circuit tick no longer reads every block of a big world each tick (the second outage: the world thread fell behind and the host hung), and `MALLOC_ARENA_MAX=2` cuts a planet tile with one player from about 1.2 GB to about 370 MB. 0.4.3: the worlds are saved again when the container stops (`vox-supervise`'s log reader died first on a runtime's group signal, so a server's `saving…` line broke its pipe and killed it mid-save; measured and checked by `tools/dev/stop_probe.sh`). Notes: `docs/releases/0.4.3.md`, `docs/releases/0.4.2.md`, `docs/releases/0.4.1.md`, `docs/releases/0.4.0.md`.

## Unverified
- A planet tile's memory is not bounded; the larger container is the stopgap.
- The symbols upload to `vox-symbols` runs from the next `v*` tag (its keys were set on 2026-12-04).
- Texture memory and frame time measured on one integrated GPU only.

## Waiting on the owner
Steamworks and signing items as in `status/roadmap`.
