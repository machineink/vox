//! The launcher's Tauri shell: one window that shows the launcher's version, checks for and
//! installs the launcher's own updates, and installs, checks and starts a game version. The
//! page is apps/launcher. The page can call only the commands here (see
//! capabilities/default.json); the updater, opener and deep-link plugins and every download are
//! Rust only, so the page never reaches the network itself. The downloads are in `dl`, the game
//! process in `game`, the sign-in, the keychain and `vox://` links in `account`, the profiles
//! that decide how the game starts in `profiles`, the game's own settings files in `settings`, the
//! stream's settings file in `stream_settings`, the resource packs in `packs` (the file dialog that
//! adds one is opened from Rust here, so the page needs no dialog permission), and the AppImage's
//! install on this computer in `selfinstall`.

pub mod account;
pub mod stream_settings;
pub mod character;
pub mod credfile;
pub mod dl;
pub mod game;
pub mod notes;
pub mod collections;
pub mod packs;
pub mod prefs;
pub mod products;
pub mod profiles;
pub mod reports;
pub mod selfinstall;
pub mod settings;
pub mod steam_art;
pub mod steam_mode;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, TryLockError};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::UpdaterExt;
use vox_dist::{Manifest, Platform, Product, install};

/// The configuration file, for the tests that check its shape. At run time the key comes from
/// the configuration the app was built with (`app.config()`), which a release build may have
/// had its real key merged into (`tauri build --config`).
#[cfg(test)]
const CONFIG: &str = include_str!("../tauri.conf.json");

/// What tauri.conf.json holds until a real updater key is put in. Updates stay off with it.
const PLACEHOLDER_PUBKEY: &str = "REPLACE_WITH_TAURI_UPDATER_PUBKEY";

const UPDATES_OFF: &str = "updates are not set up in this build";

#[derive(Serialize)]
pub struct LauncherInfo {
    pub version: String,
    pub platform: String,
    pub data_dir: String,
    pub updates: bool,
    /// Started beside a `steam.json`: the depot's game and stream, no downloads and no updates.
    pub steam_mode: bool,
    /// Started by Steam (it sets `SteamGameId` for what it launches, a non-Steam shortcut in Game
    /// Mode included): the page may ask Steam for its on-screen keyboard.
    pub steam_launched: bool,
}

#[derive(Serialize)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: Option<String>,
}

/// Whether a configured updater key can be used: present, not empty, not the placeholder.
fn pubkey_usable(key: Option<&str>) -> bool {
    matches!(key, Some(k) if !k.trim().is_empty() && k != PLACEHOLDER_PUBKEY)
}

fn configured_pubkey(app: &AppHandle) -> Option<String> {
    app.config()
        .plugins
        .0
        .get("updater")
        .and_then(|u| u.get("pubkey"))
        .and_then(|k| k.as_str())
        .map(str::to_string)
}

fn updates_enabled(app: &AppHandle) -> bool {
    pubkey_usable(configured_pubkey(app).as_deref())
}

/// Removes control characters, and anything after `?` or `#` in a URL, so a log line or an
/// error shown to the page never carries a query string (which may hold a token).
fn scrub(msg: &str) -> String {
    // control characters become spaces, so a new line still separates words
    let clean: String = msg
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    clean
        .split(' ')
        // a URL, or anything with a query (`/dl/x?token=...`), loses everything from `?` or `#`
        .map(|word| match word.find(['?', '#']) {
            Some(cut) if word.contains("://") || word[cut..].contains('=') => &word[..cut],
            _ => word,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Appends one line to <app data>/launcher.log. Logging must never fail the caller, so
/// errors here are dropped.
fn log_line(app: &AppHandle, msg: &str) {
    let Ok(dir) = app.path().app_data_dir() else {
        return;
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("launcher.log"))
    else {
        return;
    };
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let _ = writeln!(file, "{secs} {}", scrub(msg));
}

/// Logs a failure and returns it for the page, without any query string.
fn fail(app: &AppHandle, what: &str, err: impl std::fmt::Display) -> String {
    let msg = scrub(&format!("{what} failed: {err}"));
    log_line(app, &msg);
    msg
}

#[tauri::command]
fn launcher_info(app: AppHandle) -> Result<LauncherInfo, String> {
    let data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    Ok(LauncherInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        platform: vox_dist::Platform::current()
            .map_or("unknown", |p| p.as_str())
            .to_string(),
        data_dir: data_dir.to_string_lossy().into_owned(),
        updates: updates_enabled(&app),
        steam_mode: steam_mode::managed(),
        steam_launched: std::env::var_os("SteamGameId").is_some_and(|v| !v.is_empty()),
    })
}

#[tauri::command]
async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    if steam_mode::managed() {
        log_line(&app, "update check skipped: Steam updates the launcher");
        return Ok(None);
    }
    if !updates_enabled(&app) {
        log_line(&app, &format!("update check skipped: {UPDATES_OFF}"));
        return Ok(None);
    }
    let found = app
        .updater()
        .map_err(|e| fail(&app, "update check", e))?
        .check()
        .await
        .map_err(|e| fail(&app, "update check", e))?;
    match found {
        Some(update) => {
            log_line(
                &app,
                &format!("launcher update {} is available", update.version),
            );
            Ok(Some(UpdateInfo {
                version: update.version,
                notes: update.body,
            }))
        }
        None => {
            log_line(&app, "no launcher update");
            Ok(None)
        }
    }
}

/// The launcher's update is refused while a game it started runs: the restart (or, on Windows,
/// the installer) ends this launcher, and the new one would not know the game is running, so it
/// could install over the files the game is using.
fn refuse_update_while_running(launcher: &Launcher) -> Result<(), String> {
    if launcher.game.is_running() {
        return Err("close the game before updating the launcher".to_string());
    }
    if launcher.stream.is_running() {
        return Err("close Stream before updating the launcher".to_string());
    }
    Ok(())
}

/// The `launcher-update-progress` event: bytes of the launcher's update downloaded so far, and the
/// size if the server said it.
#[derive(Clone, Serialize, Debug, PartialEq, Eq)]
pub struct UpdateProgress {
    pub downloaded: u64,
    pub total: Option<u64>,
}

/// Counts the update's download and says when the page should hear of it: at most once per whole
/// percent when the size is known, once per mebibyte when it is not, so a download in many small
/// chunks does not flood the page with events.
#[derive(Default)]
struct UpdateMeter {
    downloaded: u64,
    /// The percent (size known) or mebibyte (size unknown) last reported.
    last: Option<u64>,
}

impl UpdateMeter {
    fn add(&mut self, chunk: usize, total: Option<u64>) -> Option<UpdateProgress> {
        self.downloaded = self.downloaded.saturating_add(chunk as u64);
        let step = match total {
            Some(t) if t > 0 => self.downloaded.saturating_mul(100) / t,
            _ => self.downloaded / (1024 * 1024),
        };
        if self.last == Some(step) {
            return None;
        }
        self.last = Some(step);
        Some(UpdateProgress {
            downloaded: self.downloaded,
            total,
        })
    }
}

#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    if steam_mode::managed() {
        return Err(steam_mode::STEAM_LAUNCHER.to_string());
    }
    if !updates_enabled(&app) {
        return Err(UPDATES_OFF.to_string());
    }
    refuse_update_while_running(&app.state::<Launcher>())?;
    // Check again here: the page may have been open for a while, and the install must use the
    // update the server offers now.
    let update = app
        .updater()
        .map_err(|e| fail(&app, "install", e))?
        .check()
        .await
        .map_err(|e| fail(&app, "install", e))?
        .ok_or_else(|| "no update is available".to_string())?;
    log_line(&app, &format!("downloading launcher {}", update.version));
    let mut meter = UpdateMeter::default();
    let bytes = update
        .download(
            |chunk, total| {
                if let Some(progress) = meter.add(chunk, total) {
                    let _ = app.emit("launcher-update-progress", progress);
                }
            },
            || {},
        )
        .await
        .map_err(|e| fail(&app, "install", e))?;
    // The install lock is held from here to the restart, so neither game can start in between;
    // the checks are made again, since one may have started during the download.
    let launcher = app.state::<Launcher>();
    let _no_starts = install_lock(&launcher)?;
    refuse_update_while_running(&launcher)?;
    log_line(&app, &format!("installing launcher {}", update.version));
    update
        .install(&bytes)
        .map_err(|e| fail(&app, "install", e))?;
    log_line(&app, "launcher update installed; restarting");
    // Restart into the new build. This does not return.
    app.restart();
}

/// What the commands share: one install at a time, the game that may be running, and one lock
/// for the profiles file and the packs folder (each change reads, checks and writes, and unpacks
/// into the packs folder must not overlap).
#[derive(Default)]
struct Launcher {
    install: Mutex<()>,
    game: game::Game,
    /// Vox Stream, when this launcher started it (`stream_settings` edits only while it is not running).
    stream: game::Game,
    store: Mutex<()>,
}

fn store_lock(launcher: &Launcher) -> std::sync::MutexGuard<'_, ()> {
    launcher.store.lock().unwrap_or_else(|e| e.into_inner())
}

fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_data_dir().map_err(|e| e.to_string())
}

/// Where the device credential is kept: the system keychain, and on Linux a file in the data folder
/// when the keychain cannot be reached (SteamOS's Game Mode has no Secret Service; `credfile`).
fn keychain(root: &std::path::Path) -> credfile::WithFile<account::OsKeychain> {
    credfile::WithFile::new(account::OsKeychain, root)
}

/// The device credential of the signed-in account, for a report to be tied to it. None when nobody
/// is signed in or the keychain can't be read: the report is then sent as a guest's.
fn signed_in_credential(app: &AppHandle) -> Option<String> {
    use account::Keychain;
    let root = data_dir(app).ok()?;
    keychain(&root).get().ok().flatten()
}

fn this_platform() -> Result<Platform, String> {
    Platform::current().ok_or_else(|| "there is no game build for this system".to_string())
}

/// What a channel offers, what is installed, and whether it matches the worlds. Fetches the
/// index and `/api/version`; a failure goes in the answer's `error`, so the page can still list
/// what is installed.
#[tauri::command]
async fn versions_state(app: AppHandle, channel: String) -> Result<dl::VersionsState, String> {
    // Steam mode answers from the depot: no index, no network, no channel.
    if let Some(folder) = steam_mode::here() {
        return Ok(steam_mode::game_state(&folder?));
    }
    dl::valid_channel(&channel)?;
    let platform = this_platform()?;
    let dirs = dl::Dirs::new(data_dir(&app)?);
    tauri::async_runtime::spawn_blocking(move || {
        let config = dl::config();
        dl::state(
            config.as_ref().map_err(Clone::clone),
            &dirs,
            &channel,
            platform,
        )
    })
    .await
    .map_err(|e| fail(&app, "version check", e))
}

/// Installs the version a channel points at, for this platform. One install runs at a time, and
/// none while the game runs (an install replaces files it is using).
#[tauri::command]
async fn install_channel(app: AppHandle, channel: String) -> Result<(), String> {
    if steam_mode::managed() {
        return Err(steam_mode::STEAM_FILES.to_string());
    }
    dl::valid_channel(&channel)?;
    let platform = this_platform()?;
    let dirs = dl::Dirs::new(data_dir(&app)?);
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let launcher = handle.state::<Launcher>();
        let _one_at_a_time = match launcher.install.try_lock() {
            Ok(guard) => guard,
            Err(TryLockError::Poisoned(p)) => p.into_inner(),
            Err(TryLockError::WouldBlock) => return Err("an install is already running".into()),
        };
        if launcher.game.is_running() {
            return Err("close the game before installing".to_string());
        }
        let config = dl::config()?;
        let index = config.fetch_index(&dirs)?;
        let id = dl::channel_version(&index, &channel, platform)?.id.clone();
        log_line(
            &handle,
            &format!("installing {id} for {}", platform.as_str()),
        );
        let note = dl::install_version(&config, &dirs, &index, &id, platform, &|progress| {
            let _ = handle.emit("install-progress", progress);
        })?;
        match note {
            Some(note) => log_line(&handle, &format!("installed {id}; tidying failed: {note}")),
            None => log_line(&handle, &format!("installed {id}")),
        }
        Ok(())
    })
    .await
    .map_err(|e| fail(&app, "install", e))?
    .map_err(|e| fail(&app, "install", e))
}

/// Starts the installed version of the selected profile's channel with that profile's options,
/// unless its protocol is known not to match the worlds'. The index is read and checked again
/// first, so what runs is what the signed index pins.
#[tauri::command]
async fn start_game(app: AppHandle) -> Result<Option<String>, String> {
    let platform = this_platform()?;
    let dirs = dl::Dirs::new(data_dir(&app)?);
    let handle = app.clone();
    let root = dirs.root().to_path_buf();
    tauri::async_runtime::spawn_blocking(move || -> Result<Option<String>, String> {
        let launcher = handle.state::<Launcher>();
        let events = handle.clone();
        let started = SystemTime::now();
        // decided before the start, from what the player has set now: a capture asked for is this
        // run's, and the run is sent whatever the automatic switch says
        let (sends_run, how) = run_sends(&root);
        let sink: Arc<dyn Fn(game::Event) + Send + Sync> = Arc::new(move |event| match event {
            game::Event::Line(line) => {
                let _ = events.emit("game-line", line);
            }
            game::Event::Exit(exit) => {
                match exit.code {
                    Some(code) => log_line(&events, &format!("the game exited with code {code}")),
                    None => log_line(&events, "the game was ended by a signal"),
                }
                // Send a report without asking, when the player chose that (Settings, Updates &
                // storage). Off this thread: the send may wait up to 30 s for vox.fail.
                if sends_run {
                    let app = events.clone();
                    std::thread::spawn(move || auto_send_report(&app, started, how));
                }
                let _ = events.emit("game-exit", exit);
            }
        });
        // Asked just before the start, so the token is as fresh as it can be. A refused
        // credential is gone by the time this returns, and the page is told.
        let token = || -> Result<Option<String>, String> {
            let api = account::Api::new(&dl::base_url())?;
            let log = |m: &str| log_line(&handle, m);
            account::launch_token(&keychain(&root), &api, &root, &log).map_err(|e| {
                if e == account::LaunchError::SignedOut {
                    log_line(&handle, "the launch token was refused: signed out");
                    let _ = handle.emit("signed-out", ());
                }
                e.message()
            })
        };
        // Steam mode starts the depot's game: no index, no download, no channel.
        if let Some(folder) = steam_mode::here() {
            return start_steam_game(&launcher, &root, &folder?, sink, &token, &|msg| {
                log_line(&handle, msg)
            });
        }
        start_channel(&launcher, &dirs, platform, sink, &token, &|msg| {
            log_line(&handle, msg)
        })
    })
    .await
    .map_err(|e| fail(&app, "start", e))?
    // The sign-in message is shown as it is, without "start failed:" in front.
    .map_err(|e| {
        if e == account::SIGNED_OUT {
            e
        } else {
            fail(&app, "start", e)
        }
    })
}

/// Steam mode's start (what `start_game` does in Steam mode): `game/<entry>` from the depot, with the
/// selected installation's folder, options and launch token, as `start_channel` gives them. No index
/// is read, no version is downloaded or recorded, and nothing is written into the launcher's folder.
fn start_steam_game(
    launcher: &Launcher,
    root: &Path,
    folder: &steam_mode::Folder,
    sink: Arc<dyn Fn(game::Event) + Send + Sync>,
    token: &dyn Fn() -> Result<Option<String>, String>,
    log: &dyn Fn(&str),
) -> Result<Option<String>, String> {
    let _one_at_a_time = match launcher.install.try_lock() {
        Ok(guard) => guard,
        Err(TryLockError::Poisoned(p)) => p.into_inner(),
        Err(TryLockError::WouldBlock) => return Err("an install is running".into()),
    };
    if launcher.game.is_running() {
        return Err("the game is already running".to_string());
    }
    let profile = {
        let _store = store_lock(launcher);
        profiles::load(root, log)
            .selected()
            .cloned()
            .ok_or_else(|| "no profile is selected".to_string())?
    };
    let start = steam_mode::start_for(&folder.dir, &folder.steam.game, "game")?;
    let home = profiles::home_for(&profile, &game::player_dir()?);
    std::fs::create_dir_all(&home).map_err(|e| format!("could not make the game folder: {e}"))?;
    let args = profiles::game_args(&profile, &packs::packs_dir(root));
    let token = token()?;
    let mut command = game::command(&start.program, &start.cwd, &home, token.as_deref(), &args);
    prefs::apply(&mut command, &prefs::load(root));
    // the Steam copy's version is not named here: the entries say `unknown`
    reports::note_started("");
    // the game is built against the Steam runtime, not the launcher's libraries
    steam_mode::restore_env(&mut command);
    launcher.game.start(command, sink)?;
    if let Err(e) = prefs::consume_capture(root) {
        log(&scrub(&format!("could not clear the capture request: {e}")));
    }
    log("started the game from Steam's folder");
    Ok(None)
}

/// Steam mode's Vox Stream start (what `start_stream` does in Steam mode): `stream/<entry>` from the
/// depot, in its own folder. As in `start_stream` there is no profile and no token; nothing is
/// downloaded or recorded.
fn start_steam_stream(
    launcher: &Launcher,
    folder: &steam_mode::Folder,
    handle: &AppHandle,
) -> Result<Option<String>, String> {
    let entry = folder
        .steam
        .stream
        .as_deref()
        .ok_or("Stream is not in this build")?;
    let start = steam_mode::start_for(&folder.dir, entry, "stream")?;
    let mut cmd = std::process::Command::new(&start.program);
    cmd.current_dir(&start.cwd);
    // Vox Stream is built against the Steam runtime too (`start_steam_game`)
    steam_mode::restore_env(&mut cmd);
    launcher.stream.start(cmd, stream_sink(handle))?;
    log_line(handle, "started Stream from Steam's folder");
    Ok(None)
}

/// What happens when Vox Stream exits, for both of its start paths: its exit code goes to the log.
fn stream_sink(handle: &AppHandle) -> Arc<dyn Fn(game::Event) + Send + Sync> {
    let events = handle.clone();
    Arc::new(move |event| {
        if let game::Event::Exit(exit) = event {
            match exit.code {
                Some(code) => log_line(&events, &format!("Stream exited with code {code}")),
                None => log_line(&events, "Stream was ended by a signal"),
            }
        }
    })
}

/// The part of `start_game` that can be tested without the app: the install lock, the checks,
/// the start. It answers the id started without the index (offline), if that is how it went. The
/// install lock is held until the start is recorded, so an install cannot replace
/// the version in between. `token` gives the launch token for the player who is signed in (none
/// for a guest start, an error to refuse the start); it is asked once the checks pass, and while
/// the install lock is held, so an install asked for meanwhile is refused until the start is
/// recorded. `log` gets the lines for the launcher's log. The profile (the selected one, read
/// under the install lock) decides the channel, the game's flags and its folder; it was checked
/// when it was saved or loaded.
fn start_channel(
    launcher: &Launcher,
    dirs: &dl::Dirs,
    platform: Platform,
    sink: Arc<dyn Fn(game::Event) + Send + Sync>,
    token: &dyn Fn() -> Result<Option<String>, String>,
    log: &dyn Fn(&str),
) -> Result<Option<String>, String> {
    let _one_at_a_time = match launcher.install.try_lock() {
        Ok(guard) => guard,
        Err(TryLockError::Poisoned(p)) => p.into_inner(),
        Err(TryLockError::WouldBlock) => return Err("an install is running".into()),
    };
    if launcher.game.is_running() {
        return Err("the game is already running".to_string());
    }
    // Read under the install lock: remove_pack takes the same lock before it deletes a pack, so
    // this profile never names a pack that is being removed.
    let profile = {
        let _store = store_lock(launcher);
        profiles::load(dirs.root(), log)
            .selected()
            .cloned()
            .ok_or_else(|| "no profile is selected".to_string())?
    };
    let config = dl::config()?;
    let (id, manifest, offline) = resolve_version(&config, dirs, &profile.channel, platform, log)?;
    let offline_id = offline.then(|| id.clone());
    let program = install::entry_path(&dirs.versions(), &manifest)
        .map_err(|e| format!("the entry is refused: {e}"))?;
    let cwd = dirs.versions().join(&id);
    let home = profiles::home_for(&profile, &game::player_dir()?);
    // A game folder the player named may not be there yet.
    std::fs::create_dir_all(&home).map_err(|e| format!("could not make the game folder: {e}"))?;
    let args = profiles::game_args(&profile, &packs::packs_dir(dirs.root()));
    let token = token()?;
    let mut command = game::command(&program, &cwd, &home, token.as_deref(), &args);
    prefs::apply(&mut command, &prefs::load(dirs.root()));
    reports::note_started(&id);
    // Recorded before the start, so the next install keeps this version for rollback. A failure
    // here does not stop the game: the record only decides what an install keeps.
    if let Err(e) = dl::record_started(dirs, &profile.channel, &id) {
        log(&format!("could not record the started version: {e}"));
    }
    launcher.game.start(command, sink)?;
    if let Err(e) = prefs::consume_capture(dirs.root()) {
        log(&scrub(&format!("could not clear the capture request: {e}")));
    }
    log(&format!("started {id}"));
    Ok(offline_id)
}

/// The version of `channel` to start, and its manifest as the kept copy checks out. Online: the
/// index is read, the channel's version must be installed and match the worlds' protocol when the
/// product speaks one (`dl::online_start`), the kept manifest must match the signed index, and its
/// pin is recorded. Offline (only the network failed): the version the channel last started, or
/// installed and never started, if it still checks out (`dl::load_offline`). The `bool` is true
/// for an offline start, whose protocol is not checked.
fn resolve_version(
    config: &dl::Dl,
    dirs: &dl::Dirs,
    channel: &str,
    platform: Platform,
    log: &dyn Fn(&str),
) -> Result<(String, Manifest, bool), String> {
    match config.fetch_index_or_offline(dirs) {
        Ok(index) => {
            let (id, manifest) = dl::online_start(config, dirs, &index, channel, platform)?;
            // The manifest has just matched the fresh index, so its pin is recorded now: an
            // install from before pins were kept can then start offline too.
            if let Err(e) = dl::keep_pin(dirs, &index, &id, platform) {
                log(&format!("could not keep the manifest's pin: {e}"));
            }
            Ok((id, manifest, false))
        }
        // Offline: when only the network failed, the version this channel last started, or
        // installed and never started, may start if its kept manifest still matches the pin
        // recorded at install.
        Err(failure) => {
            let (id, manifest) = dl::offline_start(failure, dirs, channel, platform)?;
            log(&format!("offline: starting {id} without the index"));
            Ok((id, manifest, true))
        }
    }
}

/// Vox Stream's platform: this system's, if the stream has a build for it.
fn stream_platform() -> Result<Platform, String> {
    Platform::current()
        .filter(|p| Product::Stream.platforms().contains(p))
        .ok_or_else(|| "there is no Stream build for this system".to_string())
}

/// Vox Stream's folders under the launcher's data folder, and the channel it follows.
fn stream_dirs(app: &AppHandle) -> Result<(dl::Dirs, String), String> {
    let root = data_dir(app)?;
    let channel = products::channel(&root, products::STREAM)?;
    Ok((dl::Dirs::for_product(root, Product::Stream), channel))
}

/// The one install lock, as the Vox Stream commands take it. `install_channel` and `start_game`
/// take the same lock inline, with their own refusal wording.
fn install_lock(launcher: &Launcher) -> Result<std::sync::MutexGuard<'_, ()>, String> {
    match launcher.install.try_lock() {
        Ok(guard) => Ok(guard),
        Err(TryLockError::Poisoned(p)) => Ok(p.into_inner()),
        Err(TryLockError::WouldBlock) => Err("an install is already running".into()),
    }
}

/// What the Vox Stream page shows: the version its channel offers and what is installed.
#[tauri::command]
async fn stream_state(app: AppHandle) -> Result<dl::VersionsState, String> {
    let platform = stream_platform()?;
    // Steam mode answers from the depot, as `versions_state` does.
    if let Some(folder) = steam_mode::here() {
        return Ok(steam_mode::stream_state(&folder?));
    }
    let (dirs, channel) = stream_dirs(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let config = dl::config();
        dl::state(
            config.as_ref().map_err(Clone::clone),
            &dirs,
            &channel,
            platform,
        )
    })
    .await
    .map_err(|e| fail(&app, "stream check", e))
}

/// Installs the version Vox Stream's channel points at. Like `install_channel`: one install at a
/// time, and none while the stream runs, since an install replaces the files it is using.
#[tauri::command]
async fn install_stream(app: AppHandle) -> Result<(), String> {
    if steam_mode::managed() {
        return Err(steam_mode::STEAM_FILES.to_string());
    }
    let platform = stream_platform()?;
    let (dirs, channel) = stream_dirs(&app)?;
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let launcher = handle.state::<Launcher>();
        let _one_at_a_time = install_lock(&launcher)?;
        if launcher.stream.is_running() {
            return Err("close Stream before installing".to_string());
        }
        let config = dl::config()?;
        let index = config.fetch_index(&dirs)?;
        let id = dl::channel_version(&index, &channel, platform)?.id.clone();
        log_line(
            &handle,
            &format!("installing Stream {id} for {}", platform.as_str()),
        );
        let note = dl::install_version(&config, &dirs, &index, &id, platform, &|progress| {
            let _ = handle.emit("stream-install-progress", progress);
        })?;
        match note {
            Some(note) => log_line(&handle, &format!("installed {id}; tidying failed: {note}")),
            None => log_line(&handle, &format!("installed Stream {id}")),
        }
        Ok(())
    })
    .await
    .map_err(|e| fail(&app, "stream install", e))?
    .map_err(|e| fail(&app, "stream install", e))
}

/// Starts the installed Vox Stream version of its channel, in its version folder. The checks are
/// those of `start_game` (the index is read and checked, the kept manifest matches its pin), but
/// there is no profile, no launch token and no protocol check: the stream speaks no world protocol.
/// Its settings are in its own folder (`stream_settings`). Answers the id started without the index
/// (offline), if that is how it went.
#[tauri::command]
async fn start_stream(app: AppHandle) -> Result<Option<String>, String> {
    let platform = stream_platform()?;
    let (dirs, channel) = stream_dirs(&app)?;
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<Option<String>, String> {
        let launcher = handle.state::<Launcher>();
        let _one_at_a_time = install_lock(&launcher)?;
        if launcher.stream.is_running() {
            return Err("Stream is already running".to_string());
        }
        if let Some(folder) = steam_mode::here() {
            return start_steam_stream(&launcher, &folder?, &handle);
        }
        let config = dl::config()?;
        let log = |m: &str| log_line(&handle, m);
        let (id, manifest, offline) = resolve_version(&config, &dirs, &channel, platform, &log)?;
        let program = install::entry_path(&dirs.versions(), &manifest)
            .map_err(|e| format!("the entry is refused: {e}"))?;
        // The folder the stream's settings page edits (`stream_settings::folder`). It is made here
        // so the stream finds it on its first start; the version folder is never the stream's.
        let home = stream_settings::folder()?;
        std::fs::create_dir_all(&home)
            .map_err(|e| format!("could not make the stream's folder: {e}"))?;
        let cmd = game::stream_command(&program, &dirs.versions().join(&id), &home);
        // Recorded before the start, as for the game: the next install keeps this version.
        if let Err(e) = dl::record_started(&dirs, &channel, &id) {
            log(&format!("could not record the started version: {e}"));
        }
        launcher.stream.start(cmd, stream_sink(&handle))?;
        log(&format!("started Stream {id}"));
        Ok(offline.then_some(id))
    })
    .await
    .map_err(|e| fail(&app, "start Stream", e))?
    .map_err(|e| fail(&app, "start Stream", e))
}

/// What the Stream page says about the virtual camera on this system (its name, whether it is
/// there, and the one-time command on Linux).
#[tauri::command]
async fn stream_camera() -> stream_settings::CameraView {
    tauri::async_runtime::spawn_blocking(|| {
        stream_settings::camera_view(std::env::consts::OS, Path::new("/sys"))
    })
    .await
    .unwrap_or_else(|_| stream_settings::camera_view("", Path::new("/sys")))
}

/// Asks the stream this launcher started to close. Only one it started can be stopped here.
#[tauri::command]
fn stop_stream(app: AppHandle) -> Result<(), String> {
    let launcher = app.state::<Launcher>();
    launcher.stream.stop().map_err(|e| fail(&app, "stop Stream", e))
}

/// The stream's control address, the only link `open_stream_control` opens.
const STREAM_CONTROL_URL: &str = "http://127.0.0.1:7777/";

/// Opens the running stream's control page in the system browser. The page has no opener
/// permission, so the link is opened here, and only this fixed address can be.
#[tauri::command]
fn open_stream_control(app: AppHandle) -> Result<(), String> {
    open_link(&app, STREAM_CONTROL_URL).map_err(|e| fail(&app, "open the control page", e))
}

/// Whether a credential is kept, and the account's name.
#[tauri::command]
async fn account_state(app: AppHandle) -> Result<account::AccountState, String> {
    let root = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || account::state(&keychain(&root), &root))
        .await
        .map_err(|e| fail(&app, "account", e))
}

/// Signs in through the system browser; answers when the sign-in is done, cancelled or timed
/// out. One at a time.
#[tauri::command]
async fn sign_in(app: AppHandle) -> Result<account::AccountState, String> {
    let root = data_dir(&app)?;
    let handle = app.clone();
    let name = tauri::async_runtime::spawn_blocking(move || -> Result<String, String> {
        let api = account::Api::new(&dl::base_url())?;
        // Steam mode signs in with a Steam ticket when the `steam` feature is built; otherwise the
        // browser does, as it does outside Steam mode.
        // A steam.json that cannot be used is an error here too, not a fall back to the browser.
        let steam = match steam_mode::here() {
            Some(folder) => steam_mode::sign_in(&folder?, &keychain(&root), &api, &root),
            None => None,
        };
        let name = match steam {
            Some(done) => done?,
            None => {
                let open = |url: &str| open_link(&handle, url);
                let pending = handle.state::<account::Account>();
                account::sign_in_waiting(&pending, &keychain(&root), &api, &root, &open)?
            }
        };
        log_line(&handle, "signed in");
        Ok(name)
    })
    .await
    .map_err(|e| fail(&app, "sign-in", e))?
    .map_err(|e| fail(&app, "sign-in", e))?;
    // A link may have finished the sign-in while the window was behind the browser.
    focus_main(&app);
    Ok(account::AccountState {
        signed_in: true,
        name: Some(name),
    })
}

/// Signs in with a code shown here and allowed on another device (a phone): for Game Mode, where no
/// browser opens on this screen. The code and its QR code go to the page as the `pair-code` event;
/// answers when the sign-in is done, cancelled or timed out, as `sign_in` does.
#[tauri::command]
async fn sign_in_with_code(app: AppHandle) -> Result<account::AccountState, String> {
    let root = data_dir(&app)?;
    let handle = app.clone();
    let name = tauri::async_runtime::spawn_blocking(move || -> Result<String, String> {
        let api = account::Api::new(&dl::base_url())?;
        let pending = handle.state::<account::Account>();
        let show = |shown: account::PairShown| {
            let _ = handle.emit("pair-code", shown);
        };
        // ten minutes: as long as the directory keeps a pairing
        let name = account::sign_in_with_code(&pending, &keychain(&root), &api, &root, &show, std::time::Duration::from_secs(600))?;
        log_line(&handle, "signed in with a code");
        Ok(name)
    })
    .await
    .map_err(|e| fail(&app, "sign-in", e))?
    .map_err(|e| fail(&app, "sign-in", e))?;
    Ok(account::AccountState {
        signed_in: true,
        name: Some(name),
    })
}

/// Ends the sign-in that is waiting, if any.
#[tauri::command]
fn cancel_sign_in(pending: tauri::State<account::Account>) {
    pending.cancel();
}

/// Forgets the credential here and tells the server (a network failure does not stop it).
#[tauri::command]
async fn sign_out(app: AppHandle) -> Result<(), String> {
    let root = data_dir(&app)?;
    let result = tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let api = account::Api::new(&dl::base_url())?;
        account::sign_out(&keychain(&root), &api, &root)
    })
    .await
    .map_err(|e| fail(&app, "sign-out", e))?;
    let _ = app.emit("signed-out", ());
    log_line(&app, "signed out");
    result.map_err(|e| fail(&app, "sign-out", e))
}

/// One account route with the device credential (launcher-v2.md, "Signing in from the launcher"):
/// the directory answers the launcher's credential only on its allow-list, so these are the only
/// account reads and changes the launcher makes. A refused credential is signed out here and the
/// window is told, as after a sign-out elsewhere.
async fn directory_call(
    app: AppHandle,
    path: &'static str,
    body: Option<serde_json::Value>,
) -> Result<serde_json::Value, String> {
    let root = data_dir(&app)?;
    let handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let api = account::Api::new(&dl::base_url()).map_err(account::LaunchError::Failed)?;
        account::call(&keychain(&root), &api, &root, path, body.as_ref())
    })
    .await
    .map_err(|e| fail(&app, "account", e))?;
    match result {
        Ok(answer) => Ok(answer),
        Err(account::LaunchError::SignedOut) => {
            let _ = handle.emit("signed-out", ());
            Err(account::SIGNED_OUT.to_string())
        }
        Err(e) => Err(fail(&app, "account", e.message())),
    }
}

/// The account's character and name (`GET /api/me`).
#[tauri::command]
async fn account_profile(app: AppHandle) -> Result<serde_json::Value, String> {
    directory_call(app, "/api/me", None).await
}

/// The catalogue the character editor picks from: the characters and the wardrobe
/// (`GET /api/catalogue`).
#[tauri::command]
async fn account_catalogue(app: AppHandle) -> Result<serde_json::Value, String> {
    directory_call(app, "/api/catalogue", None).await
}

/// Saves the account's character (`PUT /api/character`): `{ model, wear }`. The directory checks
/// the model and one item per slot, and its words come back as the error.
#[tauri::command]
async fn account_set_character(
    app: AppHandle,
    character: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let root = data_dir(&app)?;
    let handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let api = account::Api::new(&dl::base_url()).map_err(account::LaunchError::Failed)?;
        account::call_put(&keychain(&root), &api, &root, "/api/character", &character)
    })
    .await
    .map_err(|e| fail(&app, "account", e))?;
    match result {
        Ok(answer) => Ok(answer),
        Err(account::LaunchError::SignedOut) => {
            let _ = handle.emit("signed-out", ());
            Err(account::SIGNED_OUT.to_string())
        }
        Err(e) => Err(fail(&app, "account", e.message())),
    }
}

/// What the account holds (`GET /api/inventory`): coins, deeds, keys, banners, trophies, the
/// wardrobe, and the bag the worlds keep (`bag`, null when the host cannot be asked).
#[tauri::command]
async fn account_inventory(app: AppHandle) -> Result<serde_json::Value, String> {
    directory_call(app, "/api/inventory", None).await
}

/// Arranges the bag (`PUT /api/inventory/bag`): `{ slots, hand, belt }`. The world's host checks it
/// and the directory refuses it while the player is in a world; their words come back as the error.
#[tauri::command]
async fn account_set_bag(app: AppHandle, layout: serde_json::Value) -> Result<serde_json::Value, String> {
    let root = data_dir(&app)?;
    let handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let api = account::Api::new(&dl::base_url()).map_err(account::LaunchError::Failed)?;
        account::call_put(&keychain(&root), &api, &root, "/api/inventory/bag", &layout)
    })
    .await
    .map_err(|e| fail(&app, "account", e))?;
    match result {
        Ok(answer) => Ok(answer),
        Err(account::LaunchError::SignedOut) => {
            let _ = handle.emit("signed-out", ());
            Err(account::SIGNED_OUT.to_string())
        }
        Err(e) => Err(fail(&app, "account", e.message())),
    }
}

/// A catalogue portrait (`portraits/<name>.png`) as a `data:` URI, for the editor's grid. The
/// page cannot load images from the site, so the launcher fetches them; the path is checked.
#[tauri::command]
async fn catalogue_portrait(app: AppHandle, path: String) -> Result<String, String> {
    let url_path = character::portrait_url_path(&path).ok_or("not a catalogue portrait")?;
    tauri::async_runtime::spawn_blocking(move || {
        let api = account::Api::new(&dl::base_url())?;
        let bytes = account::public_file(&api, &url_path, character::PORTRAIT_MAX)?;
        character::data_uri(&bytes).ok_or_else(|| "the portrait is not a PNG".to_string())
    })
    .await
    .map_err(|e| fail(&app, "account", e))?
    .map_err(|e| fail(&app, "account", e))
}

/// The preview's session cache (`character::Cache`). Fetches happen outside its lock.
fn preview_cache() -> &'static std::sync::Mutex<character::Cache> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<character::Cache>> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(character::Cache::new(character::CACHE_MAX)))
}

/// A file for the editor's 3D preview, as bytes: a character's or a wardrobe item's GLB, or the
/// fit tables (`character::preview_file` says which paths). Kept in memory for the session.
#[tauri::command]
async fn catalogue_file(app: AppHandle, path: String) -> Result<tauri::ipc::Response, String> {
    let (url_path, cap, kind) = character::preview_file(&path).ok_or("not a catalogue file")?;
    let held = preview_cache().lock().unwrap_or_else(|e| e.into_inner()).get(&path);
    if let Some(bytes) = held {
        return Ok(tauri::ipc::Response::new(bytes.as_ref().clone()));
    }
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        let api = account::Api::new(&dl::base_url())?;
        let bytes = account::public_file(&api, &url_path, cap)?;
        if !character::preview_bytes_ok(kind, &bytes) {
            return Err("the file is not what its name says".to_string());
        }
        Ok(bytes)
    })
    .await
    .map_err(|e| fail(&app, "account", e))?
    .map_err(|e| fail(&app, "account", e))?;
    let shared = std::sync::Arc::new(bytes);
    preview_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .put(&path, shared.clone());
    Ok(tauri::ipc::Response::new(shared.as_ref().clone()))
}

/// The account's launchers, newest first (`GET /api/launcher/devices`).
#[tauri::command]
async fn account_devices(app: AppHandle) -> Result<serde_json::Value, String> {
    directory_call(app, "/api/launcher/devices", None).await
}

/// Friends, requests, crews and the presence switch (`GET /api/people`). The worlds' addresses are
/// made absolute here, since a profile keeps only a ws:// or wss:// address.
#[tauri::command]
async fn people(app: AppHandle) -> Result<serde_json::Value, String> {
    let mut answer = directory_call(app, "/api/people", None).await?;
    resolve_worlds(&dl::base_url(), &mut answer);
    Ok(answer)
}

/// A world's address as a ws:// or wss:// URL. The directory names a world by its path on its own
/// site (`/w/7781/ws`), so it is joined to `base` first; an absolute address is kept, with http(s)
/// turned into ws(s). `None` when it is not a URL at all.
fn world_address(base: &str, url: &str) -> Option<String> {
    let mut joined = url::Url::parse(base).ok()?.join(url).ok()?;
    let scheme = match joined.scheme() {
        "http" => "ws",
        "https" => "wss",
        "ws" | "wss" => return Some(joined.to_string()),
        _ => return None,
    };
    joined.set_scheme(scheme).ok()?;
    Some(joined.to_string())
}

/// Rewrites the `url` of each friend's `where` and each crew's raid in the directory's answer with
/// `world_address`. A world with no usable address keeps no `url`, so no Join is offered for it.
fn resolve_worlds(base: &str, people: &mut serde_json::Value) {
    let fix = |slot: Option<&mut serde_json::Value>| {
        let Some(slot) = slot else { return };
        let resolved = slot
            .as_str()
            .and_then(|u| world_address(base, u))
            .map_or(serde_json::Value::Null, serde_json::Value::String);
        *slot = resolved;
    };
    if let Some(friends) = people.get_mut("friends").and_then(|f| f.as_array_mut()) {
        for friend in friends {
            if let Some(where_) = friend.get_mut("where").filter(|w| w.is_object()) {
                fix(where_.get_mut("url"));
            }
        }
    }
    if let Some(crews) = people.get_mut("crews").and_then(|c| c.as_array_mut()) {
        for crew in crews {
            if let Some(raid) = crew.get_mut("raid").filter(|r| r.is_object()) {
                fix(raid.get_mut("url"));
            }
        }
    }
}

/// The directory route each friends, crew and presence action posts to. The page names an action,
/// never a path, so the window cannot reach a route that is not on this list.
fn social_path(action: &str) -> Option<&'static str> {
    Some(match action {
        "befriend" => "/api/friends",
        "answer_friend" => "/api/friends/answer",
        "unfriend" => "/api/friends/remove",
        "new_crew" => "/api/crews",
        "invite" => "/api/crews/invite",
        "answer_invite" => "/api/crews/answer",
        "leave_crew" => "/api/crews/leave",
        "presence" => "/api/privacy",
        _ => return None,
    })
}

/// Posts one friends, crew or presence action with the page's JSON body.
#[tauri::command]
async fn social_action(
    app: AppHandle,
    action: String,
    body: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let path = social_path(&action).ok_or_else(|| "that is not a friends action".to_string())?;
    directory_call(app, path, Some(body)).await
}

/// Opens one of the site's pages in the system browser. The launcher does not change names,
/// passwords or devices itself (those stay on the site, cookie only), so the page links there.
#[tauri::command]
fn open_site(app: AppHandle, page: String) -> Result<(), String> {
    let path = match page.as_str() {
        "account" => "/",
        "friends" => "/friends",
        _ => return Err("that is not a page the launcher opens".to_string()),
    };
    let url = format!("{}{path}", dl::base_url().trim_end_matches('/'));
    open_link(&app, &url).map_err(|e| fail(&app, "open", e))
}

/// The game's release notes (`notes.rs`): for `version` (the one the channel offers), or the
/// newest game release when there is none. Kept notes answer when GitHub cannot be reached.
#[tauri::command]
async fn release_notes(app: AppHandle, version: Option<String>) -> Result<notes::ReleaseNotes, String> {
    let dir = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || notes::notes_or_cache(&dir, version.as_deref(), notes::fetch))
        .await
        .map_err(|e| fail(&app, "release notes", e))?
        .map_err(|e| fail(&app, "release notes", e))
}

/// Opens a game release's page on GitHub. The address is built here from a checked tag.
#[tauri::command]
fn open_release_page(app: AppHandle, tag: String) -> Result<(), String> {
    let url = notes::release_page(&tag).ok_or_else(|| "that is not a game version".to_string())?;
    open_link(&app, &url).map_err(|e| fail(&app, "open", e))
}

/// Whether this copy is an AppImage that can install itself, and whether it is installed.
#[tauri::command]
fn self_install_state(app: AppHandle) -> Result<selfinstall::State, String> {
    // Not an AppImage: nothing to show. Checked before HOME is read, which is usually unset on Windows.
    let Some(source) = selfinstall::appimage_source() else {
        return Ok(selfinstall::State::unavailable());
    };
    let home = selfinstall::home_dir().map_err(|e| fail(&app, "install state", e))?;
    let data = data_dir(&app)?;
    Ok(selfinstall::state(&home, &data, Some(&source)))
}

/// Copies this AppImage into the home and writes its desktop entry and icon. A different file
/// already at the install path is replaced only when the page asks with `replace`.
#[tauri::command]
async fn install_self(app: AppHandle, replace: bool) -> Result<selfinstall::Outcome, String> {
    let source = selfinstall::appimage_source()
        .ok_or_else(|| "this launcher is not an AppImage".to_string())?;
    let home = selfinstall::home_dir().map_err(|e| fail(&app, "install", e))?;
    let data = data_dir(&app)?;
    let extracting = selfinstall::started_extracting();
    let result = tauri::async_runtime::spawn_blocking(move || {
        selfinstall::install(
            &home,
            &data,
            &source,
            replace,
            extracting,
            &selfinstall::register_scheme,
        )
    })
    .await
    .map_err(|e| fail(&app, "install", e))?;
    let outcome = result.map_err(|e| fail(&app, "install", e))?;
    log_line(
        &app,
        match outcome {
            selfinstall::Outcome::Installed => "installed on this computer",
            selfinstall::Outcome::Exists => "a different launcher is at the install path; kept",
        },
    );
    Ok(outcome)
}

/// Deletes what the install recorded, and nothing else.
#[tauri::command]
fn remove_self_install(app: AppHandle) -> Result<(), String> {
    let home = selfinstall::home_dir().map_err(|e| fail(&app, "remove", e))?;
    let data = data_dir(&app)?;
    selfinstall::remove(&home, &data).map_err(|e| fail(&app, "remove", e))?;
    // Our art in Steam's grid folder goes too; art the person chose stays (steam_art::remove).
    match steam_art::remove(&home) {
        Ok(0) => {}
        Ok(n) => log_line(&app, &format!("took {n} Steam library images out")),
        Err(e) => log_line(&app, &format!("Steam library art not removed: {e}")),
    }
    log_line(&app, "removed from this computer");
    Ok(())
}

/// Copies the Steam library art in for any non-Steam shortcut that starts this launcher
/// (`steam_art`). The shortcut is matched by its program: this AppImage, the installed copy, this
/// program, or a file named `vox-launcher…`.
#[cfg(target_os = "linux")]
fn place_steam_art(app: &AppHandle) {
    let Ok(home) = selfinstall::home_dir() else {
        return;
    };
    let mut ours = vec![selfinstall::image_path(&home)];
    ours.extend(selfinstall::appimage_source());
    ours.extend(std::env::current_exe().ok());
    match steam_art::place(&home, &ours) {
        Ok(0) => {}
        Ok(n) => log_line(app, &format!("added {n} Steam library images (shown after Steam restarts)")),
        Err(e) => log_line(app, &format!("Steam library art not added: {e}")),
    }
}

/// Opens a link in the system browser (or hands it to Steam). On Linux, in an AppImage or the
/// Steam depot's wrapper, `xdg-open` runs with the launcher's own library path taken out, so the
/// system's browser loads the system's libraries (`selfinstall::open_command`); elsewhere, or when
/// `xdg-open` cannot start, the opener plugin does it.
fn open_link(app: &AppHandle, url: &str) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let env: Vec<_> = std::env::vars_os().collect();
        if let Some(mut cmd) = selfinstall::open_command(url, &env)
            && let Ok(mut child) = cmd
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
        {
            // reaped on its own thread, so no zombie is left behind
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            return Ok(());
        }
    }
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}

/// The address that asks Steam for its on-screen keyboard (Game Mode, a focused text field).
const STEAM_KEYBOARD: &str = "steam://open/keyboard";

/// Asks Steam to open its on-screen keyboard. The page has no opener permission, so the link is
/// opened here, and only this fixed address can be.
#[tauri::command]
fn open_steam_keyboard(app: AppHandle) -> Result<(), String> {
    open_link(&app, STEAM_KEYBOARD).map_err(|e| fail(&app, "keyboard", e))
}

/// Brings the window forward, for a `vox://` link or a second start.
fn focus_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// A `vox://` link: the window comes forward, and the link finishes the pending sign-in only if
/// it carries that sign-in's state. Any other link does nothing more. The log has the link's
/// host only: the old `vox://login/<token>` form has a token in its path.
fn handle_link(app: &AppHandle, link: &str) {
    focus_main(app);
    let took = app.state::<account::Account>().deliver(link);
    let what = if took {
        "finished the sign-in"
    } else {
        "ignored"
    };
    log_line(app, &format!("link {} {what}", account::link_label(link)));
}

/// The site's address that opens the report form for a bug (`/?report=bug`, apps/site). Built
/// here, not taken from the page, so the page cannot make the launcher open any address.
fn report_url(base: &str) -> String {
    format!("{}/?report=bug", base.trim_end_matches('/'))
}

/// The report form with a bundle's id on it (`&support=S-XXXXXXXX`; the form reads it, the
/// directory checks it). The id must already be checked by `game::parse_support_id`.
fn report_url_with_support(base: &str, id: &str) -> String {
    format!("{}/?report=bug&support={id}", base.trim_end_matches('/'))
}

/// Opens the site's report form in the system browser, for after a crash. With a support id (the
/// page passes the one a send got), the form opens with that bundle on it.
#[tauri::command]
fn open_report(app: AppHandle, support: Option<String>) -> Result<(), String> {
    let base = dl::base_url();
    let url = match support.as_deref() {
        None => report_url(&base),
        Some(text) => match game::parse_support_id(text) {
            Some(id) => report_url_with_support(&base, &id),
            None => return Err(fail(&app, "report", "not a support id")),
        },
    };
    open_link(&app, &url).map_err(|e| fail(&app, "report", e))
}

/// The folder the selected profile's game uses: where its `vox.log` and its crash records are.
fn game_home(app: &AppHandle) -> Result<PathBuf, String> {
    let root = data_dir(app)?;
    let book = {
        let launcher = app.state::<Launcher>();
        let _store = store_lock(&launcher);
        profiles::load(&root, &|m| log_line(app, m))
    };
    match book.selected() {
        Some(p) => Ok(profiles::home_for(p, &game::player_dir()?)),
        None => game::player_dir(),
    }
}

/// The last lines of the game's own log, `vox.log` in the folder the selected profile uses.
#[tauri::command]
fn game_log_tail(app: AppHandle) -> Result<String, String> {
    let home = game_home(&app)?;
    game::log_tail(&home, game::LOG_LINES).map(|text| scrub_text(&text))
}

/// One crash record as the Diagnostics page lists it: when, how the run ended, the build, and the
/// record's message and place, scrubbed of the player's names and folders.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct CrashView {
    time: u64,
    /// how the run ended, in the words the report uses (`last_exit`)
    ended: &'static str,
    commit: String,
    message: String,
    location: String,
    /// the player dismissed it, or a report was sent after it
    seen: bool,
}

/// What the Diagnostics page shows: the game's crash records (newest first), the reports this
/// launcher sent or failed to send, and whether a report would carry the signed-in account.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Diagnostics {
    crashes: Vec<CrashView>,
    sends: Vec<reports::Entry>,
    signed_in: bool,
}

/// The most crash records the page lists.
const CRASHES_SHOWN: usize = 30;
/// The longest crash message shown, in characters.
const MESSAGE_SHOWN: usize = 400;

/// The crash records of the game folder `home`, newest first, scrubbed.
fn crash_views(home: &Path) -> Vec<CrashView> {
    let seen_until = vox_support::crash::seen_until(home);
    let homes = vox_support::scrub::Homes::from_env(home, &std::env::temp_dir());
    let mut records = vox_support::crash::pending(home);
    records.sort_by_key(|r| std::cmp::Reverse(r.time));
    records
        .into_iter()
        .take(CRASHES_SHOWN)
        .map(|r| {
            let r = r.scrubbed(&homes);
            CrashView {
                time: r.time,
                ended: r.kind.last_exit().word(),
                commit: r.commit.chars().take(12).collect(),
                message: scrub(&r.message).chars().take(MESSAGE_SHOWN).collect(),
                location: scrub(&r.location),
                seen: r.time <= seen_until,
            }
        })
        .collect()
}

/// The Diagnostics page's data. Reads files only; sends nothing.
#[tauri::command(async)]
fn diagnostics(app: AppHandle) -> Result<Diagnostics, String> {
    let root = data_dir(&app)?;
    Ok(Diagnostics { crashes: game_home(&app).map(|h| crash_views(&h)).unwrap_or_default(), sends: reports::load(&root), signed_in: signed_in_credential(&app).is_some() })
}

/// Sends a report now, from the Diagnostics page: the bundle of the game's folder, with the
/// signed-in credential when there is one (so it is tied to the account), and answers with its id.
/// The crash records it held are marked seen, and the outcome joins the list either way. No browser
/// opens. A command is `async` since reading and scrubbing the logs would stall the window.
#[tauri::command(async)]
fn diagnostics_send(app: AppHandle) -> Result<String, String> {
    let home = game_home(&app)?;
    let newest = vox_support::crash::latest(&vox_support::crash::pending(&home)).map(|r| r.time);
    let sent = game::support_bundle(&home).and_then(|bytes| game::send_support(&dl::base_url(), &bytes, signed_in_credential(&app).as_deref()));
    keep_report(&app, &sent.clone().map_err(|e| scrub(&e)), reports::How::Manual);
    let id = sent.map_err(|e| fail(&app, "support send", e))?;
    if let Some(time) = newest {
        if let Err(e) = vox_support::crash::mark_seen(&home, time) {
            log_line(&app, &scrub(&format!("could not remember the sent record: {e}")));
        }
    }
    Ok(id)
}

/// Dismisses crash records up to `time` (the newest the page drew): they are remembered as seen.
#[tauri::command(async)]
fn diagnostics_dismiss(app: AppHandle, time: u64) -> Result<(), String> {
    let home = game_home(&app)?;
    vox_support::crash::mark_seen(&home, time).map_err(|e| format!("could not remember the dismissal: {e}"))
}

/// Saves a copy of the bundle a report would send to `support/vox-support-<time>.zip` in the
/// player's folder, to read first or to keep, and answers with that path.
#[tauri::command(async)]
fn support_save(app: AppHandle) -> Result<String, String> {
    let home = game_home(&app)?;
    let bytes = game::support_bundle(&home)?;
    let path = game::support_path(&home, game::now_secs());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(&path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path.display().to_string())
}

/// Opens the folder the bundles are saved in, in the system's file manager.
#[tauri::command(async)]
fn support_open_folder(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let dir = game_home(&app)?.join("support");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    app.opener()
        .open_path(dir.display().to_string(), None::<&str>)
        .map_err(|e| e.to_string())
}

/// Whether the run about to start is sent when it stops, and as what: with `auto_reports` on, or a
/// capture asked for on the next launch (`prefs`).
fn run_sends(root: &Path) -> (bool, reports::How) {
    let p = prefs::load(root);
    (p.sends(), if p.capture_next { reports::How::Capture } else { reports::How::Automatic })
}

/// After a run the launcher sends the report of: sends it (`prefs::auto_send`), logs its id and
/// keeps it in the list Settings shows (`reports`), so the id is not only in the log. Tells the
/// page, which refreshes that list.
fn auto_send_report(app: &AppHandle, started: SystemTime, how: reports::How) {
    let result = game_home(app).and_then(|home| prefs::auto_send(&dl::base_url(), &home, started, signed_in_credential(app).as_deref()));
    let outcome = match result {
        Ok(Some(id)) => {
            log_line(app, &format!("sent the game's report on its own: {id}"));
            Some(Ok(id))
        }
        Ok(None) => {
            log_line(app, "the run left no report to send");
            None
        }
        Err(e) => {
            let e = scrub(&format!("could not send the game's report: {e}"));
            log_line(app, &e);
            Some(Err(e))
        }
    };
    if let Some(outcome) = outcome {
        keep_report(app, &outcome, how);
    }
}

/// Puts a send's outcome in the list, and tells the page.
fn keep_report(app: &AppHandle, outcome: &Result<String, String>, how: reports::How) {
    if let Ok(root) = data_dir(app) {
        if let Err(e) = reports::record(&root, reports::entry(outcome, how, game::now_secs())) {
            log_line(app, &scrub(&format!("could not keep the report in the list: {e}")));
        }
    }
    let _ = app.emit("reports-changed", ());
}

/// The reports sent from here, newest first (`reports`).
#[tauri::command]
fn list_sent_reports(app: AppHandle) -> Result<Vec<reports::Entry>, String> {
    Ok(reports::load(&data_dir(&app)?))
}

/// The launcher's own preferences (`prefs`).
#[tauri::command]
fn get_launcher_prefs(app: AppHandle) -> Result<prefs::Prefs, String> {
    Ok(prefs::load(&data_dir(&app)?))
}

/// Saves the launcher's own preferences. Answers with them as read back.
#[tauri::command]
fn save_launcher_prefs(app: AppHandle, prefs: prefs::Prefs) -> Result<prefs::Prefs, String> {
    let root = data_dir(&app)?;
    prefs::save(&root, &prefs)?;
    log_line(
        &app,
        &format!("auto reports {}, capture on the next launch {}", if prefs.auto_reports { "on" } else { "off" }, if prefs.capture_next { "on" } else { "off" }),
    );
    Ok(prefs::load(&root))
}

/// The profiles and which one is selected.
#[tauri::command]
fn list_profiles(app: AppHandle, launcher: tauri::State<Launcher>) -> Result<profiles::Profiles, String> {
    let root = data_dir(&app)?;
    let _store = store_lock(&launcher);
    Ok(profiles::load(&root, &|m| log_line(&app, m)))
}

/// Adds a profile (an empty id) or replaces one, after the checks. Answers with all of them.
#[tauri::command]
fn save_profile(
    app: AppHandle,
    launcher: tauri::State<Launcher>,
    profile: profiles::Profile,
) -> Result<profiles::Profiles, String> {
    let root = data_dir(&app)?;
    let _store = store_lock(&launcher);
    profiles::upsert(&root, profile, &|m| log_line(&app, m))
}

/// Deletes a profile, never the last one.
#[tauri::command]
fn delete_profile(
    app: AppHandle,
    launcher: tauri::State<Launcher>,
    id: String,
) -> Result<profiles::Profiles, String> {
    let root = data_dir(&app)?;
    let _store = store_lock(&launcher);
    profiles::delete(&root, &id, &|m| log_line(&app, m))
}

/// Makes a profile the one Play uses.
#[tauri::command]
fn select_profile(
    app: AppHandle,
    launcher: tauri::State<Launcher>,
    id: String,
) -> Result<profiles::Profiles, String> {
    let root = data_dir(&app)?;
    let _store = store_lock(&launcher);
    profiles::select(&root, &id, &|m| log_line(&app, m))
}

/// Clears the note that lists the installations whose graphics were not moved.
#[tauri::command]
fn dismiss_not_moved(app: AppHandle, launcher: tauri::State<Launcher>) -> Result<profiles::Profiles, String> {
    let root = data_dir(&app)?;
    let _store = store_lock(&launcher);
    profiles::dismiss_not_moved(&root, &|m| log_line(&app, m))
}

/// The folder the game keeps its settings in for a profile: its game folder, else the player's
/// folder (the rule `start_channel` uses for `VOX_HOME`).
fn settings_folder(app: &AppHandle, launcher: &Launcher, profile_id: &str) -> Result<PathBuf, String> {
    let book = {
        let _store = store_lock(launcher);
        profiles::load(&data_dir(app)?, &|m| log_line(app, m))
    };
    settings::folder_for(&book, profile_id, &game::player_dir()?)
}

/// The settings the game keeps in a profile's folder: graphics, controls and voice.
#[tauri::command]
fn get_game_settings(
    app: AppHandle,
    launcher: tauri::State<Launcher>,
    profile_id: String,
) -> Result<settings::Loaded, String> {
    let dir = settings_folder(&app, &launcher, &profile_id)?;
    Ok(settings::load(&dir))
}

/// Checks and saves the sections of a profile's game settings the page edited. Answers with the files read back.
#[tauri::command]
fn save_game_settings(
    app: AppHandle,
    launcher: tauri::State<Launcher>,
    profile_id: String,
    changes: settings::Changes,
) -> Result<settings::Loaded, String> {
    let dir = settings_folder(&app, &launcher, &profile_id)?;
    save_settings_in(&launcher, &dir, changes).map_err(|e| fail(&app, "save settings", e))
}

/// The part of `save_game_settings` that can be tested without the app. Not while the game runs:
/// it saves these files itself and would overwrite the change, or be read half-written. The
/// install lock is the one `start_channel` holds until the start is recorded, so a start cannot
/// begin during the write.
fn save_settings_in(
    launcher: &Launcher,
    dir: &std::path::Path,
    changed: settings::Changes,
) -> Result<settings::Loaded, String> {
    let _one_at_a_time = match launcher.install.try_lock() {
        Ok(guard) => guard,
        Err(TryLockError::Poisoned(p)) => p.into_inner(),
        Err(TryLockError::WouldBlock) => {
            return Err("the game is starting or an install is running; try again".into());
        }
    };
    if launcher.game.is_running() {
        return Err("close the game before changing its settings".to_string());
    }
    settings::save(dir, changed)
}

/// The stream's settings the launcher edits (the allow-list), from its folder. Secrets and other
/// lines are not in the answer. Async: the running probe and the file read block.
#[tauri::command]
async fn get_stream_settings(app: AppHandle) -> Result<stream_settings::View, String> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<stream_settings::View, String> {
        let dir = stream_settings::folder()?;
        // True while the stream this launcher started runs, before its control page answers.
        let started_here = handle.state::<Launcher>().stream.is_running();
        stream_settings::load(&dir, stream_settings::is_running(started_here))
    })
    .await
    .map_err(|e| fail(&app, "stream settings", e))?
}

/// Checks and saves the stream settings the page edited, then answers with the file read back.
/// Async, as `get_stream_settings`: the probe and the write block.
#[tauri::command]
async fn save_stream_settings(
    app: AppHandle,
    changes: std::collections::BTreeMap<String, String>,
) -> Result<stream_settings::View, String> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<stream_settings::View, String> {
        let dir = stream_settings::folder()?;
        // See `get_stream_settings`.
        let running = stream_settings::is_running(handle.state::<Launcher>().stream.is_running());
        stream_settings::save(&dir, &changes, running)
            .map_err(|e| fail(&handle, "save stream settings", e))?;
        stream_settings::load(&dir, running)
    })
    .await
    .map_err(|e| fail(&app, "save stream settings", e))?
}

/// The default packs the game ships with, for what the launcher starts. Steam mode: the depot's
/// `game/` folder. Otherwise the folder of the version the selected installation would start. None
/// installed (or no profile): no default packs, and the page says they come with the game.
fn default_packs(root: &Path, log: &dyn Fn(&str)) -> Vec<packs::PackInfo> {
    let game = match steam_mode::here() {
        Some(Ok(folder)) => folder.dir.join("game"),
        Some(Err(_)) => return Vec::new(),
        None => match installed_game_folder(root, log) {
            Some(folder) => folder,
            None => return Vec::new(),
        },
    };
    packs::builtin(&game, log)
}

/// The folder of the version the selected installation's channel would start: the version it
/// last started, if that still checks out (`dl::load_offline`), else the newest installed version
/// (the last of `install::installed`, which sorts ids as text, so v0.10 sorts before v0.9; few versions
/// are kept, so this is close enough for showing the default packs).
fn installed_game_folder(root: &Path, log: &dyn Fn(&str)) -> Option<PathBuf> {
    let dirs = dl::Dirs::new(root.to_path_buf());
    let channel = profiles::load(root, log).selected()?.channel.clone();
    let versions = dirs.versions();
    if let Some(platform) = Platform::current()
        && let Ok((id, _)) = dl::load_offline(&dirs, &channel, platform)
    {
        return Some(versions.join(id));
    }
    install::installed(&versions).pop().map(|id| versions.join(id))
}

/// The default packs the game ships with, then the installed resource packs.
#[tauri::command]
fn list_packs(app: AppHandle, launcher: tauri::State<Launcher>) -> Result<Vec<packs::PackInfo>, String> {
    let root = data_dir(&app)?;
    let _store = store_lock(&launcher);
    let mut all = default_packs(&root, &|m| log_line(&app, m));
    all.extend(packs::list(&root));
    Ok(all)
}

/// Asks for a resource pack zip with the system's file dialog, checks it and installs it.
/// Answers None when the dialog is closed without a choice.
#[tauri::command]
async fn add_pack(app: AppHandle) -> Result<Option<packs::PackInfo>, String> {
    use tauri_plugin_dialog::DialogExt;
    let root = data_dir(&app)?;
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<Option<packs::PackInfo>, String> {
        // The dialog blocks, so it is opened here and not on the main thread.
        let Some(chosen) = handle
            .dialog()
            .file()
            .add_filter("Resource pack (zip)", &["zip"])
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = chosen.into_path().map_err(|e| e.to_string())?;
        let launcher = handle.state::<Launcher>();
        let _store = store_lock(&launcher);
        let info = packs::add_file(&root, &path)?;
        log_line(&handle, &format!("added the pack {} {}", info.id, info.version));
        Ok(Some(info))
    })
    .await
    .map_err(|e| fail(&app, "add pack", e))?
    .map_err(|e| fail(&app, "add pack", e))
}

/// Deletes a resource pack and drops it from every profile. Not while the game runs: it may be
/// reading the pack.
#[tauri::command]
fn remove_pack(
    app: AppHandle,
    launcher: tauri::State<Launcher>,
    hash: String,
) -> Result<profiles::Profiles, String> {
    let root = data_dir(&app)?;
    // A default pack comes with the game: refused before anything else is checked.
    {
        let _store = store_lock(&launcher);
        packs::check_not_builtin(&default_packs(&root, &|m| log_line(&app, m)), &hash)?;
    }
    // The install lock is the one start_channel holds from its check until the start is recorded,
    // so the running check below cannot race a start.
    let _one_at_a_time = match launcher.install.try_lock() {
        Ok(guard) => guard,
        Err(TryLockError::Poisoned(p)) => p.into_inner(),
        Err(TryLockError::WouldBlock) => {
            return Err("the game is starting or an install is running; try again".into());
        }
    };
    if launcher.game.is_running() {
        return Err("close the game before removing a pack".to_string());
    }
    let _store = store_lock(&launcher);
    let book = profiles::remove_pack(&root, &hash, &|m| log_line(&app, m))
        .map_err(|e| fail(&app, "remove pack", e))?;
    log_line(&app, "removed a pack");
    Ok(book)
}

/// The collections the directory offers (`GET /api/collections`): approved packs with worn items,
/// characters or emotes, newest first. Public, so it needs no sign-in.
#[tauri::command]
async fn list_collections(app: AppHandle) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(|| collections::offered(&dl::base_url()))
        .await
        .map_err(|e| fail(&app, "collections", e))?
        .map_err(|e| fail(&app, "collections", e))
}

/// Installs a collection from the directory by its hash, turns it on in the selected profile and
/// answers the packs, as the page shows them. A newer version of an id that is already installed
/// takes the older one's place in every profile, and the older one is removed (not while the game
/// runs: it may be reading it).
#[tauri::command]
async fn install_collection(
    app: AppHandle,
    launcher: tauri::State<'_, Launcher>,
    hash: String,
) -> Result<Vec<packs::PackInfo>, String> {
    let root = data_dir(&app)?;
    if launcher.game.is_running() {
        return Err("close the game before changing collections".to_string());
    }
    let (r2, h2) = (root.clone(), hash.clone());
    let info = tauri::async_runtime::spawn_blocking(move || collections::install(&r2, &dl::base_url(), &h2))
        .await
        .map_err(|e| fail(&app, "collections", e))?
        .map_err(|e| fail(&app, "collections", e))?;
    let _store = store_lock(&launcher);
    let older: Vec<String> = packs::list(&root).into_iter().filter(|p| p.id == info.id && p.hash != info.hash).map(|p| p.hash).collect();
    profiles::enable_pack(&root, &info.hash, &older, &|m| log_line(&app, m)).map_err(|e| fail(&app, "collections", e))?;
    for old in &older {
        let _ = packs::remove(&root, old);
    }
    log_line(&app, &format!("installed the collection {} {}", info.id, info.version));
    let mut all = default_packs(&root, &|m| log_line(&app, m));
    all.extend(packs::list(&root));
    Ok(all)
}

/// The worn items, characters and emotes of the installed collections, for the Wardrobe page.
#[tauri::command]
fn list_look_parts(app: AppHandle, launcher: tauri::State<Launcher>) -> Result<Vec<packs::LookParts>, String> {
    let root = data_dir(&app)?;
    let _store = store_lock(&launcher);
    Ok(packs::look_parts_all(&root))
}

/// [`scrub`] for several lines: each line on its own, so line breaks stay.
fn scrub_text(text: &str) -> String {
    text.lines().map(scrub).collect::<Vec<_>>().join("\n")
}

pub fn run() {
    // First: the webview reads the environment when it starts, and no thread is running yet.
    steam_mode::prepare_env();
    tauri::Builder::default()
        // First, so a second start hands its link to the running launcher and quits.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            focus_main(app);
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(Launcher::default())
        .manage(account::Account::default())
        .setup(|app| {
            use tauri_plugin_deep_link::DeepLinkExt;
            // An unbundled debug run has no installed scheme handler of its own.
            #[cfg(all(debug_assertions, target_os = "linux"))]
            app.deep_link().register_all()?;
            let handle = app.handle().clone();
            // Library art for a non-Steam shortcut to this launcher (the Steam Deck's usual way).
            // Off the main thread and best effort: Steam may not be installed at all.
            #[cfg(target_os = "linux")]
            {
                let handle = app.handle().clone();
                std::thread::spawn(move || place_steam_art(&handle));
            }
            app.deep_link().on_open_url(move |event| {
                for url in event.urls() {
                    handle_link(&handle, url.as_str());
                }
            });
            // The link the launcher was started with (Windows and Linux pass it as an argument).
            if let Ok(Some(urls)) = app.deep_link().get_current() {
                for url in urls {
                    handle_link(app.handle(), url.as_str());
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            launcher_info,
            check_update,
            install_update,
            versions_state,
            install_channel,
            start_game,
            game_log_tail,
            diagnostics,
            diagnostics_send,
            diagnostics_dismiss,
            support_save,
            support_open_folder,
            open_report,
            get_launcher_prefs,
            save_launcher_prefs,
            list_sent_reports,
            list_profiles,
            save_profile,
            delete_profile,
            select_profile,
            dismiss_not_moved,
            get_game_settings,
            save_game_settings,
            get_stream_settings,
            save_stream_settings,
            stream_state,
            install_stream,
            start_stream,
            stop_stream,
            stream_camera,
            open_stream_control,
            list_packs,
            add_pack,
            remove_pack,
            list_collections,
            install_collection,
            list_look_parts,
            account_state,
            sign_in,
            sign_in_with_code,
            cancel_sign_in,
            sign_out,
            account_profile,
            account_catalogue,
            account_set_character,
            account_inventory,
            account_set_bag,
            catalogue_portrait,
            catalogue_file,
            account_devices,
            people,
            social_action,
            open_site,
            release_notes,
            open_release_page,
            open_steam_keyboard,
            self_install_state,
            install_self,
            remove_self_install
        ])
        .run(tauri::generate_context!())
        .expect("error while running the Vox launcher");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn conf() -> serde_json::Value {
        serde_json::from_str(CONFIG).expect("tauri.conf.json parses")
    }

    #[test]
    fn csp_has_no_eval_and_only_the_ipc_origin() {
        let csp = conf()["app"]["security"]["csp"]
            .as_str()
            .expect("csp is a string")
            .to_string();
        assert!(!csp.contains("unsafe-eval"), "csp allows eval: {csp}");
        for token in csp.split_whitespace() {
            if token.contains("://") {
                let token = token.trim_end_matches(';');
                assert_eq!(token, "http://ipc.localhost", "remote source in csp: {csp}");
            }
        }
    }

    #[test]
    fn global_tauri_is_off_and_frontend_is_local() {
        let c = conf();
        assert_eq!(c["app"]["withGlobalTauri"].as_bool(), Some(false));
        let dist = c["build"]["frontendDist"].as_str().expect("frontendDist");
        assert!(!dist.contains("://"), "frontendDist is remote: {dist}");
        assert!(!dist.starts_with('/'), "frontendDist is absolute: {dist}");
        assert!(c["build"].get("devUrl").is_none(), "devUrl is set");
    }

    #[test]
    fn updater_endpoint_is_the_launcher_channel() {
        let c = conf();
        let endpoints: Vec<&str> = c["plugins"]["updater"]["endpoints"]
            .as_array()
            .expect("endpoints")
            .iter()
            .map(|v| v.as_str().expect("endpoint string"))
            .collect();
        assert_eq!(endpoints, vec!["https://vox.fail/dl/launcher/latest.json"]);
    }

    #[test]
    fn capabilities_allow_exactly_the_launcher_commands() {
        let cap: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json"))
                .expect("capability parses");
        let mut got: Vec<&str> = cap["permissions"]
            .as_array()
            .expect("permissions")
            .iter()
            .map(|v| v.as_str().expect("permission string"))
            .collect();
        got.sort_unstable();
        let mut want = vec![
            "core:app:default",
            "core:event:default",
            "core:window:default",
            "allow-launcher-info",
            "allow-check-update",
            "allow-install-update",
            "allow-versions-state",
            "allow-install-channel",
            "allow-start-game",
            "allow-game-log-tail",
            "allow-support-save",
            "allow-support-open-folder",
            "allow-open-report",
            "allow-list-profiles",
            "allow-save-profile",
            "allow-delete-profile",
            "allow-select-profile",
            "allow-get-game-settings",
            "allow-save-game-settings",
            "allow-get-stream-settings",
            "allow-save-stream-settings",
            "allow-stream-state",
            "allow-install-stream",
            "allow-start-stream",
            "allow-list-packs",
            "allow-add-pack",
            "allow-remove-pack",
            "allow-list-collections",
            "allow-install-collection",
            "allow-list-look-parts",
            "allow-account-state",
            "allow-sign-in",
            "allow-sign-in-with-code",
            "allow-cancel-sign-in",
            "allow-sign-out",
            "allow-dismiss-not-moved",
            "allow-account-profile",
            "allow-account-catalogue",
            "allow-account-set-character",
            "allow-account-inventory",
            "allow-account-set-bag",
            "allow-catalogue-portrait",
            "allow-catalogue-file",
            "allow-account-devices",
            "allow-people",
            "allow-social-action",
            "allow-open-site",
            "allow-release-notes",
            "allow-open-release-page",
            "allow-open-steam-keyboard",
            "allow-self-install-state",
            "allow-install-self",
            "allow-remove-self-install",
            "allow-get-launcher-prefs",
            "allow-save-launcher-prefs",
            "allow-list-sent-reports",
            "allow-diagnostics",
            "allow-diagnostics-send",
            "allow-diagnostics-dismiss",
            "allow-stop-stream",
            "allow-stream-camera",
            "allow-open-stream-control",
        ];
        want.sort_unstable();
        assert_eq!(got, want);
    }

    /// The names in build.rs's `commands(&[...])` list: the launcher's own commands.
    fn build_commands(build: &str) -> Vec<String> {
        let start = build
            .find("commands(&[")
            .expect("build.rs lists its commands");
        let block = &build[start..];
        let block = &block[..block.find(']').expect("the command list ends")];
        // the quoted names are every second piece when the text is split on quotes
        block
            .split('"')
            .skip(1)
            .step_by(2)
            .map(str::to_string)
            .collect()
    }

    /// The names passed to `invoke` in api.ts, with or without a type (`invoke<T>("name")`).
    /// Plugin calls (`plugin:event|listen`) are not the launcher's commands, so they are left out.
    fn invoked_commands(api: &str) -> Vec<String> {
        let mut names = Vec::new();
        let mut rest = api;
        while let Some(i) = rest.find("invoke") {
            rest = &rest[i + "invoke".len()..];
            let mut after = rest;
            if let Some(generic) = after.strip_prefix('<') {
                let Some(end) = generic.find('>') else { break };
                after = &generic[end + 1..];
            }
            let Some(args) = after.strip_prefix('(').and_then(|a| a.strip_prefix('"')) else {
                continue;
            };
            let Some(end) = args.find('"') else { break };
            let name = &args[..end];
            if !name.contains('|') && !name.contains(':') {
                names.push(name.to_string());
            }
            rest = &args[end..];
        }
        names
    }

    #[test]
    fn build_rs_api_ts_and_capability_name_the_same_commands() {
        let build = include_str!("../build.rs");
        let api = include_str!("../../../apps/launcher/src/api.ts");
        let commands = build_commands(build);
        let invoked = invoked_commands(api);
        assert!(!commands.is_empty(), "no commands found in build.rs");
        assert!(!invoked.is_empty(), "no invoke calls found in api.ts");
        for name in &invoked {
            assert!(
                commands.contains(name),
                "api.ts invokes {name}, which build.rs does not list"
            );
        }
        let cap: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json"))
                .expect("capability parses");
        let perms: Vec<&str> = cap["permissions"]
            .as_array()
            .expect("permissions")
            .iter()
            .map(|v| v.as_str().expect("permission string"))
            .collect();
        for name in &commands {
            let perm = format!("allow-{}", name.replace('_', "-"));
            assert!(
                perms.contains(&perm.as_str()),
                "build.rs lists {name}, but the capability has no {perm}"
            );
        }
        for perm in perms.iter().filter(|p| !p.starts_with("core:")) {
            let name = perm
                .strip_prefix("allow-")
                .unwrap_or_else(|| panic!("capability entry {perm} is neither core: nor allow-"));
            assert!(
                commands.contains(&name.replace('-', "_")),
                "capability entry {perm} names no build.rs command"
            );
        }
    }

    #[test]
    fn a_directory_world_path_becomes_a_ws_address_on_its_site() {
        // The directory sends a world as its path on the site (deploy/vox-directory.service).
        assert_eq!(
            world_address("https://vox.fail", "/w/7781/ws").as_deref(),
            Some("wss://vox.fail/w/7781/ws")
        );
        // An absolute address is kept, http(s) becoming ws(s); a local server stays local.
        assert_eq!(
            world_address("https://vox.fail", "wss://vox.fail/w/home/ws").as_deref(),
            Some("wss://vox.fail/w/home/ws")
        );
        assert_eq!(
            world_address("http://127.0.0.1:7700", "/w/1/ws").as_deref(),
            Some("ws://127.0.0.1:7700/w/1/ws")
        );
        assert_eq!(world_address("https://vox.fail", "http://[bad"), None);
        assert_eq!(world_address("https://vox.fail", "ftp://vox.fail/x"), None);
    }

    #[test]
    fn the_people_answer_gets_its_world_addresses_resolved() {
        let mut people = serde_json::json!({
            "friends": [
                {"name": "Ada", "where": {"name": "Home", "url": "/w/7781/ws"}},
                {"name": "Theo", "where": {"name": "a dungeon", "url": null}},
                {"name": "Mo", "where": null}
            ],
            "crews": [{"id": 1, "raid": {"world_name": "Crypt", "url": "/w/9/ws"}}]
        });
        resolve_worlds("https://vox.fail", &mut people);
        assert_eq!(people["friends"][0]["where"]["url"], "wss://vox.fail/w/7781/ws");
        assert!(people["friends"][1]["where"]["url"].is_null());
        assert!(people["friends"][2]["where"].is_null());
        assert_eq!(people["crews"][0]["raid"]["url"], "wss://vox.fail/w/9/ws");
    }

    #[test]
    fn the_friends_actions_reach_only_their_routes() {
        assert_eq!(social_path("befriend"), Some("/api/friends"));
        assert_eq!(social_path("answer_friend"), Some("/api/friends/answer"));
        assert_eq!(social_path("leave_crew"), Some("/api/crews/leave"));
        assert_eq!(social_path("presence"), Some("/api/privacy"));
        // A route the device credential is not allowed on, and an empty name, are refused here.
        assert_eq!(social_path("/api/launcher/signout"), None);
        assert_eq!(social_path("password"), None);
        assert_eq!(social_path(""), None);
    }

    #[test]
    fn placeholder_key_turns_updates_off() {
        assert!(!pubkey_usable(None));
        assert!(!pubkey_usable(Some("")));
        assert!(!pubkey_usable(Some("  ")));
        assert!(!pubkey_usable(Some(PLACEHOLDER_PUBKEY)));
        assert!(pubkey_usable(Some("dW50cnVzdGVkIGNvbW1lbnQ6")));
    }

    #[test]
    fn the_report_address_is_the_sites_form() {
        assert_eq!(report_url("https://vox.fail"), "https://vox.fail/?report=bug");
        assert_eq!(report_url("http://127.0.0.1:7700/"), "http://127.0.0.1:7700/?report=bug");
    }

    #[test]
    fn a_steam_game_start_is_refused_before_any_token_or_index_is_read() {
        let launcher = Launcher::default();
        let _install = launcher.install.lock().unwrap_or_else(|e| e.into_inner());
        let folder = steam_mode::Folder {
            dir: PathBuf::new(),
            steam: steam_mode::Steam {
                app_id: 1,
                game: "game/vox-client".into(),
                stream: None,
            },
        };
        let sink: Arc<dyn Fn(game::Event) + Send + Sync> = Arc::new(|_| {});
        let err = start_steam_game(
            &launcher,
            Path::new(""),
            &folder,
            sink,
            &|| panic!("no token is asked while an install holds the lock"),
            &|_| {},
        )
        .unwrap_err();
        assert_eq!(err, "an install is running");
        assert!(!launcher.game.is_running());
    }

    #[test]
    fn a_steam_game_start_with_no_program_in_the_depot_is_refused_before_the_token() {
        // The depot has no program at `game/vox-client`: the start stops there, before the token
        // is asked, and nothing is recorded or downloaded.
        let root = std::env::temp_dir().join(format!("vox-steam-start-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("make the test folder");
        let folder = steam_mode::Folder {
            dir: root.clone(),
            steam: steam_mode::Steam {
                app_id: 1,
                game: "game/vox-client".into(),
                stream: None,
            },
        };
        let launcher = Launcher::default();
        let sink: Arc<dyn Fn(game::Event) + Send + Sync> = Arc::new(|_| {});
        let err = start_steam_game(
            &launcher,
            &root,
            &folder,
            sink,
            &|| panic!("no token is asked without a profile"),
            &|_| {},
        )
        .unwrap_err();
        let _ = std::fs::remove_dir_all(&root);
        assert!(err.starts_with("the game program is not in this install"), "{err}");
        assert!(!launcher.game.is_running());
    }

    #[test]
    fn the_page_knows_the_words_a_start_is_refused_with() {
        // api.ts matches these to check the channel again in place of showing an error.
        let api = include_str!("../../../apps/launcher/src/api.ts");
        for (name, words) in [("UPDATE_FIRST", dl::UPDATE_FIRST), ("NOT_READY", dl::NOT_READY)] {
            assert!(
                api.contains(&format!("const {name} = \"{words}\";")),
                "api.ts does not have {name} as dl.rs spells it"
            );
        }
    }

    #[test]
    fn a_start_is_refused_while_an_install_holds_the_lock() {
        let launcher = Launcher::default();
        let _install = launcher.install.lock().unwrap_or_else(|e| e.into_inner());
        let sink: Arc<dyn Fn(game::Event) + Send + Sync> = Arc::new(|_| {});
        // The lock is checked first, so no network or file is touched on this path.
        let err = start_channel(
            &launcher,
            &dl::Dirs::new(PathBuf::new()),
            Platform::WindowsX64,
            sink,
            &|| panic!("no token is asked while an install holds the lock"),
            &|_| {},
        )
        .unwrap_err();
        assert_eq!(err, "an install is running");
        assert!(!launcher.game.is_running());
    }

    #[test]
    fn the_deep_link_scheme_is_vox_and_no_plugin_is_given_to_the_page() {
        let c = conf();
        assert_eq!(
            c["plugins"]["deep-link"]["desktop"]["schemes"],
            serde_json::json!(["vox"])
        );
        let cap = include_str!("../capabilities/default.json");
        for plugin in [
            "opener",
            "dialog",
            "deep-link",
            "single-instance",
            "updater",
            "keyring",
        ] {
            assert!(
                !cap.contains(&format!("{plugin}:")),
                "the page may use {plugin}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn settings_are_not_saved_while_the_game_runs() {
        let dir = std::env::temp_dir().join(format!("vox-launcher-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let changed = settings::Changes {
            graphics: Some(settings::GraphicsForm { detail: Some("mobile".into()), ..Default::default() }),
            ..Default::default()
        };
        let launcher = Launcher::default();
        // idle: saved
        assert!(save_settings_in(&launcher, &dir, changed.clone()).is_ok());
        assert!(dir.join("settings.toml").exists());
        std::fs::remove_file(dir.join("settings.toml")).unwrap();
        // an install or a start holds the lock: refused
        {
            let _install = launcher.install.lock().unwrap_or_else(|e| e.into_inner());
            assert!(save_settings_in(&launcher, &dir, changed.clone()).is_err());
        }
        // running: refused
        let sink: Arc<dyn Fn(game::Event) + Send + Sync> = Arc::new(|_| {});
        let mut cmd = std::process::Command::new("sh");
        cmd.args(["-c", "sleep 1"]);
        launcher.game.start(cmd, sink).unwrap();
        let err = save_settings_in(&launcher, &dir, changed).unwrap_err();
        assert!(err.contains("close the game"), "{err}");
        assert!(!dir.join("settings.toml").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn stop_closes_the_running_program_and_refuses_when_nothing_runs() {
        let launcher = Launcher::default();
        assert!(launcher.stream.stop().is_err());
        let sink: Arc<dyn Fn(game::Event) + Send + Sync> = Arc::new(|_| {});
        let mut cmd = std::process::Command::new("sh");
        cmd.args(["-c", "sleep 30"]);
        launcher.stream.start(cmd, sink).unwrap();
        assert!(launcher.stream.stop().is_ok());
        for _ in 0..100 {
            if !launcher.stream.is_running() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("it was still running after stop");
    }

    #[test]
    fn the_launcher_is_not_updated_while_a_game_runs() {
        let launcher = Launcher::default();
        assert!(refuse_update_while_running(&launcher).is_ok());
        let sink: Arc<dyn Fn(game::Event) + Send + Sync> = Arc::new(|_| {});
        let mut cmd = std::process::Command::new("sh");
        cmd.args(["-c", "sleep 1"]);
        launcher.stream.start(cmd, sink.clone()).unwrap();
        let err = refuse_update_while_running(&launcher).unwrap_err();
        assert!(err.contains("Stream"), "{err}");
        let mut cmd = std::process::Command::new("sh");
        cmd.args(["-c", "sleep 1"]);
        launcher.game.start(cmd, sink).unwrap();
        let err = refuse_update_while_running(&launcher).unwrap_err();
        assert!(err.contains("close the game"), "{err}");
    }

    #[test]
    fn the_update_meter_reports_each_percent_once() {
        let mut meter = UpdateMeter::default();
        let first = meter.add(10, Some(1000)).expect("the first chunk is reported");
        assert_eq!(first, UpdateProgress { downloaded: 10, total: Some(1000) });
        // still 1%
        assert!(meter.add(5, Some(1000)).is_none());
        assert_eq!(meter.add(5, Some(1000)).map(|p| p.downloaded), Some(20));
        assert_eq!(meter.add(980, Some(1000)).map(|p| p.downloaded), Some(1000));
        // no size: once per mebibyte, and a zero size counts as none
        let mut meter = UpdateMeter::default();
        assert!(meter.add(1, None).is_some());
        assert!(meter.add(1024 * 1024 - 2, Some(0)).is_none());
        assert_eq!(meter.add(1, None).map(|p| p.downloaded), Some(1024 * 1024));
    }

    #[test]
    fn the_report_link_carries_a_checked_support_id_only() {
        assert_eq!(report_url_with_support("https://vox.fail/", "S-0123ABCD"), "https://vox.fail/?report=bug&support=S-0123ABCD");
        assert!(game::parse_support_id("S-0123ABCD&x=1").is_none());
    }

    #[test]
    fn the_diagnostics_list_crashes_newest_first_scrubbed_and_marks_the_seen() {
        use vox_support::crash::{CrashRecord, Kind};
        let home = std::env::temp_dir().join(format!("vox-launcher-diag-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let record = |time: u64, message: String| CrashRecord {
            kind: Kind::Panic,
            time,
            commit: "0123456789abcdef".into(),
            thread: "main".into(),
            message,
            location: String::new(),
            frames: Vec::new(),
            backtrace: String::new(),
            log_tail: Vec::new(),
        };
        vox_support::crash::write_record(&home, &record(100, "old".into())).unwrap();
        vox_support::crash::write_record(&home, &record(200, format!("failed in {}/x ?token=abc", home.display()))).unwrap();
        vox_support::crash::mark_seen(&home, 100).unwrap();
        let views = crash_views(&home);
        assert_eq!(views.iter().map(|v| v.time).collect::<Vec<_>>(), vec![200, 100], "newest first");
        assert_eq!(views.iter().map(|v| v.seen).collect::<Vec<_>>(), vec![false, true]);
        assert_eq!(views[0].commit.len(), 12);
        assert!(!views[0].message.contains(&home.display().to_string()), "the folder is taken out: {}", views[0].message);
        assert!(!views[0].message.contains("token=abc"));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn scrub_text_keeps_the_line_breaks() {
        assert_eq!(scrub_text("a\nb?x=1\nc"), "a\nb\nc");
    }

    #[test]
    fn scrub_drops_query_and_fragment() {
        assert_eq!(
            scrub("failed https://vox.fail/dl/launcher/latest.json?token=abc#x now"),
            "failed https://vox.fail/dl/launcher/latest.json now"
        );
        assert_eq!(scrub("a\u{7}b"), "a b");
        assert_eq!(scrub("GET /dl/x?token=abc failed"), "GET /dl/x failed");
        assert_eq!(scrub("what? nothing"), "what? nothing");
    }

    /// With no profile file and no version started, the default packs come from the newest version
    /// that is installed (a folder with no `.ok` marker is not installed, so it is not counted).
    #[test]
    fn the_default_packs_come_from_the_newest_installed_version() {
        let root = crate::packs::tests::scratch("default-folder");
        let versions = root.join("versions");
        for id in ["v0.5.2", "v0.5.3"] {
            fs::create_dir_all(versions.join(id)).unwrap();
            fs::write(versions.join(format!("{id}.ok")), b"").unwrap();
        }
        // half installed: no marker, so never chosen
        fs::create_dir_all(versions.join("v0.9.0")).unwrap();
        let folder = installed_game_folder(&root, &|_| {}).expect("a version is installed");
        assert_eq!(folder, versions.join("v0.5.3"));
        let _ = fs::remove_dir_all(&root);
        let empty = crate::packs::tests::scratch("default-none");
        assert!(installed_game_folder(&empty, &|_| {}).is_none());
        let _ = fs::remove_dir_all(&empty);
    }
}
