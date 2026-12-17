# Troubleshooting

Each entry gives the symptom, the cause, and the fix.

## "Port 7780, 7781 or 7782 is taken" (play-local.sh will not start)

**Cause:** an earlier world server is still running. `tools/dev/play-local.sh` refuses to
start while ports 7780 to 7782 are in use.

**Fix:** stop the old servers, then start again:

```bash
pkill vox-server
```

## The first build takes several minutes

**Cause:** the first `cargo build` compiles Bevy, the game engine. It takes about five minutes.

**Fix:** wait. Later builds are much faster. To check the code without building the game,
run `cargo check --workspace`.

## Linux build fails on missing audio or input headers

**Cause:** the audio and input libraries need their development headers.

**Fix:**

- Debian or Ubuntu: `sudo apt install libasound2-dev libudev-dev`
- Arch: `sudo pacman -S alsa-lib systemd-libs`

## The browser client does not start

**Cause:** the browser client needs WebGPU.

**Fix:** use a current version of Chrome, Edge, Safari or Firefox. These have WebGPU. Then
open the page again.

## My launch code does not work

**Cause:** a launch code lasts a day. An older code is no longer valid.

A code you gave with `--token` or `VOX_TOKEN` is saved in `launch-code.txt`, in the Vox folder
(see [Where is the log?](#where-is-the-log)). The next start uses it when you give no code. An
expired saved code is ignored, and you join as a guest. A code that came in by a `vox://` link is
used for that start only and is not saved.

**Fix:** open the start page again and copy a new code. Then run
`vox-client --token <code>`.

To forget a saved code, close the game and delete `launch-code.txt` from the Vox folder. The next
start then joins as a guest unless you give a code.

## I walked into a portal and I am back where I started

**Cause:** the destination world could not be reached. The client then returns you to the
world you came from.

**Fix:** the destination is probably down or not running. Try again later. Developers can
check the world's port and its `url` in the level file.

## The Linux webcam doesn't show up

**Cause:** one of these:

- v4l2loopback isn't loaded. The info line says `no Linux virtual camera found`.
- It was loaded without `exclusive_caps=1`, so Chrome, Meet and Discord don't list it.
- OBS's virtual camera is writing to the same device. The info line says it is in use.
- You can't open `/dev/videoN`. The info line says `no permission`.

**Fix:** load the module with
`sudo modprobe v4l2loopback exclusive_caps=1 card_label="Vox Stream"` (reload it with
`sudo modprobe -r v4l2loopback` first if it was loaded without that option). Stop OBS's virtual
camera, or point the avatar at another device with `--webcam-device /dev/videoN`. For
permission errors, run `sudo usermod -aG video $USER` and log in again. Then press `W`.

## Nobody hears me

**Cause:** one of these:

- Voice is off. It is off by default.
- You are on the party channel, and the other player is not in your raid party in this world.
  The party rules are read from the directory about every 30 seconds, so a new party can take
  that long to count.
- Push to talk is on and you are not holding B (or D-pad right on a controller).
- You are too far away. On the nearby channel, the default distance is 64 blocks (16 m).
- The other player is muted on your Voice screen, or has muted you (you cannot tell).

**Fix:** press Esc, choose **Voice**, and check these in order: **Enable voice** says **On**;
**Channel** matches who you want to reach; **Talk mode** is what you expect. Then hold V
(or D-pad right) to talk, and walk closer. Check that no **Mute** row says **Muted**.

## I hear an echo

**Cause:** your microphone picks up the sound from your speakers, and sends it back.

**Fix:** use headphones.

## The microphone light stays on

**Cause:** voice is on, so the microphone is open (push to talk only stops it from sending).
Your operating system may show that as a microphone indicator.

**Fix:** turn voice off with **Enable voice** on the Voice screen.

## Where is the log?

The desktop client writes `vox.log` to its Vox folder, as it runs. Each line starts with the time.
The previous run's log is kept as `vox.prev.log` in the same folder. A line with `PANIC` in it
is a crash. The file stops growing at 8 MB, after one line that says `log full`.

The Vox folder is:

- for a Steam install (Windows, Linux or macOS), or the macOS app (`Vox.app`): your own folder,
  `%APPDATA%\Vox` on Windows, `~/Library/Application Support/Vox` on macOS, and
  `$XDG_DATA_HOME/vox` (or `~/.local/share/vox`) on Linux. Steam replaces the game's folder on an
  update, and a Mac app's contents are signed, so neither is used for your files;
- otherwise, the folder that holds `vox-client`, when you can write to it (a portable copy, or
  running from source);
- otherwise, for an installed copy: `%APPDATA%\Vox` on Windows, `~/Library/Application Support/Vox`
  on macOS, and `$XDG_DATA_HOME/vox` (or `~/.local/share/vox`) elsewhere.
- `VOX_HOME`, if it is set, is always used instead.

Your key bindings, voice and emote settings, and your own levels are kept in the same folder as
`vox.log`.

The Windows build has no console window, so this file is the only place its messages go. If a
problem happened and you have started the game again since, the problem is in `vox.prev.log`.
Attach the file to your report. It does not hold your launch code or sign-in token. It does list
the worlds and portals you went through.

## The game is slow or stutters

**Fix:** measure it and send us the numbers. Turn on **Send reports automatically** on the
launcher's Diagnostics page (above Settings): each time the game stops, the launcher sends its
performance record (frame times a second at a time, what happened in the session, your graphics
card and settings) to vox.fail.

To measure one run only, turn on **Capture performance on next launch** on that page. The next
time you start the game from the launcher it records about 30 seconds once the world has settled and
the launcher sends them when the game stops; nothing opens, and the switch turns itself off after that
run. **Sent reports**, on that page, lists what the launcher sent (the `S-` id, the time, the
game version, and whether it got through), so you can quote an id when you add a note to it. The
Deck's Game Mode runs the launcher too, so this works there.

For a closer look, capture a run: set `VOX_PERF_CAPTURE` to the seconds to capture (up to 600;
`1` means 30). It starts once the world has loaded, and also times the graphics card; it keeps the
slowest frames and what the game was doing in each, and goes with the next report. On a Steam
Deck, set the game's launch options in Steam to `VOX_PERF_CAPTURE=60 %command%`. The file is kept
in the Vox folder (see "Where is the log?") until the next capture replaces it.

## Something else is wrong, or you have an idea

**Fix:** press **Report / Suggest** in the bottom right corner of any page (in the game, press
Esc first to free the mouse). Choose **Something's wrong**, **An idea**, **A new avatar** or
**A new prop**, and fill it in. You do not need a GitHub account: it becomes an issue on the
project's GitHub, and you get its link to follow it there. **Show what else is sent** lists the
details that go with it (the page, your browser, the world and where you stand in it, recent
errors). Your name goes with it only if you are signed in and leave **Include my name** ticked. Issues are public, so do not put
passwords or anything private in a report.
