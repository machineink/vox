# The Vox launcher

The Vox launcher installs and updates Vox and Vox Avatar, signs you in, keeps your settings, and
starts them. If you get Vox through Steam, Steam starts the launcher for you: Steam installs and
updates the launcher and both games, and the launcher only starts them (its Steam mode).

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
gh attestation verify vox-launcher-v0.1.0-windows-x64-setup.exe -R machineink/vox
```

The Windows installer is not signed with a Windows certificate yet, so SmartScreen may warn. See
[Windows warnings](verify-downloads.md#windows-warnings).

The launcher updates itself. **Check for launcher updates** looks for a new version, and
**Install** with its number installs it. The Windows installer, the Mac app and the AppImage are
updated this way. A `.deb` has no update file, so install a newer `.deb` from the releases page.

## Signing in

1. Press **Sign in**. Your browser opens the Vox sign-in page. Sign in there as you usually do
   ([Accounts](accounts.md)).
2. The page asks whether to sign the launcher in on your computer, as your name. Press **Allow**.
   Only allow it if you just started signing in from the launcher on your own computer. Nothing
   is sent until you press Allow.
3. The launcher shows your name. While it waits, it reads **Signing in…**; press **Cancel** to
   stop. The wait ends after five minutes.

The launcher keeps the sign-in in your system's keychain, not in its files. Press **Sign out** to
remove it from this computer. To remove a launcher from your account, open **Your launchers** on
the home page and press **Remove**.

Without a sign-in the game starts as a guest, so you can join guest worlds only. Any `vox://`
link other than the sign-in's only brings the launcher's window forward.

## Play and channels

The main button in the Play panel says what it will do:

- **Install** or **Update** downloads the version on your profile's channel.
- **Play** starts the game. **Playing** shows while it runs.
- If vox.fail can't be reached, Play stays on and says so before you press it. It starts the
  version you played last on that channel, as long as it is still installed and the record the
  launcher kept for it is unchanged. The panel then says "Offline: starting <id>, the version you
  played last." Nothing else starts offline. A version installed before this was added needs one
  Play while vox.fail can be reached first.
- **Not ready** means the channel's version does not match the worlds yet, so it won't start.
- **Not available** means the channel has no version.

Each profile has a channel, **stable** or **beta**. Beta gets every release. Stable gets only
full releases, not pre-releases, whose version names have a dash, such as `v0.4.0-rc1`.

The panel keeps the game's last 500 lines of output. **Show vox.log** shows the end of the game's
log.

## Profiles

A profile is one set of options for Play. Pick it beside Play, and edit it under **Profiles**.
**New** adds one, **Save** keeps your changes, and **Delete** removes it. The last profile cannot
be deleted.

- **Name:** the name in the profile picker.
- **Channel:** stable or beta.
- **World:** the `ws://` or `wss://` address to join. Empty uses the game's own default.
- **Detail:** `desktop`, `browser` or `mobile`, which set how much the game draws and keeps.
  Automatic leaves the choice to the game.
- **Far settings:** each row overrides one of the far-field numbers the game takes (`--far-<key>`).
  The value is digits and dots.
- **Play the intro:** switch it off to start the game with `--no-intro`.
- **Game folder:** where the game keeps its files, as an absolute path. Empty uses your own Vox
  folder.
- **Resource packs:** tick the packs this profile uses, and use ↑ and ↓ to set their order. The
  game reads the last pack first, so a later pack wins where two replace the same file.

## Resource packs

On the **Packs** tab, **Add a pack** opens a file dialog for a `.zip` of at most 16 MiB. The
launcher checks the pack before it unpacks it, and refuses anything else. A resource pack can
replace block tiles, ambience sounds and fonts. It cannot contain shaders.

**Remove** deletes a pack and takes it out of every profile. Close the game first. A pack that
may not work with the current version is still shown, with a note, and is not blocked. The game
leaves such a pack out and writes a note to `vox.log`.

## Where its files are

- **The launcher's folder** (its app data folder, named for the identifier `fail.vox.launcher`):
  `profiles.json`, `launcher.log`, the installed versions and the packs.
- **The game's folder:** the profile's **Game folder**, or your own Vox folder when it is empty.
  It holds `vox.log`, your key bindings and settings. [Troubleshooting](troubleshooting.md#where-is-the-log)
  says where your Vox folder is on each system.

## When something breaks

1. Find `launcher.log` in the launcher's folder, and `vox.log` in the game's folder. **Show vox.log**
   in the Play panel shows the end of `vox.log`. After the game stops with an error, **Copy log**
   copies what is shown, and **Report this** opens the Report form on vox.fail in your browser.
2. Send `launcher.log` and `vox.log` with **Report / Suggest**, in the bottom right corner of any
   page. If the problem happened before you started the game again, send `vox.prev.log` too.
