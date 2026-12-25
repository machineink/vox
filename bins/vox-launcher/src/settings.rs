//! The game's own settings files in a profile's game folder (`settings.toml` graphics,
//! `controls.json` bindings, `voice.json`), viewed and changed through the `vox-settings` crate so
//! the launcher and the game read and write the same files.
//!
//! The page can send anything, so a save checks every field first and refuses the whole save on
//! the first bad one; nothing is written then. The game saves these files itself, so `lib.rs`
//! refuses a save while it runs. The page sends only the sections the player edited, and a file is
//! written only when its content changed, so a save from the graphics form leaves the controls and
//! voice files as the game last wrote them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use vox_settings::{
    BRIGHTNESS_STOPS, CONTROLS_FILE, Controls, Display, FPS_LIMITS, Graphics, SETTINGS_FILE, Settings, VOICE_FILE,
    VOICE_NEARBY, VOICE_PARTY, Voice, WINDOW_MODES,
};

use crate::profiles::{self, Profiles};

/// The most inputs one action may have on one device.
const INPUTS_MAX: usize = 8;
/// The longest a device name may be, in characters.
const DEVICE_MAX: usize = 128;
/// The layout of default bindings the launcher's lists stand for: the game's `LAYOUT` in
/// `bindings.rs` (a test reads it). A file saved here is written with it, because the game runs
/// its migration (which puts back wheel and voice bindings the player cleared) on older files.
const CONTROLS_LAYOUT: u32 = 3;

/// The actions `controls.json` may name (`vox_world::input::Action::ALL`, by variant name).
pub const ACTIONS: &[&str] = &[
    "Forward", "Backward", "Left", "Right", "Jump", "Down", "Sprint", "Break", "Place", "Pick", "HotbarNext", "HotbarPrev",
    "Inventory", "Menu", "Chat", "View", "Fly", "Confirm", "Back", "TabNext", "TabPrev", "Alternate", "QuickWheel",
    "EmoteWheel", "LockOn", "PushToTalk", "VoiceChannel", "BuildMode", "CombatMode", "QuickUse", "Journal",
];

/// The key names after `key:` (`vox_world::input::bindings`' `KEYS`).
pub const KEYS: &[&str] = &[
    "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y",
    "Z", "0", "Space", "Enter", "Esc", "Backspace", "Tab", "Shift", "Right Shift", "Ctrl", "Right Ctrl", "Alt", "Caps Lock",
    "Page Up", "Page Down", "Home", "End", "Insert", "Delete", "Up", "Down", "Left", "Right", "`", "-", "=", "[", "]", ";", "'",
    ",", ".", "/", "\\", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10",
];

/// The mouse button names after `mouse:` (`MICE`).
pub const MICE: &[&str] = &["Left click", "Right click", "Middle click", "Mouse back", "Mouse forward"];

/// The gamepad button names after `pad:` (`PAD`).
pub const PAD: &[&str] = &[
    "South", "East", "West", "North", "LeftBumper", "RightBumper", "LeftTrigger", "RightTrigger", "LeftStick", "RightStick",
    "Select", "Start", "DPadUp", "DPadDown", "DPadLeft", "DPadRight",
];

/// The graphics settings as the page edits them (`vox_settings::Graphics` only serializes).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct GraphicsForm {
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub intro: Option<bool>,
    #[serde(default)]
    pub far: BTreeMap<String, String>,
    /// `off`, `fsr1`, `fsr2` or `dlss`; `None` is the preset's own (off, FSR 1 on the Deck)
    #[serde(default)]
    pub upscaler: Option<String>,
    /// `native`, `quality`, `balanced`, `performance` or `ultra`
    #[serde(default)]
    pub upscale_quality: Option<String>,
    /// `off`, `msaa`, `fxaa` or `smaa`; `None` is the preset's own
    #[serde(default)]
    pub anti_aliasing: Option<String>,
    /// 0 to 1
    #[serde(default)]
    pub sharpness: Option<f64>,
    /// `off` or `on`; `None` is off
    #[serde(default)]
    pub frame_generation: Option<String>,
}

/// The `[display]` table as the page edits it (`vox_settings::Display`). `None` is "the game
/// decides": the field is left out of the file.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct DisplayForm {
    #[serde(default)]
    pub window: Option<String>,
    #[serde(default)]
    pub fps: Option<u32>,
    #[serde(default)]
    pub brightness: Option<f64>,
}

/// Everything the page edits.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct GameSettings {
    #[serde(default)]
    pub graphics: GraphicsForm,
    #[serde(default)]
    pub controls: Controls,
    #[serde(default)]
    pub voice: Voice,
    #[serde(default)]
    pub display: DisplayForm,
}

/// The sections of `GameSettings` the player edited; the others are left alone.
#[derive(Deserialize, Clone, Debug, Default)]
pub struct Changes {
    #[serde(default)]
    pub graphics: Option<GraphicsForm>,
    #[serde(default)]
    pub controls: Option<Controls>,
    #[serde(default)]
    pub voice: Option<Voice>,
    #[serde(default)]
    pub display: Option<DisplayForm>,
}

/// What `get_game_settings` and `save_game_settings` answer: the folder read, the settings, and
/// what was wrong with the files (each wrong field kept its default or was dropped).
#[derive(Serialize, Debug)]
pub struct Loaded {
    pub folder: String,
    pub settings: GameSettings,
    pub problems: Vec<String>,
}

/// The folder the game keeps its files in for profile `id`: the same rule as starting the game.
pub fn folder_for(book: &Profiles, id: &str, player_dir: &Path) -> Result<PathBuf, String> {
    let profile = book.profiles.iter().find(|p| p.id == id).ok_or_else(|| "there is no such profile".to_string())?;
    Ok(profiles::home_for(profile, player_dir))
}

fn action_ok(name: &str) -> bool {
    ACTIONS.contains(&name)
}

/// An input on the keyboard or mouse: `key:<name>` or `mouse:<name>`.
fn kbm_ok(input: &str) -> bool {
    match input.split_once(':') {
        Some(("key", name)) => KEYS.contains(&name),
        Some(("mouse", name)) => MICE.contains(&name),
        _ => false,
    }
}

/// An input on a gamepad: `pad:<name>`.
fn pad_ok(input: &str) -> bool {
    matches!(input.split_once(':'), Some(("pad", name)) if PAD.contains(&name))
}

/// `Controls` without the actions and inputs this version does not know (a file from a newer game
/// has some), and what was dropped. The game drops the same ones when it reads the file.
fn known_controls(mut c: Controls) -> (Controls, Vec<String>) {
    let mut problems = Vec::new();
    for (table, device, ok) in [(&mut c.keyboard, "keyboard", kbm_ok as fn(&str) -> bool), (&mut c.gamepad, "gamepad", pad_ok)] {
        table.retain(|action, inputs| {
            if !action_ok(action) {
                problems.push(format!("controls.{device} has the action {action:?}, which this launcher does not know; left out, and saving the controls removes it from the file"));
                return false;
            }
            inputs.retain(|i| {
                let keep = ok(i);
                if !keep {
                    problems.push(format!("controls.{device}.{action} has the input {i:?}, which this launcher does not know; left out, and saving the controls removes it from the file"));
                }
                keep
            });
            true
        });
    }
    (c, problems)
}

fn check_controls(c: &Controls) -> Result<(), String> {
    for (table, device, ok) in [(&c.keyboard, "keyboard", kbm_ok as fn(&str) -> bool), (&c.gamepad, "gamepad", pad_ok)] {
        for (action, inputs) in table {
            if !action_ok(action) {
                return Err(format!("{action:?} is not an action"));
            }
            if inputs.len() > INPUTS_MAX {
                return Err(format!("{action} has more than {INPUTS_MAX} {device} inputs"));
            }
            if let Some(bad) = inputs.iter().find(|i| !ok(i)) {
                return Err(format!("{bad:?} is not a {device} input"));
            }
        }
    }
    let s = &c.settings;
    let finite = [s.mouse_look, s.stick_look, s.dead_zone].iter().all(|v| v.is_finite());
    if !finite || s.mouse_look < 0.0 || s.stick_look < 0.0 || !(0.0..=1.0).contains(&s.dead_zone) {
        return Err("the look speeds must be zero or more and the dead zone from 0 to 1".to_string());
    }
    Ok(())
}

fn check_graphics(g: &GraphicsForm) -> Result<Graphics, String> {
    let (clean, problems) = Graphics {
        detail: g.detail.clone(),
        intro: g.intro,
        far: g.far.clone(),
        upscaler: g.upscaler.clone(),
        upscale_quality: g.upscale_quality.clone(),
        anti_aliasing: g.anti_aliasing.clone(),
        sharpness: g.sharpness,
        frame_generation: g.frame_generation.clone(),
    }
    .sanitized();
    if problems.is_empty() { Ok(clean) } else { Err(problems.join("; ")) }
}

/// A device name without control characters and outer spaces; `None` when nothing is left.
fn device_name(name: Option<String>) -> Result<Option<String>, String> {
    let clean: String = name.unwrap_or_default().chars().filter(|c| !c.is_control()).collect();
    let clean = clean.trim().to_string();
    if clean.chars().count() > DEVICE_MAX {
        return Err(format!("a device name is over {DEVICE_MAX} characters"));
    }
    Ok(Some(clean).filter(|s| !s.is_empty()))
}

/// The display fields the client takes (`vox_settings::Display`'s rules). Refused whole, like the
/// others, so a bad value is never written.
fn check_display(d: &DisplayForm) -> Result<Display, String> {
    if let Some(w) = &d.window
        && !WINDOW_MODES.contains(&w.as_str())
    {
        return Err(format!("{w:?} is not a window mode"));
    }
    if let Some(f) = d.fps
        && !FPS_LIMITS.contains(&f)
    {
        return Err(format!("{f} is not a frame limit"));
    }
    if let Some(b) = d.brightness
        && !(b.is_finite() && b.abs() <= BRIGHTNESS_STOPS)
    {
        return Err(format!("the brightness must be from -{BRIGHTNESS_STOPS} to {BRIGHTNESS_STOPS} stops"));
    }
    Ok(Display { window: d.window.clone(), fps: d.fps, brightness: d.brightness })
}

fn check_voice(v: Voice) -> Result<Voice, String> {
    if !v.in_gain.is_finite() || !(0.0..=4.0).contains(&v.in_gain) {
        return Err("the microphone gain must be from 0 to 4".to_string());
    }
    if !v.out_gain.is_finite() || !(0.0..=1.0).contains(&v.out_gain) {
        return Err("the volume must be from 0 to 1".to_string());
    }
    if v.channel != VOICE_NEARBY && v.channel != VOICE_PARTY {
        return Err("the voice channel is not one the game knows".to_string());
    }
    let (device_in, device_out) = (device_name(v.device_in.clone())?, device_name(v.device_out.clone())?);
    Ok(Voice { device_in, device_out, ..v }.sanitized())
}

/// The three files in `dir`, as the page shows them.
pub fn load(dir: &Path) -> Loaded {
    let (settings, mut problems) = Settings::load(dir);
    let (controls, dropped) = known_controls(Controls::load(dir));
    problems.extend(dropped);
    let (display, display_problems) = Display::load(dir);
    // A file that is not TOML, or cannot be read, was reported by `Settings::load` already, and it
    // has no display fields to report; field problems are the only ones added here.
    if !problems.iter().any(|p| p.contains(SETTINGS_FILE)) {
        problems.extend(display_problems);
    }
    let g = settings.graphics;
    Loaded {
        folder: dir.to_string_lossy().into_owned(),
        settings: GameSettings {
            graphics: GraphicsForm { detail: g.detail, intro: g.intro, far: g.far, upscaler: g.upscaler, upscale_quality: g.upscale_quality, anti_aliasing: g.anti_aliasing, sharpness: g.sharpness, frame_generation: g.frame_generation },
            controls,
            voice: Voice::load(dir),
            display: DisplayForm { window: display.window, fps: display.fps, brightness: display.brightness },
        },
        problems,
    }
}

/// Checks `incoming` and writes the files of the sections it has, when they changed, into `dir`.
/// Nothing is written when a check fails. Answers with the files as read back.
pub fn save(dir: &Path, incoming: Changes) -> Result<Loaded, String> {
    let graphics = incoming.graphics.as_ref().map(check_graphics).transpose()?;
    let controls = match incoming.controls {
        Some(mut c) => {
            check_controls(&c)?;
            c.version = CONTROLS_LAYOUT;
            Some(c)
        }
        None => None,
    };
    let voice = incoming.voice.map(check_voice).transpose()?;
    let display = incoming.display.as_ref().map(check_display).transpose()?;
    if let Some(graphics) = graphics {
        let settings = Settings { graphics };
        if settings != Settings::load(dir).0 {
            settings.save(dir).map_err(|e| format!("could not write {SETTINGS_FILE}: {e}"))?;
        }
    }
    if let Some(controls) = controls
        && controls != Controls::load(dir)
    {
        controls.save(dir).map_err(|e| format!("could not write {CONTROLS_FILE}: {e}"))?;
    }
    if let Some(voice) = voice
        && voice != Voice::load(dir)
    {
        voice.save(dir).map_err(|e| format!("could not write {VOICE_FILE}: {e}"))?;
    }
    if let Some(display) = display
        && display != Display::load(dir).0
    {
        display.save(dir).map_err(|e| format!("could not write {SETTINGS_FILE}: {e}"))?;
    }
    Ok(load(dir))
}

/// Merges one installation's graphics into `dir`'s `settings.toml`, key by key, where the file has
/// no value for that key; a value the file already has is kept. Answers with the graphics the file
/// holds afterwards, and writes nothing when that is what it already holds. A file that does not
/// read cleanly is an error, so the move waits instead of overwriting what it cannot read. Any problem
/// `Settings::load` reports counts. Keys and tables this version does not know are not problems, and
/// the rewrite (`Settings::save`) replaces the file's `[graphics]` table, so a key inside it that this
/// version does not know is lost; other tables are kept. The caller (`profiles::migrate`) then leaves
/// the profiles unmoved until the player fixes the file.
pub fn fill_graphics(dir: &Path, own: &Graphics) -> Result<Graphics, String> {
    let (settings, problems) = Settings::load(dir);
    if !problems.is_empty() {
        return Err(format!("{SETTINGS_FILE} in {} does not read cleanly: {}", dir.display(), problems.join("; ")));
    }
    let mut merged = settings.graphics.clone();
    if merged.detail.is_none() {
        merged.detail = own.detail.clone();
    }
    if merged.intro.is_none() {
        merged.intro = own.intro;
    }
    if merged.upscaler.is_none() {
        merged.upscaler = own.upscaler.clone();
    }
    if merged.upscale_quality.is_none() {
        merged.upscale_quality = own.upscale_quality.clone();
    }
    if merged.anti_aliasing.is_none() {
        merged.anti_aliasing = own.anti_aliasing.clone();
    }
    if merged.sharpness.is_none() {
        merged.sharpness = own.sharpness;
    }
    if merged.frame_generation.is_none() {
        merged.frame_generation = own.frame_generation.clone();
    }
    for (key, value) in &own.far {
        merged.far.entry(key.clone()).or_insert_with(|| value.clone());
    }
    if merged != settings.graphics {
        // `Settings::save` copies the file's other tables over; only `[graphics]` is replaced.
        Settings { graphics: merged.clone() }.save(dir).map_err(|e| format!("could not write {SETTINGS_FILE}: {e}"))?;
    }
    Ok(merged)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::Profile;

    impl Changes {
        /// Every section, as a page that edited all of them would send.
        pub fn all(s: GameSettings) -> Changes {
            let display = Some(DisplayForm { window: s.display.window, fps: s.display.fps, brightness: s.display.brightness });
            Changes { graphics: Some(s.graphics), controls: Some(s.controls), voice: Some(s.voice), display }
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vox-launcher-settings-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The names the game's source gives, one per line that starts with `marker`, taken from the
    /// source between `start` and the next `];`.
    fn names(src: &str, start: &str, marker: &str) -> Vec<String> {
        let from = src.find(start).unwrap_or_else(|| panic!("{start:?} is not in the source"));
        let rest = &src[from..];
        let rest = &rest[..rest.find("];").expect("the list ends")];
        rest.lines()
            .filter(|l| l.trim_start().starts_with(marker))
            .map(|l| {
                let open = l.find(", \"").expect("a name") + 3;
                let close = l.rfind("\")").expect("a name ends");
                l[open..close].replace("\\\\", "\\")
            })
            .collect()
    }

    #[test]
    fn the_names_match_the_game() {
        // The launcher cannot depend on vox-world, so its lists are copies; reading the game's
        // source makes a new name fail here rather than be refused to a player.
        const BINDINGS: &str = include_str!("../../../crates/vox-world/src/input/bindings.rs");
        const INPUT: &str = include_str!("../../../crates/vox-world/src/input/mod.rs");
        assert_eq!(names(BINDINGS, "const KEYS:", "(KeyCode::"), KEYS);
        assert_eq!(names(BINDINGS, "const MICE:", "(MouseButton::"), MICE);
        assert_eq!(names(BINDINGS, "const PAD:", "(GamepadButton::"), PAD);
        let from = INPUT.find("pub const ALL: [Action;").expect("Action::ALL");
        let rest = &INPUT[from..];
        let all: Vec<&str> = rest[..rest.find("];").unwrap()].lines().filter_map(|l| l.trim().strip_prefix("Action::")).map(|l| l.trim_end_matches(',')).collect();
        assert_eq!(all, ACTIONS);
        // The page maps DOM key codes to these names; every key but the letters and F1 to F10 (which
        // it builds from the code) must be spelled in api.ts.
        const API: &str = include_str!("../../../apps/launcher/src/api.ts");
        for key in KEYS.iter().filter(|k| !(k.len() == 1 && k.chars().all(|c| c.is_ascii_alphabetic())) && !(k.starts_with('F') && k.len() > 1 && k[1..].chars().all(|c| c.is_ascii_digit()))) {
            let quoted = format!("\"{}\"", key.replace('\\', "\\\\"));
            assert!(API.contains(&quoted), "api.ts does not name the key {key}");
        }
        for name in MICE.iter().chain(PAD).chain(ACTIONS) {
            assert!(API.contains(&format!("\"{name}\"")), "api.ts does not name {name}");
        }
    }

    const SETTINGS_TOML: &str = "[graphics]\ndetail = \"browser\"\nintro = false\n[graphics.far]\nmarch = \"0\"\nview_m = 96\n";
    const CONTROLS_JSON: &str = r#"{"version":3,"keyboard":{"Jump":["key:J","mouse:Left click"],"Fly":[]},"gamepad":{"Jump":["pad:South"]},"settings":{"invert_y":true,"mouse_look":0.005,"stick_look":2.6,"dead_zone":0.2,"nintendo_confirm":false}}"#;
    const VOICE_JSON: &str = r#"{"enabled":true,"device_in":"USB Mic","device_out":null,"in_gain":2.5,"out_gain":0.5,"ptt":false,"channel":1}"#;

    #[test]
    fn existing_files_are_read_and_written_back_the_same() {
        let dir = scratch("round");
        std::fs::write(dir.join("settings.toml"), SETTINGS_TOML).unwrap();
        std::fs::write(dir.join("controls.json"), CONTROLS_JSON).unwrap();
        std::fs::write(dir.join("voice.json"), VOICE_JSON).unwrap();
        let loaded = load(&dir);
        assert!(loaded.problems.is_empty(), "{:?}", loaded.problems);
        let s = &loaded.settings;
        assert_eq!(s.graphics.detail.as_deref(), Some("browser"));
        assert_eq!(s.graphics.intro, Some(false));
        assert_eq!(s.graphics.far.get("view_m").map(String::as_str), Some("96"));
        assert_eq!(s.controls.keyboard["Jump"], ["key:J", "mouse:Left click"]);
        assert!(s.controls.settings.invert_y);
        assert_eq!((s.voice.in_gain, s.voice.channel, s.voice.device_in.as_deref()), (2.5, VOICE_PARTY, Some("USB Mic")));

        // a change in each file, then read back
        let mut next = loaded.settings.clone();
        next.graphics.far.insert("march_m".into(), "1500".into());
        next.controls.keyboard.insert("Jump".into(), vec!["key:Space".into()]);
        next.voice.out_gain = 0.25;
        let saved = save(&dir, Changes::all(next.clone())).unwrap();
        assert_eq!(saved.settings, next);
        assert_eq!(load(&dir).settings, next);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_a_changed_file_is_written() {
        let dir = scratch("changed");
        let changes = Changes {
            graphics: Some(GraphicsForm { detail: Some(" Mobile ".into()), ..Default::default() }),
            ..Default::default()
        };
        let saved = save(&dir, changes).unwrap();
        assert_eq!(saved.settings.graphics.detail.as_deref(), Some("mobile"), "the name is trimmed and lower-cased");
        assert!(dir.join("settings.toml").exists());
        assert!(!dir.join("controls.json").exists());
        assert!(!dir.join("voice.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bad_field_refuses_the_save_and_writes_nothing() {
        let dir = scratch("bad");
        let good = GameSettings::default();
        type Change = Box<dyn Fn(&mut GameSettings)>;
        let cases: Vec<(&str, Change)> = vec![
            ("detail", Box::new(|s| s.graphics.detail = Some("ultra".into()))),
            ("upscaler", Box::new(|s| s.graphics.upscaler = Some("taa".into()))),
            ("upscale quality", Box::new(|s| s.graphics.upscale_quality = Some("max".into()))),
            ("anti-aliasing", Box::new(|s| s.graphics.anti_aliasing = Some("taa".into()))),
            ("sharpness", Box::new(|s| s.graphics.sharpness = Some(3.0))),
            ("frame generation", Box::new(|s| s.graphics.frame_generation = Some("auto".into()))),
            ("far key", Box::new(|s| drop(s.graphics.far.insert("bogus".into(), "1".into())))),
            ("far value", Box::new(|s| drop(s.graphics.far.insert("march".into(), "1 2".into())))),
            ("action", Box::new(|s| drop(s.controls.keyboard.insert("Teleport".into(), vec![])))),
            ("key", Box::new(|s| drop(s.controls.keyboard.insert("Jump".into(), vec!["key:Nope".into()])))),
            ("pad in keyboard", Box::new(|s| drop(s.controls.keyboard.insert("Jump".into(), vec!["pad:South".into()])))),
            ("key in gamepad", Box::new(|s| drop(s.controls.gamepad.insert("Jump".into(), vec!["key:Space".into()])))),
            ("no kind", Box::new(|s| drop(s.controls.keyboard.insert("Jump".into(), vec!["Space".into()])))),
            ("too many", Box::new(|s| drop(s.controls.keyboard.insert("Jump".into(), vec!["key:A".into(); 9])))),
            ("dead zone", Box::new(|s| s.controls.settings.dead_zone = 2.0)),
            ("look", Box::new(|s| s.controls.settings.mouse_look = f32::NAN)),
            ("in gain", Box::new(|s| s.voice.in_gain = 5.0)),
            ("nan gain", Box::new(|s| s.voice.out_gain = f32::NAN)),
            ("channel", Box::new(|s| s.voice.channel = 3)),
            ("device", Box::new(|s| s.voice.device_in = Some("x".repeat(DEVICE_MAX + 1)))),
        ];
        for (name, change) in cases {
            let mut s = good.clone();
            change(&mut s);
            assert!(save(&dir, Changes::all(s)).is_err(), "{name} was accepted");
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "a refused save writes nothing");
        // a good graphics change beside a bad voice one is refused whole
        let mut s = good;
        s.graphics.detail = Some("mobile".into());
        s.voice.channel = 9;
        assert!(save(&dir, Changes::all(s)).is_err());
        assert!(!dir.join("settings.toml").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn device_names_lose_control_characters_and_outer_spaces() {
        let dir = scratch("device");
        let voice = Voice { device_in: Some("  USB\u{7} Mic\n ".into()), device_out: Some("\u{7} ".into()), ..Default::default() };
        let saved = save(&dir, Changes { voice: Some(voice), ..Default::default() }).unwrap();
        assert_eq!(saved.settings.voice.device_in.as_deref(), Some("USB Mic"));
        assert_eq!(saved.settings.voice.device_out, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_this_version_does_not_know_is_left_out_on_load() {
        let dir = scratch("unknown");
        let text = r#"{"keyboard":{"Teleport":["key:T"],"Jump":["key:J","key:Hyper"]},"gamepad":{"Jump":["pad:South","key:J"]}}"#;
        std::fs::write(dir.join("controls.json"), text).unwrap();
        let loaded = load(&dir);
        assert_eq!(loaded.problems.len(), 3, "{:?}", loaded.problems);
        assert_eq!(loaded.settings.controls.keyboard.len(), 1);
        assert_eq!(loaded.settings.controls.keyboard["Jump"], ["key:J"]);
        assert_eq!(loaded.settings.controls.gamepad["Jump"], ["pad:South"]);
        // so what the page gets can be saved
        assert!(save(&dir, Changes::all(loaded.settings)).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_save_leaves_the_sections_it_does_not_have() {
        // The game rebinds keys and changes voice while the page holds an older copy; a graphics
        // save from that page must not put the older copies back.
        let dir = scratch("sections");
        std::fs::write(dir.join("controls.json"), CONTROLS_JSON).unwrap();
        std::fs::write(dir.join("voice.json"), VOICE_JSON).unwrap();
        let (controls, voice) = (std::fs::read(dir.join("controls.json")).unwrap(), std::fs::read(dir.join("voice.json")).unwrap());
        let changes = Changes { graphics: Some(GraphicsForm { detail: Some("mobile".into()), ..Default::default() }), ..Default::default() };
        save(&dir, changes).unwrap();
        assert_eq!(std::fs::read(dir.join("controls.json")).unwrap(), controls);
        assert_eq!(std::fs::read(dir.join("voice.json")).unwrap(), voice);
        assert!(dir.join("settings.toml").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn display_is_saved_beside_the_graphics_and_refused_when_wrong() {
        let dir = scratch("display");
        std::fs::write(dir.join("settings.toml"), "[graphics]\ndetail = \"mobile\"\n[future]\nkeep = 1\n").unwrap();
        let display = DisplayForm { window: Some("fullscreen".into()), fps: Some(144), brightness: Some(-0.5) };
        let saved = save(&dir, Changes { display: Some(display.clone()), ..Default::default() }).unwrap();
        assert_eq!(saved.settings.display, display);
        assert_eq!(saved.settings.graphics.detail.as_deref(), Some("mobile"), "the graphics table is kept");
        let text = std::fs::read_to_string(dir.join("settings.toml")).unwrap();
        assert!(text.contains("[future]"), "a table this version does not know is kept");
        // a bad value refuses the save, and the file is left as it was
        let bad = [
            DisplayForm { window: Some("Fullscreen ".into()), ..Default::default() },
            DisplayForm { fps: Some(90), ..Default::default() },
            DisplayForm { brightness: Some(2.5), ..Default::default() },
            DisplayForm { brightness: Some(f64::NAN), ..Default::default() },
        ];
        for d in bad {
            assert!(save(&dir, Changes { display: Some(d.clone()), ..Default::default() }).is_err(), "{d:?} was accepted");
        }
        assert_eq!(std::fs::read_to_string(dir.join("settings.toml")).unwrap(), text);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saved_controls_carry_the_games_layout() {
        // Version 0 would make the game run its migration and rebind what the player cleared.
        const BINDINGS: &str = include_str!("../../../crates/vox-world/src/input/bindings.rs");
        assert!(BINDINGS.contains(&format!("const LAYOUT: u32 = {CONTROLS_LAYOUT};")), "the game's LAYOUT moved");
        let dir = scratch("layout");
        let loaded = load(&dir);
        assert_eq!(loaded.settings.controls.version, 0, "no file is the default");
        let mut controls = loaded.settings.controls;
        controls.keyboard.insert("QuickWheel".into(), vec![]);
        let saved = save(&dir, Changes { controls: Some(controls), ..Default::default() }).unwrap();
        assert_eq!(saved.settings.controls.version, CONTROLS_LAYOUT);
        assert!(Controls::load(&dir).keyboard["QuickWheel"].is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_folder_is_the_profiles_game_folder_or_the_player_folder() {
        let mut own = Profile::default_profile();
        own.id = "own".into();
        own.game_dir = Some("/games/vox".into());
        let book = Profiles { schema: 1, selected: "default".into(), profiles: vec![Profile::default_profile(), own], not_moved: Vec::new() };
        let player = Path::new("/player");
        assert_eq!(folder_for(&book, "default", player).unwrap(), PathBuf::from("/player"));
        assert_eq!(folder_for(&book, "own", player).unwrap(), PathBuf::from("/games/vox"));
        assert!(folder_for(&book, "gone", player).is_err());
    }
}
