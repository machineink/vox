//! Anti-aliasing for the 3D view: what `settings.toml`'s `anti_aliasing` (or `--aa`, `VOX_AA`) asks for.
//!
//! The default (`auto`) is the preset's own ([`Detail::anti_alias`](crate::detail::Detail)):
//! multisampling (MSAA) on the desktop and `high`, FXAA in a browser and on a phone, none on the
//! Deck, and no multisampling at the `Low` level. A choice made by name wins over the preset and
//! the level. FXAA and SMAA are Bevy's post-process filters; they run after tonemapping, on a
//! camera with multisampling off, so they cost far less than MSAA at the price of a softer picture
//! (FXAA) or one more set of passes (SMAA). No filter is combined with an upscaler: FSR 2 and DLSS
//! do their own anti-aliasing (and no multisampling either), and FSR 1 is best fed by
//! multisampling, which already works at its low render size (AMD's advice is to anti-alias before
//! the upscale, and these filters run after it).
//!
//! [`Aa::resolve`] is the one place that decides; the client applies its answer to the world camera.
//!
//! The far ray march (`far_march`) reads the multisampled depth, so it runs only on a multisampled
//! camera: with FXAA, SMAA or Off the far field is drawn as rings instead, which is what happens
//! wherever the march is not on.

use bevy::prelude::*;

use crate::Level;
use crate::detail::AntiAlias;
use crate::upscale::Mode;

/// The anti-aliasing asked for.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Aa {
    /// the preset's own
    #[default]
    Auto,
    Off,
    Msaa,
    Fxaa,
    Smaa,
}

impl Aa {
    pub const WORDS: [&'static str; 5] = ["auto", "off", "msaa", "fxaa", "smaa"];

    pub fn parse(word: &str) -> Option<Aa> {
        Some(match word.trim().to_ascii_lowercase().as_str() {
            "auto" => Aa::Auto,
            "off" | "none" => Aa::Off,
            "msaa" => Aa::Msaa,
            "fxaa" => Aa::Fxaa,
            "smaa" => Aa::Smaa,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        Aa::WORDS[self as usize]
    }

    /// The choice for the word asked for, with a line to log when it is not one.
    pub fn from_word(word: Option<&str>) -> (Aa, Option<String>) {
        match word {
            None => (Aa::Auto, None),
            Some(w) => match Aa::parse(w) {
                Some(a) => (a, None),
                None => (Aa::Auto, Some(format!("--aa {w:?} is not one of {:?}; ignored", Aa::WORDS))),
            },
        }
    }

    /// What the world camera gets, from this choice, the preset's own, the draw level and the
    /// upscaler. A temporal upscaler (FSR 2, or DLSS, which falls back to it) takes none. Else a
    /// choice made by name wins; `auto` is the preset at this level. Under any upscaler there is
    /// no filter over the image.
    pub fn resolve(self, preset: AntiAlias, level: Level, upscaler: Mode) -> AntiAlias {
        if matches!(upscaler, Mode::Fsr2 | Mode::Dlss) {
            return AntiAlias::Off;
        }
        let want = match self {
            Aa::Auto => preset.at(level),
            Aa::Off => AntiAlias::Off,
            Aa::Msaa => AntiAlias::Msaa,
            Aa::Fxaa => AntiAlias::Fxaa,
            Aa::Smaa => AntiAlias::Smaa,
        };
        match want {
            AntiAlias::Fxaa | AntiAlias::Smaa if upscaler != Mode::Off => AntiAlias::Off,
            other => other,
        }
    }
}

impl AntiAlias {
    /// Puts this on a camera, taking off whatever it had before: never multisampling and a filter
    /// at once.
    pub fn apply(self, cam: &mut EntityCommands) {
        cam.remove::<(bevy::anti_alias::fxaa::Fxaa, bevy::anti_alias::smaa::Smaa)>();
        match self {
            AntiAlias::Msaa => {
                cam.insert(Msaa::Sample4);
            }
            AntiAlias::Fxaa => {
                cam.insert((Msaa::Off, bevy::anti_alias::fxaa::Fxaa::default()));
            }
            AntiAlias::Smaa => {
                cam.insert((Msaa::Off, bevy::anti_alias::smaa::Smaa::default()));
            }
            AntiAlias::Off => {
                cam.insert(Msaa::Off);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words() {
        for w in Aa::WORDS {
            assert_eq!(Aa::parse(w).map(Aa::name), Some(w));
        }
        assert_eq!(Aa::from_word(Some("taa")).0, Aa::Auto);
        assert!(Aa::from_word(Some("taa")).1.is_some());
    }

    #[test]
    fn one_answer_for_the_camera() {
        use AntiAlias::{Fxaa, Msaa, Off, Smaa};
        use Level::{High, Low, Medium};
        // (asked, preset, level, upscaler, the camera gets)
        let table = [
            // auto is the preset's own, and Low drops only its multisampling
            (Aa::Auto, Msaa, High, Mode::Off, Msaa),
            (Aa::Auto, Msaa, Medium, Mode::Off, Msaa),
            (Aa::Auto, Msaa, Low, Mode::Off, Off),
            (Aa::Auto, Fxaa, Low, Mode::Off, Fxaa),
            (Aa::Auto, Off, High, Mode::Off, Off),
            // a choice by name wins over the preset and the level
            (Aa::Off, Msaa, High, Mode::Off, Off),
            (Aa::Off, Fxaa, High, Mode::Off, Off),
            (Aa::Msaa, Off, High, Mode::Off, Msaa),
            (Aa::Msaa, Fxaa, Low, Mode::Off, Msaa),
            (Aa::Fxaa, Msaa, High, Mode::Off, Fxaa),
            (Aa::Smaa, Fxaa, Low, Mode::Off, Smaa),
            // FSR 1 and bilinear: multisampling stays, no filter over the image
            (Aa::Auto, Msaa, High, Mode::Fsr1, Msaa),
            (Aa::Auto, Msaa, Low, Mode::Fsr1, Off),
            (Aa::Auto, Fxaa, High, Mode::Fsr1, Off),
            (Aa::Auto, Off, High, Mode::Fsr1, Off),
            (Aa::Msaa, Off, High, Mode::Fsr1, Msaa),
            (Aa::Fxaa, Msaa, High, Mode::Fsr1, Off),
            (Aa::Smaa, Msaa, High, Mode::Bilinear, Off),
            // a temporal upscaler does its own, whatever was asked
            (Aa::Auto, Msaa, High, Mode::Fsr2, Off),
            (Aa::Msaa, Msaa, High, Mode::Fsr2, Off),
            (Aa::Fxaa, Fxaa, High, Mode::Fsr2, Off),
            (Aa::Smaa, Msaa, High, Mode::Dlss, Off),
            (Aa::Msaa, Msaa, Medium, Mode::Dlss, Off),
        ];
        for (asked, preset, level, upscaler, gets) in table {
            assert_eq!(asked.resolve(preset, level, upscaler), gets, "{asked:?} {preset:?} {level:?} {upscaler:?}");
        }
    }
}
