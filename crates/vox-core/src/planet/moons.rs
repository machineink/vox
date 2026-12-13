//! A planet's moons: where each one is in its orbit, how much of it is lit (its phase), where it
//! stands in the sky over a map column, and the tide they raise together with the sun
//! (docs/design/moons.md). A planet lists its moons in `planet.ron` ([`Params::moons`]); a planet
//! that lists none (Home today) has no moons here and no tide, and draws its sky as before.
//!
//! Like `sky`, everything is a pure function of planet time, so the server, every client and the
//! orbit view agree without a message: nothing is stored, stepped or sent. The same determinism
//! rules hold (`sky`'s module doc): whole-number parameters, and floats using only `+ - * /`,
//! `floor`, `abs`, `min`, `max` and the rational sine [`wave`].
//!
//! The model. Each moon goes round on a circle at a steady rate: `period_mday` thousandths of a
//! planet day for one turn against the stars, eastwards (or westwards when `retrograde`). Its
//! longitude along the ecliptic is measured from the northern spring equinox, as the sun's is, so
//! the angle between them (the elongation) sets the phase: new when it is beside the sun, full
//! when opposite. A moon crosses the sky later than the sun by its elongation (a full moon is
//! highest at midnight), and its declination follows its longitude as the sun's follows the year,
//! with the orbit's own inclination on top.
//!
//! The tide is the equilibrium tide: each body (every moon, and the sun) lifts the sea by
//! `tide_cm × (3 s² − 1) / 2`, with `s` the sine of its elevation, so the sea is highest under it
//! and opposite it and lowest at right angles: two highs a lunar day, bigger at full and new
//! moon (springs) than at the quarters (neaps). [`tide_m`] gives the sea level against its
//! highest possible, so it is never above 0: the generated sea is high water, and the tide
//! uncovers the shallows as it ebbs (the drawn sea's top falls; see `docs/design/moons.md`).

use serde::{Deserialize, Serialize};

use super::Params;
use super::sky::{declination_deg, wave};

/// Most moons a planet keeps ([`Params::sane`] drops the rest): the sky draws three.
pub const MAX_MOONS: usize = 3;

/// One moon as `planet.ron` lists it. Every number is whole and clamped by [`MoonSpec::sane`].
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct MoonSpec {
    /// Its name, for people (logs, a map). At most 32 characters are kept.
    pub name: String,
    /// One turn of its orbit against the stars, in thousandths of a planet day. Range
    /// 100..=3_650_000 (a tenth of a day to ten thousand days).
    pub period_mday: u32,
    /// It goes round westwards, against the planet's spin.
    pub retrograde: bool,
    /// Its orbit's tilt against the planet's orbit, degrees. Range 0..=90.
    pub incl_deg: u16,
    /// Where it is in its orbit at the epoch, in thousandths of a turn from the spring equinox's
    /// direction. Range 0..=999.
    pub start_permille: u16,
    /// Its apparent radius, thousandths of a degree (Earth's moon is about 260). Range 50..=20_000.
    pub radius_mdeg: u16,
    /// Its colour, sRGB.
    pub colour: [u8; 3],
    /// Its tide's amplitude at the sub-moon point, centimetres. Range 0..=2000.
    pub tide_cm: u16,
}

impl Default for MoonSpec {
    fn default() -> Self {
        MoonSpec {
            name: String::new(),
            period_mday: 27_300,
            retrograde: false,
            incl_deg: 5,
            start_permille: 0,
            radius_mdeg: 260,
            colour: [230, 232, 240],
            tide_cm: 50,
        }
    }
}

impl MoonSpec {
    /// This moon with every number clamped to its range (see the field docs).
    pub fn sane(self) -> MoonSpec {
        MoonSpec {
            name: self.name.chars().filter(|c| !c.is_control()).take(32).collect(),
            period_mday: self.period_mday.clamp(100, 3_650_000),
            retrograde: self.retrograde,
            incl_deg: self.incl_deg.min(90),
            start_permille: self.start_permille.min(999),
            radius_mdeg: self.radius_mdeg.clamp(50, 20_000),
            colour: self.colour,
            tide_cm: self.tide_cm.min(2000),
        }
    }
}

/// A moon as seen from one map column at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoonSky {
    /// How far round from the sun it is, in turns, 0..1: 0 new, a quarter first quarter
    /// (waxing), a half full, three quarters last quarter.
    pub elongation: f32,
    /// The share of its disc that is lit, 0 (new) to 1 (full).
    pub lit: f32,
    /// Its declination, degrees.
    pub declination_deg: f32,
    /// Its local hour (0..24): the local solar hour less its elongation. It is highest at 12.
    pub hour: f32,
    /// The sine of its elevation: 1 overhead, 0 on the horizon, negative below.
    pub height: f32,
}

/// The sun's longitude along the ecliptic at planet time `t`, in turns: 0 at the northern spring
/// equinox (the year's phase, as `sky` counts it).
fn sun_longitude(params: &Params, t: f64) -> f64 {
    let year_s = f64::from(params.year_days) * f64::from(params.day_s);
    (t / year_s).rem_euclid(1.0)
}

/// `moon`'s longitude along the ecliptic at planet time `t`, in turns (0..1).
pub fn moon_longitude(params: &Params, moon: &MoonSpec, t: f64) -> f64 {
    let t = if t.is_finite() { t } else { 0.0 };
    let period_s = f64::from(moon.period_mday) / 1000.0 * f64::from(params.day_s);
    let turns = t / period_s;
    let start = f64::from(moon.start_permille) / 1000.0;
    let along = if moon.retrograde { start - turns } else { start + turns };
    along.rem_euclid(1.0)
}

/// The sine of a body's elevation at latitude `lat_deg`, declination `dec_deg` and local hour
/// `hour` (12 when it is due south or north, highest): `sky::sun_height`'s formula.
fn body_height(lat_deg: f32, dec_deg: f32, hour: f32) -> f32 {
    let (lat, dec) = (lat_deg / 360.0, dec_deg / 360.0);
    let cos_h = wave((hour - 12.0) / 24.0 + 0.25);
    wave(lat) * wave(dec) + wave(lat + 0.25) * wave(dec + 0.25) * cos_h
}

/// Where `moon` is, seen from latitude `lat_deg` at local solar hour `solar_hour` (`sky`'s clock:
/// 12 at the sun's noon) at planet time `t`.
pub fn moon_sky(params: &Params, moon: &MoonSpec, lat_deg: f32, solar_hour: f32, t: f64) -> MoonSky {
    let t = if t.is_finite() { t } else { 0.0 };
    let l_moon = moon_longitude(params, moon, t);
    let elongation = (l_moon - sun_longitude(params, t)).rem_euclid(1.0) as f32;
    // the lit share of a sphere seen at this angle from its light: (1 - cos e) / 2
    let lit = ((1.0 - wave(elongation + 0.25)) / 2.0).clamp(0.0, 1.0);
    let l = l_moon as f32;
    // along the ecliptic, as the sun's declination goes with the year, with the orbit's own tilt
    // a quarter turn on (its node fixed at the equinox's direction)
    let dec = f32::from(params.tilt_deg) * wave(l) + f32::from(moon.incl_deg) * wave(l + 0.25);
    let declination_deg = dec.clamp(-90.0, 90.0);
    let hour = (solar_hour - elongation * 24.0).rem_euclid(24.0);
    let height = body_height(lat_deg, declination_deg, hour);
    MoonSky { elongation, lit, declination_deg, hour, height }
}

/// One body's equilibrium tide, in units of its amplitude: `(3 s² − 1) / 2`, from 1 (overhead or
/// underfoot) to −½ (on the horizon).
fn lift(height: f32) -> f32 {
    (3.0 * height * height - 1.0) / 2.0
}

/// How far the tide can move the sea, metres: from high water (0) down to `-tide_range_m`. 0 for
/// a planet without moons or a solar tide.
pub fn tide_range_m(params: &Params) -> f32 {
    let cm: u32 = params.moons.iter().map(|m| u32::from(m.tide_cm)).sum::<u32>() + u32::from(params.sun_tide_cm);
    cm as f32 * 1.5 / 100.0
}

/// The sea's level at latitude `lat_deg` and local solar hour `solar_hour` at planet time `t`,
/// metres against high water: 0 at the highest tide the planet can raise, `-tide_range_m` at the
/// lowest. Always 0 on a planet with no moons and no solar tide.
pub fn tide_m(params: &Params, lat_deg: f32, solar_hour: f32, t: f64) -> f32 {
    if tide_range_m(params) <= 0.0 {
        return 0.0;
    }
    let t = if t.is_finite() { t } else { 0.0 };
    let sun = body_height(lat_deg, declination_deg(params, t), solar_hour);
    let mut cm = f32::from(params.sun_tide_cm) * (lift(sun) - 1.0);
    for m in &params.moons {
        let s = moon_sky(params, m, lat_deg, solar_hour, t);
        cm += f32::from(m.tide_cm) * (lift(s.height) - 1.0);
    }
    (cm / 100.0).min(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tempest's moons as `docs/design/moons.md` gives them.
    fn tempest() -> Params {
        Params {
            moons: vec![
                MoonSpec {
                    name: "Lantern".into(),
                    period_mday: 8_000,
                    incl_deg: 6,
                    start_permille: 120,
                    radius_mdeg: 900,
                    colour: [226, 232, 244],
                    tide_cm: 80,
                    ..MoonSpec::default()
                },
                MoonSpec {
                    name: "Ember".into(),
                    period_mday: 1_700,
                    incl_deg: 14,
                    start_permille: 610,
                    radius_mdeg: 260,
                    colour: [255, 150, 110],
                    tide_cm: 30,
                    ..MoonSpec::default()
                },
            ],
            sun_tide_cm: 20,
            ..Params::default()
        }
        .sane()
    }

    #[test]
    fn no_moons_no_tide() {
        let p = Params::default();
        assert!(p.moons.is_empty());
        assert_eq!(tide_range_m(&p), 0.0);
        for k in 0..50 {
            assert_eq!(tide_m(&p, 10.0, k as f32 * 0.5, f64::from(k) * 977.0), 0.0);
        }
    }

    #[test]
    fn a_moon_goes_through_its_phases() {
        let p = tempest();
        let lantern = &p.moons[0];
        // synodic month: 1 / (1/8 - 1/30) days
        let synodic_days = 1.0 / (1.0 / 8.0 - 1.0 / 30.0);
        let day = f64::from(p.day_s);
        let (mut min, mut max) = (1.0f32, 0.0f32);
        let mut last = moon_sky(&p, lantern, 0.0, 12.0, 0.0).elongation;
        let mut turns = 0;
        for k in 1..=2000 {
            let t = f64::from(k) * synodic_days * day / 500.0;
            let s = moon_sky(&p, lantern, 0.0, 12.0, t);
            min = min.min(s.lit);
            max = max.max(s.lit);
            // a new moon: the elongation wraps from nearly a turn back to nearly 0
            if s.elongation < last {
                turns += 1;
            }
            last = s.elongation;
        }
        assert!(min < 0.001 && max > 0.999, "lit from {min} to {max}");
        assert_eq!(turns, 4, "four synodic months, four new moons");
    }

    #[test]
    fn full_moon_is_highest_at_midnight() {
        let p = tempest();
        let lantern = &p.moons[0];
        let day = f64::from(p.day_s);
        // find a full moon
        let t = (0..20_000)
            .map(|k| f64::from(k) * day / 1000.0)
            .find(|&t| (moon_sky(&p, lantern, 0.0, 0.0, t).elongation - 0.5).abs() < 0.001)
            .expect("a full moon within twenty days");
        let s = moon_sky(&p, lantern, 0.0, 0.0, t);
        assert!(s.lit > 0.99);
        assert!((s.hour - 12.0).abs() < 0.1, "a full moon crosses the meridian at midnight");
        assert!(s.height > 0.85, "a full moon at the equinox stands high at midnight");
    }

    #[test]
    fn a_retrograde_moon_runs_the_other_way() {
        let p = Params::default();
        let pro = MoonSpec { period_mday: 2_000, ..MoonSpec::default() };
        let retro = MoonSpec { retrograde: true, ..pro.clone() };
        let t = f64::from(p.day_s) * 0.25;
        let a = moon_longitude(&p, &pro, t);
        let b = moon_longitude(&p, &retro, t);
        assert!((a - 0.125).abs() < 1e-9, "prograde: an eighth of a turn east");
        assert!((b - 0.875).abs() < 1e-9, "retrograde: an eighth of a turn west");
    }

    #[test]
    fn tides_ebb_and_flow_twice_a_lunar_day() {
        let p = tempest();
        let range = tide_range_m(&p);
        assert!((range - 1.95).abs() < 1e-4, "range {range}");
        let day = f64::from(p.day_s);
        let (mut lo, mut hi) = (0.0f32, f32::MIN);
        let mut highs = 0;
        let (mut a, mut b) = (f32::MIN, f32::MIN);
        // a day at the equator, a sample a minute of planet time (1/1440 of a day)
        for k in 0..1440 {
            let t = 10.0 * day + f64::from(k) * day / 1440.0;
            let hour = ((t / day).rem_euclid(1.0) * 24.0) as f32;
            let h = tide_m(&p, 0.0, hour, t);
            assert!(h <= 0.0 && h >= -range - 1e-3, "{h}");
            lo = lo.min(h);
            hi = hi.max(h);
            if b > a && b > h {
                highs += 1;
            }
            (a, b) = (b, h);
        }
        println!("a day's tide: {lo:.2} m to {hi:.2} m, {highs} highs");
        assert!(hi - lo > 0.5, "the sea moves: {lo} to {hi}");
        // Lantern's two highs, with Ember's smaller ones on top
        assert!(highs >= 2, "{highs} highs");
    }

    #[test]
    fn springs_are_bigger_than_neaps() {
        let p = tempest();
        let only_lantern = Params { moons: vec![p.moons[0].clone()], ..p.clone() };
        let day = f64::from(p.day_s);
        let lantern = &p.moons[0];
        let swing = |t0: f64| {
            let (mut lo, mut hi) = (0.0f32, f32::MIN);
            for k in 0..720 {
                let t = t0 + f64::from(k) * day / 720.0;
                let hour = ((t / day).rem_euclid(1.0) * 24.0) as f32;
                let h = tide_m(&only_lantern, 0.0, hour, t);
                lo = lo.min(h);
                hi = hi.max(h);
            }
            hi - lo
        };
        let find = |e: f32| {
            (0..40_000)
                .map(|k| f64::from(k) * day / 1000.0)
                .find(|&t| (moon_sky(&p, lantern, 0.0, 0.0, t).elongation - e).abs() < 0.002)
                .unwrap()
        };
        let (spring, neap) = (swing(find(0.5) - day / 2.0), swing(find(0.25) - day / 2.0));
        println!("spring {spring:.2} m, neap {neap:.2} m");
        assert!(spring > neap * 1.2, "spring {spring} vs neap {neap}");
    }

    #[test]
    fn sane_clamps_a_moon() {
        let m = MoonSpec {
            name: "x".repeat(100),
            period_mday: 0,
            incl_deg: 400,
            start_permille: 5000,
            radius_mdeg: 0,
            tide_cm: 60_000,
            ..MoonSpec::default()
        }
        .sane();
        assert_eq!(m.name.len(), 32);
        assert_eq!((m.period_mday, m.incl_deg, m.start_permille, m.radius_mdeg, m.tide_cm), (100, 90, 999, 50, 2000));
        let many = Params { moons: vec![MoonSpec::default(); 9], ..Params::default() }.sane();
        assert_eq!(many.moons.len(), MAX_MOONS);
    }

    #[test]
    fn bad_times_read_as_the_epoch() {
        let p = tempest();
        assert_eq!(tide_m(&p, 20.0, 3.0, f64::NAN), tide_m(&p, 20.0, 3.0, 0.0));
        let m = &p.moons[1];
        assert_eq!(moon_sky(&p, m, 0.0, 1.0, f64::INFINITY), moon_sky(&p, m, 0.0, 1.0, 0.0));
    }
}
