//! Convection worked out above the grid (`weather::sounding`, `weather::Convection`), and what it does to the grid.

use super::*;

fn small(c: Climate) -> Weather {
    Weather::with_grid(c, 7, [16, 8, 16], [8.0, 5.0, 8.0], [-64.0, -64.0])
}

/// A climate `t` °C at relative humidity `rh`, otherwise the default.
fn humid(t: f32, rh: f32) -> Climate {
    Climate { temperature: t, humidity: rh, ..Climate::default() }
}

/// A small grid under a high sun after ten minutes.
fn afternoon(c: Climate, sun: f32) -> Weather {
    let mut w = small(c);
    w.sun = sun;
    w.step(600.0);
    w
}

#[test]
fn a_parcel_no_warmer_than_the_air_round_it_does_not_rise() {
    let q = 0.6 * saturation(15.0, 1013.0);
    assert_eq!(sounding(15.0, q, 2.5, 15.0, 0.6, 1000.0, 1013.0, 0.0), Convection::default());
    // just warmer, but not by MIN_EXCESS
    assert_eq!(sounding(15.3, q, 2.5, 15.0, 0.6, 1000.0, 1013.0, 0.0), Convection::default());
    for bad in [f32::NAN, f32::INFINITY] {
        assert_eq!(sounding(bad, q, 2.5, 15.0, 0.6, 1000.0, 1013.0, 0.0), Convection::default());
        assert_eq!(sounding(17.0, q, 2.5, 15.0, 0.6, bad, 1013.0, 0.0), Convection::default());
    }
}

#[test]
fn dry_thermals_rise_through_the_mixed_layer_and_make_no_cloud() {
    let q = 0.2 * saturation(15.0, 1013.0);
    let c = sounding(17.0, q, 2.5, 15.0, 0.2, 1000.0, 1013.0, 0.0);
    assert!(c.thermals > 1000.0, "{c:?}");
    assert!(c.updraft > 0.5 && c.updraft <= UPDRAFT_MAX, "{c:?}");
    assert_eq!((c.base, c.top, c.cover, c.shower), (0.0, 0.0, 0.0, 0.0), "{c:?}");
}

#[test]
fn a_moist_thermal_makes_a_cumulus_based_at_its_lifting_level() {
    let q = 0.6 * saturation(15.0, 1013.0);
    let c = sounding(17.0, q, 2.5, 15.0, 0.6, 1500.0, 1013.0, 0.0);
    // the base is where the rising air reaches its dew point: about 125 m a degree of spread
    let rh = q / saturation(17.0, 1013.0);
    let lcl = 125.0 * (17.0 - dew_point(17.0, rh));
    assert!((c.base - lcl).abs() < 250.0, "base {} lifting level {lcl}", c.base);
    assert!(c.top > c.base && c.cover > 0.0 && c.cover <= 0.85, "{c:?}");
    assert_eq!(c.thermals, c.base);
    // a fair-weather cumulus is too shallow to rain
    assert_eq!(c.shower, 0.0, "{c:?}");
}

#[test]
fn hot_humid_air_towers_into_showers_and_dry_air_aloft_holds_it_down() {
    let q = 0.85 * saturation(30.0, 1013.0);
    let deep = sounding(31.5, q, 2.5, 30.0, 0.85, 1500.0, 1013.0, 0.0);
    assert!(deep.top - deep.base > SHOWER_DEPTH[0], "{deep:?}");
    assert!(deep.shower > 0.0, "{deep:?}");
    // the same air under a stormy climate's wetter air aloft grows deeper still
    let wet = sounding(31.5, q, 2.5, 30.0, 1.1, 1500.0, 1013.0, 0.0);
    assert!(wet.top > deep.top && wet.shower > deep.shower, "{wet:?} {deep:?}");
}

#[test]
fn the_mixed_layer_is_deep_by_day_and_shallow_at_night() {
    assert_eq!(mixed_depth(0.0, 2.0), MIXED_SHALLOW);
    assert_eq!(mixed_depth(1.0, 2.0), MIXED_DEEP);
    assert!(mixed_depth(0.5, 2.0) > MIXED_SHALLOW && mixed_depth(0.5, 2.0) < MIXED_DEEP);
    assert_eq!(mixed_depth(f32::NAN, 2.0), MIXED_SHALLOW);
}

/// What an hour of afternoon looks like under drifting cumulus, sampled every 30 s after ten
/// minutes: the share of the time the columns are shaded, and the ground air's temperature and
/// the rain in the sun (shade under 0.05) and in the shade (over 0.95), as (sum, samples).
struct Hour {
    w: Weather,
    shaded: f32,
    sun_t: (f32, f32),
    shade_t: (f32, f32),
    sun_rain: (f32, f32),
    shade_rain: (f32, f32),
    /// whether some column was seen both in the sun and in the shade
    moved: bool,
}

fn hour(c: Climate) -> Hour {
    let mut w = afternoon(c, 0.9);
    let (mut sun_t, mut shade_t, mut sun_rain, mut shade_rain) = ((0.0, 0.0), (0.0, 0.0), (0.0, 0.0), (0.0, 0.0));
    let mut seen = vec![(false, false); w.shade.len()];
    let (mut sum, mut n) = (0.0, 0.0);
    let add = |a: &mut (f32, f32), v: f32| *a = (a.0 + v, a.1 + 1.0);
    for _ in 0..120 {
        w.step(30.0);
        for k in 0..w.nz {
            for i in 0..w.nx {
                let col = k * w.nx + i;
                let (s, t, r) = (w.shade[col], w.t[w.idx(i, 0, k)], w.rain[col]);
                sum += s;
                n += 1.0;
                if s > 0.95 {
                    add(&mut shade_t, t);
                    add(&mut shade_rain, r);
                    seen[col].0 = true;
                } else if s < 0.05 {
                    add(&mut sun_t, t);
                    add(&mut sun_rain, r);
                    seen[col].1 = true;
                }
            }
        }
    }
    let moved = seen.iter().any(|&(a, b)| a && b);
    Hour { w, shaded: sum / n, sun_t, shade_t, sun_rain, shade_rain, moved }
}

fn mean(a: (f32, f32)) -> f32 {
    a.0 / a.1.max(1.0)
}

#[test]
fn a_sunny_humid_afternoon_grows_cumulus_whose_drifting_shade_cools_the_ground() {
    let h = hour(humid(20.0, 0.75));
    let c = h.w.convection();
    assert!(c.cover > 0.2 && c.base > 300.0, "{c:?}");
    // over the hour about `cover` of the ground was in the shade, and the shade moved on
    assert!((h.shaded - c.cover).abs() < 0.2, "shade {} cover {}", h.shaded, c.cover);
    assert!(h.moved, "the shade should drift over the ground");
    // the ground's air is cooler in the shade
    assert!(h.sun_t.1 > 0.0 && h.shade_t.1 > 0.0);
    assert!(mean(h.shade_t) < mean(h.sun_t) - 0.2, "shade {} sun {}", mean(h.shade_t), mean(h.sun_t));
    // the air reports it
    let a = h.w.air([0.0, 2.0, 0.0]);
    assert_eq!(a.cumulus, c.cover);
    assert!((0.0..=1.0).contains(&a.shade));
}

#[test]
fn showers_fall_under_the_cloud_and_not_in_the_sun() {
    let h = hour(humid(30.0, 0.85));
    assert!(h.w.convection().shower > 0.0, "{:?}", h.w.convection());
    let (under, sun) = (mean(h.shade_rain), mean(h.sun_rain));
    assert!(under > 0.5 && sun < 0.25 * under, "under {under} sun {sun}");
}

#[test]
fn no_cumulus_at_night_or_in_mist_and_fog() {
    assert_eq!(afternoon(humid(20.0, 0.75), 0.0).convection().cover, 0.0);
    for name in ["mist", "fog", "luminous", "snow"] {
        let w = afternoon(Climate::preset(name, 0.0).unwrap(), 0.9);
        assert_eq!(w.convection(), Convection::default(), "{name}");
        assert!(w.shade.iter().all(|&s| s == 0.0), "{name}");
    }
}

#[test]
fn thermals_rise_over_warm_ground_in_the_sun() {
    let w = afternoon(humid(15.0, 0.4), 0.9);
    assert!(w.convection().updraft > 1.0, "{:?}", w.convection());
    let up = w.w.iter().cloned().fold(0.0f32, f32::max);
    assert!(up > 0.2, "strongest updraft {up}");
    // with no sun to drive them, the air is far stiller
    let still = afternoon(humid(15.0, 0.4), 0.0);
    assert!(still.convection().updraft < w.convection().updraft);
}

#[test]
fn convection_is_worked_out_again_from_a_keyframe() {
    let w = afternoon(humid(20.0, 0.75), 0.9);
    let back = Weather::from_keyframe(&w.keyframe()).unwrap();
    let (a, b) = (w.convection(), back.convection());
    assert!((a.cover - b.cover).abs() < 0.05 && (a.base - b.base).abs() <= SOUNDING_STEP, "{a:?} {b:?}");
}
