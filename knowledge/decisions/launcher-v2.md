---
type: Decision
title: "Launcher v2: one front door for Vox and Vox Avatar, shared settings, one Steam app"
description: "The launcher became the front door for Vox and Vox Avatar: a rail of games, installations without graphics, one Settings page, the avatar from its own signed index, Friends with presence off by default, Steam mode and the SteamOS AppImage; built 2026-12-07 with known gaps."
tags: [decision, launcher, vox-avatar, steam, steamos, settings]
generated: { by: agent/mcp, at: "2026-12-11T21:21:14Z" }
status: stable
---

## Decision (owner, 2026-12-06)

1. **Who uses the launcher:** everyone, Steam players included.
2. **Settings:** shared. One set of settings for everything. An installation (the old profile) keeps only its version (channel), start world, game folder and packs; its graphics move into `settings.toml` once.
3. **Vox Avatar:** the launcher installs and updates it from a signed index of its own, `/dl/avatar/index.json`; the first release is `avatar-v0.1.0`.
4. **Look:** dark, the site gate blue as the one accent, Barlow and Bebas.
5. **One Steam app:** Vox Avatar is a free tool inside the Vox Steam app (Windows and Linux depots; macOS has no avatar build). The separate avatar Steam app is retired.
6. **Presence:** off until the player turns it on.
7. **On Steam** the launcher runs on every platform with a depot; there is no fallback that skips it.
8. **SteamOS outside Steam:** the AppImage installs itself into the home, works in Game Mode as a non-Steam game with a controller and the on-screen keyboard, installs and updates both games and itself.
9. **Testing:** the lead tests locally (read-only-root container without webkit, the Steam Linux Runtime); the owner runs the Deck and beta-branch checks.
10. **Done:** merged to main with green CI; no tag without the owner.

## As built (2026-12-07, PRs #133 #134 #136 #138 #139 #141 #142 #143 #144 #145 #146)

- All of L1 to L6 of docs/design/launcher-v2.md: the rail and pages, installations, one Settings page (Display card included), the avatar as a product (`vox-dist` per-product base path, `avatar.yml` publishes, allow-listed `avatar_settings.txt` editing), the directory taking the device credential on an allow-list, `POST /api/password`, presence and `POST /api/privacy`, Steam mode (`steam.json`, depot layout, `vox-launcher.sh`), controller navigation, the SteamOS AppImage self-install, `tools/dev/appimage_smoke.sh`.
- **Differs from the plan:** Steam ticket sign-in is behind the `steam` feature and not shipped (the browser signs in); sniper has a FreeType too old for webkit2gtk, so the AppImage and the Linux depot bundle one; the `[display]` settings apply to the desktop client only; the game's default packs (#146) are listed first, always on and not removable; the character was edited on vox.fail and only shown in the launcher (changed 2026-12-11, below); no Worlds tab, no per-product news, "What's new" is disabled.
- **Known gaps:** an avatar the launcher starts outside Steam mode does not run the one-time move from an old Block Avatar folder (the launcher sets `VOX_AVATAR_HOME`, and the move runs only on the `VOX_HOME` path); the owner's Deck checks (overlay, Game Mode, on-screen keyboard, SteamOS Mesa, the beta branch) are not done; rich presence cannot be turned on from the launcher (the client's Steam presence needs `VOX_STEAM_PRESENCE=on`, and the launcher does not set it); the avatar started inside the Steam Linux Runtime is a further Deck check; the AppImage runtime may strip `--appimage-extract-and-run`, so only `APPIMAGE_EXTRACT_AND_RUN` is detected; Windows needs WebView2 and it is not a Steam redistributable.

## Character tab (2026-12-11)

The launcher now edits the character: a Character tab on the Vox page, a wizard for a first or new character and one page to change it, saving with `PUT /api/character` under the device credential (already on the allow-list; the directory is unchanged). A switch also sets Vox Avatar's `model=`. A three.js turntable shows the pick wearing its hat, face piece and held thing, placed by the numbers of `data/head_fit.json` and `data/bare_heads.json`; the portrait stands in without WebGL. The page may fetch nothing, so Rust fetches the models, items and tables (`catalogue_file`, `catalogue_portrait`: path-checked, size-capped, kept in memory for the session). The one CSP change is `blob:` in `connect-src`: three.js fetches a GLB's embedded textures through a `blob:` URL it makes, and without it the model draws white (found by running the launcher under Xvfb with WebGL). Wardrobe items live in five folders under `props/` (wardrobe, lead, cast, cats, roasted), not only `props/wardrobe`.

## Where

- docs/design/launcher-v2.md, docs/design/launcher.md, docs/help/launcher.md, deploy/steam/README.md, apps/launcher/src/Character.tsx, apps/launcher/src/preview/, bins/vox-launcher/src/character.rs

# Related Concepts
- [Desktop launcher: Tauri, own workspace, R2 updates under an Ed25519 release key, owns vox://](desktop-launcher.md): builds on the first launcher; the Steam row there is superseded
- [Decision: Vox Avatar and the Game Share One Codebase (Rename, Data Folder, Dedup)](avatar-and-game-shared-code.md): Vox Avatar's Avatar/ folder and its old Block Avatar move; the avatar's separate Steam app is retired here
