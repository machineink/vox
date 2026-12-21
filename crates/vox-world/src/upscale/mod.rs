//! Upscaling: the 3D view drawn at a share of the window's size and brought back up to it.
//!
//! **FSR 1** ([`Mode::Fsr1`]): the main pass draws into the top-left `scale` of the camera's
//! full-size texture (Bevy's `MainPassResolutionOverride`), EASU upsamples that to the whole texture
//! before bloom and tonemapping, and RCAS sharpens the tonemapped frame. The HUD is drawn after, at
//! the window's own size, so it stays crisp. Both stages are AMD FidelityFX Super Resolution 1
//! (MIT; the notices are in the shaders), ported to WESL: `assets/shaders/fsr1_easu.wesl` and
//! `fsr1_rcas.wesl`. The design and the numbers are in `docs/upscaling.md`.
//!
//! This file is the part with no GPU in it: the modes and numbers the player can ask for, the
//! size arithmetic, and the camera component the render side reads ([`render`]).

use bevy::{
    ecs::{component::Component, resource::Resource},
    math::UVec2,
    render::extract_component::ExtractComponent,
};

pub mod render;

pub use render::UpscalePlugin;

/// The lowest share of the window's size the 3D view is drawn at.
pub const MIN_SCALE: f32 = 0.25;
/// The share FSR 1 uses when none is asked for: AMD's "Quality" preset (1.5x per axis).
pub const DEFAULT_SCALE: f32 = 2.0 / 3.0;
/// The sharpness used when none is asked for: 0 is none, 1 the most RCAS gives. A little under
/// AMD's own default (0.2 stops, 0.9 here), since voxel edges ring easily.
pub const DEFAULT_SHARPNESS: f32 = 0.8;

/// Which upscaler. The words are those of `--upscaler` and `VOX_UPSCALER`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Mode {
    /// the window is drawn at its own size (or, with a render scale, the compositor upscales it)
    #[default]
    Off,
    /// FSR 1: EASU and RCAS, spatial only
    Fsr1,
    /// the same smaller main pass, brought up with a plain bilinear filter and no sharpening: the
    /// baseline FSR 1 is compared with (a picture, or a measurement, at the same render scale)
    Bilinear,
}

impl Mode {
    pub const WORDS: [&'static str; 3] = ["off", "fsr1", "bilinear"];

    /// The mode for a word (trimmed, any case). None for a word that is not one.
    pub fn parse(word: &str) -> Option<Mode> {
        match word.trim().to_ascii_lowercase().as_str() {
            "off" | "none" | "native" => Some(Mode::Off),
            "fsr1" | "fsr" | "fsr-1" | "easu" => Some(Mode::Fsr1),
            "bilinear" | "linear" => Some(Mode::Bilinear),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Mode::Off => "off",
            Mode::Fsr1 => "fsr1",
            Mode::Bilinear => "bilinear",
        }
    }
}

/// The settings the client asks for: the mode, the share of the window drawn, the sharpness.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub mode: Mode,
    /// 0.25 to 1
    pub scale: f32,
    /// 0 to 1
    pub sharpness: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { mode: Mode::Off, scale: 1.0, sharpness: DEFAULT_SHARPNESS }
    }
}

impl Settings {
    /// The settings for what was asked, each `None` meaning not asked for. A word that is not a
    /// mode, a number that is not a number, is not asked for either: it comes back as a line to
    /// log, and the rest is kept. `deck` makes FSR 1 at [`DEFAULT_SCALE`] the default for a
    /// mode or scale not asked for, since that GPU is a quarter of a desktop's.
    pub fn from_words(mode: Option<&str>, scale: Option<&str>, sharpness: Option<&str>, deck: bool) -> (Settings, Vec<String>) {
        let mut problems = Vec::new();
        let asked_mode = mode.and_then(|w| {
            let m = Mode::parse(w);
            if m.is_none() {
                problems.push(format!("--upscaler {w:?} is not one of {:?}; ignored", Mode::WORDS));
            }
            m
        });
        let asked_scale = scale.and_then(|w| {
            let s = parse_scale(w);
            if s.is_none() {
                problems.push(format!("render scale {w:?} is not a number from {MIN_SCALE} to 1; ignored"));
            }
            s
        });
        let sharp = sharpness
            .and_then(|w| {
                let s = parse_sharpness(w);
                if s.is_none() {
                    problems.push(format!("sharpness {w:?} is not a number from 0 to 1; ignored"));
                }
                s
            })
            .unwrap_or(DEFAULT_SHARPNESS);
        // a scale asked for with no mode asked for is the old behaviour (the compositor upscales a
        // smaller window): the mode stays off unless the Deck's default applies
        let mode = asked_mode.unwrap_or(if deck && scale.is_none() { Mode::Fsr1 } else { Mode::Off });
        let scale = match mode {
            Mode::Off => 1.0,
            Mode::Fsr1 | Mode::Bilinear => asked_scale.unwrap_or(DEFAULT_SCALE),
        };
        (Settings { mode, scale, sharpness: sharp }, problems)
    }

    /// Whether the 3D view is upscaled.
    pub fn active(&self) -> bool {
        self.mode != Mode::Off
    }
}

/// A share of the window from text: 0.25 to 1, a number. Above 1 is 1 (never more than the
/// window's pixels), below [`MIN_SCALE`] is that.
pub fn parse_scale(word: &str) -> Option<f32> {
    let v: f32 = word.trim().parse().ok()?;
    v.is_finite().then(|| v.clamp(MIN_SCALE, 1.0))
}

/// A sharpness from text: 0 to 1 (a number outside it is clamped).
pub fn parse_sharpness(word: &str) -> Option<f32> {
    let v: f32 = word.trim().parse().ok()?;
    v.is_finite().then(|| v.clamp(0.0, 1.0))
}

/// The size the 3D view is drawn at for an output of `out` pixels at `scale`: each side rounded,
/// never under 1 pixel nor over the output's.
pub fn render_size(out: UVec2, scale: f32) -> UVec2 {
    let s = scale.clamp(MIN_SCALE, 1.0);
    let side = |v: u32| (((v as f32) * s).round() as u32).clamp(1, v.max(1));
    UVec2::new(side(out.x), side(out.y))
}

/// RCAS's attenuation for a sharpness: AMD takes the sharpness in stops (0 the sharpest, 2 none)
/// and uses `exp2(-stops)`. A sharpness of 1 here is 0 stops, 0 is 2 stops (a quarter, which is
/// hardly anything), so the scale runs from none to full.
pub fn rcas_attenuation(sharpness: f32) -> f32 {
    let s = sharpness.clamp(0.0, 1.0);
    if s <= 0.0 { 0.0 } else { (-(1.0 - s) * 2.0).exp2() }
}

/// What the render side reads from a camera: the share of the camera's target the main pass is
/// drawn at and the sharpness. Put on the world camera by [`apply_settings`]; taken off when the
/// mode is off.
#[derive(Component, Clone, Copy, Debug, PartialEq, ExtractComponent)]
#[extract_app(bevy::render::RenderApp)]
pub struct Upscale {
    pub scale: f32,
    pub sharpness: f32,
    /// a bilinear filter in place of EASU, and no RCAS
    pub bilinear: bool,
}

/// Puts [`Upscale`] on the world camera (or takes it off) when [`Settings`] change, and drops
/// what cannot work at a smaller main pass: defocus samples the depth with whole-target
/// coordinates.
pub fn apply_settings(
    settings: bevy::ecs::system::Res<Settings>,
    cams: bevy::ecs::system::Query<(bevy::ecs::entity::Entity, Option<&Upscale>), bevy::ecs::query::With<crate::WorldCamera>>,
    mut commands: bevy::ecs::system::Commands,
) {
    for (cam, have) in &cams {
        let want = settings.active().then_some(Upscale { scale: settings.scale, sharpness: settings.sharpness, bilinear: settings.mode == Mode::Bilinear });
        match (want, have) {
            (Some(w), Some(h)) if w == *h => {}
            (Some(w), _) => {
                commands.entity(cam).insert(w).remove::<bevy::post_process::dof::DepthOfField>();
            }
            (None, Some(_)) => {
                commands.entity(cam).remove::<Upscale>();
            }
            (None, None) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_words() {
        assert_eq!(Mode::parse("fsr1"), Some(Mode::Fsr1));
        assert_eq!(Mode::parse(" FSR1 "), Some(Mode::Fsr1));
        assert_eq!(Mode::parse("off"), Some(Mode::Off));
        assert_eq!(Mode::parse("bilinear"), Some(Mode::Bilinear));
        assert_eq!(Mode::parse("dlss"), None);
        for w in Mode::WORDS {
            assert_eq!(Mode::parse(w).map(Mode::name), Some(w));
        }
    }

    #[test]
    fn scale_and_sharpness_words() {
        assert_eq!(parse_scale("0.67"), Some(0.67));
        assert_eq!(parse_scale("2"), Some(1.0));
        assert_eq!(parse_scale("0.01"), Some(MIN_SCALE));
        assert_eq!(parse_scale("nan"), None);
        assert_eq!(parse_scale("big"), None);
        assert_eq!(parse_sharpness("0.5"), Some(0.5));
        assert_eq!(parse_sharpness("7"), Some(1.0));
        assert_eq!(parse_sharpness("-1"), Some(0.0));
        assert_eq!(parse_sharpness("x"), None);
    }

    #[test]
    fn the_render_size_rounds_and_stays_inside_the_output() {
        assert_eq!(render_size(UVec2::new(1280, 800), 0.5), UVec2::new(640, 400));
        assert_eq!(render_size(UVec2::new(1280, 800), 2.0 / 3.0), UVec2::new(853, 533));
        assert_eq!(render_size(UVec2::new(1280, 800), 1.0), UVec2::new(1280, 800));
        assert_eq!(render_size(UVec2::new(1280, 800), 5.0), UVec2::new(1280, 800), "never more than the output");
        assert_eq!(render_size(UVec2::new(1280, 800), 0.0), UVec2::new(320, 200), "never under the lowest scale");
        assert_eq!(render_size(UVec2::new(1, 1), 0.25), UVec2::new(1, 1));
        assert_eq!(render_size(UVec2::ZERO, 0.5), UVec2::new(1, 1), "a zero-size window is a pixel, not a crash");
    }

    #[test]
    fn rcas_attenuation_runs_from_none_to_full() {
        assert_eq!(rcas_attenuation(0.0), 0.0);
        assert!((rcas_attenuation(1.0) - 1.0).abs() < 1e-6);
        assert!((rcas_attenuation(0.9) - (-0.2f32).exp2()).abs() < 1e-6, "0.9 is AMD's default 0.2 stops");
        assert!(rcas_attenuation(0.3) < rcas_attenuation(0.6));
    }

    #[test]
    fn settings_from_what_was_asked() {
        // nothing asked for: off on a desktop, FSR 1 at Quality on the Deck
        let (s, p) = Settings::from_words(None, None, None, false);
        assert_eq!((s.mode, s.scale), (Mode::Off, 1.0));
        assert!(p.is_empty());
        let (s, _) = Settings::from_words(None, None, None, true);
        assert_eq!((s.mode, s.scale), (Mode::Fsr1, DEFAULT_SCALE));
        // asked for: FSR 1 with its default scale, or with a scale
        let (s, _) = Settings::from_words(Some("fsr1"), None, Some("0.5"), false);
        assert_eq!((s.mode, s.scale, s.sharpness), (Mode::Fsr1, DEFAULT_SCALE, 0.5));
        let (s, _) = Settings::from_words(Some("fsr1"), Some("0.5"), None, false);
        assert_eq!((s.mode, s.scale), (Mode::Fsr1, 0.5));
        // off asked for on the Deck is off, at full scale
        let (s, _) = Settings::from_words(Some("off"), None, None, true);
        assert_eq!((s.mode, s.scale), (Mode::Off, 1.0));
        // a scale alone keeps the old render scale (the compositor does the upscaling), even on the Deck
        let (s, _) = Settings::from_words(None, Some("0.75"), None, true);
        assert_eq!(s.mode, Mode::Off);
        // bad words are logged and ignored
        let (s, p) = Settings::from_words(Some("fsr9"), Some("tiny"), Some("sharp"), true);
        assert_eq!((s.mode, s.sharpness), (Mode::Off, DEFAULT_SHARPNESS), "a bad mode word is not asked for, and a scale was");
        assert_eq!(p.len(), 3);
    }
}
