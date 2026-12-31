//! The player's settings files, in one engine-free crate so the desktop client and the launcher
//! read and write the same things and cannot drift apart.
//!
//! Three files live in the player's folder:
//!
//! - `settings.toml` ([`Settings`]): graphics, as defaults for what the client's flags set
//!   (`--detail`, `--no-intro`, `--far-<key>`). Flags and environment variables win over it.
//!   Its `[display]` table (window mode, frame limit, brightness) is read and written by
//!   [`Display`], which keeps the file's other tables.
//! - `controls.json` ([`Controls`]): key, mouse and gamepad bindings by name, and how the
//!   controls feel. A mirror of what `vox-world`'s input code saves, with the same JSON shape.
//! - `voice.json` ([`Voice`]): the voice chat settings.
//!
//! Every file is read leniently: a missing or unreadable file, or a field that is the wrong
//! kind of value, keeps its default and never stops the game from starting. Writes go to a
//! temporary file that is renamed into place, so a crash cannot leave half a file.
//!
//! The names here (detail names, far keys, voice channels) are copies of `vox-world`'s and
//! `vox-core`'s, which this crate cannot depend on; tests in `vox-world` check that they match.
//! It builds for WebAssembly, where there is no folder to read, so the file calls just return
//! defaults or errors; the browser keeps its controls in local storage and uses the JSON functions.

use std::{
    collections::BTreeMap,
    io,
    path::Path,
};

use serde::{Deserialize, Serialize};

/// The graphics file's name.
pub const SETTINGS_FILE: &str = "settings.toml";
/// The controls file's name.
pub const CONTROLS_FILE: &str = "controls.json";
/// The voice file's name.
pub const VOICE_FILE: &str = "voice.json";

/// The detail profile names `--detail` takes (`vox_world::detail::Profile::parse`).
pub const DETAILS: [&str; 5] = ["desktop", "browser", "mobile", "high", "deck"];
/// The keys `--far-<key>` takes (`vox_world::detail::OVERRIDE_KEYS`).
pub const FAR_KEYS: [&str; 17] = ["far", "view_m", "march", "march_m", "march_steps", "footprint_px", "tree_mb", "far_depth", "far_kbps", "far_mb", "far_ambient", "tex", "water", "haze", "clouds", "cloud_shadows", "foliage"];
/// The upscalers `[graphics] upscaler` takes (`vox_world::upscale::Mode::WORDS`, less the test-only
/// bilinear one). `off` is the default; `dlss` falls back to `fsr2` on a machine that cannot run it.
pub const UPSCALERS: [&str; 4] = ["off", "fsr1", "fsr2", "dlss"];
/// The quality modes `[graphics] upscale_quality` takes, from the sharpest picture to the fastest:
/// `native` draws at the window's size (DLAA / FSR native AA), `ultra` is ultra performance.
pub const UPSCALE_QUALITIES: [&str; 5] = ["native", "quality", "balanced", "performance", "ultra"];
/// The anti-aliasing modes `[graphics] anti_aliasing` takes (`vox_world::aa::Aa`).
pub const ANTI_ALIASING: [&str; 4] = ["off", "msaa", "fxaa", "smaa"];
/// The frame-generation choices `[graphics] frame_generation` takes (`off` is the default and
/// `on` still needs FSR 2 or DLSS, a vsync present mode and a game that holds half the refresh rate).
pub const FRAME_GENERATION: [&str; 2] = ["off", "on"];
/// The longest a far value may be, in characters.
const FAR_VALUE_MAX: usize = 16;

/// Voice channel: people near you (`vox_core::wire::VOICE_NEARBY`).
pub const VOICE_NEARBY: u8 = 0;
/// Voice channel: your raid party (`vox_core::wire::VOICE_PARTY`).
pub const VOICE_PARTY: u8 = 1;

/// The most a settings file may hold; a bigger one is not ours and keeps the defaults.
const FILE_MAX: u64 = 1 << 20;

/// The window modes `[display] window` takes.
pub const WINDOW_MODES: [&str; 3] = ["windowed", "borderless", "fullscreen"];
/// The frame limits `[display] fps` takes; 0 is no limit.
pub const FPS_LIMITS: [u32; 5] = [30, 60, 120, 144, 0];
/// The brightness range in stops, either way: `[display] brightness` is -2 to 2.
pub const BRIGHTNESS_STOPS: f64 = 2.0;

/// `dir/name` as text, or an error for a missing, unreadable or too big file.
fn read_capped(dir: &Path, name: &str) -> io::Result<String> {
    use std::io::Read;
    let mut text = String::new();
    std::fs::File::open(dir.join(name))?.take(FILE_MAX + 1).read_to_string(&mut text)?;
    if text.len() as u64 > FILE_MAX {
        return Err(io::Error::other("the file is too big"));
    }
    Ok(text)
}

/// Write `text` to `dir/name` through a temporary file and a rename. Callers outside this crate
/// (the avatar's settings and hotkeys files) use it too, so every rewrite of a hand-kept file
/// gets the same crash safety.
pub fn write_atomic(dir: &Path, name: &str, text: &str) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    // the process id keeps the launcher and a running game from sharing one temporary file
    let tmp = dir.join(format!("{name}.{}.tmp", std::process::id()));
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, dir.join(name)).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

// ---- settings.toml

/// Graphics defaults. Each is `None` (or empty) when the file does not say.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Graphics {
    /// one of [`DETAILS`]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// the studio intro: `false` leaves it out
    #[serde(skip_serializing_if = "Option::is_none")]
    pub intro: Option<bool>,
    /// far-field overrides by key (one of [`FAR_KEYS`]) to a value of 1 to 16 letters, digits or dots
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub far: BTreeMap<String, String>,
    /// the upscaler, one of [`UPSCALERS`]; unset is off
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upscaler: Option<String>,
    /// the upscaler's quality mode, one of [`UPSCALE_QUALITIES`]; unset is `quality`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upscale_quality: Option<String>,
    /// anti-aliasing, one of [`ANTI_ALIASING`]; unset is the preset's own
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anti_aliasing: Option<String>,
    /// the upscaler's sharpening, 0 to 1; unset is the game's own
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sharpness: Option<f64>,
    /// frame generation, one of [`FRAME_GENERATION`]; unset is off
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_generation: Option<String>,
}

impl Graphics {
    /// The far overrides as the `key=value` pairs the client's detail code takes, by key.
    pub fn far_pairs(&self) -> Vec<String> {
        self.far.iter().map(|(k, v)| format!("{k}={v}")).collect()
    }

    /// Drops what the client would not accept, and says what it dropped. Names are lower-cased
    /// and trimmed first (the client does the same).
    pub fn sanitized(mut self) -> (Graphics, Vec<String>) {
        let mut problems = Vec::new();
        if let Some(d) = self.detail.take() {
            let name = d.trim().to_ascii_lowercase();
            if DETAILS.contains(&name.as_str()) {
                self.detail = Some(name);
            } else {
                problems.push(format!("graphics.detail {d:?} is not one of {}; ignored", DETAILS.join(", ")));
            }
        }
        for (field, name, allowed) in [
            (&mut self.upscaler, "upscaler", &UPSCALERS[..]),
            (&mut self.upscale_quality, "upscale_quality", &UPSCALE_QUALITIES[..]),
            (&mut self.anti_aliasing, "anti_aliasing", &ANTI_ALIASING[..]),
            (&mut self.frame_generation, "frame_generation", &FRAME_GENERATION[..]),
        ] {
            if let Some(d) = field.take() {
                let word = d.trim().to_ascii_lowercase();
                if allowed.contains(&word.as_str()) {
                    *field = Some(word);
                } else {
                    problems.push(format!("graphics.{name} {d:?} is not one of {}; ignored", allowed.join(", ")));
                }
            }
        }
        if let Some(v) = self.sharpness.take() {
            if v.is_finite() && (0.0..=1.0).contains(&v) {
                self.sharpness = Some(v);
            } else {
                problems.push(format!("graphics.sharpness {v} is not a number from 0 to 1; ignored"));
            }
        }
        let mut far = BTreeMap::new();
        for (k, v) in std::mem::take(&mut self.far) {
            let key = k.trim().to_ascii_lowercase();
            let value = v.trim().to_string();
            if !FAR_KEYS.contains(&key.as_str()) {
                problems.push(format!("graphics.far key {k:?} is not a far-field setting; ignored"));
            } else if !far_value_ok(&value) {
                problems.push(format!("graphics.far.{key} {v:?} is not 1 to {FAR_VALUE_MAX} letters, digits or dots; ignored"));
            } else {
                far.insert(key, value);
            }
        }
        self.far = far;
        (self, problems)
    }
}

fn far_value_ok(v: &str) -> bool {
    (1..=FAR_VALUE_MAX).contains(&v.len()) && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '.')
}

/// The contents of `settings.toml`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Settings {
    /// the `[graphics]` table
    pub graphics: Graphics,
}

impl Settings {
    /// Settings from TOML text, with what was wrong with it. Text that is not TOML gives the
    /// defaults. Each field is read on its own, so one wrong value drops only itself; keys this
    /// version does not know are ignored. A far value may be written as a string, number or
    /// boolean.
    pub fn parse(text: &str) -> (Settings, Vec<String>) {
        let table = match text.parse::<toml::Table>() {
            Ok(t) => t,
            Err(e) => return (Settings::default(), vec![format!("{SETTINGS_FILE} is not valid TOML ({}); using defaults", e.message())]),
        };
        let mut problems = Vec::new();
        let mut g = Graphics::default();
        match table.get("graphics") {
            None => {}
            Some(toml::Value::Table(t)) => {
                match t.get("detail") {
                    None => {}
                    Some(toml::Value::String(s)) => g.detail = Some(s.clone()),
                    Some(_) => problems.push("graphics.detail is not text; ignored".into()),
                }
                match t.get("intro") {
                    None => {}
                    Some(toml::Value::Boolean(b)) => g.intro = Some(*b),
                    Some(_) => problems.push("graphics.intro is not true or false; ignored".into()),
                }
                for (key, slot) in [("upscaler", &mut g.upscaler), ("upscale_quality", &mut g.upscale_quality), ("anti_aliasing", &mut g.anti_aliasing), ("frame_generation", &mut g.frame_generation)] {
                    match t.get(key) {
                        None => {}
                        Some(toml::Value::String(s)) => *slot = Some(s.clone()),
                        Some(_) => problems.push(format!("graphics.{key} is not text; ignored")),
                    }
                }
                match t.get("sharpness") {
                    None => {}
                    Some(toml::Value::Float(f)) => g.sharpness = Some(*f),
                    Some(toml::Value::Integer(i)) => g.sharpness = Some(*i as f64),
                    Some(_) => problems.push("graphics.sharpness is not a number; ignored".into()),
                }
                match t.get("far") {
                    None => {}
                    Some(toml::Value::Table(far)) => {
                        for (k, v) in far {
                            match far_text(v) {
                                Some(s) => {
                                    g.far.insert(k.clone(), s);
                                }
                                None => problems.push(format!("graphics.far.{k} is not a string, number or boolean; ignored")),
                            }
                        }
                    }
                    Some(_) => problems.push("graphics.far is not a table; ignored".into()),
                }
            }
            Some(_) => problems.push("graphics is not a table; ignored".into()),
        }
        let (graphics, more) = g.sanitized();
        problems.extend(more);
        (Settings { graphics }, problems)
    }

    /// The file's text: only what is set, checked first.
    pub fn to_toml(&self) -> String {
        let clean = Settings { graphics: self.graphics.clone().sanitized().0 };
        toml::to_string(&clean).unwrap_or_default()
    }

    /// `settings.toml` in `dir`, with what was wrong with it. A missing or unreadable file is
    /// the defaults, with nothing to report for a missing one.
    pub fn load(dir: &Path) -> (Settings, Vec<String>) {
        match read_capped(dir, SETTINGS_FILE) {
            Ok(t) => Settings::parse(&t),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (Settings::default(), Vec::new()),
            Err(e) => (Settings::default(), vec![format!("can't read {SETTINGS_FILE}: {e}")]),
        }
    }

    /// Write `settings.toml` into `dir`. The file's tables this version does not know (a newer
    /// launcher's `[display]`, say) are copied over from the file as it is now, so an older writer
    /// does not drop them. The `[graphics]` table is replaced whole, so a key inside it this version
    /// does not know (a newer `[graphics]` key) is lost; comments and the order of the tables are not
    /// kept either. A file that is not TOML, or cannot be read, is replaced as before.
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        let mut table: toml::Table = read_capped(dir, SETTINGS_FILE).ok().and_then(|t| t.parse().ok()).unwrap_or_default();
        // our own text is always TOML; it holds only `[graphics]`, which replaces the file's table whole
        let mine: toml::Table = self.to_toml().parse().unwrap_or_default();
        for (name, value) in mine {
            table.insert(name, value);
        }
        let text = toml::to_string(&table).map_err(io::Error::other)?;
        write_atomic(dir, SETTINGS_FILE, &text)
    }
}

/// A far value as text, if it is a string, a finite number or a boolean.
fn far_text(v: &toml::Value) -> Option<String> {
    match v {
        toml::Value::String(s) => Some(s.clone()),
        toml::Value::Integer(i) => Some(i.to_string()),
        toml::Value::Float(f) if f.is_finite() => Some(f.to_string()),
        toml::Value::Boolean(b) => Some(b.to_string()),
        _ => None,
    }
}

// ---- settings.toml [display]

/// The `[display]` table: window mode, frame limit and brightness. Each is `None` when the file
/// does not say (or says something wrong; see [`Display::parse`]). It is kept apart from
/// [`Settings`] so that code building a `Settings` from its own fields does not have to know
/// about it, and [`Display::save`] leaves the file's other tables as they are.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Display {
    /// one of [`WINDOW_MODES`]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<String>,
    /// one of [`FPS_LIMITS`]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<u32>,
    /// in stops, from -[`BRIGHTNESS_STOPS`] to [`BRIGHTNESS_STOPS`]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brightness: Option<f64>,
}

/// The canonical name of a window mode, if `text` is one (trimmed and lower-cased first, as the
/// client does).
fn window_mode(text: &str) -> Option<&'static str> {
    let name = text.trim().to_ascii_lowercase();
    WINDOW_MODES.into_iter().find(|m| *m == name.as_str())
}

fn brightness_ok(b: f64) -> bool {
    b.is_finite() && b.abs() <= BRIGHTNESS_STOPS
}

impl Display {
    /// Display settings from TOML text, with what was wrong with it. Each field is read on its
    /// own: a wrong one is dropped with a line saying so, and the others are kept. Other tables
    /// are ignored.
    pub fn parse(text: &str) -> (Display, Vec<String>) {
        let table = match text.parse::<toml::Table>() {
            Ok(t) => t,
            Err(e) => return (Display::default(), vec![format!("{SETTINGS_FILE} is not valid TOML ({}); no display settings", e.message())]),
        };
        let mut problems = Vec::new();
        let mut d = Display::default();
        match table.get("display") {
            None => {}
            Some(toml::Value::Table(t)) => {
                match t.get("window") {
                    None => {}
                    Some(toml::Value::String(s)) => match window_mode(s) {
                        Some(w) => d.window = Some(w.to_string()),
                        None => problems.push(format!("display.window {s:?} is not one of {}; ignored", WINDOW_MODES.join(", "))),
                    },
                    Some(_) => problems.push("display.window is not text; ignored".into()),
                }
                match t.get("fps") {
                    None => {}
                    Some(toml::Value::Integer(i)) => match u32::try_from(*i).ok().filter(|f| FPS_LIMITS.contains(f)) {
                        Some(f) => d.fps = Some(f),
                        None => problems.push(format!("display.fps {i} is not 30, 60, 120, 144 or 0; ignored")),
                    },
                    Some(_) => problems.push("display.fps is not a whole number; ignored".into()),
                }
                let brightness = match t.get("brightness") {
                    None => None,
                    Some(toml::Value::Integer(i)) => Some(*i as f64),
                    Some(toml::Value::Float(f)) => Some(*f),
                    Some(_) => {
                        problems.push("display.brightness is not a number; ignored".into());
                        None
                    }
                };
                if let Some(b) = brightness {
                    if brightness_ok(b) {
                        d.brightness = Some(b);
                    } else {
                        problems.push(format!("display.brightness {b} is not between -{BRIGHTNESS_STOPS} and {BRIGHTNESS_STOPS} stops; ignored"));
                    }
                }
            }
            Some(_) => problems.push("display is not a table; ignored".into()),
        }
        (d, problems)
    }

    /// These settings with anything the client would refuse left out. Writes go through this, so
    /// a file the launcher writes is one the client reads without a word.
    pub fn checked(self) -> Display {
        Display {
            window: self.window.and_then(|w| window_mode(&w).map(str::to_string)),
            fps: self.fps.filter(|f| FPS_LIMITS.contains(f)),
            brightness: self.brightness.filter(|b| brightness_ok(*b)),
        }
    }

    /// `settings.toml` in `dir`, its `[display]` table read with what was wrong with it. A missing
    /// or unreadable file is the defaults, and nothing is reported for a missing one.
    pub fn load(dir: &Path) -> (Display, Vec<String>) {
        match read_capped(dir, SETTINGS_FILE) {
            Ok(t) => Display::parse(&t),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (Display::default(), Vec::new()),
            Err(e) => (Display::default(), vec![format!("can't read {SETTINGS_FILE}: {e}")]),
        }
    }

    /// Write this `[display]` table into `settings.toml` in `dir`. The file's other tables (the
    /// graphics, tables from newer versions) are kept; a file that is not TOML is replaced, as
    /// [`Settings::save`] does.
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        let mut table: toml::Table = read_capped(dir, SETTINGS_FILE).ok().and_then(|t| t.parse().ok()).unwrap_or_default();
        let mine = toml::Value::try_from(self.clone().checked()).map_err(io::Error::other)?;
        table.insert("display".into(), mine);
        let text = toml::to_string(&table).map_err(io::Error::other)?;
        write_atomic(dir, SETTINGS_FILE, &text)
    }
}

// ---- controls.json

/// How the player likes the controls to feel. Mirrors `vox_world::input::InputSettings`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ControlSettings {
    /// radians per pixel of mouse movement
    pub mouse_look: f32,
    /// radians per second at full stick
    pub stick_look: f32,
    pub invert_y: bool,
    /// sticks: below this, nothing
    pub dead_zone: f32,
    /// Nintendo's way: confirm on the right button, back on the bottom
    pub nintendo_confirm: bool,
    /// the minimap: "north" (north up), "turn" (turns with the camera) or "off"
    pub minimap: String,
    /// the minimap's size: 0, 1 or 2 for 48, 96 or 192 m across
    pub minimap_zoom: u8,
}

impl Default for ControlSettings {
    fn default() -> Self {
        ControlSettings { mouse_look: 0.0035, stick_look: 2.6, invert_y: false, dead_zone: 0.15, nintendo_confirm: false, minimap: "north".into(), minimap_zoom: 1 }
    }
}

/// The contents of `controls.json`: bindings by name, then the feel of the controls. Names are
/// kept as text here (an action such as `"Jump"`, an input such as `"key:Space"`, `"mouse:Left
/// click"` or `"pad:South"`); `vox-world` turns them into keys and buttons and drops the ones
/// it does not know.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Controls {
    /// the layout of default bindings these were saved under (0 for files from before it existed)
    pub version: u32,
    /// action name -> keyboard and mouse inputs
    pub keyboard: BTreeMap<String, Vec<String>>,
    /// action name -> gamepad buttons
    pub gamepad: BTreeMap<String, Vec<String>>,
    pub settings: ControlSettings,
}

impl Controls {
    /// From JSON; anything unreadable is the defaults (so the game's own bindings stand).
    pub fn from_json(text: &str) -> Controls {
        serde_json::from_str(text).unwrap_or_default()
    }

    /// The file's text.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// `controls.json` in `dir`; missing or unreadable is the defaults.
    pub fn load(dir: &Path) -> Controls {
        read_capped(dir, CONTROLS_FILE).map(|t| Controls::from_json(&t)).unwrap_or_default()
    }

    /// Write `controls.json` into `dir`.
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        write_atomic(dir, CONTROLS_FILE, &self.to_json())
    }
}

// ---- voice.json

/// The contents of `voice.json`. Mirrors the saved part of `vox_world::voice::VoiceSettings`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Voice {
    /// voice is on: the microphone and speakers are open
    pub enabled: bool,
    /// the microphone and speaker to use (a part of the device's name); `None` is the default
    pub device_in: Option<String>,
    pub device_out: Option<String>,
    /// mic gain, 0 to 4
    pub in_gain: f32,
    /// master volume for the voices you hear, 0 to 1
    pub out_gain: f32,
    /// push to talk (send only while the key is held); off is an open mic with a gate
    pub ptt: bool,
    /// [`VOICE_NEARBY`] or [`VOICE_PARTY`]
    pub channel: u8,
}

impl Default for Voice {
    fn default() -> Self {
        Voice { enabled: false, device_in: None, device_out: None, in_gain: 1.0, out_gain: 1.0, ptt: true, channel: VOICE_NEARBY }
    }
}

impl Voice {
    /// Keeps values in range and device names printable, whatever the file says.
    pub fn sanitized(mut self) -> Voice {
        let clean = |s: Option<String>| s.map(|s| s.chars().filter(|c| !c.is_control()).collect::<String>()).filter(|s| !s.trim().is_empty());
        self.device_in = clean(self.device_in);
        self.device_out = clean(self.device_out);
        self.in_gain = if self.in_gain.is_finite() { self.in_gain.clamp(0.0, 4.0) } else { 1.0 };
        self.out_gain = if self.out_gain.is_finite() { self.out_gain.clamp(0.0, 1.0) } else { 1.0 };
        if self.channel != VOICE_NEARBY && self.channel != VOICE_PARTY {
            self.channel = VOICE_NEARBY;
        }
        self
    }

    /// From JSON, checked; anything missing or unreadable keeps its default, so a broken file
    /// leaves voice off.
    pub fn from_json(text: &str) -> Voice {
        serde_json::from_str::<Voice>(text).unwrap_or_default().sanitized()
    }

    /// The file's text.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// `voice.json` in `dir`; missing or unreadable is the defaults.
    pub fn load(dir: &Path) -> Voice {
        read_capped(dir, VOICE_FILE).map(|t| Voice::from_json(&t)).unwrap_or_default()
    }

    /// Write `voice.json` into `dir`.
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        write_atomic(dir, VOICE_FILE, &self.to_json())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh empty folder for one test.
    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("vox-settings-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn graphics_are_read_and_checked() {
        let text = "[graphics]\ndetail = \" Browser \"\nintro = false\n[graphics.far]\nmarch = \"0\"\nview_m = 96\nfar_ambient = 0.5\nfar = false\n";
        let (s, problems) = Settings::parse(text);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(s.graphics.detail.as_deref(), Some("browser"));
        assert_eq!(s.graphics.intro, Some(false));
        assert_eq!(s.graphics.far_pairs(), ["far=false", "far_ambient=0.5", "march=0", "view_m=96"]);
    }

    #[test]
    fn upscaler_fields_are_read_and_checked() {
        let (s, problems) = Settings::parse("[graphics]\nupscaler = \" DLSS \"\nupscale_quality = \"Balanced\"\nanti_aliasing = \"SMAA\"\nsharpness = 1\n");
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(s.graphics.upscaler.as_deref(), Some("dlss"));
        assert_eq!(s.graphics.upscale_quality.as_deref(), Some("balanced"));
        assert_eq!(s.graphics.sharpness, Some(1.0));
        assert_eq!(s.graphics.anti_aliasing.as_deref(), Some("smaa"));
        let (s, problems) = Settings::parse("[graphics]\nframe_generation = \" ON \"\n");
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(s.graphics.frame_generation.as_deref(), Some("on"));
        let (s, problems) = Settings::parse("[graphics]\nframe_generation = \"auto\"\n");
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(s.graphics.frame_generation, None);
        let (s, problems) = Settings::parse("[graphics]\nupscaler = \"taa\"\nupscale_quality = 3\nsharpness = 2.5\nanti_aliasing = \"taa\"\n");
        assert_eq!(problems.len(), 4, "{problems:?}");
        assert_eq!(s.graphics, Graphics::default());
        // what is written reads back the same, and an unset field is not written
        let mut g = Graphics::default();
        assert!(!Settings { graphics: g.clone() }.to_toml().contains("upscal"));
        g.upscaler = Some("fsr2".into());
        g.sharpness = Some(0.25);
        let text = Settings { graphics: g.clone() }.to_toml();
        assert_eq!(Settings::parse(&text).0.graphics, g);
    }

    #[test]
    fn bad_fields_drop_alone_and_are_reported() {
        let text = "[graphics]\ndetail = \"ultra\"\nintro = 3\n[graphics.far]\nbogus = \"1\"\nmarch = \"1 2\"\ntree_mb = \"12345678901234567\"\nfar_mb = \"\"\nmarch_m = 1500\nfar_kbps = [1]\n";
        let (s, problems) = Settings::parse(text);
        assert_eq!(problems.len(), 7, "{problems:?}");
        assert_eq!(s.graphics.detail, None);
        assert_eq!(s.graphics.intro, None);
        assert_eq!(s.graphics.far_pairs(), ["march_m=1500"]);
    }

    #[test]
    fn not_toml_or_wrong_shapes_are_the_defaults() {
        let (s, problems) = Settings::parse("graphics = [");
        assert_eq!(s, Settings::default());
        assert_eq!(problems.len(), 1);
        let (s, problems) = Settings::parse("graphics = 4\n");
        assert_eq!(s, Settings::default());
        assert_eq!(problems.len(), 1);
        let (s, problems) = Settings::parse("[graphics]\nfar = 1\n[audio]\nvolume = 3\n");
        assert_eq!(s, Settings::default());
        assert_eq!(problems.len(), 1, "unknown tables are ignored without a word");
    }

    #[test]
    fn settings_save_and_load_round_trip() {
        let dir = temp("settings");
        let mut s = Settings::default();
        s.graphics.detail = Some("mobile".into());
        s.graphics.intro = Some(false);
        s.graphics.far.insert("march".into(), "0".into());
        s.graphics.far.insert("view_m".into(), "96.5".into());
        s.save(&dir).unwrap();
        assert!(!dir.join("settings.toml.tmp").exists(), "the temporary file is renamed away");
        let (back, problems) = Settings::load(&dir);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(back, s);
        // an empty set of settings is a file with an empty table, which reads back as the same
        Settings::default().save(&dir).unwrap();
        assert_eq!(Settings::load(&dir).0, Settings::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_keeps_tables_this_version_does_not_know() {
        let dir = temp("keeps");
        std::fs::write(dir.join(SETTINGS_FILE), "[display]\nwindow = \"fullscreen\"\nfps = 120\n[graphics]\ndetail = \"mobile\"\n[audio]\nvolume = 3\n").unwrap();
        // what the launcher does: it reads the file, changes the graphics and writes it back
        let (mut s, problems) = Settings::load(&dir);
        assert!(problems.is_empty(), "{problems:?}");
        s.graphics.intro = Some(false);
        s.save(&dir).unwrap();
        let back: toml::Table = std::fs::read_to_string(dir.join(SETTINGS_FILE)).unwrap().parse().unwrap();
        assert_eq!(back["display"]["window"].as_str(), Some("fullscreen"));
        assert_eq!(back["display"]["fps"].as_integer(), Some(120));
        assert_eq!(back["audio"]["volume"].as_integer(), Some(3));
        assert_eq!(back["graphics"]["detail"].as_str(), Some("mobile"));
        assert_eq!(back["graphics"]["intro"].as_bool(), Some(false));
        // a save with nothing changed keeps them too
        let (s, _) = Settings::load(&dir);
        s.save(&dir).unwrap();
        assert_eq!(Settings::load(&dir).0, s);
        assert!(std::fs::read_to_string(dir.join(SETTINGS_FILE)).unwrap().contains("[display]"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_replaces_a_file_that_is_not_toml() {
        let dir = temp("garbage");
        std::fs::write(dir.join(SETTINGS_FILE), "graphics = [").unwrap();
        let mut s = Settings::default();
        s.graphics.detail = Some("browser".into());
        s.save(&dir).unwrap();
        assert_eq!(Settings::load(&dir).0, s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saving_leaves_out_what_the_client_would_refuse() {
        let mut s = Settings::default();
        s.graphics.detail = Some("ultra".into());
        s.graphics.far.insert("bogus".into(), "1".into());
        s.graphics.far.insert("march".into(), "0".into());
        let (back, problems) = Settings::parse(&s.to_toml());
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(back.graphics.detail, None);
        assert_eq!(back.graphics.far_pairs(), ["march=0"]);
    }

    #[test]
    fn missing_and_unreadable_files_are_the_defaults() {
        let dir = temp("missing");
        let (s, problems) = Settings::load(&dir);
        assert_eq!(s, Settings::default());
        assert!(problems.is_empty(), "a missing file is not a problem");
        assert_eq!(Controls::load(&dir), Controls::default());
        assert_eq!(Voice::load(&dir), Voice::default());
        std::fs::write(dir.join("settings.toml"), [0xff, 0xfe, 0x00]).unwrap();
        std::fs::write(dir.join("controls.json"), "{ not json").unwrap();
        std::fs::write(dir.join("voice.json"), [0xff, 0xfe]).unwrap();
        let (s, problems) = Settings::load(&dir);
        assert_eq!(s, Settings::default());
        assert_eq!(problems.len(), 1);
        assert_eq!(Controls::load(&dir), Controls::default());
        assert_eq!(Voice::load(&dir), Voice::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn display_is_read_and_checked_field_by_field() {
        let (d, problems) = Display::parse("[display]\nwindow = \" Fullscreen \"\nfps = 144\nbrightness = -0.5\n");
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(d, Display { window: Some("fullscreen".into()), fps: Some(144), brightness: Some(-0.5) });
        let (d, problems) = Display::parse("[display]\nfps = 0\nbrightness = -2\n");
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(d, Display { window: None, fps: Some(0), brightness: Some(-2.0) });
    }

    #[test]
    fn bad_display_fields_drop_alone_and_are_reported() {
        let text = "[display]\nwindow = \"retro\"\nfps = 90\nbrightness = 2.5\n[graphics]\ndetail = \"mobile\"\n";
        let (d, problems) = Display::parse(text);
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert_eq!(d, Display::default());
        // the wrong kinds of value, and a value that is not finite
        let (d, problems) = Display::parse("[display]\nwindow = 1\nfps = 60.0\nbrightness = \"bright\"\n");
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert_eq!(d, Display::default());
        let (d, problems) = Display::parse("[display]\nfps = -30\nbrightness = nan\nwindow = \"borderless\"\n");
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert_eq!(d.window.as_deref(), Some("borderless"));
        assert_eq!((d.fps, d.brightness), (None, None));
        let (d, problems) = Display::parse("display = 3\n");
        assert_eq!(d, Display::default());
        assert_eq!(problems.len(), 1);
        let (d, problems) = Display::parse("display = [");
        assert_eq!(d, Display::default());
        assert_eq!(problems.len(), 1);
    }

    #[test]
    fn display_save_keeps_the_other_tables() {
        let dir = temp("display-keeps");
        std::fs::write(dir.join(SETTINGS_FILE), "[graphics]\ndetail = \"mobile\"\n[audio]\nvolume = 3\n[display]\nwindow = \"windowed\"\n").unwrap();
        let want = Display { window: Some("fullscreen".into()), fps: Some(144), brightness: Some(0.5) };
        want.save(&dir).unwrap();
        let back: toml::Table = std::fs::read_to_string(dir.join(SETTINGS_FILE)).unwrap().parse().unwrap();
        assert_eq!(back["graphics"]["detail"].as_str(), Some("mobile"));
        assert_eq!(back["audio"]["volume"].as_integer(), Some(3));
        assert_eq!(Display::load(&dir), (want.clone(), Vec::new()));
        // the graphics writer keeps the display table too
        let (mut s, _) = Settings::load(&dir);
        s.graphics.intro = Some(false);
        s.save(&dir).unwrap();
        assert_eq!(Display::load(&dir).0, want);
        assert_eq!(Settings::load(&dir).0.graphics.intro, Some(false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn display_save_leaves_out_what_the_client_would_refuse() {
        let dir = temp("display-checked");
        let bad = Display { window: Some("retro".into()), fps: Some(90), brightness: Some(9.0) };
        bad.save(&dir).unwrap();
        assert_eq!(Display::load(&dir), (Display::default(), Vec::new()));
        Display::default().save(&dir).unwrap();
        assert_eq!(Display::load(&dir).0, Display::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn controls_round_trip_and_keep_the_json_shape() {
        let mut c = Controls { version: 1, ..Default::default() };
        c.keyboard.insert("Jump".into(), vec!["key:Space".into(), "mouse:Left click".into()]);
        c.gamepad.insert("Jump".into(), vec!["pad:South".into()]);
        c.settings.invert_y = true;
        let v: serde_json::Value = serde_json::from_str(&c.to_json()).unwrap();
        assert_eq!(
            v,
            serde_json::json!({
                "version": 1,
                "keyboard": { "Jump": ["key:Space", "mouse:Left click"] },
                "gamepad": { "Jump": ["pad:South"] },
                "settings": { "mouse_look": 0.0035, "stick_look": 2.6, "invert_y": true, "dead_zone": 0.15, "nintendo_confirm": false, "minimap": "north", "minimap_zoom": 1 }
            })
        );
        // a file from before the minimap had a setting reads as north up
        let old = Controls::from_json(r#"{"version": 1, "settings": {"invert_y": true}}"#);
        assert_eq!(old.settings.minimap, "north");
        assert_eq!(old.settings.minimap_zoom, 1);
        let dir = temp("controls");
        c.save(&dir).unwrap();
        assert_eq!(Controls::load(&dir), c);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn controls_missing_fields_keep_their_defaults() {
        let c = Controls::from_json(r#"{"settings":{"invert_y":true}}"#);
        assert!(c.keyboard.is_empty() && c.gamepad.is_empty());
        assert_eq!(c.version, 0);
        assert!(c.settings.invert_y);
        assert_eq!(c.settings.dead_zone, 0.15);
        assert_eq!(Controls::from_json("not json"), Controls::default());
        assert_eq!(Controls::from_json(r#"{"keyboard": 5}"#), Controls::default());
    }

    #[test]
    fn voice_round_trips_and_fixes_bad_values() {
        let v = Voice { enabled: true, device_in: Some("USB Mic".into()), device_out: None, in_gain: 2.5, out_gain: 0.5, ptt: false, channel: VOICE_PARTY };
        assert_eq!(Voice::from_json(&v.to_json()), v);
        let dir = temp("voice");
        v.save(&dir).unwrap();
        assert_eq!(Voice::load(&dir), v);
        let _ = std::fs::remove_dir_all(&dir);
        let s = Voice::from_json(r#"{"enabled":true,"in_gain":99,"out_gain":-1,"channel":5,"device_in":"\u0007  "}"#);
        assert!(s.enabled);
        assert_eq!((s.in_gain, s.out_gain, s.channel), (4.0, 0.0, VOICE_NEARBY));
        assert_eq!(s.device_in, None);
        assert_eq!(Voice::from_json("not json"), Voice::default());
    }
}
