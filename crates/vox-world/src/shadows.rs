//! The key light's shadow cascades, fitted to the camera.
//!
//! The cascades used to be one fixed set (3 cascades, 0.1 to 70 m) at Bevy's default 2048 pixels
//! a side, whatever the camera saw. From above the visible ground reaches about 17 m at the
//! closest zoom and about 80 m at the furthest, so the fixed set drew shadow views nothing
//! needed at one end and left the far corners unshadowed at the other. [`cascades_for`] is the
//! pure fit; `outdoors::update` applies it when the mode, the level or the zoom (by more than
//! 10 %) changes (docs/design/audit-2026-12-19-engine-rendering.md 5.4, item 7).

use bevy::light::{CascadeShadowConfig, CascadeShadowConfigBuilder};

use crate::Level;
use crate::client::CamMode;
use crate::detail::Profile;

/// Where cascade 0 starts, m: nothing is shaded closer than the near plane.
const MIN_DISTANCE: f32 = 0.1;
/// Bevy's default vertical field of view (the client's cameras keep it).
const FOV_Y: f32 = std::f32::consts::FRAC_PI_4;
/// The widest screen the corners are fitted for (width over height); a narrower one needs less.
const ASPECT: f32 = 2.0;
/// The extra reach past the furthest visible ground, so its edge does not pop at the bound.
const MARGIN: f32 = 1.1;
/// The camera's focus is the chest, this far over the ground under it (`vox_core::in_blocks(1.2)`).
const CHEST_M: f32 = 1.2;
/// The zoom range of the follow camera, m (`client::camera`, `WorldClient::join`'s clamp).
const ZOOM_MIN: f32 = 4.0;
const ZOOM_MAX: f32 = 45.0;
/// How far each cascade reaches back into the one before it, as a share (Bevy's blend zone): the
/// next cascade starts at `first_far * (1 - OVERLAP)`.
const OVERLAP: f32 = 0.25;
/// The least a fit reaches, m, so a camera at its closest still shades what stands round it.
const MIN_REACH: f32 = 10.0;
/// The zoom a non-finite one is taken as (`WorldClient`'s default).
const ZOOM_DEFAULT: f32 = 13.0;
/// How far the zoom may move before the fit is made again, as a share of the zoom it was made for.
const REFIT_SHARE: f32 = 0.1;

/// A cascade fit: how many, where they end and how big each map is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cascades {
    pub num: usize,
    /// the far bound of cascade 0, m
    pub first_far: f32,
    /// the far bound of the last cascade, m
    pub max: f32,
    /// the side of each cascade's shadow map, pixels
    pub map: u32,
}

impl Cascades {
    /// The set Vox Stream (which has no `Detail`) and a camera that looks anywhere always had.
    pub const LEGACY: Cascades = Cascades { num: 3, first_far: 7.0, max: 70.0, map: 2048 };

    /// The same fit on a device. The browser and a phone get maps of 1024 pixels in every view.
    /// From above (`Diablo`) they and the Deck also get one cascade; the audit's one-cascade rows
    /// are for that view, so the other views keep their count (and their reach) on every device.
    pub fn on(self, profile: Profile, mode: CamMode) -> Cascades {
        let map = match profile {
            Profile::Browser | Profile::Mobile => 1024,
            Profile::Deck | Profile::Desktop | Profile::High => self.map,
        };
        let one = mode == CamMode::Diablo && matches!(profile, Profile::Browser | Profile::Mobile | Profile::Deck);
        Cascades { num: if one { 1 } else { self.num }, map, ..self }
    }

    /// Bevy's config for it.
    pub fn config(&self) -> CascadeShadowConfig {
        CascadeShadowConfigBuilder {
            num_cascades: self.num,
            minimum_distance: MIN_DISTANCE,
            first_cascade_far_bound: self.first_far,
            maximum_distance: self.max,
            overlap_proportion: OVERLAP,
        }
        .build()
    }
}

/// The nearest and furthest the ground can be from the Diablo camera at `zoom`, m: the nearest as
/// depth along the view (the way Bevy's bounds count), the furthest to the screen's far corner
/// (further than its depth, so a bound that holds it holds the depth too).
pub fn visible_ground_m(zoom: f32) -> (f32, f32) {
    let (zoom, tilt) = zoom_and_tilt(zoom);
    let height = zoom * tilt.sin() + CHEST_M;
    let half = FOV_Y * 0.5;
    let depth = |pitch: f32| height / pitch.sin() * half.cos();
    let near = depth(tilt + half);
    let far = depth(tilt - half) * (1.0 + (ASPECT * half.tan()).powi(2) + half.tan().powi(2)).sqrt();
    (near, far)
}

/// The zoom as the camera can have it (a non-finite one is the default) and the tilt it looks
/// down at, radians.
fn zoom_and_tilt(zoom: f32) -> (f32, f32) {
    let zoom = if zoom.is_finite() { zoom.clamp(ZOOM_MIN, ZOOM_MAX) } else { ZOOM_DEFAULT };
    // `client::camera`: steeper the further out, 38 degrees close in to 62 degrees far out
    let t = (zoom - ZOOM_MIN) / (ZOOM_MAX - ZOOM_MIN);
    (zoom, (38.0 + 24.0 * t).to_radians())
}

/// The view depth of the ground under the character's feet, m: the chest is `zoom` away along the
/// view and the feet are [`CHEST_M`] below it.
pub fn feet_depth_m(zoom: f32) -> f32 {
    let (zoom, tilt) = zoom_and_tilt(zoom);
    zoom + CHEST_M * tilt.sin()
}

/// The cascades for a camera in `mode` at `zoom` and a quality `level`. From above there are two,
/// the first reaching past the character's feet and the second just past the ground the screen
/// shows (a third would spend a view on the same ground); from anywhere else (the body's own
/// eyes, a shoulder, a fixed shot) the sun's reach is the old 70 m, in three at High, else two.
pub fn cascades_for(mode: CamMode, zoom: f32, level: Level) -> Cascades {
    let num = if level >= Level::High { 3 } else { 2 };
    match mode {
        CamMode::Diablo => {
            let zoom = zoom_and_tilt(zoom).0;
            let (_, far) = visible_ground_m(zoom);
            let max = (far * MARGIN).max(MIN_REACH);
            // cascade 0 must hold the feet before the next one blends in (at `1 - OVERLAP` of its
            // bound), or the character and its shadow fall in the coarser view
            let first_far = (feet_depth_m(zoom) / (1.0 - OVERLAP) * 1.05).clamp(5.0, max * 0.8);
            Cascades { num: 2, first_far, max, map: 2048 }
        }
        CamMode::Behind | CamMode::First if num == 3 => Cascades::LEGACY,
        CamMode::Behind | CamMode::First => Cascades { num, first_far: 14.0, ..Cascades::LEGACY },
    }
}

/// What a fit was made for, so it is made again only when it could differ.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fitted {
    pub mode: CamMode,
    pub level: Level,
    pub zoom: f32,
    pub cascades: Cascades,
}

impl Fitted {
    /// Whether the camera has left what this fit was made for: another mode or level, or a zoom
    /// more than [`REFIT_SHARE`] away. Only the follow camera from above depends on the zoom.
    pub fn stale(&self, mode: CamMode, zoom: f32, level: Level) -> bool {
        mode != self.mode
            || level != self.level
            || (mode == CamMode::Diablo && (zoom - self.zoom).abs() > self.zoom * REFIT_SHARE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cascades_for_covers_the_visible_ground_at_every_zoom() {
        for level in [Level::Medium, Level::High] {
            for zoom in [4.0, 13.0, 45.0] {
                let c = cascades_for(CamMode::Diablo, zoom, level);
                let (near, far) = visible_ground_m(zoom);
                let bounds = c.config().bounds;
                assert!(near >= MIN_DISTANCE, "{level:?} zoom {zoom}: near {near}");
                assert!(far <= *bounds.last().unwrap(), "{level:?} zoom {zoom}: far {far} past {bounds:?}");
                assert_eq!(bounds.len(), c.num);
                assert!(bounds.windows(2).all(|p| p[0] < p[1]), "{bounds:?} rise");
                assert!(c.first_far > MIN_DISTANCE && c.first_far < c.max);
            }
        }
    }

    #[test]
    fn cascades_for_follows_the_zoom_and_keeps_the_far_corners_at_zoom_45() {
        let (near, far) = visible_ground_m(4.0);
        assert!((3.0..6.0).contains(&near) && far < 25.0, "{near} {far}");
        // the audit: at zoom 45 the corners (about 78 m) were past the old 70 m limit
        let (_, far) = visible_ground_m(45.0);
        assert!(far > Cascades::LEGACY.max && far < 90.0, "{far}");
        assert!(cascades_for(CamMode::Diablo, 45.0, Level::High).max > Cascades::LEGACY.max);
        assert!(cascades_for(CamMode::Diablo, 4.0, Level::High).max < cascades_for(CamMode::Diablo, 13.0, Level::High).max);
    }

    #[test]
    fn cascades_for_fits_a_zoom_outside_the_camera_range_as_its_end() {
        assert_eq!(visible_ground_m(1.0), visible_ground_m(ZOOM_MIN));
        assert_eq!(visible_ground_m(300.0), visible_ground_m(ZOOM_MAX));
        assert!(cascades_for(CamMode::Diablo, f32::MAX, Level::High).config().bounds.iter().all(|b| b.is_finite()));
        assert_eq!(cascades_for(CamMode::Diablo, f32::NAN, Level::High), cascades_for(CamMode::Diablo, 13.0, Level::High));
    }

    #[test]
    fn cascades_for_the_other_views_keeps_the_old_reach() {
        for mode in [CamMode::First, CamMode::Behind] {
            assert_eq!(cascades_for(mode, 13.0, Level::High), Cascades::LEGACY);
            let medium = cascades_for(mode, 13.0, Level::Medium);
            assert_eq!((medium.num, medium.max), (2, 70.0));
            assert!(medium.config().bounds.windows(2).all(|p| p[0] < p[1]));
        }
    }

    #[test]
    fn cascades_for_the_map_follows_the_device() {
        let c = cascades_for(CamMode::Diablo, 13.0, Level::High);
        for p in [Profile::Browser, Profile::Mobile] {
            assert_eq!((c.on(p, CamMode::Diablo).num, c.on(p, CamMode::Diablo).map), (1, 1024), "{p:?}");
        }
        let deck = c.on(Profile::Deck, CamMode::Diablo);
        assert_eq!((deck.num, deck.map), (1, 2048));
        assert_eq!(c.on(Profile::Desktop, CamMode::Diablo), c);
        assert_eq!(c.on(Profile::High, CamMode::Diablo), c);
        assert_eq!(c.on(Profile::Browser, CamMode::Diablo).config().bounds.len(), 1);
    }

    #[test]
    fn cascades_for_the_device_cuts_the_count_only_from_above() {
        let c = cascades_for(CamMode::Behind, 13.0, Level::High);
        assert_eq!(c.num, 3);
        for p in [Profile::Browser, Profile::Mobile, Profile::Deck] {
            let on = c.on(p, CamMode::Behind);
            assert_eq!((on.num, on.max, on.first_far), (3, c.max, c.first_far), "{p:?}");
        }
        assert_eq!(c.on(Profile::Browser, CamMode::Behind).map, 1024, "the map is per tier in every view");
        assert_eq!(c.on(Profile::Deck, CamMode::Behind).map, 2048);
    }

    #[test]
    fn cascades_for_holds_the_character_in_cascade_0_from_above() {
        for level in [Level::Medium, Level::High] {
            for zoom in [4.0, 13.0, 45.0] {
                let c = cascades_for(CamMode::Diablo, zoom, level);
                assert_eq!(c.num, 2, "{level:?} zoom {zoom}");
                let bounds = c.config().bounds;
                let feet = feet_depth_m(zoom);
                assert!(feet < bounds[0] * (1.0 - OVERLAP), "{level:?} zoom {zoom}: feet at {feet}, cascade 0 ends at {bounds:?}");
            }
        }
    }

    #[test]
    fn cascades_for_goes_stale_on_a_mode_or_level_change_or_a_tenth_of_zoom() {
        let f = Fitted { mode: CamMode::Diablo, level: Level::High, zoom: 20.0, cascades: Cascades::LEGACY };
        assert!(!f.stale(CamMode::Diablo, 21.9, Level::High));
        assert!(!f.stale(CamMode::Diablo, 18.1, Level::High));
        assert!(f.stale(CamMode::Diablo, 22.1, Level::High));
        assert!(f.stale(CamMode::Diablo, 17.9, Level::High));
        assert!(f.stale(CamMode::Behind, 20.0, Level::High));
        assert!(f.stale(CamMode::Diablo, 20.0, Level::Medium));
        let g = Fitted { mode: CamMode::Behind, ..f };
        assert!(!g.stale(CamMode::Behind, 40.0, Level::High), "the zoom is for the camera from above");
    }
}
