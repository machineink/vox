---
type: Decision
title: "Support bundles: private crash reports the player reads and sends"
description: "Crash and log bundles are built and scrubbed on the player's machine, shown in full (Show everything), sent only on Send to a private R2 bucket kept 30 days, read by moderators through a moderator-only route; symbols are kept aside in a private store."
tags: [decision, support, privacy, crash, r2, release-0.4.0]
generated: { by: agent/mcp, at: "2026-12-07T01:46:58Z" }
status: stable
---

## Decision

- **Where:** `crates/vox-support` (manifest, crash records, scrubber, bundle, and the performance record `perf`) used by the game, the launcher and the servers. Design and as-built notes: `docs/design/support-bundles.md`; player text: `docs/help/privacy.md`.
- **Consent:** nothing leaves the machine until the player presses Send after the contents can be read (Show everything in the game and the launcher). Save writes the same bytes locally.
- **Prompt:** a run that died with or without a panic prompts once on the next start, in a world (owner, 2026-12-03).
- **Performance record (2026-12-06, G1):** the client keeps `vox_support::perf::Record` (an hour of per-second frame, mesh and network numbers, 500 session events, a scrubbed machine part) and writes it to `perf.json` in the player's folder every minute, on exit and before Send a report. Client and launcher bundles take it when it is a valid record within 256 KiB; the edge accepts the name. See `decisions/reconnect-and-hello-rules` and `decisions/playtest-2026-12-06-plan`.
- **Storage:** the edge Worker checks the zip (2 MiB body, 8 MiB unpacked, 16 entries, fixed names, inflated sizes) and keeps it in the private R2 bucket `vox-support` with a 30-day lifecycle rule. The directory admits uploads (guest 2/h 5/day, signed-in 5/10, global 40/100; IPv6 guests by /64) and stores no address or account id.
- **Reading:** moderators (the pack moderators) read through `GET /api/support/<id>`, which asks the directory's `may-read` first; the owner can also use `tools/dev/support_fetch.sh`.
- **Symbols:** debug info stays out of shipped files; `release-sym` builds split it to the private `vox-symbols` bucket under `<commit>/<target>/`; `tools/dev/symbolicate.sh` names frames offline.
- **Servers:** `--support-bundle` on vox-server, vox-host, vox-directory; flags with secrets and account names removed; no player data and no perf.json. vox-host's `/api/host/support-bundle` needs the world secret.
- **Proof:** `tools/dev/support_e2e.sh` runs crash, prompt, bundle, upload through the real Worker and moderator fetch locally.

## Why

Bundles hold logs and machine facts, so they never go into public GitHub issues (the issue gets the id only). R2 with a lifecycle rule deletes by age without code and keeps them out of the Litestream-replicated databases. The performance record lets a playtester's stutter, slow loads and reconnects be read from their own machine, not guessed.

## Known limits

The scrubber removes what it recognises (tokens, keys, addresses, home folders); a name in free text or a folder outside the usual home folders can remain, which is why the player sees every file before sending.

## Related

- [Closed alpha banner and reports filed as GitHub issues](alpha-reports-to-github.md): the public report form that carries a bundle's id, never the bundle.
- [Current state](../status/current-state.md)
- [The client's reconnect and Hello rules](reconnect-and-hello-rules.md): the session events in perf.json.
- [The 2026-12-06 playtest's plan](playtest-2026-12-06-plan.md)
