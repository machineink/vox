//! The Graphics tab: the desktop game's `settings.toml` defaults, its `[graphics]` detail and intro
//! and its `[display]` window, frame limit and brightness, read and written with `vox_settings` (the
//! same file the launcher's Settings page writes). They take effect at the next start, as the
//! client reads them only then (`bins/vox-client/src/main.rs`, `display.rs`). The browser has no
//! such file, so the tab is the desktop's only.

use bevy::prelude::*;
use vox_settings::{BRIGHTNESS_STOPS, Display, FPS_LIMITS, Settings, ANTI_ALIASING, UPSCALERS, UPSCALE_QUALITIES, WINDOW_MODES};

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
    /// the upscaler: 0 is Auto (the preset's), then each of `UPSCALERS` after it
    Upscaler(u8),
    /// the upscaler's quality mode, by its place in `UPSCALE_QUALITIES`
    UpscaleQuality(u8),
    /// anti-aliasing: 0 is Auto (the preset's), then each of `ANTI_ALIASING` after it
    Aa(u8),
    /// the upscaler's sharpness down (-1) or up (1) a tenth
    Sharpness(i8),
    /// frame generation on or off
    FrameGen(bool),
}

/// The words the Upscaling row shows, in the order of `UPSCALERS`.
/// The words the Anti-aliasing row shows, in the order of `ANTI_ALIASING`.
const AA_WORDS: [&str; 4] = ["Off", "MSAA", "FXAA", "SMAA"];
const UPSCALER_WORDS: [&str; 4] = ["Off", "FSR 1", "FSR 2", "DLSS"];
/// The words the Quality mode row shows, in the order of `UPSCALE_QUALITIES`.
const QUALITY_WORDS: [&str; 5] = ["Native", "Quality", "Balanced", "Performance", "Ultra Performance"];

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
    /// whether this computer can run DLSS (set from `upscale::DlssAvailable` by [`sync_dlss`])
    pub dlss: bool,
    /// what frame generation is doing right now, in words (set by [`sync_frame_generation`]); empty when it is off
    pub frame_status: String,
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
            self.problem = saved.err().map(|e| format!("Couldn't save your settings: {e}"));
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
        Gfx::Upscaler(i) => settings.graphics.upscaler = (i as usize).checked_sub(1).and_then(|i| UPSCALERS.get(i)).map(|w| w.to_string()),
        Gfx::Aa(i) => settings.graphics.anti_aliasing = (i as usize).checked_sub(1).and_then(|i| ANTI_ALIASING.get(i)).map(|w| w.to_string()),
        Gfx::UpscaleQuality(i) => settings.graphics.upscale_quality = UPSCALE_QUALITIES.get(i as usize).map(|w| w.to_string()),
        Gfx::FrameGen(on) => settings.graphics.frame_generation = Some(if on { "on" } else { "off" }.to_string()),
        Gfx::Sharpness(d) => {
            let v = (settings.graphics.sharpness.unwrap_or(f64::from(crate::upscale::DEFAULT_SHARPNESS)) + f64::from(d) * 0.1).clamp(0.0, 1.0);
            settings.graphics.sharpness = Some((v * 10.0).round() / 10.0);
        }
    }
}

/// Keeps [`GraphicsFile::dlss`] as the upscaler's own startup check found it.
pub fn sync_dlss(mut gfx: ResMut<GraphicsFile>, available: Option<Res<crate::upscale::DlssAvailable>>) {
    let now = available.is_some_and(|a| a.0);
    if gfx.dlss != now {
        gfx.dlss = now;
    }
}

/// What frame generation is doing, in plain words: the hint line says it while the Frame generation row has focus. `asked` is whether this run
/// was started with it on; `in_file` is what the file says now (a change there waits for the next start).
pub fn frame_generation_line(asked: bool, status: &crate::framegen::Status, in_file: bool) -> String {
    use crate::framegen::WhyNot;
    match (asked, in_file) {
        (false, false) => String::new(),
        (false, true) => "Turns on the next time the game starts".into(),
        (true, _) => {
            let tail = if !in_file { " (turns off the next time the game starts)" } else { "" };
            let now = if status.running {
                "Running".to_string()
            } else {
                match status.why_not {
                    Some(WhyNot::CapMissed) if status.retry_in >= 1.0 => format!("{} (trying again in {:.0} s)", WhyNot::CapMissed.text(), status.retry_in),
                    Some(why) => why.text().to_string(),
                    None => "Starting".to_string(),
                }
            };
            format!("{now}{tail}")
        }
    }
}

/// Keeps [`GraphicsFile::frame_status`] as the running game has it.
pub fn sync_frame_generation(mut gfx: ResMut<GraphicsFile>, settings: Option<Res<crate::framegen::Settings>>, status: Option<Res<crate::framegen::Status>>) {
    let asked = settings.is_some_and(|s| s.enabled);
    let in_file = gfx.settings.graphics.frame_generation.as_deref() == Some("on");
    let line = frame_generation_line(asked, &status.map(|s| *s).unwrap_or_default(), in_file);
    if gfx.frame_status != line {
        gfx.frame_status = line;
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
pub fn rows(settings: &Settings, display: &Display, dlss: bool) -> Vec<Row> {
    let detail = settings.graphics.detail.as_deref().and_then(|d| DETAILS.iter().find(|(n, _)| *n == d)).map_or("Standard", |(_, w)| *w);
    let window = title_case(display.window.as_deref().unwrap_or("windowed"));
    let fps = display.fps.map_or_else(|| "None".to_string(), fps_word);
    let b = display.brightness.unwrap_or(0.0);
    let g = &settings.graphics;
    let upscaler = g.upscaler.as_deref().and_then(|u| UPSCALERS.iter().position(|w| *w == u)).map_or("Auto", |i| UPSCALER_WORDS[i]);
    let upscaler_on = !matches!(g.upscaler.as_deref(), Some("off"));
    let quality = g.upscale_quality.as_deref().and_then(|q| UPSCALE_QUALITIES.iter().position(|w| *w == q)).map_or("Quality", |i| QUALITY_WORDS[i]);
    let sharp = g.sharpness.unwrap_or(f64::from(crate::upscale::DEFAULT_SHARPNESS));
    let mut upscaling: Vec<(Choice, String)> = vec![(Choice::Gfx(Gfx::Upscaler(0)), "Auto".into())];
    for (i, w) in UPSCALER_WORDS.iter().enumerate() {
        // DLSS needs an NVIDIA RTX card: where this computer has none the game uses FSR 2 instead, and says so here
        let word = if UPSCALERS[i] == "dlss" && !dlss { "DLSS (uses FSR 2 here)" } else { w };
        upscaling.push((Choice::Gfx(Gfx::Upscaler(i as u8 + 1)), word.into()));
    }
    let upscaler = if upscaler == "DLSS" && !dlss { "DLSS (uses FSR 2 here)" } else { upscaler };
    let aa = g.anti_aliasing.as_deref().and_then(|a| ANTI_ALIASING.iter().position(|w| *w == a)).map_or("Auto", |i| AA_WORDS[i]);
    let mut aa_choices: Vec<(Choice, String)> = vec![(Choice::Gfx(Gfx::Aa(0)), "Auto".into())];
    aa_choices.extend(AA_WORDS.iter().enumerate().map(|(i, w)| (Choice::Gfx(Gfx::Aa(i as u8 + 1)), w.to_string())));
    let mut v = vec![
        ("Detail".into(), detail.into(), DETAILS.iter().enumerate().map(|(i, (_, w))| (Choice::Gfx(Gfx::Detail(i as u8)), w.to_string())).collect()),
        ("Window".into(), window, WINDOW_MODES.iter().enumerate().map(|(i, m)| (Choice::Gfx(Gfx::Window(i as u8)), title_case(m))).collect()),
        ("Frame limit".into(), fps, FPS_LIMITS.iter().enumerate().map(|(i, f)| (Choice::Gfx(Gfx::Fps(i as u8)), fps_word(*f))).collect()),
        (
            "Brightness".into(),
            if b == 0.0 { "0".into() } else { format!("{b:+.2}") },
            vec![(Choice::Gfx(Gfx::Brightness(-1)), "-".into()), (Choice::Gfx(Gfx::Brightness(1)), "+".into())],
        ),
        ("Studio intro".into(), String::new(), vec![(Choice::Gfx(Gfx::Intro), if settings.graphics.intro.unwrap_or(true) { "On" } else { "Off" }.into())]),
        ("Anti-aliasing".into(), aa.into(), aa_choices),
        ("Upscaling".into(), upscaler.into(), upscaling),
    ];
    // the quality mode and sharpness only mean something while an upscaler is on
    if upscaler_on {
        v.push((
            "Quality mode".into(),
            quality.into(),
            QUALITY_WORDS.iter().enumerate().map(|(i, w)| (Choice::Gfx(Gfx::UpscaleQuality(i as u8)), w.to_string())).collect(),
        ));
        v.push((
            "Sharpness".into(),
            format!("{sharp:.1}"),
            vec![(Choice::Gfx(Gfx::Sharpness(-1)), "-".into()), (Choice::Gfx(Gfx::Sharpness(1)), "+".into())],
        ));
    }
    // one button that says the state and flips it, like the intro's
    let frame_gen_on = g.frame_generation.as_deref() == Some("on");
    v.push(("Frame generation".into(), String::new(), vec![(Choice::Gfx(Gfx::FrameGen(!frame_gen_on)), if frame_gen_on { "On" } else { "Off" }.into())]));
    v
}

/// The one short line under the rows for the row that has focus: what it does, in plain words. The
/// longer explanations are in `docs/upscaling.md`. The NVIDIA notices the DLSS licence asks for are in
/// `licenses/NVIDIA-DLSS-NOTICES.txt` beside the game.
pub fn hint(g: Gfx) -> &'static str {
    match g {
        Gfx::Detail(_) => "How much the game draws. Handheld is the lightest.",
        Gfx::Window(_) => "Windowed, or the whole screen.",
        Gfx::Fps(_) => "The game will not draw faster than this.",
        Gfx::Brightness(_) => "Makes everything lighter or darker.",
        Gfx::Intro => "The studio logo shown when the game starts.",
        Gfx::Upscaler(_) => "Draws smaller, then sharpens, for more frames. DLSS is NVIDIA's (licenses folder).",
        Gfx::UpscaleQuality(_) => "Native is sharpest. Ultra Performance is fastest.",
        Gfx::Sharpness(_) => "How crisp the stretched picture looks.",
        Gfx::FrameGen(_) => "Makes extra frames between real ones, for smoother motion. Needs FSR 2 or DLSS.",
        Gfx::Aa(_) => "Smooths jagged edges. MSAA is best, FXAA is lightest.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_has_one_short_plain_hint() {
        let all = [Gfx::Detail(0), Gfx::Window(0), Gfx::Fps(0), Gfx::Brightness(1), Gfx::Intro, Gfx::Upscaler(0), Gfx::UpscaleQuality(0), Gfx::Aa(0), Gfx::Sharpness(1)];
        for g in all {
            let h = hint(g);
            assert!(!h.is_empty() && h.len() <= 90 && !h.contains('\n'), "{g:?}: {h}");
        }
    }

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
    fn frame_generation_is_off_until_it_is_turned_on() {
        let (mut s, mut d) = (Settings::default(), Display::default());
        let word = |s: &Settings, d: &Display| rows(s, d, true).iter().find(|r| r.0 == "Frame generation").map(|r| r.2[0].1.clone());
        assert_eq!(word(&s, &d).as_deref(), Some("Off"));
        step(&mut s, &mut d, Gfx::FrameGen(true));
        assert_eq!(s.graphics.frame_generation.as_deref(), Some("on"));
        assert_eq!(word(&s, &d).as_deref(), Some("On"));
        step(&mut s, &mut d, Gfx::FrameGen(false));
        assert_eq!(s.graphics.frame_generation.as_deref(), Some("off"));
        // what it writes is a word the file takes
        assert!(vox_settings::FRAME_GENERATION.contains(&s.graphics.frame_generation.as_deref().unwrap()));
    }

    #[test]
    fn frame_generation_says_what_it_is_doing() {
        use crate::framegen::{Status, WhyNot};
        let idle = Status::default();
        assert_eq!(frame_generation_line(false, &idle, false), "");
        assert!(frame_generation_line(false, &idle, true).contains("next time the game starts"));
        assert_eq!(frame_generation_line(true, &Status { running: true, ..idle }, true), "Running");
        assert_eq!(frame_generation_line(true, &Status { why_not: Some(WhyNot::NeedsTemporalUpscaler), ..idle }, true), "Needs FSR 2 or DLSS");
        let paused = Status { why_not: Some(WhyNot::CapMissed), retry_in: 42.4, ..idle };
        assert_eq!(frame_generation_line(true, &paused, true), "Paused: frame rate too low (trying again in 42 s)");
        assert!(frame_generation_line(true, &Status { running: true, ..idle }, false).ends_with("(turns off the next time the game starts)"));
    }

    #[test]
    fn upscaling_steps_write_words_the_file_takes() {
        let (mut s, mut d) = (Settings::default(), Display::default());
        let rows_now = |s: &Settings, d: &Display, dlss| rows(s, d, dlss);
        // unset is Auto, and the quality rows are offered (Auto may mean the Deck's FSR 1)
        assert_eq!(rows_now(&s, &d, true)[6].1, "Auto");
        step(&mut s, &mut d, Gfx::Upscaler(3));
        assert_eq!(s.graphics.upscaler.as_deref(), Some("fsr2"));
        step(&mut s, &mut d, Gfx::UpscaleQuality(3));
        assert_eq!(s.graphics.upscale_quality.as_deref(), Some("performance"));
        for _ in 0..30 {
            step(&mut s, &mut d, Gfx::Sharpness(1));
        }
        assert_eq!(s.graphics.sharpness, Some(1.0));
        step(&mut s, &mut d, Gfx::Upscaler(4));
        assert_eq!(rows_now(&s, &d, false)[6].1, "DLSS (uses FSR 2 here)");
        assert_eq!(rows_now(&s, &d, true)[6].1, "DLSS");
        // Off hides the quality rows; Auto clears the key
        step(&mut s, &mut d, Gfx::Upscaler(1));
        assert_eq!(rows_now(&s, &d, true).len(), 8);
        step(&mut s, &mut d, Gfx::Upscaler(0));
        assert_eq!(s.graphics.upscaler, None);
        // every word written is one the file reads back unchanged
        let (back, problems) = Settings::parse(&s.to_toml());
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(back.graphics, s.graphics);
    }

    #[test]
    fn the_rows_name_the_current_choice() {
        let (s, mut d) = (Settings::default(), Display::default());
        let r = rows(&s, &d, false);
        assert_eq!(r[0].1, "Standard");
        assert_eq!(r[1].1, "Windowed");
        d.fps = Some(60);
        assert_eq!(rows(&s, &d, false)[2].1, "60");
        // each segmented row's value is one of its buttons' words, so `draw_rows` can mark it
        for row in rows(&s, &d, false).iter().take(3) {
            assert!(row.2.iter().any(|(_, w)| *w == row.1), "{}", row.0);
        }
    }
}
