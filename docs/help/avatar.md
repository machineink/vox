# Vox Avatar

Vox Avatar is a desktop app that makes your block-style character move with your voice.
It is built for streaming through OBS. It lip-syncs to your microphone, reacts to how loud you
are and plays gestures and emotes.

It uses the same characters and blocks as Vox. For the full manual, including its keys and its
chat and viewer features, see:

[Vox Avatar manual](../avatar/manual.md)

It is released as **vox-avatar**, for Windows (an installer or a zip) and Linux, on the
project's GitHub releases tagged `avatar-v…`. To check a download is genuine, see
[Checking a download](verify-downloads.md).

## Upgrading from Block Avatar

The app was renamed from Block Avatar to Vox Avatar. The installer upgrades an older install in
place. The first time Vox Avatar starts, your files move to the `Avatar` folder inside the Vox
folder:

- Windows: `%APPDATA%\Vox\Avatar`
- macOS: `~/Library/Application Support/Vox/Avatar`
- Linux: `$XDG_DATA_HOME/vox/Avatar`, or `~/.local/share/vox/Avatar`

This move does not run when the [launcher](launcher.md) starts Vox Avatar outside Steam. Then it starts
from default settings.

A portable copy keeps them next to the program. The old name's `BLOCK_AVATAR_*` variables still work; the
new ones start with `VOX_AVATAR_`.
