//! Anti-aliasing for the 3D view: what `settings.toml`'s `anti_aliasing` (or `--aa`, `VOX_AA`) asks for.
//!
//! The default is the preset's own: multisampling (MSAA) where it is on today, off on Low and the
//! Deck. FXAA and SMAA are Bevy's post-process filters; they run after tonemapping, on a camera with
//! multisampling off, so they cost far less than MSAA at the price of a softer picture (FXAA) or one
//! more set of passes (SMAA). They are not combined with an upscaler: FSR 2 and DLSS do their own
//! anti-aliasing, and FSR 1 is best fed by multisampling, which already works at its low render size
//! (AMD's advice is to anti-alias before the upscale, and these filters run after it).
//!
//! The far ray march (`far_march`) reads the multisampled depth, so it runs only on a multisampled
//! camera: with FXAA, SMAA or Off the far field is drawn as rings instead, which is what happens
//! wherever the march is not on.

use bevy::prelude::*;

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

    /// The multisampling this choice gives the camera; `None` leaves what the preset set. A filter
    /// needs it off, and so does an upscaler (it does its own anti-aliasing).
    pub fn msaa(self, upscaler_on: bool) -> Option<Msaa> {
        match self {
            Aa::Auto => None,
            Aa::Msaa if !upscaler_on => Some(Msaa::Sample4),
            Aa::Msaa => None,
            Aa::Off | Aa::Fxaa | Aa::Smaa => Some(Msaa::Off),
        }
    }

    /// Puts the filter on the camera, unless an upscaler is on (it has its own).
    pub fn apply_filter(self, cam: &mut EntityCommands, upscaler_on: bool) {
        if upscaler_on {
            return;
        }
        match self {
            Aa::Fxaa => {
                cam.insert(bevy::anti_alias::fxaa::Fxaa::default());
            }
            Aa::Smaa => {
                cam.insert(bevy::anti_alias::smaa::Smaa::default());
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_and_what_they_do_to_the_camera() {
        for w in Aa::WORDS {
            assert_eq!(Aa::parse(w).map(Aa::name), Some(w));
        }
        assert_eq!(Aa::from_word(Some("taa")).0, Aa::Auto);
        assert!(Aa::from_word(Some("taa")).1.is_some());
        assert_eq!(Aa::Auto.msaa(false), None, "the preset's own");
        assert_eq!(Aa::Fxaa.msaa(false), Some(Msaa::Off));
        assert_eq!(Aa::Msaa.msaa(false), Some(Msaa::Sample4));
        assert_eq!(Aa::Msaa.msaa(true), None, "an upscaler decides its own multisampling");
    }
}
