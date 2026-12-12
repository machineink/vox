---
type: Decision
title: "Desktop launcher: Tauri, own workspace, R2 updates under an Ed25519 release key, owns vox://"
description: "A Tauri v2 launcher installs, updates and starts vox-client from a signed, content-addressed index on R2, signs in with PKCE device credentials, keeps profiles and game settings, installs resource packs, owns vox://; built phases 1-7 (2026-12-02); launcher v2 (2026-12-07) added Vox Avatar, Steam mode and shared settings (decisions/launcher-v2)."
tags: [decision, launcher, tauri, updates, release, mods, vox-client]
generated: { by: agent/mcp, at: "2026-12-11T03:43:19Z" }
status: stable
---

## Decision (owner, 2026-12-01)

- **Separate Cargo workspace** for `bins/vox-launcher` (Tauri v2); the root excludes it. Engine-free `crates/vox-dist` (index, manifests, object store, install, pack.json checks, CLI) stays in the main workspace.
- **Update trust:** an Ed25519 release key signs `/dl/index.json`; public key built into the launcher (`VOX_RELEASE_PUBKEY` at build time); the launcher keeps a floor on `generated` against replayed indexes; channels never move backwards without `--allow-older-channel` (ADR 0007).
- **Hosting:** R2 behind the edge Worker under `/dl/` (index, per-platform manifests, objects by SHA-256; `launcher/` for Tauri's updater).
- **Steam:** the Steam build did not use the launcher. Launcher v2 reversed this: the launcher is the Steam launch entry, in Steam mode (see decisions/launcher-v2).
- **vox://** belongs to the launcher; sign-in uses a loopback listener plus PKCE, and `vox://login/cb` only with the pending state; codes reach the client in `VOX_TOKEN` with `VOX_TOKEN_NOSAVE=1`. The site's open-in-app button is gone.

## As built (2026-12-02)

- Phases 1-7 of docs/design/launcher.md: downloads and publishing (`tools/release/dl_publish.py`, `steam.yml` downloads job), shell and self-update, install/start/logs, sign-in (directory `/api/launcher/*`, site `/launcher`, keychain), packaging (`launcher.yml` on `launcher-v*` tags), resource packs (`vox-client --pack`), content packs (see decisions/content-packs), settings (`crates/vox-settings`, `--data-dir`, the launcher's Settings tab).
- Needs real keys before a release: `VOX_RELEASE_KEY`/`VOX_RELEASE_PUBKEY`, the Tauri updater key pair, R2 tokens; the workflows have not run on real tags.

## Self-update (launcher 0.2.1)

- The page checks for a launcher update quietly on opening (not in Steam mode, not without an updater key) and offers it at the top of every page; failures are only logged.
- `install_update` downloads with `launcher-update-progress` events (once per percent, or per MiB with no size), then installs. It refuses while the game or Vox Avatar runs, and holds the install lock from the download's end to the restart, so neither can start in between: the restart ends the launcher and the new one would not know a game is running.

## Offline start of a version never started (owner approved, 2026-12-10)

- Before, only the version a channel last started could start without the index, so a player who installed and then lost the network could not play (the 2026-12-10 usability review, B1).
- Now a channel may also start the version last installed for it: `manifests/installed-<channel>.txt`, written at install for every channel the signed index points at that version, and whenever `versions_state` reads an index that names an installed version as the channel's (so an install by an older launcher gains the record the next time the launcher is opened online). The version played last is still tried first.
- The checks are unchanged: only a network failure allows it (never a refused signature, an older index or a 404), the version must still be installed, and its kept manifest must match the pin saved from the signed index at install (`dl::load_offline`). Tidying keeps each channel's last installed version as it keeps the last started one.
- A start that is refused because the channel's version is not installed ("install the update first") or does not speak the worlds' protocol ("does not match the worlds yet") is known to the page (`dl::UPDATE_FIRST`, `dl::NOT_READY`, `startRefusal` in api.ts): it checks the channel again, so the button says Update or Not ready, with no error.

## Where

- docs/design/launcher.md, docs/design/launcher-v2.md, docs/decisions/0007-launcher-updates-and-links.md, docs/help/launcher.md

# Related Concepts
- [Signed release downloads](signed-release-downloads.md): cosign signing kept beside the release key
- [Content packs](content-packs.md): world-required packs
- [vox-client and the web](../architecture/vox-client-and-web.md): the client the launcher starts
