//! The Graphics tab: the desktop game's `settings.toml` defaults, its `[graphics]` detail and intro
//! and its `[display]` window, frame limit and brightness, read and written with `vox_settings` (the
//! same file the launcher's Settings page writes). They take effect at the next start, as the
//! client reads them only then (`bins/vox-client/src/main.rs`, `display.rs`). The browser has no
//! such file, so the tab is the desktop's only.

use bevy::prelude::*;
use vox_settings::{BRIGHTNESS_STOPS, Display, FPS_LIMITS, Settings, WINDOW_MODES};

use super::{Choice, rows::Row};

/// One step a Graphics choice takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gfx {
    /// the detail profile, by its place in [`DETAILS`]
    Detail(u8),
    /// the window mode, by its place in `WINDOW_MODES`
    Window(u8),
    /// the frame limit, by its place in `FPS_LIMITS`
    Fps(u8),
    /// brightness down (-1) or up (1) a quarter stop
    Brightness(i8),
    /// the studio intro on or off
    Intro,
}

/// The detail profiles offered here, as the file names them, with the words the tab shows. The
/// browser and mobile profiles are for those builds and are not offered on a desktop.
pub const DETAILS: [(&str, &str); 3] = [("desktop", "Standard"), ("high", "High"), ("deck", "Handheld")];

/// A quarter stop: the brightness step.
const STEP: f64 = 0.25;

/// The file's tables as the tab last read or wrote them.
#[derive(Resource, Default)]
pub struct GraphicsFile {
    pub settings: Settings,
    pub display: Display,
    loaded: bool,
    /// what went wrong with the last save, shown under the rows
    pub problem: Option<String>,
}

impl GraphicsFile {
    /// Reads the file the first time the tab opens.
    pub fn load_once(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        #[cfg(not(target_arch = "wasm32"))]
        {
            let dir = crate::files::user_dir();
            self.settings = Settings::load(&dir).0;
            self.display = Display::load(&dir).0;
        }
    }

    /// Takes one step and writes the file.
    pub fn apply(&mut self, g: Gfx) {
        step(&mut self.settings, &mut self.display, g);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let dir = crate::files::user_dir();
            // the graphics table first, then the display table into the file it wrote
            let saved = self.settings.save(&dir).and_then(|_| self.display.save(&dir));
            self.problem = saved.err().map(|e| format!("Could not save settings.toml: {e}"));
        }
    }
}

/// One step on the tables, with no file: what [`GraphicsFile::apply`] writes.
pub fn step(settings: &mut Settings, display: &mut Display, g: Gfx) {
    match g {
        Gfx::Detail(i) => settings.graphics.detail = DETAILS.get(i as usize).map(|(name, _)| name.to_string()),
        Gfx::Window(i) => display.window = WINDOW_MODES.get(i as usize).map(|m| m.to_string()),
        Gfx::Fps(i) => display.fps = FPS_LIMITS.get(i as usize).copied(),
        Gfx::Brightness(d) => {
            let b = (display.brightness.unwrap_or(0.0) + f64::from(d) * STEP).clamp(-BRIGHTNESS_STOPS, BRIGHTNESS_STOPS);
            // nought is the default, so the file says nothing
            display.brightness = (b.abs() > 1e-9).then_some(b);
        }
        Gfx::Intro => settings.graphics.intro = Some(!settings.graphics.intro.unwrap_or(true)),
    }
}

fn fps_word(f: u32) -> String {
    if f == 0 { "None".into() } else { f.to_string() }
}

fn title_case(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// The tab's rows. A row's value is the word of its current choice, which `draw_rows` marks.
pub fn rows(settings: &Settings, display: &Display) -> Vec<Row> {
    let detail = settings.graphics.detail.as_deref().and_then(|d| DETAILS.iter().find(|(n, _)| *n == d)).map_or("Standard", |(_, w)| *w);
    let window = title_case(display.window.as_deref().unwrap_or("windowed"));
    let fps = display.fps.map_or_else(|| "None".to_string(), fps_word);
    let b = display.brightness.unwrap_or(0.0);
    vec![
        ("Detail".into(), detail.into(), DETAILS.iter().enumerate().map(|(i, (_, w))| (Choice::Gfx(Gfx::Detail(i as u8)), w.to_string())).collect()),
        ("Window".into(), window, WINDOW_MODES.iter().enumerate().map(|(i, m)| (Choice::Gfx(Gfx::Window(i as u8)), title_case(m))).collect()),
        ("Frame limit".into(), fps, FPS_LIMITS.iter().enumerate().map(|(i, f)| (Choice::Gfx(Gfx::Fps(i as u8)), fps_word(*f))).collect()),
        (
            "Brightness".into(),
            if b == 0.0 { "0".into() } else { format!("{b:+.2}") },
            vec![(Choice::Gfx(Gfx::Brightness(-1)), "-".into()), (Choice::Gfx(Gfx::Brightness(1)), "+".into())],
        ),
        ("Studio intro".into(), String::new(), vec![(Choice::Gfx(Gfx::Intro), if settings.graphics.intro.unwrap_or(true) { "On" } else { "Off" }.into())]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_write_only_what_the_file_takes() {
        let (mut s, mut d) = (Settings::default(), Display::default());
        step(&mut s, &mut d, Gfx::Detail(2));
        assert_eq!(s.graphics.detail.as_deref(), Some("deck"));
        step(&mut s, &mut d, Gfx::Window(1));
        assert_eq!(d.window.as_deref(), Some("borderless"));
        step(&mut s, &mut d, Gfx::Fps(3));
        assert_eq!(d.fps, Some(0));
        for _ in 0..20 {
            step(&mut s, &mut d, Gfx::Brightness(1));
        }
        assert_eq!(d.brightness, Some(BRIGHTNESS_STOPS));
        for _ in 0..8 {
            step(&mut s, &mut d, Gfx::Brightness(-1));
        }
        assert_eq!(d.brightness, None);
        step(&mut s, &mut d, Gfx::Intro);
        assert_eq!(s.graphics.intro, Some(false));
        // every value written is one the file reads back unchanged
        assert_eq!(d.clone().checked(), d);
        for (name, _) in DETAILS {
            assert!(vox_settings::DETAILS.contains(&name));
        }
    }

    #[test]
    fn the_rows_name_the_current_choice() {
        let (s, mut d) = (Settings::default(), Display::default());
        let r = rows(&s, &d);
        assert_eq!(r[0].1, "Standard");
        assert_eq!(r[1].1, "Windowed");
        d.fps = Some(60);
        assert_eq!(rows(&s, &d)[2].1, "60");
        // each segmented row's value is one of its buttons' words, so `draw_rows` can mark it
        for row in rows(&s, &d).iter().take(3) {
            assert!(row.2.iter().any(|(_, w)| *w == row.1), "{}", row.0);
        }
    }
}
