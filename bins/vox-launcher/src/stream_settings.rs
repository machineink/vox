//! The stream's settings file (`stream_settings.txt`), read and changed by the launcher for the
//! Settings · Vox Stream section.
//!
//! The launcher edits only an allow-list of keys, each with its own check (the design's list,
//! docs/design/launcher-v2.md). Every other line, secrets such as `youtube_key` included, is kept
//! as it is and is never sent to the page. A save keeps the file's other lines in their order,
//! strips control characters from keys and values, refuses the whole save on the first bad value,
//! and is written with `vox_settings::write_atomic`: the stream rewrites the same file from its
//! control page, and a crash mid-write must not leave it cut short.
//!
//! A save is refused while the stream runs: one the launcher started, or anything that answers on
//! its control port. The control page is how to change settings then, because the stream keeps
//! its own values in memory and would write them back over a launcher's change.

use std::collections::{BTreeMap, BTreeSet};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;

use crate::game;

/// The settings file, in the stream's folder.
pub const FILE: &str = "stream_settings.txt";
/// The stream's control page (its `--port`, 7777 by default).
pub const CONTROL_PORT: u16 = 7777;
/// The longest a text value may be, in characters (the microphone's name).
const TEXT_MAX: usize = 128;
/// The longest a Twitch login may be, in characters.
const TWITCH_MAX: usize = 25;

/// How one allow-listed key is checked.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Check {
    /// A model name: `models/<name>.glb` or `<name>.glb`, in the form the stream's own list takes
    /// (`find_models`). Only the name's form is checked; the file is not looked up.
    Model,
    /// One of these names, spelt as the stream writes them.
    Name(&'static [&'static str]),
    /// An index from 0 to the given number (the stream's framings).
    Index(usize),
    /// `true` or `false`.
    Flag,
    /// A number from the first value to the second, inclusive.
    Number(f64, f64),
    /// Printable text of at most [`TEXT_MAX`] characters; empty means the default.
    Text,
    /// `<width>x<height>`, each from 160 to 4096 (the webcam's size).
    Size,
    /// A Twitch login (letters, digits, underscores), or empty for off.
    Twitch,
    /// A Kick channel name (letters, digits, `_` and `-`) or a chatroom number, or empty for off.
    Kick,
}

/// The keys the launcher edits, with their checks.
const KEYS: &[(&str, Check)] = &[
    ("model", Check::Model),
    (
        "background",
        Check::Name(&["green", "magenta", "studio", "transparent"]),
    ),
    ("framing", Check::Index(2)),
    (
        "lip_mode",
        Check::Name(&["Visemes", "Detailed", "Flap", "Volume", "Chatter"]),
    ),
    // The stream's own control clamps the gate to -80..-10 (controls/commands.rs), and a file it
    // wrote must load and save here.
    ("gate_db", Check::Number(-80.0, -10.0)),
    ("reactions", Check::Flag),
    ("bop", Check::Flag),
    ("auto_talk", Check::Flag),
    ("body_language", Check::Flag),
    ("hud", Check::Flag),
    ("webcam", Check::Flag),
    ("sleep_after", Check::Number(0.0, 600.0)),
    // The stream reads both from the file when the command line gives none (configure.rs).
    ("webcam_size", Check::Size),
    ("webcam_fps", Check::Number(5.0, 120.0)),
    ("mic", Check::Text),
    ("twitch_channel", Check::Twitch),
    ("kick_channel", Check::Kick),
];

/// What the page is shown: the allow-listed values the file sets, and a few facts for its
/// checklist. Nothing else from the file leaves the launcher.
#[derive(Serialize, Debug, Default, PartialEq, Eq)]
pub struct View {
    /// The settings file exists in the folder.
    pub found: bool,
    /// The allow-listed keys the file sets, by key.
    pub values: BTreeMap<String, String>,
    /// `vowels=` has a value: the microphone's vowels are calibrated.
    pub vowels: bool,
    /// The stream is running, so the page must not save.
    pub running: bool,
}

/// Removes control characters (a newline would write extra keys into the file) and surrounding
/// spaces. The stream's own `save_keys` strips the same characters from values.
fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_string()
}

/// Checks one cleaned value against its key's check. Returns the value as the file should hold it.
fn check_value(check: Check, value: &str) -> Result<String, String> {
    match check {
        Check::Model => {
            // the stream's own list (`find_models`): `.glb` files, minus two it hides
            let name = value.strip_prefix("models/").unwrap_or(value);
            let ok = name.ends_with(".glb")
                && name.len() > ".glb".len()
                && !name.contains(['/', '\\'])
                && !name.contains("..")
                && !name.contains("stepped")
                && name != "character_rigged.glb"
                && value.chars().count() <= TEXT_MAX;
            if ok {
                Ok(value.to_string())
            } else {
                Err("not a model the stream lists".into())
            }
        }
        Check::Name(names) => {
            if names.contains(&value) {
                Ok(value.to_string())
            } else {
                Err(format!("must be one of {}", names.join(", ")))
            }
        }
        Check::Index(max) => match value.parse::<usize>() {
            Ok(i) if i <= max => Ok(i.to_string()),
            _ => Err(format!("must be a number from 0 to {max}")),
        },
        Check::Flag => {
            if value == "true" || value == "false" {
                Ok(value.to_string())
            } else {
                Err("must be true or false".into())
            }
        }
        Check::Number(low, high) => match value.parse::<f64>() {
            Ok(n) if n.is_finite() && n >= low && n <= high => Ok(value.to_string()),
            _ => Err(format!("must be a number from {low} to {high}")),
        },
        Check::Text => {
            if value.chars().count() <= TEXT_MAX {
                Ok(value.to_string())
            } else {
                Err(format!("must be at most {TEXT_MAX} characters"))
            }
        }
        Check::Size => {
            let ok = value.split_once('x').is_some_and(|(w, h)| {
                let side = |t: &str| {
                    t.bytes().all(|b| b.is_ascii_digit())
                        && t.parse::<u32>().is_ok_and(|n| (160..=4096).contains(&n))
                };
                side(w) && side(h)
            });
            if ok {
                Ok(value.to_string())
            } else {
                Err("must look like 1280x720 (160 to 4096 each way)".into())
            }
        }
        Check::Twitch => {
            // the stream drops a leading '#' (`Chat::connect`)
            let login = value.trim_start_matches('#');
            let ok = login.len() <= TWITCH_MAX
                && login
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_');
            if ok {
                Ok(login.to_string())
            } else {
                Err("not a Twitch channel name".into())
            }
        }
        Check::Kick => {
            // the stream drops a leading '@'; a chatroom number is a u64 (`kick_chatroom`)
            let name = value.trim_start_matches('@');
            let number = !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit());
            let ok = if number {
                name.parse::<u64>().is_ok()
            } else {
                name.len() <= TEXT_MAX
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            };
            if ok {
                Ok(name.to_string())
            } else {
                Err("not a Kick channel name or chatroom number".into())
            }
        }
    }
}

/// The file's text with the changes applied. Pure, so each rule can be tested. Refuses the whole
/// edit on the first bad key or value; nothing is changed then.
pub fn edit(text: &str, changes: &BTreeMap<String, String>) -> Result<String, String> {
    let mut want: BTreeMap<String, String> = BTreeMap::new();
    for (key, value) in changes {
        let key = clean(key);
        let Some((name, check)) = KEYS.iter().find(|(k, _)| *k == key) else {
            return Err("not a setting the launcher edits".into());
        };
        let value = check_value(*check, &clean(value)).map_err(|why| format!("{name}: {why}"))?;
        // two spellings of one key (one with a control character) would fight over the line
        if want.insert(name.to_string(), value).is_some() {
            return Err(format!("{name}: given twice"));
        }
    }
    let mut out = String::new();
    let mut written = BTreeSet::new();
    for line in text.lines() {
        let key = line.split_once('=').map(|(k, _)| k.trim());
        match key.and_then(|k| want.get(k).map(|v| (k, v))) {
            Some((k, v)) => {
                // every line for the key takes the new value, so no stale copy is read later
                out.push_str(&format!("{k}={v}\n"));
                written.insert(k.to_string());
            }
            None => {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    for (name, value) in &want {
        if !written.contains(name) {
            out.push_str(&format!("{name}={value}\n"));
        }
    }
    Ok(out)
}

/// The page's view of the file's text. The last line for a key is the one that counts, as the
/// stream reads it.
fn view_of(found: bool, text: &str, running: bool) -> View {
    let mut values = BTreeMap::new();
    let mut vowels = false;
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let (k, v) = (k.trim(), clean(v));
        if k == "vowels" {
            vowels = !v.is_empty();
        } else if KEYS.iter().any(|(name, _)| *name == k) {
            values.insert(k.to_string(), v);
        }
    }
    View {
        found,
        values,
        vowels,
        running,
    }
}

/// The folder for the stream's files, by the stream's own rule (`applog::choose_dir`):
/// `VOX_STREAM_HOME` (or the old `VOX_STREAM_HOME`, `BLOCK_AVATAR_HOME`) is the folder; else `Stream/` in the Vox
/// folder, which is `VOX_HOME` or the player's folder. The program's own folder is never used, so
/// a portable copy is not edited. A relative path is ignored, as `game::player_dir_from` does:
/// the stream would resolve it against its own working folder. Pure: `player` is asked only when
/// the others are unset.
pub fn folder_from(
    stream_home: Option<PathBuf>,
    vox_home: Option<PathBuf>,
    player: impl FnOnce() -> Option<PathBuf>,
) -> Option<PathBuf> {
    let absolute = |p: Option<PathBuf>| p.filter(|p| p.is_absolute());
    if let Some(home) = absolute(stream_home) {
        return Some(home);
    }
    absolute(vox_home)
        .or_else(player)
        .map(|vox| vox.join("Stream"))
}

/// The stream's folder in this environment.
pub fn folder() -> Result<PathBuf, String> {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let stream_home = var("VOX_STREAM_HOME").or_else(|| var("VOX_AVATAR_HOME")).or_else(|| var("BLOCK_AVATAR_HOME"));
    let dir = folder_from(stream_home, var("VOX_HOME"), || game::player_dir().ok())
        .ok_or_else(|| "could not find the stream's folder".to_string())?;
    migrate_old_names(&dir);
    Ok(dir)
}

/// The stream was Vox Stream before it was named: its folder was `Avatar/` and its settings
/// file `stream_settings.txt`. Move them to the new names when only the old ones exist.
/// Best effort: a failure leaves the old files where they were.
pub fn migrate_old_names(dir: &Path) {
    if !dir.exists() {
        if let Some(old) = dir.parent().map(|p| p.join("Avatar")).filter(|o| o.is_dir()) {
            if dir.file_name().is_some_and(|n| n == "Stream") {
                let _ = std::fs::rename(old, dir);
            }
        }
    }
    let (old, new) = (dir.join("stream_settings.txt"), dir.join(FILE));
    if old.is_file() && !new.exists() {
        let _ = std::fs::rename(old, new);
    }
}

/// Whether the stream runs: `started_here` for one the launcher started, or anything answering on
/// the control port (the connection is accepted; the page itself is not read).
pub fn is_running(started_here: bool) -> bool {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, CONTROL_PORT));
    started_here || TcpStream::connect_timeout(&addr, Duration::from_millis(250)).is_ok()
}

/// The file's text in `dir`: empty when there is no file.
fn read_text(dir: &Path) -> Result<(bool, String), String> {
    match std::fs::read_to_string(dir.join(FILE)) {
        Ok(text) => Ok((true, text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((false, String::new())),
        Err(e) => Err(format!("could not read {FILE}: {e}")),
    }
}

/// The view of the settings in `dir`.
pub fn load(dir: &Path, running: bool) -> Result<View, String> {
    let (found, text) = read_text(dir)?;
    Ok(view_of(found, &text, running))
}

/// Saves the changes into `dir`'s settings file. Refused while the stream runs. A file is written
/// only when its text changed.
pub fn save(dir: &Path, changes: &BTreeMap<String, String>, running: bool) -> Result<(), String> {
    // one save at a time: each reads the file it then writes
    static WRITE: Mutex<()> = Mutex::new(());
    let _one = WRITE.lock().unwrap_or_else(|e| e.into_inner());
    if running {
        return Err("close Stream to change its settings, or use its control page".into());
    }
    let (_, text) = read_text(dir)?;
    let next = edit(&text, changes)?;
    if next == text {
        return Ok(());
    }
    vox_settings::write_atomic(dir, FILE, &next).map_err(|e| format!("could not write {FILE}: {e}"))
}

/// The one-time command that makes the Linux camera (needs the v4l2loopback package).
pub const LINUX_CAMERA_COMMAND: &str = "sudo modprobe v4l2loopback exclusive_caps=1 card_label=\"Vox Stream\"";
/// The camera name apps list on Linux (`card_label=`).
const LINUX_CAMERA_NAME: &str = "Vox Stream";

/// What the Stream page says about the virtual camera on this system.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct CameraView {
    /// The name apps list, or none where there is no camera.
    pub name: Option<String>,
    /// The camera is there now (on Windows, OBS's cannot be checked here, so it counts as there).
    pub ready: bool,
    /// One plain sentence for the page.
    pub note: String,
    /// A command to run once, when there is one.
    pub command: Option<String>,
}

/// The cameras the system lists: the names in `<sysfs>/class/video4linux/*/name`.
fn linux_camera_names(sysfs: &Path) -> Vec<String> {
    let mut names = Vec::new();
    if let Ok(dir) = std::fs::read_dir(sysfs.join("class/video4linux")) {
        for entry in dir.flatten() {
            if let Ok(text) = std::fs::read_to_string(entry.path().join("name")) {
                names.push(text.trim().to_string());
            }
        }
    }
    names
}

/// The camera view for `os` (`std::env::consts::OS`); `sysfs` is `/sys`. Pure, so each answer is
/// tested.
pub fn camera_view(os: &str, sysfs: &Path) -> CameraView {
    match os {
        "linux" => {
            let names = linux_camera_names(sysfs);
            let loaded = sysfs.join("module/v4l2loopback").exists();
            let command = Some(LINUX_CAMERA_COMMAND.to_string());
            let named = names.iter().any(|n| n == LINUX_CAMERA_NAME);
            let (ready, note, command) = if named {
                (true, "Ready. Apps list a camera called Vox Stream.", None)
            } else if loaded {
                (
                    false,
                    "A virtual camera is loaded, but it is not called Vox Stream. Unload it (sudo modprobe -r v4l2loopback), then run this:",
                    command,
                )
            } else {
                (
                    false,
                    "There is no Vox Stream camera yet. Install the v4l2loopback package, then run this once:",
                    command,
                )
            };
            CameraView {
                name: Some(LINUX_CAMERA_NAME.to_string()),
                ready,
                note: note.to_string(),
                command,
            }
        }
        "windows" => CameraView {
            name: Some("OBS Virtual Camera".to_string()),
            ready: true,
            note: "Windows uses the camera that OBS Studio installs. Turn off OBS's own virtual camera while Stream runs.".to_string(),
            command: None,
        },
        _ => CameraView {
            name: None,
            ready: false,
            note: "This system has no virtual camera for Stream yet.".to_string(),
            command: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changes(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("vox-launcher-stream-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn stream_settings_keeps_other_lines_order_and_secrets() {
        let text = "model=models/dog.glb\nyoutube_key=SECRET\n# a note\nmic=Old\nunknown line\nlip_mode=Flap\n";
        let out = edit(text, &changes(&[("mic", "New"), ("hud", "false")])).unwrap();
        assert_eq!(
            out,
            "model=models/dog.glb\nyoutube_key=SECRET\n# a note\nmic=New\nunknown line\nlip_mode=Flap\nhud=false\n"
        );
    }

    #[test]
    fn stream_settings_view_never_sends_secrets_or_unknown_lines() {
        let text = "youtube_key=SECRET\nmic=Desk\nwhatever=1\nvowels=0.1,0.2\n";
        let view = view_of(true, text, false);
        assert_eq!(view.values.get("mic").map(String::as_str), Some("Desk"));
        assert!(!view.values.contains_key("youtube_key"));
        assert!(!view.values.contains_key("whatever"));
        assert!(view.vowels);
        let json = serde_json::to_string(&view).unwrap();
        assert!(!json.contains("SECRET"), "{json}");
        assert!(!json.contains("whatever"), "{json}");
    }

    #[test]
    fn stream_settings_vowels_need_a_value() {
        assert!(!view_of(true, "vowels=\n", false).vowels);
        assert!(!view_of(false, "", false).vowels);
    }

    #[test]
    fn stream_settings_strips_control_characters_from_keys_and_values() {
        let out = edit("", &changes(&[("mi\u{7}c", "a\nb\u{1b}c")])).unwrap();
        assert_eq!(out, "mic=abc\n");
    }

    #[test]
    fn stream_settings_refuses_a_key_it_does_not_edit() {
        assert!(edit("", &changes(&[("youtube_key", "x")])).is_err());
        assert!(edit("", &changes(&[("unknown", "x")])).is_err());
        // a control character cannot make an allowed key out of a secret
        assert!(edit("", &changes(&[("youtube\u{0}_key", "x")])).is_err());
    }

    #[test]
    fn stream_settings_refuses_two_spellings_of_one_key() {
        assert!(edit("", &changes(&[("mic", "a"), ("mi\u{7}c", "b")])).is_err());
    }

    #[test]
    fn stream_settings_checks_each_key_at_its_limits() {
        let long = "x".repeat(TEXT_MAX + 1);
        let ok_text = "x".repeat(TEXT_MAX);
        let twenty_five = "a".repeat(25);
        let twenty_six = "a".repeat(26);
        let cases: &[(&str, &str, bool)] = &[
            ("gate_db", "-80", true),
            ("gate_db", "-10", true),
            ("gate_db", "-80.5", false),
            ("gate_db", "-9.9", false),
            ("gate_db", "nan", false),
            ("sleep_after", "0", true),
            ("sleep_after", "600", true),
            ("sleep_after", "601", false),
            ("sleep_after", "-1", false),
            ("framing", "2", true),
            ("framing", "3", false),
            ("framing", "-1", false),
            ("hud", "true", true),
            ("hud", "yes", false),
            ("webcam", "1", false),
            ("webcam_size", "1280x720", true),
            ("webcam_size", "160x4096", true),
            ("webcam_size", "159x720", false),
            ("webcam_size", "1280x4097", false),
            ("webcam_size", "1280", false),
            ("webcam_size", "-1280x720", false),
            ("webcam_fps", "60", true),
            ("webcam_fps", "4", false),
            ("webcam_fps", "121", false),
            ("reactions", "false", true),
            ("bop", "TRUE", false),
            ("auto_talk", "false", true),
            ("body_language", "true", true),
            ("background", "green", true),
            ("background", "blue", false),
            ("lip_mode", "Flap", true),
            ("lip_mode", "flap", false),
            ("model", "models/dog.glb", true),
            ("model", "dog.glb", true),
            ("model", "../dog.glb", false),
            ("model", "models/dog.exe", false),
            ("model", "models/.glb", false),
            ("model", "models/stepped_dog.glb", false),
            ("model", "models/character_rigged.glb", false),
            ("twitch_channel", "", true),
            ("twitch_channel", "#Some_Name1", true),
            ("twitch_channel", "bad name", false),
            ("twitch_channel", twenty_five.as_str(), true),
            ("twitch_channel", twenty_six.as_str(), false),
            ("kick_channel", "chat-room", true),
            ("kick_channel", "@chatroom", true),
            ("kick_channel", "12345", true),
            ("kick_channel", "bad/name", false),
            ("kick_channel", "99999999999999999999999", false),
            ("mic", "", true),
            ("mic", ok_text.as_str(), true),
            ("mic", long.as_str(), false),
        ];
        for (key, value, ok) in cases {
            let got = edit("", &changes(&[(*key, *value)]));
            assert_eq!(got.is_ok(), *ok, "{key}={value}: {got:?}");
        }
    }

    #[test]
    fn stream_settings_refuses_the_whole_save_on_one_bad_value() {
        let dir = scratch("whole");
        let bad = changes(&[("hud", "false"), ("gate_db", "-5")]);
        assert!(save(&dir, &bad, false).is_err());
        assert!(!dir.join(FILE).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stream_settings_save_writes_once_and_leaves_no_temporary_file() {
        let dir = scratch("write");
        std::fs::write(dir.join(FILE), "model=models/dog.glb\nyoutube_key=SECRET\n").unwrap();
        save(&dir, &changes(&[("mic", "Desk")]), false).unwrap();
        let got = std::fs::read_to_string(dir.join(FILE)).unwrap();
        assert_eq!(got, "model=models/dog.glb\nyoutube_key=SECRET\nmic=Desk\n");
        // the same change again: nothing is written, and no temporary file is left behind
        save(&dir, &changes(&[("mic", "Desk")]), false).unwrap();
        let names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into())
            .collect();
        assert_eq!(names, vec![FILE.to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stream_settings_refused_while_the_stream_runs() {
        let dir = scratch("running");
        let c = changes(&[("mic", "Desk")]);
        let err = save(&dir, &c, true).unwrap_err();
        assert!(err.contains("control page"), "{err}");
        assert!(!dir.join(FILE).exists());
        assert!(load(&dir, true).unwrap().running);
        assert!(!load(&dir, false).unwrap().running);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stream_settings_folder_follows_the_streams_rule() {
        let stream = PathBuf::from("/a/stream-home");
        let vox = PathBuf::from("/v/vox");
        let player = PathBuf::from("/p/vox");
        assert_eq!(
            folder_from(Some(stream.clone()), Some(vox.clone()), || Some(
                player.clone()
            )),
            Some(stream)
        );
        assert_eq!(
            folder_from(None, Some(vox.clone()), || Some(player.clone())),
            Some(vox.join("Stream"))
        );
        assert_eq!(
            folder_from(None, None, || Some(player.clone())),
            Some(player.join("Stream"))
        );
        assert_eq!(folder_from(None, None, || None), None);
        // a relative path is ignored, as in game::player_dir_from
        assert_eq!(
            folder_from(Some(PathBuf::from("rel")), Some(vox.clone()), || None),
            Some(vox.join("Stream"))
        );
        assert_eq!(
            folder_from(None, Some(PathBuf::from("rel")), || Some(player.clone())),
            Some(player.join("Stream"))
        );
        assert_eq!(folder_from(Some(PathBuf::from("rel")), None, || None), None);
    }

    #[test]
    fn camera_view_says_what_each_system_has() {
        let dir = scratch("camera");
        let video = dir.join("class/video4linux/video10");
        std::fs::create_dir_all(&video).unwrap();
        // nothing loaded
        let v = camera_view("linux", &dir);
        assert!(!v.ready);
        assert_eq!(v.command.as_deref(), Some(LINUX_CAMERA_COMMAND));
        assert!(v.note.contains("no Vox Stream camera"));
        // loaded under another name
        std::fs::write(video.join("name"), "Dummy video device\n").unwrap();
        std::fs::create_dir_all(dir.join("module/v4l2loopback")).unwrap();
        let v = camera_view("linux", &dir);
        assert!(!v.ready);
        assert!(v.note.contains("not called Vox Stream"));
        // named right
        std::fs::write(video.join("name"), "Vox Stream\n").unwrap();
        let v = camera_view("linux", &dir);
        assert!(v.ready);
        assert_eq!(v.name.as_deref(), Some("Vox Stream"));
        assert_eq!(v.command, None);
        // the other systems
        assert_eq!(camera_view("windows", &dir).name.as_deref(), Some("OBS Virtual Camera"));
        assert!(!camera_view("macos", &dir).ready);
        assert_eq!(camera_view("macos", &dir).name, None);
    }
}
