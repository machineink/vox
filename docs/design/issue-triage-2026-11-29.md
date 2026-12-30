# Open GitHub issues: triage, 2026-11-29

Basis: `knowledge/measurements/audit-2026-11-28.md`, `risks-and-open-issues`, `verification-gaps`,
`roadmap`, the design docs and the beads. Every issue has a bead carrying its `gh-<n>`.

| # | Issue | Bead | Reproduction | Plan |
| --- | --- | --- | --- | --- |
| 58 | Water swell flat at the far-ring handover | `vox-6iq.3.11` | **Reproduced** (real GPU, `--far-view_m 32`: a full-width edge, `/tmp/shots/seam_fv32_*.png`); at 128 m lost in haze. Cause: `water.wesl` lifts only vertices where `at_surface(y)` holds; ring pool tops (size 2^level, sunk 0.1 m a level) never satisfy it, so ring water never heaves while its fragment shading still does | Flag water tops in the vertex and give ring water the swell, or fade the swell to the handover; before/after pictures |
| 57 | Editor form stale after own drag | `vox-6iq.4.9` | Read from code (`PortalInspector.tsx` loads once) | Form follows the entity when clean; says "changed underneath" and offers reload when dirty; bun test |
| 56 | Editor header "0 here", never offline | `vox-6iq.4.8` | **Confirmed**: nothing emits `Event::Here`; no link-state event | Emit presence and link state from the client bridge; site shows them |
| 55 | Build undo lost on reconnect; overlapping builds | `vox-6iq.4.7` | Read from code | Record cells that already held the block; keep undo across reconnect (per account); server test |
| 54 | Portal Make retried after reconnect charged twice | `vox-6iq.4.4` | Read from code and its own comment | Idempotency key from a client-kept id, not the connection; server test |
| 53 | Redo of a paid portal charges twice | `vox-6iq.4.3` | **Not reproducible as written** (test `editor_portal_redo_after_undo_is_charged_once_net`): the redo keeps the portal's key, so `judge` refuses it `NotYours` before any charge; net charge is one. Residual: undo of a paid portal refunds its Authority only if it was placed in the last minute, and undoing a Remove buys the portal again; the page asks first for both | Close #53 with the test; open a follow-up on the redo UX (refund or re-create without the key) |
| 52 | Undo wedges on a permanently refused step | `vox-6iq.4.2` | Read from code (`undo.rs` `refused`) | Keep a step only for refusals that can pass later; drop and say why; test |
| 51 | Basic portal limits disagree (world, directory, page) | `vox-6iq.4.1` | **Confirmed** by reading all three | One set in metres in `vox-core`, used by the three; drift test |
| 50 | Authority farmed by place/break and idling | `vox-6iq.2.1` | Read from code | Net new blocks only; presence paid after movement; opus review of the rule |
| 42 | Separate tags for Vox and Vox Avatar (formerly Block Avatar) | `vox-1e4` | n/a | `windows.yml` on `avatar-v*`; roadmap and deploy docs |
| 41 | Visual tests fail on main | `vox-alv` | **Already fixed**: references refreshed in `f9436ac`; `visual` has passed on main since | Verify, comment and close |
| 40 | Windows client writes no logs | `vox-pek` | **Confirmed**: `vox-client` never calls `files::set_logger` | Log file in the player's folder; troubleshooting page; unit test |
| 39 | Steam depots ship only client assets | `vox-7xd` | n/a | List what the client loads, stage it, keep the list beside the workflow |
| 38 | macOS build for Steam | `vox-ef5` | n/a | Installer and reusable workflow exist (`vox-u0m.3/.6`); add depot and launch option; signing needs Apple credentials |
| 37 | Steam Deck | `vox-aia` | n/a | HUD at 1280x800 and controller reachability checked here; keyboard needs #36's SDK; review is the owner's |
| 36 | Steam ticket sign-in | `vox-ci0` | n/a | Directory endpoint with a fakeable verifier and tests; client side behind a feature; publisher key is the owner's |
| 35 | Steamworks setup and first upload | `vox-kkz` | n/a | Mostly the owner's accounts and secrets; pin `SNIPER_SDK`, check the dry-run script |
| 13 | World editor in the browser | `vox-pjs` | n/a | Audit against `/edit` and the bridge (epics `vox-tol`, `vox-6iq.4`); slices and follow-ups |

Also fixed with #42/#39: `vox-4un` (release assets refused on an immutable release).
