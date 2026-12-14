# Vox Launcher: the page

The launcher's window is a Tauri app (`bins/vox-launcher`, its own Cargo workspace). This folder
is the page it shows: Bun, React 19 and Mantine 9, with the site's colours.

```bash
bun install                # at the repository root
cd apps/launcher
bun run build              # writes dist/, which the Tauri app loads
bun run typecheck
bun test
```

Build the page before the Rust app: `generate_context!` reads `dist/`.

```bash
cd bins/vox-launcher
cargo test
```

The page calls only the commands in `bins/vox-launcher/src/lib.rs` (`src/api.ts`):

- `launcher_info`, `check_update`, `install_update`: the launcher's own version and updates.
- `versions_state`, `install_channel`, `start_game`, `game_log_tail`: the game (`src/Play.tsx`).
- `list_profiles`, `save_profile`, `delete_profile`, `select_profile`: profiles, which decide the
  channel and the flags the game starts with (`src/Profiles.tsx`; the picker is in `src/Play.tsx`).
- `get_game_settings`, `save_game_settings`: the settings files the game keeps in a profile's game folder
  (or the player's folder), through the `vox-settings` crate (`src/Settings.tsx`): graphics in
  `settings.toml`, key and button bindings in `controls.json`, `voice.json`. A save is checked in
  Rust and refused while the game runs.
- `list_packs`, `add_pack`, `remove_pack`: resource packs (`src/Packs.tsx`). `add_pack` opens the
  file dialog from Rust, so the page needs no dialog permission.
- `release_notes`, `open_release_page`: the Patch notes tab (`src/PatchNotes.tsx`, read by `src/notes.ts`).
  Rust reads `docs/releases/<version>.md` at the release's tag (or the GitHub release's text) from
  GitHub, and keeps the last notes in `release-notes.json` for an offline start.
- `account_state`, `sign_in`, `cancel_sign_in`, `sign_out`: the account (`src/Account.tsx`). Sign-in
  opens the system browser; the credential is kept in the system keychain by Rust and never
  reaches the page.

It listens to four events from Rust: `install-progress`, `game-line`, `game-exit` and
`signed-out`. It makes no network requests of its own; the updater, the sign-in, the release notes and every
download run in Rust. The page has no plugin permissions: the browser opener, the file dialog, the `vox://` deep
link and the single-instance plugin are used from Rust only.

## Trying the Play panel against a local server

A release build trusts the key it was built with (`VOX_RELEASE_PUBKEY` at build time, 64 hex
digits) and downloads only from `https://vox.fail`. Without a key, the Play panel says "this
build has no release key". A debug build (`cargo run` or `cargo tauri dev`) also reads
`VOX_RELEASE_PUBKEY` and `VOX_DL_BASE` (for example `http://127.0.0.1:8000`) from the
environment. Over http only `127.0.0.1` and `localhost` are accepted. A release build ignores both.

## Trying the sign-in against a local directory

A debug build also reads `VOX_DL_BASE` for the sign-in, so the same setting that points the Play
panel at a local server points the sign-in at a local directory (for example
`http://127.0.0.1:7700`). The browser still opens that address's `/launcher` page. On Linux a debug
build registers the `vox://` scheme for itself when it starts. The credential needs a keychain
service: on Linux, the Secret Service (GNOME Keyring or KWallet) on the session bus.
