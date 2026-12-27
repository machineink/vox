# Getting started

You can play Vox in the browser or on the desktop.

## In the browser

1. Open `https://vox.fail/`. The browser needs WebGPU (current Chrome, Edge, Safari and Firefox
   have it).
2. Sign in with Steam or Discord (when the site offers them), or make a **New account** with a name and a password.
3. Pick who you are (Blue first; some, like Peanut, come in several outfits: click one, then pick its outfit) and what you wear: a hat, something on your
   face, something in your hand. You see it on a turntable.
4. Click **Save character**, then **Play**.

## On the desktop

1. On the start page, under **Get the Vox launcher**, download the launcher for your system: an
   installer for Windows, a disk image for macOS, or an AppImage (or `.deb`) for Linux. The button
   for your own system comes first. To check the file is genuine, see
   [Checking a download](verify-downloads.md).
2. Install and open the launcher. It installs the game and keeps it up to date.
3. Press **Sign in**. The launcher opens this site in your browser; press **Allow** to let it in.
4. Pick a profile and press **Play**.

More in [The Vox launcher](launcher.md).

## Running from source

Developers can run the worlds and the game on their own machine with `tools/dev/play-local.sh`. See the
[development guide](../development.md).

A client started by hand can join with a launch code from the start page instead:

```bash
vox-client --token <code>
```

The code lasts a day. To join another server, add `--world ws://host:7780/ws`.

## Next

- [Controls](controls.md): how to move, build and use the menus.
- [Troubleshooting](troubleshooting.md): when something does not work.
