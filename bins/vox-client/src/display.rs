//! The display settings the client applies at start: window mode, frame limit and brightness, from
//! `settings.toml`'s `[display]` table (read by `vox_settings::Display`, checked there). This file
//! maps the file's words to Bevy's settings. The mapping is pure, so its tests run without a
//! window or a GPU.
//!
//! The desktop client applies all three. The browser keeps the defaults for now: it does not read
//! `settings.toml`, so none of the three apply there. A measurement run or a picture
//! (`VOX_SCREENSHOT`) keeps the defaults too (`lib.rs`).

use std::time::Duration;

use bevy::{
    window::{MonitorSelection, VideoModeSelection, WindowMode},
    winit::{UpdateMode, WinitSettings},
};

/// The window mode for the file's `window` word. Nothing, or a word the file does not take, is
/// windowed.
pub fn window_mode(word: Option<&str>) -> WindowMode {
    match word {
        Some("borderless") => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
        Some("fullscreen") => WindowMode::Fullscreen(MonitorSelection::Current, VideoModeSelection::Current),
        _ => WindowMode::Windowed,
    }
}

/// The event loop's settings for a frame limit in frames a second. None or 0 is no limit, which is
/// Bevy's own game default. A limit waits a fixed time between updates and wakes for nothing else:
/// with the window and device events left in, every mouse move would start a frame and the cap
/// would not hold. The unfocused mode stays Bevy's (a low-power 60 Hz), so a background window
/// costs little whatever the limit.
pub fn winit_settings(fps: Option<u32>) -> WinitSettings {
    let game = WinitSettings::game();
    match fps.filter(|f| *f > 0) {
        None => game,
        Some(fps) => WinitSettings {
            focused_mode: UpdateMode::Reactive {
                wait: Duration::from_secs_f64(1.0 / f64::from(fps)),
                react_to_device_events: false,
                react_to_user_events: false,
                react_to_window_events: false,
            },
            unfocused_mode: game.unfocused_mode,
        },
    }
}

/// The Deck's window, in physical pixels: its panel is 1280x800, and the GPU is a quarter of a
/// desktop's, so it draws no more than that however big the compositor says the screen is.
pub const DECK_SIZE: (u32, u32) = (1280, 800);

/// The render scale asked for (`--render-scale 0.75`, or `VOX_RENDER_SCALE`): a number from 0.25 to
/// 1. Nothing, or a word that is not such a number, is no scale asked for.
pub fn render_scale(word: Option<&str>) -> Option<f32> {
    let v: f32 = word?.trim().parse().ok()?;
    v.is_finite().then(|| v.clamp(0.25, 1.0))
}

/// The window's size at start. `base` is the logical size (the default window, or a picture's
/// `VOX_SCREENSHOT_SIZE`); `scale` the render scale asked for.
///
/// On the Deck the window is 1280x800 in physical pixels whatever scale factor the compositor
/// reports: a report showed a 2773x1560 window, which is the default 1280x720 handed to winit as a
/// *logical* size (`bevy_winit` does that when no override is set) on a screen the compositor
/// scales by 2.1667: 4.3 million pixels where the panel has one million. The factor is taken over (an override of 1, or the scale asked for) so the physical
/// size is the logical one times the scale; the HUD stays crisp because it is laid out in logical
/// pixels at the window's own size (`fit_ui_scale`), and the display scales the picture up.
/// Elsewhere a scale below 1 is the same: the logical size stays and the surface shrinks. With no
/// scale asked for, off the Deck, the window is untouched.
///
/// This holds for a window. Fullscreen takes the monitor's own size from the compositor, which
/// this cannot shrink.
pub fn window_resolution(deck: bool, base: Option<(u32, u32)>, scale: Option<f32>) -> bevy::window::WindowResolution {
    use bevy::window::WindowResolution;
    let scale = scale.map(|s| s.clamp(0.25, 1.0));
    match (deck, base, scale) {
        (false, None, None) => WindowResolution::default(),
        (false, Some((w, h)), None) => WindowResolution::new(w, h),
        (deck, base, scale) => {
            let (w, h) = base.unwrap_or(if deck { DECK_SIZE } else { (1280, 720) });
            let (w, h) = if deck { (w.min(DECK_SIZE.0), h.min(DECK_SIZE.1)) } else { (w, h) };
            let s = scale.unwrap_or(1.0);
            // `new` takes physical pixels and the override divides them back into the logical size
            let phys = |v: u32| ((v as f32 * s).round() as u32).max(1);
            WindowResolution::new(phys(w), phys(h)).with_scale_factor_override(s)
        }
    }
}

/// The brightness in stops for the file's `brightness` (-2 to 2; nothing or a value that is not a
/// number is 0). Outdoors takes it off the sky's exposure, so a positive value is brighter.
pub fn brightness_stops(brightness: Option<f64>) -> f32 {
    match brightness.filter(|b| b.is_finite()) {
        Some(b) => b.clamp(-vox_settings::BRIGHTNESS_STOPS, vox_settings::BRIGHTNESS_STOPS) as f32,
        None => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_scale_words() {
        assert_eq!(render_scale(Some("0.75")), Some(0.75));
        assert_eq!(render_scale(Some(" 2 ")), Some(1.0), "never above the native size");
        assert_eq!(render_scale(Some("0.01")), Some(0.25));
        assert_eq!(render_scale(Some("nan")), None);
        assert_eq!(render_scale(Some("big")), None);
        assert_eq!(render_scale(None), None);
    }

    #[test]
    fn the_deck_window_is_its_panel_whatever_the_compositor_says() {
        let w = window_resolution(true, None, None);
        assert_eq!((w.physical_width(), w.physical_height()), (1280, 800));
        let w = window_resolution(true, None, Some(0.75));
        assert_eq!((w.width(), w.height()), (1280.0, 800.0), "the layout stays the panel's");
        assert_eq!((w.physical_width(), w.physical_height()), (960, 600));
        let w = window_resolution(true, Some((3840, 2160)), None);
        assert_eq!((w.physical_width(), w.physical_height()), (1280, 800), "a size asked for is capped on the Deck");
    }

    #[test]
    fn a_desktop_window_is_untouched_unless_a_scale_is_asked_for() {
        let d = window_resolution(false, None, None);
        let r = bevy::window::WindowResolution::default();
        assert_eq!((d.width(), d.height(), d.scale_factor_override()), (r.width(), r.height(), None));
        let w = window_resolution(false, None, Some(0.5));
        assert_eq!((w.physical_width(), w.physical_height()), (640, 360));
    }


    fn fps_wait(w: &WinitSettings) -> Option<Duration> {
        match w.focused_mode {
            UpdateMode::Reactive { wait, react_to_device_events: false, react_to_user_events: false, react_to_window_events: false } => Some(wait),
            _ => None,
        }
    }

    #[test]
    fn display_window_words_map_to_bevy_modes() {
        assert_eq!(window_mode(None), WindowMode::Windowed);
        assert_eq!(window_mode(Some("windowed")), WindowMode::Windowed);
        assert_eq!(window_mode(Some("borderless")), WindowMode::BorderlessFullscreen(MonitorSelection::Current));
        assert_eq!(window_mode(Some("fullscreen")), WindowMode::Fullscreen(MonitorSelection::Current, VideoModeSelection::Current));
        // the file checks its words; anything else that gets here is windowed, not a full screen
        assert_eq!(window_mode(Some("retro")), WindowMode::Windowed);
    }

    #[test]
    fn display_frame_limits_map_to_waits() {
        // no limit: Bevy's game settings, unchanged
        for fps in [None, Some(0)] {
            let w = winit_settings(fps);
            assert!(matches!(w.focused_mode, UpdateMode::Continuous), "no limit for {fps:?}");
            assert_eq!(w.unfocused_mode, WinitSettings::game().unfocused_mode);
        }
        assert_eq!(fps_wait(&winit_settings(Some(30))), Some(Duration::from_secs_f64(1.0 / 30.0)));
        assert_eq!(fps_wait(&winit_settings(Some(60))), Some(Duration::from_secs_f64(1.0 / 60.0)));
        assert_eq!(fps_wait(&winit_settings(Some(144))), Some(Duration::from_secs_f64(1.0 / 144.0)));
        // the unfocused mode is kept whatever the limit
        assert_eq!(winit_settings(Some(144)).unfocused_mode, WinitSettings::game().unfocused_mode);
    }

    #[test]
    fn display_brightness_is_stops_clamped_to_two_either_way() {
        assert_eq!(brightness_stops(None), 0.0);
        assert_eq!(brightness_stops(Some(0.5)), 0.5);
        assert_eq!(brightness_stops(Some(-1.5)), -1.5);
        assert_eq!(brightness_stops(Some(2.0)), 2.0);
        assert_eq!(brightness_stops(Some(-2.0)), -2.0);
        // out of range (the file already refuses these) is held at the edge, not passed on
        assert_eq!(brightness_stops(Some(9.0)), 2.0);
        assert_eq!(brightness_stops(Some(-9.0)), -2.0);
        assert_eq!(brightness_stops(Some(f64::NAN)), 0.0);
        assert_eq!(brightness_stops(Some(f64::INFINITY)), 0.0);
    }

    #[test]
    fn display_file_text_to_settings_end_to_end() {
        let (d, problems) = vox_settings::Display::parse("[display]\nwindow = \"Borderless\"\nfps = 60\nbrightness = -1\n");
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(window_mode(d.window.as_deref()), WindowMode::BorderlessFullscreen(MonitorSelection::Current));
        assert_eq!(fps_wait(&winit_settings(d.fps)), Some(Duration::from_secs_f64(1.0 / 60.0)));
        assert_eq!(brightness_stops(d.brightness), -1.0);
        // an empty file (or none) is what the game did before: windowed, no limit, no change
        let (d, _) = vox_settings::Display::parse("");
        assert_eq!(window_mode(d.window.as_deref()), WindowMode::Windowed);
        assert!(matches!(winit_settings(d.fps).focused_mode, UpdateMode::Continuous));
        assert_eq!(brightness_stops(d.brightness), 0.0);
    }
}
