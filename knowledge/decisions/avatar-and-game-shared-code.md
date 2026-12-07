---
type: Decision
title: "Decision: Vox Avatar and the Game Share One Codebase (Rename, Data Folder, Dedup)"
description: "Block Avatar became Vox Avatar (crate vox_avatar), keeps its files in the shared Vox folder under Avatar/, and shares voice, rendering, wardrobe, clips, logging and bevel code with the game through vox-world, vox-core, vox-voice and vox-art."
tags: [decision, vox-avatar, architecture, dedup, rename]
generated: { by: agent/vox-writer, at: "2026-12-07T19:08:54Z" }
status: stable
---

# Decision

Epic `vox-9xt` (2026-12), one pull request from `refactor/vox-avatar`. The design is in `docs/design/avatar-and-game-shared-code.md`, and that document holds the analysis and the bead list S1 to S22.

## Rename
- The crate `block_avatar` is now `vox_avatar`, in `bins/vox-avatar/`. The installer is `bins/vox-avatar/installer/vox-avatar.nsi`.
- The installer writes `Software\Vox Avatar` and `Uninstall\VoxAvatar`. It falls back to the old key's install folder and removes the old keys.
- The environment variables are now `VOX_AVATAR_*`. The old `BLOCK_AVATAR_*` names are still read (`vox_world::files::env_var_renamed`).
- Release tags keep the `avatar-v*` prefix. The avatar's separate Steam app was retired later: it is a tool inside the Vox Steam app (decisions/launcher-v2).

## Data folder
- The avatar's files live in `<Vox>/Avatar`: `%APPDATA%\Vox\Avatar` on Windows and the matching folders elsewhere (`vox_world::appdir`). Its logs and settings therefore never collide with the game's.
- On first start the app moves the old folder in (`%APPDATA%\Block Avatar`, or `~/.local/share/block-avatar`). If the move fails, it copies, and as a last resort it reads the old folder in place.
- A portable or source copy keeps its files in the program folder.

## What is shared now
- `vox_core::noise`: the weather's value noise and the sky's.
- `vox_art::Rng`: the avatar's particles and bevel, and the intro.
- `blocks::insert_part`: chunks, far rings, fire, portals and the avatar's sets.
- `vox_world::wardrobe`: placement and the head-fit loaders.
- `vox_world::clips`: the animation-graph builder.
- `vox_voice::uplink`, `vox_world::voice::cpal_io` and `Playback`: the avatar's mic and show voices.
- `appdir::Sink`: one log sink, which strips control characters and caps the log's size.
- `vox_settings::write_atomic`: settings and hotkey files are written atomically.
- `files::find_root`, `client::ws_scheme` and `detail::auto_level`. The game gains `--quality auto`.
- `vox_world::bevel`: the bevel pass. The game can draw it with `--bevel on`.

## Deferred
- **S20b** (bevelled characters on by default on desktop) did not start: the measured run showed about +3 ms mean per frame with 21 characters on a laptop iGPU, against a 0.3 ms gate. Bevels stay opt-in. Retry on a discrete GPU, or after a cheaper mesh.
- **S21** (world voice chat in the avatar) is left out for privacy.

## Checks
- The avatar visual suite runs against this machine's renders of main, because the committed references depend on the renderer.
- The Windows-only audio paths were compile-checked with `--cfg winchk`. The manual Windows check is the owner's (section 7 of the design).

# Related Concepts
- [Rendering, Cameras and Outputs (Avatar App)](../architecture/rendering-and-output.md): where the bevel pass now lives
- [Avatar Control Surfaces](../architecture/control-surfaces.md): the user folder and the settings file
