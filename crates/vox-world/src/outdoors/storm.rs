//! Storm clouds and lightning in the earth sky (docs/design/clouds.md): how stormy the sky looks
//! over the player, and the flashes and bolts the sky shader draws from it (`sky.wesl`'s
//! `cloud_deck` and `bolt`). Display only: the strikes that set blocks alight are the world
//! server's (`sim_tick.rs`, `lightning_one`), rolled on its own seed, so a flash seen here is not
//! the strike that burned a tree. Plain `f32`/`f64` maths, no Bevy systems, so it tests without an app.

use bevy::prelude::*;

/// How long one flash lasts, seconds: a few return strokes in under half a second.
pub const FLASH_S: f64 = 0.55;

/// How stormy the sky looks, 0 (none) to 1: the planet's storm over the player where there is
/// one, or the local air's showers (`shower`, mm an hour of convective rain) building towards
/// one. A storm set by hand (`world:storm:`) wins.
pub fn storm_level(set: Option<f32>, planet_storm: Option<f32>, shower: f32) -> f32 {
    if let Some(s) = set {
        return s.clamp(0.0, 1.0);
    }
    let showers = smooth(4.0, 25.0, if shower.is_finite() { shower } else { 0.0 }) * 0.75;
    let planet = planet_storm.filter(|s| s.is_finite()).unwrap_or(0.0).clamp(0.0, 1.0);
    planet.max(showers)
}

/// The cover a storm brings: the deck closes in as the storm grows, whatever the air's own
/// humidity says, so the sky shader and the cloud shadows (`block.wesl`) agree.
pub fn storm_cover(cover: f32, storm: f32) -> f32 {
    let s = if storm.is_finite() { storm.clamp(0.0, 1.0) } else { 0.0 };
    if s <= 0.0 { cover } else { cover.max(0.35 + 0.6 * s * s).min(1.0) }
}

/// Seconds between flashes on average for a storm (none below 0.35, so a shower has none):
/// one every half minute at the edge of a storm, one every three seconds at its heart. A planet's
/// lightning (strikes per km² a minute) brings them closer, up to twice as often.
pub fn flash_every_s(storm: f32, lightning: Option<f32>) -> Option<f64> {
    if !storm.is_finite() || storm < 0.35 {
        return None;
    }
    let k = smooth(0.35, 1.0, storm);
    let base = 30.0 + (3.0 - 30.0) * k;
    let busy = lightning.filter(|l| l.is_finite()).map_or(1.0, |l| 1.0 + l.clamp(0.0, 2.0) * 0.5);
    Some(f64::from(base / busy))
}

/// One flash in the sky.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flash {
    /// when it began, real seconds
    pub at: f64,
    /// towards it (y up), a little above the horizon
    pub dir: Vec3,
    /// how far off it is, km
    pub km: f32,
    /// a bolt to the ground under it, or only the cloud lit from inside
    pub bolt: bool,
    /// the bolt's shape
    pub seed: f32,
}

impl Flash {
    /// How bright it is `t` seconds after it began, 0 to about 1: three return strokes, each a
    /// sharp rise and a quick fall, the first the brightest.
    pub fn light(&self, now: f64) -> f32 {
        let t = (now - self.at) as f32;
        if !(0.0..FLASH_S as f32).contains(&t) {
            return 0.0;
        }
        let stroke = |start: f32, peak: f32| if t < start { 0.0 } else { peak * (-(t - start) / 0.045).exp() };
        (stroke(0.0, 1.0) + stroke(0.11, 0.7) + stroke(0.27, 0.45)).min(1.2)
    }
}

/// The storm's lightning over time: when the next flash comes, and the one showing now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lightning {
    /// a storm set by hand (`world:storm:<0-1>`); none: the weather's
    pub set: Option<f32>,
    /// the flash showing is held at its first stroke (`world:lightning:hold`, for pictures)
    pub hold: bool,
    /// real seconds of the next flash; none until a storm sets one
    next: Option<f64>,
    flash: Option<Flash>,
    rng: u64,
}

impl Default for Lightning {
    fn default() -> Self {
        Lightning { set: None, hold: false, next: None, flash: None, rng: 0x9E37_79B9_7F4A_7C15 }
    }
}

impl Lightning {
    /// A flash now (`world:lightning`), whatever the weather; lets a held one go.
    pub fn strike(&mut self, now: f64) {
        self.hold = false;
        self.flash = Some(self.roll(now));
    }

    /// A flash now towards `ahead` (a direction; its height is ignored), held lit at its first
    /// stroke until the next `strike` (`world:lightning:hold`, for pictures).
    pub fn strike_held(&mut self, now: f64, ahead: Vec3) {
        let mut f = self.roll(now);
        let flat = Vec2::new(ahead.x, ahead.z).normalize_or(Vec2::X);
        let up = f.dir.y;
        let across = (1.0 - up * up).max(0.0).sqrt();
        f.dir = Vec3::new(flat.x * across, up, flat.y * across);
        f.km = f.km.min(8.0);
        f.bolt = true;
        self.flash = Some(f);
        self.hold = true;
    }

    /// Moves to `now`: starts a flash when one is due, and returns the shader's two vectors:
    /// towards the flash and how bright it is; its distance (km), the bolt's seed, 1 for a bolt.
    pub fn step(&mut self, now: f64, storm: f32, lightning: Option<f32>) -> (Vec4, Vec4) {
        match flash_every_s(storm, lightning) {
            None => self.next = None,
            Some(every) => {
                let next = *self.next.get_or_insert_with(|| now + every * 0.5);
                if now >= next && !self.hold {
                    self.flash = Some(self.roll(now));
                    // spaced as a storm's strokes are: at random, about `every` apart
                    let u = self.unit().max(1e-3);
                    self.next = Some(now + every * f64::from(-u.ln()).clamp(0.15, 3.0));
                }
            }
        }
        match self.flash {
            Some(f) if self.hold => (f.dir.extend(f.light(f.at)), Vec4::new(f.km, f.seed, if f.bolt { 1.0 } else { 0.0 }, 0.0)),
            Some(f) if now - f.at < FLASH_S => {
                (f.dir.extend(f.light(now)), Vec4::new(f.km, f.seed, if f.bolt { 1.0 } else { 0.0 }, 0.0))
            }
            _ => {
                self.flash = None;
                (Vec4::ZERO, Vec4::ZERO)
            }
        }
    }

    fn roll(&mut self, now: f64) -> Flash {
        let az = self.unit() * std::f32::consts::TAU;
        let km = 3.0 + 22.0 * self.unit() * self.unit();
        // seen just under the cloud base at that distance: the base is about 1.1 km up in a storm
        let up = (1.1 / km).atan() * (0.4 + 0.8 * self.unit());
        let dir = Vec3::new(az.cos() * up.cos(), up.sin(), az.sin() * up.cos()).normalize();
        // nearer flashes are more often seen as bolts; far ones light the cloud from within
        let bolt = self.unit() < 0.75 - km / 40.0;
        Flash { at: now, dir, km, bolt, seed: self.unit() * 97.0 }
    }

    /// A number in 0..1 from the generator (xorshift64*).
    fn unit(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        ((x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32) / (1u64 << 24) as f32
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_storm_set_by_hand_wins_and_the_weather_rises_with_showers() {
        assert_eq!(storm_level(Some(0.8), Some(0.1), 0.0), 0.8);
        assert_eq!(storm_level(Some(3.0), None, 0.0), 1.0);
        assert_eq!(storm_level(None, None, 0.0), 0.0);
        assert!(storm_level(None, None, 30.0) > 0.7);
        assert_eq!(storm_level(None, Some(0.6), 0.0), 0.6);
        assert_eq!(storm_level(None, Some(f32::NAN), f32::NAN), 0.0);
    }

    #[test]
    fn a_storm_closes_the_sky_and_clear_weather_keeps_its_cover() {
        assert_eq!(storm_cover(0.3, 0.0), 0.3);
        assert!(storm_cover(0.1, 1.0) > 0.9);
        assert!(storm_cover(0.9, 0.2) >= 0.9);
        assert!(storm_cover(0.2, 0.5) <= 1.0);
    }

    #[test]
    fn no_flashes_without_a_storm_and_more_at_its_heart() {
        assert!(flash_every_s(0.2, None).is_none());
        let edge = flash_every_s(0.4, None).unwrap();
        let heart = flash_every_s(1.0, None).unwrap();
        assert!(heart < edge);
        assert!(flash_every_s(1.0, Some(2.0)).unwrap() < heart);
    }

    #[test]
    fn a_storm_flashes_and_each_flash_fades() {
        let mut l = Lightning::default();
        let mut seen = 0;
        let mut t = 0.0;
        while t < 120.0 {
            let (f, bolt) = l.step(t, 1.0, None);
            assert!(f.w.is_finite() && f.w >= 0.0 && f.w <= 1.2);
            if f.w > 0.1 {
                seen += 1;
                assert!(f.y > 0.0, "a flash is above the horizon");
                assert!(bolt.x >= 3.0 && bolt.x <= 25.0);
            }
            t += 1.0 / 30.0;
        }
        assert!(seen > 10, "a full storm flashes many times in two minutes ({seen})");
        let mut calm = Lightning::default();
        for i in 0..600 {
            assert_eq!(calm.step(f64::from(i) * 0.1, 0.1, None).0, Vec4::ZERO);
        }
    }

    #[test]
    fn a_strike_by_hand_shows_at_once() {
        let mut l = Lightning::default();
        l.strike(10.0);
        assert!(l.step(10.01, 0.0, None).0.w > 0.5);
        assert_eq!(l.step(11.0, 0.0, None).0, Vec4::ZERO);
    }

    #[test]
    fn a_held_strike_stays_lit_ahead_until_the_next() {
        let mut l = Lightning::default();
        l.strike_held(5.0, Vec3::new(0.0, -0.3, -1.0));
        for t in [5.0, 9.0, 60.0] {
            let (f, bolt) = l.step(t, 1.0, None);
            assert!(f.w > 0.9 && f.z < -0.9 && f.y > 0.0, "{f}");
            assert_eq!(bolt.z, 1.0);
        }
        l.strike(70.0);
        assert!(!l.hold);
        assert_eq!(l.step(72.0, 0.0, None).0, Vec4::ZERO);
    }
}
