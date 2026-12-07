//! Steam mode: the launcher as Steam's launch entry (docs/design/launcher-v2.md, "Steam").
//!
//! A `steam.json` beside the launcher's program turns Steam mode on. Steam mode starts the game from
//! the depot's `game/` folder and Vox Avatar from `avatar/`, downloads no game or avatar version,
//! offers no channel, and does not update the launcher: Steam does those. It writes nothing into
//! the launcher's folder; its data folder is the usual one. Signing in asks the Steam client for a
//! Web API ticket when the `steam` feature is built, and otherwise uses the browser as usual.
//!
//! A `steam.json` that is there but cannot be read is an error, not a fallback: the launcher then
//! starts nothing. Falling back to a download would break Steam's rule that required content comes
//! through Steam, and starting the game without the launcher is not allowed (decision 7).

use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
#[cfg(feature = "steam")]
use std::sync::{Mutex, TryLockError};

use serde::Deserialize;

use crate::account::{Api, Keychain};
use crate::dl::{VersionInfo, VersionsState};

/// The file beside the launcher's program that turns Steam mode on.
pub const FILE: &str = "steam.json";

/// The message for a page action that would download or install a game or avatar version.
pub const STEAM_FILES: &str = "Steam keeps the game's files up to date in Steam mode: update it in Steam";

/// The message for an update of the launcher itself, which Steam makes in Steam mode.
pub const STEAM_LAUNCHER: &str = "Steam updates the launcher in Steam mode";

/// WebKit's DMA-BUF renderer is turned off for Steam mode on Linux: the spike (L2a) rendered
/// only with it set.
const WEBKIT_VAR: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";

/// The variables the Linux depot's `vox-launcher.sh` sets for the launcher's own libraries (the
/// AppImage's runner and GTK hook, and WebKit's renderer). The wrapper saves each one's original in
/// `VOX_ORIG_<NAME>` (`ORIG_PREFIX`), or `UNSET` when there was none, so the game and Vox Avatar
/// can be given the environment Steam gave the launcher. A test keeps this list and the wrapper's
/// (deploy/steam/stage_depot.sh) the same.
pub const WRAPPER_VARS: [&str; 12] = [
    "LD_LIBRARY_PATH",
    "XDG_DATA_DIRS",
    "GSETTINGS_SCHEMA_DIR",
    "GI_TYPELIB_PATH",
    "GIO_MODULE_DIR",
    "GTK_EXE_PREFIX",
    "GTK_DATA_PREFIX",
    "GTK_THEME",
    "GTK_PATH",
    "GTK_IM_MODULE_FILE",
    "GDK_PIXBUF_MODULE_FILE",
    WEBKIT_VAR,
];

/// The front of the variable that holds a wrapper variable's original value.
pub const ORIG_PREFIX: &str = "VOX_ORIG_";

/// What `VOX_ORIG_<NAME>` holds when `<NAME>` was not set before the wrapper.
pub const UNSET: &str = "__vox_unset__";

/// What `steam.json` says: the Steam app and the two entries, as relative paths inside the depot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Steam {
    /// The Steam app's number: the sign-in asks for a ticket for it.
    pub app_id: u32,
    /// `game/<entry>`: the game's program, inside the depot's `game/` folder.
    pub game: String,
    /// `avatar/<entry>`, or None when this platform's depot has no Vox Avatar.
    pub avatar: Option<String>,
}

/// Steam mode for this launcher: the launcher's own folder, and what its `steam.json` says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub dir: PathBuf,
    pub steam: Steam,
}

/// The program to run and the folder it runs in.
#[derive(Debug, PartialEq, Eq)]
pub struct Start {
    pub program: PathBuf,
    pub cwd: PathBuf,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    app_id: u32,
    game: String,
    avatar: Option<String>,
}

/// Reads `steam.json` text. Unknown keys, an app number of zero, and entries that are not a
/// relative path inside `game/` (or `avatar/`) are refused.
pub fn parse(text: &str) -> Result<Steam, String> {
    let raw: Raw = serde_json::from_str(text).map_err(|e| format!("steam.json is not understood: {e}"))?;
    if raw.app_id == 0 {
        return Err("steam.json: app_id must be the Steam app's number".into());
    }
    entry_in(&raw.game, "game")?;
    if let Some(avatar) = &raw.avatar {
        entry_in(avatar, "avatar")?;
    }
    Ok(Steam {
        app_id: raw.app_id,
        game: raw.game,
        avatar: raw.avatar,
    })
}

/// The entry as a path inside `folder`: relative, made of plain names only, with `folder` as its
/// first name and at least one name after it. Anything else is refused, without echoing the entry.
fn entry_in(entry: &str, folder: &str) -> Result<PathBuf, String> {
    let refused = || format!("steam.json: the {folder} entry must be a relative path inside {folder}/");
    if entry.contains(['\\', ':', '\0']) {
        return Err(refused());
    }
    let path = Path::new(entry);
    let names: Vec<Component> = path.components().collect();
    let plain = names.iter().all(|c| matches!(c, Component::Normal(_)));
    let inside = matches!(names.first(), Some(Component::Normal(p)) if *p == folder);
    if !plain || !inside || names.len() < 2 {
        return Err(refused());
    }
    Ok(path.to_path_buf())
}

/// Steam mode's folder beside the launcher's program at `dir`: `Ok(None)` when there is no
/// `steam.json`, and an error when the file is there but cannot be used.
pub fn load_in(dir: &Path) -> Result<Option<Folder>, String> {
    match std::fs::read_to_string(dir.join(FILE)) {
        Ok(text) => Ok(Some(Folder {
            dir: dir.to_path_buf(),
            steam: parse(&text)?,
        })),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err("steam.json could not be read".into()),
    }
}

/// Steam mode for this launcher: `Some` when `steam.json` sits beside the launcher's program. A
/// `Some(Err)` names what is wrong with the file; the launcher then starts nothing.
pub fn here() -> Option<Result<Folder, String>> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    load_in(&dir).transpose()
}

/// Whether the launcher runs in Steam mode (a readable or unreadable `steam.json` is there).
pub fn managed() -> bool {
    here().is_some()
}

/// The program for `entry` inside `dir`, and its folder (`game` or `avatar`, the entry's first
/// name) as the working folder. The entry is checked again here, and the program must exist.
pub fn start_for(dir: &Path, entry: &str, folder: &str) -> Result<Start, String> {
    let rel = entry_in(entry, folder)?;
    let program = dir.join(&rel);
    if !program.is_file() {
        return Err(format!("the {folder} program is not in this install: {}", rel.display()));
    }
    Ok(Start {
        program,
        cwd: dir.join(folder),
    })
}

/// On Linux, Steam mode sets WebKit's DMA-BUF renderer off for the launcher itself, unless the
/// player set it. Called first in `run`, before the webview or any thread starts.
pub fn prepare_env() {
    #[cfg(target_os = "linux")]
    {
        if webkit_off_needed(managed(), std::env::var_os(WEBKIT_VAR).is_some()) {
            // SAFETY: `run` calls this before the launcher starts any thread, so nothing else
            // reads or writes the environment at the same time.
            unsafe {
                std::env::set_var(WEBKIT_VAR, "1");
                // so the game and Vox Avatar do not get it (`restore_with`)
                let key = format!("{ORIG_PREFIX}{WEBKIT_VAR}");
                if std::env::var_os(&key).is_none() {
                    std::env::set_var(key, UNSET);
                }
            }
        }
    }
}

/// Puts the environment Steam gave the launcher back on a command: each variable the wrapper set
/// takes its saved original again (or is removed if it had none), and the `VOX_ORIG_` copies are
/// not passed on. Without the wrapper (no `VOX_ORIG_` variable) nothing changes. `env` is the
/// launcher's environment. The game and Vox Avatar are built against the Steam runtime's
/// libraries, not the launcher's.
pub fn restore_with(cmd: &mut Command, env: &[(OsString, OsString)]) {
    for name in WRAPPER_VARS {
        let key = format!("{ORIG_PREFIX}{name}");
        let Some((_, saved)) = env.iter().find(|(k, _)| k == OsStr::new(&key)) else {
            continue;
        };
        if saved == OsStr::new(UNSET) {
            cmd.env_remove(name);
        } else {
            cmd.env(name, saved);
        }
        cmd.env_remove(&key);
    }
}

/// `restore_with` for the running launcher's environment; used for the game and Vox Avatar in
/// Steam mode.
pub fn restore_env(cmd: &mut Command) {
    let env: Vec<(OsString, OsString)> = std::env::vars_os().collect();
    restore_with(cmd, &env);
}

/// What the page shows for the game in Steam mode: no channel, no index and no network. Play is
/// there when the depot's program is, and the version is Steam's.
pub fn game_state(folder: &Folder) -> VersionsState {
    state_for(&folder.dir, Some(&folder.steam.game), "game")
}

/// What the page shows for Vox Avatar in Steam mode, as `game_state` does for the game. A depot
/// with no `avatar/` has none to offer.
pub fn avatar_state(folder: &Folder) -> VersionsState {
    state_for(&folder.dir, folder.steam.avatar.as_deref(), "avatar")
}

/// The channel name Steam mode's answers carry: Steam holds the version, so there is no channel.
const CHANNEL: &str = "steam";

fn state_for(dir: &Path, entry: Option<&str>, folder: &str) -> VersionsState {
    let mut state = VersionsState {
        channel: CHANNEL.to_string(),
        version: None,
        installed: Vec::new(),
        current_installed: false,
        server_protocol: None,
        compatible: None,
        error: None,
        offline: false,
    };
    let there = match entry {
        Some(entry) => start_for(dir, entry, folder).map(|_| ()),
        None => Err(format!("the {folder} program is not in this build")),
    };
    match there {
        Ok(()) => {
            state.current_installed = true;
            // the depot carries no version number of its own: Steam's build is the version
            state.version = Some(VersionInfo {
                id: "Steam".to_string(),
                protocol: None,
            });
        }
        Err(e) => state.error = Some(e),
    }
    state
}

/// Whether the WebKit setting is to be set: in Steam mode, and not already set by the player.
fn webkit_off_needed(steam: bool, already_set: bool) -> bool {
    steam && !already_set
}

/// Steam mode's sign-in: with the `steam` feature, a Steam ticket for this app is traded for a
/// device credential, and the name comes back. Without the feature this gives `None`, and the
/// browser sign-in applies, as it does outside Steam mode.
#[cfg(feature = "steam")]
pub fn sign_in(folder: &Folder, keychain: &dyn Keychain, api: &Api, root: &Path) -> Option<Result<String, String>> {
    // One Steam trade at a time: a second press while the first waits is refused, as the browser's
    // sign-in refuses a second one. Two trades would each leave a device credential behind.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _one = match ONE_AT_A_TIME.try_lock() {
        Ok(guard) => guard,
        Err(TryLockError::Poisoned(p)) => p.into_inner(),
        Err(TryLockError::WouldBlock) => return Some(Err("a sign-in is already waiting".into())),
    };
    let app = folder.steam.app_id;
    Some(sdk::ticket(app).and_then(|ticket| crate::account::sign_in_with_steam(keychain, api, root, app, &ticket)))
}

/// Without the `steam` feature there is no Steam client to ask: the browser sign-in applies.
#[cfg(not(feature = "steam"))]
pub fn sign_in(_folder: &Folder, _keychain: &dyn Keychain, _api: &Api, _root: &Path) -> Option<Result<String, String>> {
    None
}

#[cfg(feature = "steam")]
mod sdk {
    //! The Steam client's Web API ticket for the directory (feature `steam`). It works as
    //! `vox-client`'s steam.rs does: one client per ticket, the answer in a callback, and a wait
    //! that is bounded.

    use std::{
        sync::{Arc, Mutex},
        time::{Duration, Instant},
    };

    /// The identity the directory checks tickets for. It must match `IDENTITY` in
    /// `bins/vox-directory/src/tickets.rs` and in vox-client's steam.rs.
    const IDENTITY: &str = "vox-directory";

    /// How long Steam may take to answer, before the sign-in gives up.
    const WAIT: Duration = Duration::from_secs(15);

    /// The answer, once Steam has given one (or refused): the ticket's bytes, or why not.
    type Slot = Arc<Mutex<Option<Result<Vec<u8>, String>>>>;

    /// A fresh Web API ticket for the identity, from the Steam client running for `app_id`.
    pub fn ticket(app_id: u32) -> Result<Vec<u8>, String> {
        let client = steamworks::Client::init_app(app_id)
            .map_err(|_| "Steam isn't running: start Steam, then start Vox again".to_string())?;
        let got: Slot = Arc::new(Mutex::new(None));
        let sink = Arc::clone(&got);
        // Steam answers in a callback, after a later `run_callbacks`; the handle must stay alive.
        let _callback = client.register_callback(move |t: steamworks::TicketForWebApiResponse| {
            // the buffer is fixed-size: only the first `ticket_len` bytes are the ticket
            let bytes = usize::try_from(t.ticket_len).ok().and_then(|n| t.ticket.get(..n)).map(<[u8]>::to_vec);
            let v = match (t.result, bytes) {
                (Ok(()), Some(b)) if !b.is_empty() => Ok(b),
                _ => Err("Steam didn't give a ticket: try again".to_string()),
            };
            *sink.lock().unwrap_or_else(|e| e.into_inner()) = Some(v);
        });
        let _ticket = client.user().authentication_session_ticket_for_webapi(IDENTITY);
        let started = Instant::now();
        loop {
            client.run_callbacks();
            if let Some(v) = got.lock().unwrap_or_else(|e| e.into_inner()).take() {
                return v;
            }
            if started.elapsed() > WAIT {
                return Err("Steam didn't give a ticket in time: try again".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder under the system's temporary folder (TMPDIR), removed when the test ends.
    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Dir {
            let path = std::env::temp_dir().join(format!("vox-steam-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("make the test folder");
            Dir(path)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const GOOD: &str = r#"{"app_id": 4242, "game": "game/vox-client", "avatar": "avatar/vox-avatar"}"#;

    #[test]
    fn a_steam_json_names_the_app_and_both_entries() {
        let steam = parse(GOOD).expect("good file");
        assert_eq!(steam.app_id, 4242);
        assert_eq!(steam.game, "game/vox-client");
        assert_eq!(steam.avatar.as_deref(), Some("avatar/vox-avatar"));
    }

    #[test]
    fn a_platform_without_the_avatar_says_null_or_leaves_it_out() {
        let null = parse(r#"{"app_id": 1, "game": "game/vox-client", "avatar": null}"#).expect("null avatar");
        assert_eq!(null.avatar, None);
        let left_out = parse(r#"{"app_id": 1, "game": "game/vox-client"}"#).expect("no avatar key");
        assert_eq!(left_out.avatar, None);
    }

    #[test]
    fn a_steam_json_with_anything_else_is_refused() {
        for (what, text) in [
            ("not json", "app_id = 1"),
            ("an unknown key", r#"{"app_id": 1, "game": "game/x", "extra": true}"#),
            ("no app id", r#"{"game": "game/x"}"#),
            ("app id zero", r#"{"app_id": 0, "game": "game/x"}"#),
            ("a negative app id", r#"{"app_id": -1, "game": "game/x"}"#),
            ("no game", r#"{"app_id": 1}"#),
            ("a game outside game/", r#"{"app_id": 1, "game": "vox-client"}"#),
            ("a game named as the avatar", r#"{"app_id": 1, "game": "avatar/vox-client"}"#),
            ("a game with no name after the folder", r#"{"app_id": 1, "game": "game/"}"#),
            ("the folder alone", r#"{"app_id": 1, "game": "game"}"#),
            ("a parent step", r#"{"app_id": 1, "game": "game/../../etc/x"}"#),
            ("a parent step later", r#"{"app_id": 1, "game": "game/x/../../y"}"#),
            ("an absolute path", r#"{"app_id": 1, "game": "/game/x"}"#),
            ("a dot prefix", r#"{"app_id": 1, "game": "./game/x"}"#),
            ("a backslash", r#"{"app_id": 1, "game": "game\\x"}"#),
            ("a drive letter", r#"{"app_id": 1, "game": "C:game/x"}"#),
            ("a nul byte", r#"{"app_id": 1, "game": "game/x\u0000"}"#),
            ("an empty entry", r#"{"app_id": 1, "game": ""}"#),
            ("an avatar outside avatar/", r#"{"app_id": 1, "game": "game/x", "avatar": "game/y"}"#),
            ("an avatar with a parent step", r#"{"app_id": 1, "game": "game/x", "avatar": "avatar/../x"}"#),
        ] {
            assert!(parse(text).is_err(), "{what} must be refused: {text}");
        }
    }

    #[test]
    fn a_refusal_does_not_echo_the_entry() {
        let err = parse(r#"{"app_id": 1, "game": "/secret-place/x"}"#).expect_err("absolute");
        assert!(!err.contains("secret-place"), "{err}");
    }

    #[test]
    fn no_file_is_not_steam_mode_and_a_bad_file_is_an_error() {
        let dir = Dir::new("load");
        assert_eq!(load_in(&dir.0), Ok(None));
        std::fs::write(dir.0.join(FILE), GOOD).expect("write");
        let folder = load_in(&dir.0).expect("readable").expect("present");
        assert_eq!(folder.dir, dir.0);
        assert_eq!(folder.steam.app_id, 4242);
        std::fs::write(dir.0.join(FILE), r#"{"app_id": 1, "game": "../x"}"#).expect("write");
        assert!(load_in(&dir.0).is_err(), "a bad steam.json must not fall back to normal mode");
    }

    #[test]
    fn the_start_paths_resolve_inside_the_folder() {
        let dir = Dir::new("start");
        std::fs::create_dir_all(dir.0.join("game/bin")).expect("make game");
        std::fs::write(dir.0.join("game/bin/vox-client"), b"").expect("write program");
        let start = start_for(&dir.0, "game/bin/vox-client", "game").expect("resolves");
        assert_eq!(start.program, dir.0.join("game/bin/vox-client"));
        assert_eq!(start.cwd, dir.0.join("game"));
        assert!(start.program.starts_with(&dir.0) && start.cwd.starts_with(&dir.0));
    }

    #[test]
    fn a_missing_or_misplaced_program_is_refused() {
        let dir = Dir::new("missing");
        std::fs::create_dir_all(dir.0.join("game")).expect("make game");
        assert!(start_for(&dir.0, "game/vox-client", "game").is_err(), "not in the depot");
        assert!(start_for(&dir.0, "avatar/vox-avatar", "game").is_err(), "an avatar entry is not the game");
        assert!(start_for(&dir.0, "game/../vox-client", "game").is_err(), "no parent steps");
    }

    #[test]
    fn steam_mode_keeps_webkit_off_on_linux_unless_the_player_set_it() {
        assert!(webkit_off_needed(true, false));
        assert!(!webkit_off_needed(true, true));
        assert!(!webkit_off_needed(false, false));
        assert!(!webkit_off_needed(false, true));
    }

    #[test]
    fn steam_mode_writes_nothing_while_it_reads_its_file() {
        let dir = Dir::new("readonly");
        std::fs::write(dir.0.join(FILE), GOOD).expect("write");
        let before: Vec<_> = std::fs::read_dir(&dir.0).expect("list").map(|e| e.expect("entry").file_name()).collect();
        let _ = load_in(&dir.0);
        let after: Vec<_> = std::fs::read_dir(&dir.0).expect("list").map(|e| e.expect("entry").file_name()).collect();
        assert_eq!(before, after);
    }

    /// A depot with the game (and, when asked, the avatar) in place, and its `steam.json` read.
    fn depot(name: &str, avatar: bool) -> (Dir, Folder) {
        let dir = Dir::new(name);
        std::fs::create_dir_all(dir.0.join("game")).expect("make game");
        std::fs::write(dir.0.join("game/vox-client"), b"").expect("write game");
        if avatar {
            std::fs::create_dir_all(dir.0.join("avatar")).expect("make avatar");
            std::fs::write(dir.0.join("avatar/vox-avatar"), b"").expect("write avatar");
        }
        std::fs::write(dir.0.join(FILE), GOOD).expect("write steam.json");
        let folder = load_in(&dir.0).expect("readable").expect("present");
        (dir, folder)
    }

    #[test]
    fn the_game_can_be_played_in_steam_mode_with_no_channel_and_no_install() {
        let (_dir, folder) = depot("game-state", true);
        let state = game_state(&folder);
        assert_eq!(state.channel, "steam");
        assert!(state.current_installed, "Play is there when the depot's program is");
        assert_eq!(state.version.as_ref().map(|v| v.id.as_str()), Some("Steam"));
        assert!(state.installed.is_empty());
        assert_eq!((state.server_protocol, state.compatible, state.error, state.offline), (None, None, None, false));
    }

    #[test]
    fn a_depot_without_the_games_program_says_so_and_offers_no_play() {
        let (dir, folder) = depot("game-missing", true);
        std::fs::remove_file(dir.0.join("game/vox-client")).expect("remove");
        let state = game_state(&folder);
        assert!(!state.current_installed);
        assert!(state.version.is_none());
        assert!(state.error.is_some());
    }

    #[test]
    fn the_avatar_can_be_launched_in_steam_mode_when_the_depot_has_it() {
        let (_dir, folder) = depot("avatar-state", true);
        let state = avatar_state(&folder);
        assert_eq!(state.channel, "steam");
        assert!(state.current_installed);
        assert_eq!(state.version.as_ref().map(|v| v.id.as_str()), Some("Steam"));
        assert_eq!(state.error, None);
        // a depot with no avatar/ folder, or a steam.json that names none, has none to offer
        let (_dir, mut folder) = depot("avatar-none", false);
        assert!(!avatar_state(&folder).current_installed);
        folder.steam.avatar = None;
        let state = avatar_state(&folder);
        assert!(!state.current_installed && state.version.is_none() && state.error.is_some());
    }

    fn env(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        pairs.iter().map(|(k, v)| (OsString::from(k), OsString::from(v))).collect()
    }

    fn change(cmd: &Command, name: &str) -> Option<Option<OsString>> {
        cmd.get_envs().find(|(k, _)| *k == OsStr::new(name)).map(|(_, v)| v.map(OsString::from))
    }

    #[test]
    fn the_game_gets_the_environment_steam_gave_the_launcher() {
        let mut cmd = Command::new("game");
        restore_with(
            &mut cmd,
            &env(&[
                ("LD_LIBRARY_PATH", "/depot/lib:/steam/runtime"),
                ("VOX_ORIG_LD_LIBRARY_PATH", "/steam/runtime"),
                ("GTK_THEME", "Adwaita:light"),
                ("VOX_ORIG_GTK_THEME", UNSET),
                ("VOX_ORIG_WEBKIT_DISABLE_DMABUF_RENDERER", UNSET),
                ("HOME", "/home/p"),
            ]),
        );
        assert_eq!(change(&cmd, "LD_LIBRARY_PATH"), Some(Some(OsString::from("/steam/runtime"))), "the original is put back");
        assert_eq!(change(&cmd, "GTK_THEME"), Some(None), "a variable that was not set is removed");
        assert_eq!(change(&cmd, "WEBKIT_DISABLE_DMABUF_RENDERER"), Some(None));
        assert_eq!(change(&cmd, "VOX_ORIG_GTK_THEME"), Some(None), "the saved copies are not passed on");
        assert_eq!(change(&cmd, "VOX_ORIG_LD_LIBRARY_PATH"), Some(None));
        assert_eq!(change(&cmd, "HOME"), None, "other variables are not touched");
        assert_eq!(change(&cmd, "XDG_DATA_DIRS"), None, "a variable with no saved original is left as it is");
    }

    #[test]
    fn without_the_wrapper_the_environment_is_left_alone() {
        let mut cmd = Command::new("game");
        restore_with(&mut cmd, &env(&[("LD_LIBRARY_PATH", "/lib"), ("HOME", "/home/p")]));
        assert_eq!(cmd.get_envs().count(), 0);
    }

    #[test]
    fn the_wrapper_saves_what_the_launcher_restores() {
        // deploy/steam/stage_depot.sh writes vox-launcher.sh: every variable it exports must be one
        // it saves, and every saved one must be one `restore_with` puts back
        let script = include_str!("../../../deploy/steam/stage_depot.sh");
        let wrapper = script.split("<<'WRAP'").nth(1).and_then(|w| w.split("\nWRAP\n").next()).expect("the wrapper");
        let exported: Vec<&str> = wrapper
            .lines()
            .filter_map(|l| l.strip_prefix("export "))
            .filter_map(|l| l.split('=').next())
            .collect();
        let saved: Vec<&str> = wrapper
            .lines()
            .find_map(|l| l.strip_prefix("save_originals "))
            .expect("the wrapper's save line")
            .split_whitespace()
            .collect();
        for name in &exported {
            assert!(saved.contains(name), "the wrapper sets {name} without saving its original");
            assert!(WRAPPER_VARS.contains(name), "restore_with does not know {name}");
        }
        let mut both: Vec<&str> = saved.clone();
        both.sort_unstable();
        let mut known: Vec<&str> = WRAPPER_VARS.to_vec();
        known.sort_unstable();
        assert_eq!(both, known, "the wrapper's saved list and WRAPPER_VARS differ");
        let line_of = |prefix: &str| wrapper.lines().position(|l| l.starts_with(prefix)).expect(prefix);
        assert!(line_of("save_originals ") < line_of("export "), "originals are saved before the first export");
    }
}
