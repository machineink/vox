//! Upscaling: the 3D view drawn at a share of the window's size and brought back up to it.
//!
//! **FSR 1** ([`Mode::Fsr1`]): the main pass draws into the top-left `scale` of the camera's
//! full-size texture (Bevy's `MainPassResolutionOverride`), EASU upsamples that to the whole texture
//! before bloom and tonemapping, and RCAS sharpens the tonemapped frame. The HUD is drawn after, at
//! the window's own size, so it stays crisp. Both stages are AMD FidelityFX Super Resolution 1
//! (MIT; the notices are in the shaders), ported to WESL: `assets/shaders/fsr1_easu.wesl` and
//! `fsr1_rcas.wesl`. The design and the numbers are in `docs/upscaling.md`.
//!
//! **FSR 2** ([`Mode::Fsr2`]): the temporal path, in the style of FSR 2 and 3's upscaler. The main
//! pass is jittered by a Halton sequence, and a resolve pass (`assets/shaders/fsr2_resolve.wesl`,
//! in [`temporal`]) folds each frame into a full-size history using Bevy's depth and motion-vector
//! prepasses, then RCAS sharpens as above. The design is in `docs/upscaling.md`.
//!
//! This file is the part with no GPU in it: the modes and numbers the player can ask for, the
//! size arithmetic, and the camera component the render side reads ([`render`]).

use bevy::{
    ecs::{component::Component, resource::Resource},
    math::UVec2,
    render::extract_component::ExtractComponent,
};

pub mod dlss;
pub mod render;
pub mod temporal;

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
    /// the temporal upscaler: jittered frames, reprojected history, then RCAS
    Fsr2,
    /// NVIDIA DLSS Super Resolution (RTX GPUs, Vulkan, a build with the `dlss` feature); anywhere
    /// else it is [`Mode::Fsr2`] ([`effective_mode`])
    Dlss,
}

impl Mode {
    pub const WORDS: [&'static str; 5] = ["off", "fsr1", "fsr2", "dlss", "bilinear"];

    /// The mode for a word (trimmed, any case). None for a word that is not one.
    pub fn parse(word: &str) -> Option<Mode> {
        match word.trim().to_ascii_lowercase().as_str() {
            "off" | "none" | "native" => Some(Mode::Off),
            "fsr1" | "fsr" | "fsr-1" | "easu" => Some(Mode::Fsr1),
            "fsr2" | "fsr-2" | "fsr3" | "temporal" => Some(Mode::Fsr2),
            "dlss" | "dlss-sr" => Some(Mode::Dlss),
            "bilinear" | "linear" => Some(Mode::Bilinear),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Mode::Off => "off",
            Mode::Fsr1 => "fsr1",
            Mode::Fsr2 => "fsr2",
            Mode::Dlss => "dlss",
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
    /// for [`Mode::Dlss`]: how far down DLSS renders (it picks the size; `scale` is only what the
    /// FSR 2 fallback uses)
    pub dlss_quality: DlssQuality,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { mode: Mode::Off, scale: 1.0, sharpness: DEFAULT_SHARPNESS, dlss_quality: DlssQuality::Auto }
    }
}

/// DLSS's quality modes (`--dlss-quality`, `VOX_DLSS_QUALITY`): how far below the output it renders.
/// The same set as NVIDIA's, with `dlaa` rendering at the output's size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum DlssQuality {
    /// DLSS chooses from the output's size
    #[default]
    Auto,
    /// native size, antialiased by DLSS
    Dlaa,
    /// about 67% per axis
    Quality,
    /// about 58%
    Balanced,
    /// 50%
    Performance,
    /// about 33%
    UltraPerformance,
}

impl DlssQuality {
    pub const WORDS: [&'static str; 6] = ["auto", "dlaa", "quality", "balanced", "performance", "ultra"];

    pub fn parse(word: &str) -> Option<DlssQuality> {
        match word.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(DlssQuality::Auto),
            "dlaa" | "native" => Some(DlssQuality::Dlaa),
            "quality" => Some(DlssQuality::Quality),
            "balanced" => Some(DlssQuality::Balanced),
            "performance" | "perf" => Some(DlssQuality::Performance),
            "ultra" | "ultra-performance" | "ultraperformance" => Some(DlssQuality::UltraPerformance),
            _ => None,
        }
    }

    /// The share of the output's size each axis is drawn at in this mode (the same for FSR, where
    /// the quality words set the render scale); `None` for `auto`, which DLSS picks itself.
    pub fn scale(self) -> Option<f32> {
        match self {
            DlssQuality::Auto => None,
            DlssQuality::Dlaa => Some(1.0),
            DlssQuality::Quality => Some(2.0 / 3.0),
            DlssQuality::Balanced => Some(0.58),
            DlssQuality::Performance => Some(0.5),
            DlssQuality::UltraPerformance => Some(1.0 / 3.0),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            DlssQuality::Auto => "auto",
            DlssQuality::Dlaa => "dlaa",
            DlssQuality::Quality => "quality",
            DlssQuality::Balanced => "balanced",
            DlssQuality::Performance => "performance",
            DlssQuality::UltraPerformance => "ultra",
        }
    }
}

/// What the machine can do for DLSS, known once the renderer has started: set by [`dlss`] (always
/// false in a build without the `dlss` feature).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DlssAvailable(pub bool);

/// The mode that actually runs: DLSS asked for where it cannot run is FSR 2 (the same temporal
/// inputs, any GPU), and the second value says why, for the log.
pub fn effective_mode(asked: Mode, dlss_available: bool) -> (Mode, Option<&'static str>) {
    match (asked, dlss_available) {
        (Mode::Dlss, false) => (
            Mode::Fsr2,
            Some(if cfg!(feature = "dlss") {
                "DLSS is not available on this machine (it needs an NVIDIA RTX GPU on Vulkan and the DLSS runtime library)"
            } else {
                "this build has no DLSS (it is built with the `dlss` feature and the NVIDIA DLSS SDK)"
            }),
        ),
        (m, _) => (m, None),
    }
}

/// Marks the world camera as running DLSS, and at which quality.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DlssOn(pub DlssQuality);

impl Settings {
    /// The settings for what was asked, each `None` meaning not asked for. A word that is not a
    /// mode, a number that is not a number, is not asked for either: it comes back as a line to
    /// log, and the rest is kept. No mode asked for is off, except that the Deck preset (`deck`) starts with FSR 1 at Quality, which
    /// settings.toml's `upscaler = "off"` (or a flag) turns off.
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
        // smaller window): the mode stays off unless the Deck preset's default applies
        let mode = asked_mode.unwrap_or(if deck && scale.is_none() { Mode::Fsr1 } else { Mode::Off });
        let scale = match mode {
            Mode::Off => 1.0,
            Mode::Fsr1 | Mode::Fsr2 | Mode::Dlss | Mode::Bilinear => asked_scale.unwrap_or(DEFAULT_SCALE),
        };
        (Settings { mode, scale, sharpness: sharp, dlss_quality: DlssQuality::Auto }, problems)
    }

    /// These settings with a quality mode (settings.toml's `upscale_quality`, or the same words as
    /// `--dlss-quality`) applied: it sets the render scale of FSR, and DLSS's mode. A render scale or
    /// DLSS quality asked for by flag or variable (`scale_asked`, `dlss_asked`) is kept over it, and it
    /// does nothing while the upscaler is off.
    pub fn with_quality_word(mut self, word: Option<&str>, scale_asked: bool, dlss_asked: bool) -> (Settings, Vec<String>) {
        let mut problems = Vec::new();
        let Some(w) = word else { return (self, problems) };
        let Some(q) = DlssQuality::parse(w).filter(|q| *q != DlssQuality::Auto) else {
            problems.push(format!("upscale quality {w:?} is not one of native, quality, balanced, performance, ultra; ignored"));
            return (self, problems);
        };
        if self.mode != Mode::Off {
            if !dlss_asked {
                self.dlss_quality = q;
            }
            if !scale_asked && let Some(s) = q.scale() {
                self.scale = s;
            }
        }
        (self, problems)
    }

    /// These settings with the DLSS quality word read (`--dlss-quality`); a word that is not a
    /// quality is logged by the caller and not asked for.
    pub fn with_dlss_quality_word(mut self, word: Option<&str>) -> (Settings, Vec<String>) {
        let mut problems = Vec::new();
        if let Some(w) = word {
            match DlssQuality::parse(w) {
                Some(q) => self.dlss_quality = q,
                None => problems.push(format!("--dlss-quality {w:?} is not one of {:?}; ignored", DlssQuality::WORDS)),
            }
        }
        (self, problems)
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

/// The Halton sequence's `index`th value in `base` (index 1 is the first non-zero one).
pub fn halton(mut index: u32, base: u32) -> f32 {
    let (mut f, mut r) = (1.0f32, 0.0f32);
    let b = base as f32;
    while index > 0 {
        f /= b;
        r += f * (index % base) as f32;
        index /= base;
    }
    r
}

/// How many frames the jitter sequence runs before it repeats: FSR 2's `8 * (1/scale)^2`, so each
/// output pixel is covered by about eight distinct samples over a cycle.
pub fn jitter_phases(scale: f32) -> u32 {
    let s = scale.clamp(MIN_SCALE, 1.0);
    (8.0 * (1.0 / s) * (1.0 / s)).ceil() as u32
}

/// The sub-pixel jitter for frame `frame`, in pixels of the rendered image, each axis in -0.5..0.5:
/// Halton (2, 3), centred. The same for the same frame mod [`jitter_phases`].
pub fn jitter(frame: u32, scale: f32) -> bevy::math::Vec2 {
    let i = frame % jitter_phases(scale) + 1;
    bevy::math::Vec2::new(halton(i, 2) - 0.5, halton(i, 3) - 0.5)
}

/// The texture mip bias for a render scale: FSR 2's `log2(render / display) - 1`, which keeps
/// texture detail at the output's resolution instead of the smaller render's.
pub fn mip_bias(scale: f32) -> f32 {
    scale.clamp(MIN_SCALE, 1.0).log2() - 1.0
}

/// The rotation that takes a direction in this frame's view space to the same world direction in
/// the last frame's view space (`R_prev^T * R_cur`): how far the camera has turned. A sky pixel,
/// which has no motion vector, is reprojected with it. Rotations are the cameras' world-from-view
/// rotations.
pub fn view_delta(prev: bevy::math::Quat, cur: bevy::math::Quat) -> bevy::math::Mat3 {
    bevy::math::Mat3::from_quat(prev.inverse() * cur)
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
    /// the temporal path: jitter, the depth and motion-vector prepasses, and the resolve pass in
    /// place of EASU
    pub temporal: bool,
}

/// What [`apply_settings`] reads from the world camera: its upscaler and its DLSS mark, if any.
type WorldCameraUpscale = (bevy::ecs::entity::Entity, Option<&'static Upscale>, Option<&'static DlssOn>);

/// Puts [`Upscale`] on the world camera (or takes it off) when [`Settings`] change, and drops
/// what cannot work at a smaller main pass: defocus samples the depth with whole-target
/// coordinates. The temporal mode also asks for what it reads: the jitter, the mip bias that goes
/// with it, the depth and motion-vector prepasses, and no MSAA (the resolve is the antialiasing).
pub fn apply_settings(
    settings: bevy::ecs::system::Res<Settings>,
    dlss: bevy::ecs::system::Res<DlssAvailable>,
    cams: bevy::ecs::system::Query<WorldCameraUpscale, bevy::ecs::query::With<crate::WorldCamera>>,
    mut commands: bevy::ecs::system::Commands,
    mut told: bevy::ecs::system::Local<bool>,
) {
    use bevy::{
        core_pipeline::prepass::{DepthPrepass, MotionVectorPrepass},
        render::{
            camera::{MipBias, TemporalJitter},
            view::Msaa,
        },
    };
    let (mode, why) = effective_mode(settings.mode, dlss.0);
    if let Some(why) = why
        && !*told
    {
        *told = true;
        crate::note!("[display] --upscaler dlss: {why}; using fsr2 instead");
    }
    for (cam, have, on) in &cams {
        let want_dlss = (mode == Mode::Dlss).then_some(DlssOn(settings.dlss_quality));
        let want = (mode != Mode::Off && mode != Mode::Dlss).then_some(Upscale {
            scale: settings.scale,
            sharpness: settings.sharpness,
            bilinear: mode == Mode::Bilinear,
            temporal: mode == Mode::Fsr2,
        });
        // DLSS owns the camera's jitter, mip bias and render size, so none of ours runs beside it
        if on.copied() != want_dlss {
            let mut e = commands.entity(cam);
            match want_dlss {
                Some(w) => {
                    e.insert(w).remove::<(Upscale, bevy::post_process::dof::DepthOfField)>();
                    dlss::enable(&mut e, w.0);
                }
                None => {
                    e.remove::<DlssOn>();
                    dlss::disable(&mut e);
                }
            }
        }
        if want_dlss.is_some() {
            continue;
        }
        match (want, have) {
            (Some(w), Some(h)) if w == *h => {}
            (Some(w), _) => {
                let mut e = commands.entity(cam);
                e.insert(w).remove::<bevy::post_process::dof::DepthOfField>();
                if w.temporal {
                    e.insert((TemporalJitter::default(), MipBias(mip_bias(w.scale)), DepthPrepass, MotionVectorPrepass, Msaa::Off));
                } else {
                    e.remove::<(TemporalJitter, MotionVectorPrepass)>();
                }
            }
            (None, Some(_)) => {
                commands.entity(cam).remove::<(Upscale, TemporalJitter, MotionVectorPrepass)>();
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
        assert_eq!(Mode::parse("fsr2"), Some(Mode::Fsr2));
        assert_eq!(Mode::parse("Temporal"), Some(Mode::Fsr2));
        assert_eq!(Mode::parse("dlss"), Some(Mode::Dlss));
        assert_eq!(Mode::parse("dlls"), None);
        for w in Mode::WORDS {
            assert_eq!(Mode::parse(w).map(Mode::name), Some(w));
        }
    }

    #[test]
    fn dlss_quality_words() {
        for w in DlssQuality::WORDS {
            assert_eq!(DlssQuality::parse(w).map(DlssQuality::name), Some(w));
        }
        assert_eq!(DlssQuality::parse(" Performance "), Some(DlssQuality::Performance));
        assert_eq!(DlssQuality::parse("ultra-performance"), Some(DlssQuality::UltraPerformance));
        assert_eq!(DlssQuality::parse("max"), None);
        let (s, p) = Settings::default().with_dlss_quality_word(Some("balanced"));
        assert_eq!((s.dlss_quality, p.len()), (DlssQuality::Balanced, 0));
        let (s, p) = Settings::default().with_dlss_quality_word(Some("ludicrous"));
        assert_eq!((s.dlss_quality, p.len()), (DlssQuality::Auto, 1), "a bad word is logged and not asked for");
        assert_eq!(Settings::default().with_dlss_quality_word(None).0.dlss_quality, DlssQuality::Auto);
    }

    #[test]
    fn dlss_where_it_cannot_run_is_fsr2() {
        assert_eq!(effective_mode(Mode::Dlss, true), (Mode::Dlss, None));
        let (m, why) = effective_mode(Mode::Dlss, false);
        assert_eq!(m, Mode::Fsr2);
        assert!(why.is_some_and(|w| w.contains("DLSS")), "the log line says why: {why:?}");
        for m in [Mode::Off, Mode::Fsr1, Mode::Fsr2, Mode::Bilinear] {
            assert_eq!(effective_mode(m, false), (m, None), "only DLSS falls back");
        }
        // asked for with a scale and sharpness, the fallback keeps them
        let (s, _) = Settings::from_words(Some("dlss"), Some("0.5"), Some("0.3"), false);
        assert_eq!((s.mode, s.scale, s.sharpness), (Mode::Dlss, 0.5, 0.3));
    }

    #[test]
    fn halton_is_the_radical_inverse() {
        assert_eq!([1, 2, 3, 4].map(|i| halton(i, 2)), [0.5, 0.25, 0.75, 0.125]);
        assert!((halton(1, 3) - 1.0 / 3.0).abs() < 1e-6);
        assert!((halton(5, 3) - (2.0 / 3.0 + 1.0 / 9.0)).abs() < 1e-6);
        assert_eq!(halton(0, 2), 0.0);
    }

    #[test]
    fn jitter_stays_in_the_pixel_and_cycles() {
        let phases = jitter_phases(DEFAULT_SCALE);
        assert_eq!(phases, 18, "8 * 1.5^2");
        assert_eq!(jitter_phases(1.0), 8);
        assert_eq!(jitter_phases(0.5), 32);
        let all: Vec<_> = (0..phases).map(|f| jitter(f, DEFAULT_SCALE)).collect();
        for j in &all {
            assert!(j.x.abs() < 0.5 && j.y.abs() < 0.5, "{j:?}");
        }
        // every phase is a different sub-pixel position
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert!(a.distance(*b) > 1e-4, "{a:?} repeats");
            }
        }
        assert_eq!(jitter(phases, DEFAULT_SCALE), all[0], "the sequence repeats");
        // the first jitter is (0.5, 1/3) - 0.5
        assert!(all[0].x.abs() < 1e-6 && (all[0].y + 1.0 / 6.0).abs() < 1e-6);
    }

    #[test]
    fn mip_bias_follows_the_scale() {
        assert!((mip_bias(1.0) + 1.0).abs() < 1e-6, "no upscale is Bevy's own -1");
        assert!((mip_bias(0.5) + 2.0).abs() < 1e-6);
        assert!((mip_bias(2.0 / 3.0) - (-1.585_f32)).abs() < 1e-3);
    }

    #[test]
    fn view_delta_is_how_far_the_camera_turned() {
        use bevy::math::{Mat3, Quat, Vec3};
        assert!(view_delta(Quat::IDENTITY, Quat::IDENTITY).abs_diff_eq(Mat3::IDENTITY, 1e-6));
        // turned 90 degrees about +Y since the last frame: the direction straight ahead now is, in
        // last frame's view, off to the side
        let cur = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let d = view_delta(Quat::IDENTITY, cur) * Vec3::NEG_Z;
        assert!((d - Vec3::new(-1.0, 0.0, 0.0)).length() < 1e-5, "{d:?}");
        // no turn since the last frame is no change
        assert!(view_delta(cur, cur).abs_diff_eq(Mat3::IDENTITY, 1e-6));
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
    fn quality_modes_set_the_scale_and_dlss_unless_asked_otherwise() {
        let on = |m| Settings::from_words(Some(m), None, None, false).0;
        let (s, p) = on("fsr2").with_quality_word(Some("performance"), false, false);
        assert!(p.is_empty());
        assert_eq!((s.scale, s.dlss_quality), (0.5, DlssQuality::Performance));
        // a render scale asked for by flag wins over the mode; so does a DLSS quality
        let (s, _) = on("dlss").with_quality_word(Some("ultra"), true, true);
        assert_eq!((s.scale, s.dlss_quality), (DEFAULT_SCALE, DlssQuality::Auto));
        // native is full size
        assert_eq!(on("fsr1").with_quality_word(Some("native"), false, false).0.scale, 1.0);
        // off stays off at full scale, whatever mode is saved
        let (s, _) = on("off").with_quality_word(Some("ultra"), false, false);
        assert_eq!((s.mode, s.scale), (Mode::Off, 1.0));
        // auto is not a mode a player picks; a bad word is logged
        assert_eq!(on("fsr2").with_quality_word(Some("auto"), false, false).1.len(), 1);
        assert_eq!(on("fsr2").with_quality_word(Some("huge"), false, false).1.len(), 1);
        assert_eq!(on("fsr2").with_quality_word(None, false, false).0.scale, DEFAULT_SCALE);
    }

    #[test]
    fn settings_from_what_was_asked() {
        // nothing asked for: off, and FSR 1 at Quality on the Deck preset
        let (s, p) = Settings::from_words(None, None, None, false);
        assert_eq!((s.mode, s.scale), (Mode::Off, 1.0));
        assert!(p.is_empty());
        let (s, _) = Settings::from_words(None, None, None, true);
        assert_eq!((s.mode, s.scale), (Mode::Fsr1, DEFAULT_SCALE));
        // asked for off on the Deck is off, at full scale
        let (s, _) = Settings::from_words(Some("off"), None, None, true);
        assert_eq!((s.mode, s.scale), (Mode::Off, 1.0));
        // asked for: FSR 1 with its default scale, or with a scale
        let (s, _) = Settings::from_words(Some("fsr1"), None, Some("0.5"), false);
        assert_eq!((s.mode, s.scale, s.sharpness), (Mode::Fsr1, DEFAULT_SCALE, 0.5));
        let (s, _) = Settings::from_words(Some("fsr1"), Some("0.5"), None, false);
        assert_eq!((s.mode, s.scale), (Mode::Fsr1, 0.5));
        // the temporal mode takes the same scale and sharpness
        let (s, _) = Settings::from_words(Some("fsr2"), Some("0.5"), None, false);
        assert_eq!((s.mode, s.scale), (Mode::Fsr2, 0.5));
        let (s, _) = Settings::from_words(Some("fsr2"), None, None, false);
        assert_eq!((s.mode, s.scale), (Mode::Fsr2, DEFAULT_SCALE));
        // off asked for is off, at full scale
        let (s, _) = Settings::from_words(Some("off"), None, None, false);
        assert_eq!((s.mode, s.scale), (Mode::Off, 1.0));
        // a scale alone keeps the old render scale (the compositor does the upscaling)
        let (s, _) = Settings::from_words(None, Some("0.75"), None, true);
        assert_eq!(s.mode, Mode::Off);
        // bad words are logged and ignored
        let (s, p) = Settings::from_words(Some("fsr9"), Some("tiny"), Some("sharp"), false);
        assert_eq!((s.mode, s.sharpness), (Mode::Off, DEFAULT_SHARPNESS), "a bad mode word is not asked for, and a scale was");
        assert_eq!(p.len(), 3);
    }
}
