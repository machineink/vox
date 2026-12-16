---
type: Status
title: Roadmap and Next Steps
description: "The planned milestones from the project document, updated with what the restructure and follow-on commits already delivered."
tags: [status, roadmap, planning]
generated: { by: agent/mcp, at: "2026-12-16T15:05:00Z" }
status: stable
stale_after: 2026-12-26
---

# Roadmap

## v0.1.0: first Windows release candidate (gate: a real Windows run)
1. Tag `avatar-v0.1.0` so `avatar.yml` builds vox-avatar (it has never run). Vox Avatar has its own tag prefix, `avatar-v*`; Vox keeps `v*` (issue #42).
2. Fix risks 2, 3, 4: hotkey defaults (Ctrl+Shift or F13-F24), delete the firewall section, trust only `CF-Connecting-IP` by default.
3. Test on a clean Windows 11 VM: install, first-run setup, mic, OBS window capture, virtual camera in Zoom/Discord, hotkeys during a game, a short with sound, uninstall.
4. Live Twitch test with a second account: throws, dress-up, raid, sub, bits, a viewer question through cloudflared, ban carry-over.
5. Confirm vox.fail is actually up (DNS did not resolve from the analysis machine).

## v0.2 hardening
Code signing; Whisper build in CI plus a model download step in setup; a single audio mixer; tests for command parsing and poses; control page moved to a file with a Playwright smoke test; a CI job that runs `cargo test --workspace` and the site's tests.

## Candidate features (none started)
Pre-stream checklist page; main-window live preview; running-app window icon; demo short for a store page; official YouTube/Kick integrations; hosted relay; macOS.

## Vox online
**Done**: core, server (with move checks, snapshots, restore), clients, browser client, directory, portals, weather, economy, controls and HUD phases 1-4, React site. Release 0.2.0 and 0.2.1: plant collision, per-block state (protocol 13), fire, snow, wetness and icicles, the editor (money rules, undo, rules preview), a pull request CI gate (`ci.yml`), production caps (24 players, 20 watchers) and a click-to-watch front page, Steam prep (ticket sign-in on the directory, macOS depot, launch code without a terminal, dry run in CI). Release 0.3.0 (protocol 14): the editor's own camera (orbit, plan, streaming by its focus), a layer slice, server-checked box fills and brushes with undo and redo, rights sent by the world (`ToClient::Rights`), entity edits checked by view, play mode (`decisions/editor-camera-and-fills`). Release 0.4.0 (protocol 17): the photo-textured block catalogue (160 bases, 148 CC0 materials, KTX2 per device), shapes, working blocks, circuits, the `Charged` state and a reaction table (`decisions/block-catalogue-and-resource-packs`); signed packs and the `vox-pack` tool; content packs with ids from 2048 (`decisions/content-packs`); Lua triggers (`decisions/lua-triggers`); the planet, Limbo, respawning and the fall from orbit (`decisions/seamless-transitions`); the desktop launcher (`decisions/desktop-launcher`); the hotbar back with the reference game's default controls (`decisions/hotbar-returns-reference-controls`). **Waiting on the owner**: Steamworks app and depots (issue #35), the publisher key for ticket sign-in (#36), Apple signing, a Steam Deck run and the Valve review, requiring the `gate` check on `main`. **Unmeasured**: a weak GPU or phone in the browser, a real network, Windows and macOS runs, the browser end-to-end tests in CI (`tools/test/editor_e2e.py` passes by hand since 0.3.0).
**Before the 0.4.0 tag (owner)**: create the `vox-packs` and `vox-dl` R2 buckets (`deploy/cloudflare-setup.sh`) and upload the signed packs (`vox-pack upload ... --dry-run` prints the commands). **Next**: a better Blocks screen grid (bead vox-hhg.108); world format phases 2-7 (entities, levels as files, regions on the wire, client cache, structures, owners' restore UI); health and survival worlds; voice, name tags and text chat in worlds; token audience per world; the first-position trust gap.
**Designed, not built**: worlds at 60 x 60 km (`architecture/world-scaling-design`); a world graph with recipes written by a language model (`architecture/world-graph-and-art-design`).

## Backlog, not started: January 6 Capitol world
West Front, platform, scaffolding, barricades, lawn, Reflecting Pool edge, late-afternoon winter light; new models and animations; crowd and police (defensive poses only); no real likenesses. **Open**: what players do there; whether Twitch's and YouTube's rules allow streaming it. Settle both before any modelling. See `convention/hard-constraints`.

## Process
Install beads and run `bd init`; open GitHub issues for user-facing items; keep this bundle current per `convention/work-tracking`.

## 2026-12-16: crossings, shards and 0.8.0
- Built: the warm ring, promoted crossings, a world's resume token (protocol 20) and shards across containers, off by default (`decisions/seamless-crossings-and-shards`, epic `vox-b9h`). World generators steps 1 to 3b are built (`docs/design/world-generators.md`).
- Next: measure crossing and wake timings on vox.fail after 0.8.0 deploys; links across shards through the container's outbound intercept (`vox-b9h.26`), tried on Cloudflare first; turning `VOX_SHARDS` above 1 when one container is not enough.

# Related Concepts
- [Design (proposed): Worlds at 60 km x 60 km](../architecture/world-scaling-design.md): planned scaling work
- [Design (phase 1 built): The World Format](../architecture/world-format-design.md): next world-format phases
- [Hard Constraints Set by the Owner](../convention/hard-constraints.md): rules for the backlog Capitol world
- [Props: Phases and Open Questions](props-phases-and-open-questions.md): The proposed prop pipeline's phases and open questions.
- [Project Audit (2026-11-28): Engineering Practice, Gameplay, Graphics and the Editor](project-audit-2026-11-28.md): The 2026-11-28 audit's ranked recommendations for engineering practice, gameplay, graphics and the editor.
- [Project Audit (2026-12-05): A Week On, the Look, and What vox.pet Needs](project-audit-2026-12-05.md): The 2026-12-05 audit's ranked recommendations.
