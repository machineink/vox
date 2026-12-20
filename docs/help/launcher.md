# The Vox launcher

The Vox launcher installs and updates Vox and Vox Stream, signs you in, keeps your settings in one
place, and starts both. If you get Vox through Steam, Steam starts the launcher for you: Steam
installs and updates the launcher and both games, and the launcher only starts them
([Steam](#on-steam)).

## What is in it

- **The rail on the left** lists the games, **Vox** and **Vox Stream**, then **Friends** and
  **Settings**. Your account is at the bottom: **Sign in**, or your name and **Sign out**.
- **Each game has a page** with a big button at the bottom: **Play** on the Vox page, **Launch** on the Vox Stream page.
- **Settings** is one page for everything: [Settings](#settings).

## Getting it

Download it from the start page, under **Get the Vox launcher**: the button for your own system
comes first. The buttons always fetch the newest launcher (`https://vox.fail/download/windows`,
`/download/macos`, `/download/linux`, and `/download/linux-deb` for the `.deb`). The same files are
on Vox's [GitHub releases](https://github.com/machineink/vox/releases), as
`vox-launcher-<version>-<platform>` files: a `setup.exe` for Windows, a `.dmg` for macOS, and an
AppImage and a `.deb` for Linux.

Check the file as [Checking a download](verify-downloads.md) describes (its `cosign` command
covers the launcher's `vox-launcher-<version>-SHA256SUMS.txt` too), or with the `gh` command and
the file's name:

```bash
gh attestation verify vox-launcher-v0.2.0-windows-x64-setup.exe -R machineink/vox
```

The Windows installer is not signed with a Windows certificate yet, so SmartScreen may warn. See
[Windows warnings](verify-downloads.md#windows-warnings).

The launcher updates itself. It looks for a new version each time it opens and, when there is one,
shows it at the top of the page with an **Install** button; **Check for launcher updates** (in
Settings, Updates & storage) looks again. **Install** with its number downloads it, showing how far
it has got, installs it and restarts the launcher. Close the game and Vox Stream first: the update
waits until neither is running. The Windows installer, the Mac app and the AppImage are
updated this way. A `.deb` has no update file, so install a newer `.deb` from the releases page.

## Signing in

1. Press **Sign in** at the bottom of the rail. Your browser opens the Vox sign-in page. Sign in there as you usually do
   ([Accounts](accounts.md)).
2. The page asks whether to sign the launcher in on your computer, as your name. Press **Allow**.
   Only allow it if you just started signing in from the launcher on your own computer. Nothing
   is sent until you press Allow.
3. The launcher shows your name. While it waits, it reads **Signing in…**; press **Cancel** to
   stop. The wait ends after five minutes.

**Signing in with your phone.** Where no browser can open on the launcher's screen (SteamOS's Game
Mode, a TV), press **Sign in with a phone** instead. The launcher shows a code such as `BCDF-GHJK` and a
QR code. Scan it with your phone's camera, or open `vox.fail/pair` and type the code. Sign in there if
you aren't already, check the device's name, and press **Allow**. The launcher signs itself in a few
seconds later. Only allow a code that is on your own screen right now: if someone sent you a code or a
link, press **Refuse**. A code lasts ten minutes.

The launcher keeps the sign-in in your system's keychain. On Linux without a running keychain (such as
SteamOS's Game Mode) it keeps it in a file only you can read instead
([On SteamOS](#on-steamos-and-the-steam-deck-without-steams-copy)). Press **Sign out** to
remove it from this computer. To remove a launcher from your account, open **Your launchers** on
the home page and press **Remove**.

Without a sign-in the game starts as a guest, so you can join guest worlds only. Any `vox://`
link other than the sign-in's only brings the launcher's window forward.

## Play and channels

On the **Vox** page the bar at the bottom has an **Installation** picker, a **Detail** picker and the main
button. **Detail** is how much the game draws: **Low**, **Medium**, **High** or **Ultra**, or empty to
let the game pick for your computer. The button says what it will do:

- **Install** or **Update** downloads the version on your installation's channel. While it downloads,
  the page shows how far it is: the percentage and the megabytes done.
- **Play** starts the game. **Playing** shows while it runs.
- If vox.fail can't be reached, Play stays on and says so before you press it. It starts the
  version you played last on that channel, or the one you installed for it and have not played yet,
  as long as it is still installed and the record the launcher kept for it is unchanged. The panel
  then says "Offline: starting <id>, the version installed here." Nothing else starts offline. A
  version installed by launcher 0.2.1 or older needs the launcher opened once while vox.fail can be
  reached first.
- **Not ready** means the channel's version does not match the worlds yet, so it won't start.
- **Not available** means the channel has no version, or the launcher could not check. The reason is
  above the bar, with **Retry**. The launcher also checks again when you come back to its window.

Each installation has a channel, **stable** or **beta**. Beta gets every release. Stable gets only
full releases, not pre-releases, whose version names have a dash, such as `v0.4.0-rc1`.

The panel keeps the game's last 500 lines of output. After the game stops with an error it shows the end
of the game's log, and **Show vox.log** reads it again.

## Installations

An installation is one set of choices for starting Vox: a name, a channel, a world and some packs. Pick
it beside Play and edit it on the Vox page, under **Installations**. **New** adds one, **Save** keeps
your changes, and **Delete** removes it, after asking. The last one cannot be deleted.

- **Name:** the name in the picker.
- **Channel:** stable or beta.
- **World:** the `ws://` or `wss://` address to join. Empty uses the game's own default. When you are
  signed in, the game sends your launch code to this world, so use only worlds you trust.
- **Game folder:** where the game keeps its files, as an absolute path. Empty uses your own Vox
  folder. An installation with its own game folder has its own settings files too.
- **Resource packs:** tick the packs this installation uses, and use ↑ and ↓ to set their order. The
  game reads the last pack first, so a later pack wins where two replace the same file.

Graphics, controls and voice are not part of an installation. They are shared: change them once, in
Settings. If an older launcher gave an installation its own graphics, the launcher copied them into the
shared settings the first time it started, wherever the settings had no value. When a folder already
had other graphics, the Vox page says once that those installations now share them.

## Vox Stream

The **Vox Stream** page installs, updates and starts [Vox Stream](stream.md), the app that moves a block
character with your voice for streaming. Its button is **Launch**, and it installs and updates as Vox's
Play button does. Vox Stream has a Windows and a Linux build; on a Mac the page says there is no build.
The avatar always follows the stable channel; there is no channel picker for it, and Vox's channel does
not change it. The page lists what is set in the avatar before you launch: the
microphone and its calibrated vowels, the picture (background and framing), your Twitch channel and the
webcam output. Its settings are in
[Settings](#settings), under Stream & OBS.

## Settings

Press **Settings** in the rail. The sections are:

- **Vox:** **Graphics & detail** (the detail preset, view distance, water, haze, the studio intro, a
  **Display** card with window mode, frame limit and brightness, and the far-field settings),
  **Controls**, **Voice & audio** and **Collections**. **Haze** is off by default: the air over the planet
  is clear and only the far edge of the view fades. Turn it on for the older, hazier look (launcher
  0.2.0 and later). The display settings apply to the desktop game only, not to the browser.
  Save and Revert are shared by these sections. They are refused while the game runs, because the game
  writes the same files.
- **Vox Stream:** **Stream & OBS**: picture, microphone, behaviour and chat. It is refused while the
  avatar runs; use the avatar's control page then. Lines the launcher does not edit, secret keys
  included, are kept and never shown.
- **You:** **Account**: your character, the devices you are signed in on, and a **Privacy** switch.
  Changing your name or password, signing other devices out, and linking Steam or Discord open
  vox.fail in your browser.
- **Diagnostics** (in the rail, above Settings): the game's crashes and what to do about them, **Send a report now**, the reports sent so far with their `S-` ids, **Send reports automatically**, and **Capture performance on next launch**. Reports go with your account when you are signed in; nothing opens in a browser.
- **Launcher:** **Updates & storage**: check for launcher updates, and see the launcher's data folder.

## Character and collections

**Character** (in the rail) is the same page as vox.fail's: **Who**, **Wardrobe** and **Inventory**
tabs (see [Accounts and your character](accounts.md)). In the launcher it also offers what your
collections add: things to wear, characters and emotes.

A collection adds things to wear, characters and emotes, and can also change tiles, sounds and fonts.
On the Vox page's **Installations** tab, below the installation, **Collections** lists those you have
and those the directory has approved. **Install** adds one and turns it on for the installation; the
installation's own list turns each on or off, in order. Then open **Character**, pick what to wear, and
save.

Players who have the same collection see your things. Everyone else sees your usual look, and players
on the web see the built-in things only. Emotes from a collection are seen by everyone, because
they travel as movement.

## Resource packs

Under **Collections** (Vox · Installations, or Settings), **Add tiles, sounds or fonts from a file** opens a file dialog for a `.zip` of at
most 16 MiB. The launcher checks the pack before it unpacks it, and refuses anything else. A resource
pack can replace block tiles, ambience sounds and fonts. It cannot contain shaders.

The packs that come with the game are shown first. They are always on and cannot be removed.

**Remove** deletes a pack and takes it out of every installation. Close the game first. A pack that
may not work with the current version is still shown, with a note, and is not blocked. The game
leaves such a pack out and writes a note to `vox.log`.

## Friends

**Friends** has three tabs: **Friends**, **Requests** and **Crews**. You see each friend, which world
they are in, and a **Join** button. **Join** makes that world your installation's start world and opens
the Vox page; press **Play** to go.

Friends see which world you are in only if you turn on **Friends see which world you are in** under
Settings · Account. It is **off** until you do. A world's name comes from the worlds' own reports, so a
friend who is in the launcher or in Vox Stream shows as not in a world, and one in a dungeon shows as in a
dungeon with no Join.

## Controller and on-screen keyboard

The launcher works with a controller. The d-pad or the left stick moves between buttons, **A** presses,
**B** goes back, **LB** and **RB** switch tabs, **Start** opens Settings, and **Y** opens the launcher's
own on-screen keyboard for a text field. **A** on a text field also opens the launcher's keyboard. When
Steam started the launcher, **A** on a text field asks Steam for its keyboard first, and the launcher's
own keyboard opens if Steam's can't.

This has not been checked on a Steam Deck yet: Game Mode, Steam's keyboard and the launcher's own
keyboard there are still to be tried.

## On Steam

When Steam starts the launcher it is in **Steam mode**:

- Steam installs and updates the games and the launcher. The launcher downloads no game version and does
  not update itself, so there are no channel, Install or Update buttons: Play starts the game from the
  files Steam keeps, and says Steam keeps it up to date.
- Packs are added from a file, as outside Steam.
- Vox Stream is part of the Steam app on Windows and Linux. There is no avatar build for a Mac.
- You sign in through your browser, as above.

## On SteamOS and the Steam Deck, without Steam's copy

The Linux **AppImage** (`vox-launcher-<version>-linux-x64.AppImage`) runs on SteamOS in Desktop Mode
without installing system packages.

1. In Desktop Mode, download the AppImage. A downloaded file is not allowed to run until you say so:
   in Dolphin, right-click it, **Properties**, **Permissions**, and tick **Is executable** (or run
   `chmod +x vox-launcher-*.AppImage` in Konsole). No other app is needed.
2. Open it. If it does not start because your system cannot mount it, run it with
   `--appimage-extract-and-run`.
3. Open **Settings**, **Updates & storage**, and press **Install on this computer**. It copies itself to
   `~/Applications/vox-launcher.AppImage` and adds a menu entry and the `vox://` links, all inside your
   home folder. **Remove from this computer** takes them away again.
4. To use it in Game Mode, add it to Steam: in Steam, **Add a Non-Steam Game**, and choose the installed
   file.
5. Sign in, in either mode. In Game Mode, **Sign in with a phone** needs no browser on the Deck
   ([Signing in](#signing-in)).

**Library art.** Once the launcher is a non-Steam game, start it once: it adds Vox's capsule, wide
capsule, hero, logo and icon to Steam's grid folder (`userdata/<you>/config/grid`) for that shortcut.
Steam shows them after it restarts (in Game Mode, **Power**, **Restart Steam**). It fills only empty
slots, so art you chose yourself, from SteamGridDB or Decky, stays; **Remove from this computer**
takes out only the images that are still the launcher's own.

In Game Mode you drive it with the controller (above). It installs and updates Vox and Vox Stream from
vox.fail, and updates itself.

**Where the sign-in is kept on SteamOS.** Desktop Mode has KDE's wallet as the system keychain; Game
Mode has none running. When the keychain cannot be reached, the launcher keeps the sign-in in a file
only your user can read, `device-credential` in the launcher's folder, as Steam keeps its own. A
later sign-in that reaches the keychain removes the file. **Sign out** removes it too.

**Firefox.** Firefox asks before a website talks to programs on your own computer. After you press
**Allow**, the sign-in page hands its code to the launcher on `127.0.0.1`; if Firefox shows a
permission prompt for vox.fail, allow it. If the launcher still waits, send `launcher.log` with
**Report / Suggest** and sign in with another browser meanwhile.

## Where its files are

- **The launcher's folder** (its app data folder, named for the identifier `fail.vox.launcher`):
  `profiles.json`, `launcher.log`, the installed versions and the packs.
- **The game's folder:** the installation's **Game folder**, or your own Vox folder when it is empty.
  It holds `vox.log`, your key bindings and `settings.toml`. [Troubleshooting](troubleshooting.md#where-is-the-log)
  says where your Vox folder is on each system.
- **Vox Stream's folder:** where its settings file, `stream_settings.txt`, is. [Vox Stream](stream.md)
  says where.

## When something breaks

1. Find `launcher.log` in the launcher's folder, and `vox.log` in the game's folder. After the game
   stops with an error, the Play panel shows the end of `vox.log`: **Copy log** copies what is shown,
   **Open Diagnostics** goes to the page that sends a report from the launcher, and **Show vox.log** reads the
   log again.
2. Send `launcher.log` and `vox.log` with **Report / Suggest**, in the bottom right corner of any
   page. If the problem happened before you started the game again, send `vox.prev.log` too.
