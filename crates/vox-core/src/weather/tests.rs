//! The weather's tests (`weather.rs`): the grid's steps, the presets, keyframes and planet tiles.

use super::*;

fn small(c: Climate) -> Weather {
    Weather::with_grid(c, 7, [16, 8, 16], [8.0, 5.0, 8.0], [-64.0, -64.0])
}

#[test]
fn noise_matches_the_recorded_values() {
    // recorded before the move into vox_core::noise (bits, so any drift shows)
    let cases: [(f32, f32, f32, i32, u32); 5] = [
        (0.5, 0.25, 0.75, 4, 17),
        (-1.5, 2.3, -0.2, 8, 18),
        (7.9, 1.0, 3.4, 4, 17),
        (3.999, -0.5, 15.5, 16, 19),
        (12.25, 0.0, -7.125, 8, 0),
    ];
    let want: [u32; 5] = [1008696960, 3177253824, 3191916132, 1025933088, 3183711904];
    for ((x, y, z, p, s), bits) in cases.into_iter().zip(want) {
        assert_eq!(noise(x, y, z, p, s).to_bits(), bits, "at {:?}", (x, y, z, p, s));
    }
}

#[test]
fn saturation_and_dew_point() {
    // about 23.4 hPa at 20 °C, 6.1 at 0 °C
    assert!((saturation_pressure(20.0) - 23.4).abs() < 0.2);
    assert!((saturation_pressure(0.0) - 6.11).abs() < 0.01);
    assert!((saturation(20.0, 1013.0) * 1000.0 - 14.4).abs() < 0.3, "{}", saturation(20.0, 1013.0));
    // saturated air: the dew point is the temperature; drier, lower
    assert!((dew_point(15.0, 1.0) - 15.0).abs() < 0.01);
    assert!((dew_point(20.0, 0.5) - 9.3).abs() < 0.2, "{}", dew_point(20.0, 0.5));
}

#[test]
fn visibility_in_fog_and_haze() {
    // thick fog (0.3 g/m³): under 100 m; light fog (0.05): a few hundred; clear dry air: far
    assert!(visibility(0.3, 1.0) < 100.0);
    let light = visibility(0.05, 1.0);
    assert!(light > 200.0 && light < 600.0, "{light}");
    assert!(visibility(0.0, 0.4) > 20_000.0);
    assert!(visibility(0.0, 0.95) < visibility(0.0, 0.5));
}

#[test]
fn wind_directions() {
    let from_north = Climate { wind_from: 0.0, wind_speed: 5.0, ..Default::default() }.wind();
    assert!(from_north[0].abs() < 1e-4 && (from_north[1] - 5.0).abs() < 1e-4, "blows south (+z)");
    let from_east = Climate { wind_from: 90.0, wind_speed: 5.0, ..Default::default() }.wind();
    assert!((from_east[0] + 5.0).abs() < 1e-4, "blows west (-x)");
}

#[test]
fn dry_air_stays_clear_and_wind_follows_the_climate() {
    let mut w = small(Climate::preset("clear", 0.0).unwrap());
    w.step(120.0);
    let s = w.summary();
    assert!(s[2] < 1e-3, "no cloud in dry air: {s:?}");
    assert!(s[4] < 1e-3);
    let a = w.air([0.0, 10.0, 0.0]);
    let want = Climate::preset("clear", 0.0).unwrap().wind();
    let along = (a.wind[0] * want[0] + a.wind[2] * want[1]) / (want[0].hypot(want[1]));
    assert!(along > 0.4 * want[0].hypot(want[1]), "{a:?}");
    // slower near the ground
    let low = w.air([0.0, 1.0, 0.0]);
    assert!(low.wind[0].hypot(low.wind[2]) < a.wind[0].hypot(a.wind[2]) + 0.5);
}

#[test]
fn saturated_air_makes_fog_and_releases_heat() {
    let c = Climate::preset("fog", 0.0).unwrap();
    let mut w = small(c);
    let before = w.summary();
    w.step(30.0);
    let s = w.summary();
    assert!(s[2] > 0.02, "fog forms: {s:?}");
    assert!(s[0] > before[0], "condensing warms the air");
    let a = w.air([0.0, 2.0, 0.0]);
    assert!(a.humidity > 0.99 && a.visibility < 2000.0, "{a:?}");
    assert!((a.dew_point - a.temperature).abs() < 0.5);
}

#[test]
fn heavy_cloud_rains() {
    let mut w = small(Climate::preset("storm", 0.0).unwrap());
    w.step(600.0);
    let s = w.summary();
    assert!(s[4] > 1.0, "rain reaches the ground: {s:?}");
    // the void's luminous haze: humid, but no fog bank and no rain
    let mut l = small(Climate::preset("luminous", 0.0).unwrap());
    l.step(600.0);
    assert!(l.summary()[1] > 0.9 && l.summary()[2] < 0.05 && l.summary()[4] < 0.1, "{:?}", l.summary());
    assert!(s.iter().all(|v| v.is_finite()));
}

#[test]
fn the_wind_is_divergence_free_after_projection() {
    let mut w = small(Climate::preset("windy", 0.0).unwrap());
    // a hot spot to stir things
    let c = w.idx(8, 0, 8);
    w.t[c] += 10.0;
    w.step(20.0);
    let mut worst = 0.0f32;
    let total = {
        let (nx, ny, nz) = (w.nx as i32, w.ny as i32, w.nz as i32);
        let at = |i: i32, j: i32, k: i32| ((k.rem_euclid(nz) * ny + j) * nx + i.rem_euclid(nx)) as usize;
        let mut sum = 0.0;
        for k in 0..nz {
            for j in 1..ny - 1 {
                for i in 0..nx {
                    let d = (w.u[at(i + 1, j, k)] - w.u[at(i - 1, j, k)]) / 16.0
                        + (w.v[at(i, j, k + 1)] - w.v[at(i, j, k - 1)]) / 16.0
                        + (w.w[at(i, j + 1, k)] - w.w[at(i, j - 1, k)]) / 10.0;
                    worst = worst.max(d.abs());
                    sum += d.abs();
                }
            }
        }
        sum
    };
    assert!(worst < 0.05, "{worst} {total}");
}

#[test]
fn a_plain_weather_steps_as_before() {
    // a weather with no forcing (every hand-built world) must not move by a bit when the planet's
    // forcing changes. Recorded again when convection came in (rising air cooling as it rises, the
    // cumulus's shade and showers: the rain preset now has showers in it too)
    let mut w = small(Climate::preset("mist", 0.0).unwrap());
    w.step(60.0);
    assert_eq!(w.summary(), [10.881004, 0.96930254, 0.0, 1.6142951, 0.0]);
    assert_eq!(
        w.air([3.0, 4.0, -5.0]),
        Air {
            temperature: 11.040296,
            humidity: 0.9658795,
            dew_point: 10.518599,
            wind: [0.72009766, 0.0011118152, -0.69870025],
            cloud: 0.0,
            rain: 0.0,
            puddles: 0.41602632,
            snow: 0.0,
            visibility: 7906.066,
            pressure: 1012.6986,
            cumulus: 0.0,
            shade: 0.0,
        }
    );
    let mut w = small(Climate::preset("rain", 0.0).unwrap());
    w.step(60.0);
    assert_eq!(w.summary(), [13.618966, 1.0, 0.28683686, 5.3914456, 5.771781]);
    let mut w = small(Climate::preset("fog", 0.0).unwrap());
    w.step(60.0);
    assert_eq!(w.summary(), [9.197184, 1.0, 0.17009422, 1.2918793, 0.0]);
    let mut w = Weather::new(Climate::default(), 1);
    w.sun = 0.9;
    w.step(120.0);
    assert_eq!(w.summary(), [14.9010725, 0.5977348, 0.0, 3.3419163, 0.0]);
    assert_eq!(w.air([10.0, 1.0, 20.0]).temperature, 15.478663);
}

use std::sync::Arc;

use crate::planet::{Formula, Params, Planet, PlanetWeather, Sky};
use crate::terrain::TILE;

/// A planet's sky for the tests: cold and wet on the west of the map (x < 0), warm and dry on
/// the east, with a wind of `.0` m/s from the west. The wind carries the west's air east in a
/// few seconds, so the pull test uses none.
struct Halves(f32);

impl PlanetWeather for Halves {
    fn sky(&self, x: i32, _z: i32, _t: f64) -> Sky {
        let west = x < 0;
        sky_of(Climate {
            temperature: if west { 0.0 } else { 12.0 },
            humidity: if west { 1.0 } else { 0.3 },
            wetness: if west { 0.9 } else { 0.1 },
            wind_speed: self.0,
            wind_from: 270.0,
            ..Default::default()
        })
    }
}

/// A planet's sky that is the same everywhere: 10 C, 1013 hPa, its ground `0` m up.
struct Flat(f32);

impl PlanetWeather for Flat {
    fn sky(&self, _x: i32, _z: i32, _t: f64) -> Sky {
        sky_of(Climate { temperature: 10.0, pressure: 1013.0, ground: self.0, ..Default::default() })
    }
}

fn sky_of(climate: Climate) -> Sky {
    Sky { climate, cloud: 0.0, rain: 0.0, snow: false, storm: 0.0, blizzard: 0.0, lightning: 0.0, sun: 0.0 }
}

/// A small forced weather: 8 × 4 × 8 cells of 8 × 5 × 8 m, its corner at map block (-128, -128),
/// so its columns are centred on x and z from -112 to 112 blocks.
fn forced_small(sky: impl PlanetWeather + 'static) -> Weather {
    let mut w = Weather::with_grid(Climate::default(), 7, [8, 4, 8], [8.0, 5.0, 8.0], [-32.0, -32.0]);
    w.set_forcing(Some(Forcing { sky: Arc::new(sky), corner: [-128, -128], t0: 0.0, every: 10.0 }));
    w
}

/// A strip for `forced_small`'s east side, every field `v`.
fn strip_of(v: f32) -> Strip {
    let (n, ny) = (8, 4);
    Strip { n, ny, cell: [8.0, 5.0, 8.0], fields: vec![v; STRIP_FIELDS * n as usize * ny as usize] }
}

#[test]
fn a_bad_air_strip_is_refused() {
    let mut w = forced_small(Flat(0.0));
    let good = w.edge_strip(0).unwrap();
    assert_eq!(good.fields.len(), STRIP_FIELDS * 8 * 4);
    // a plain grid wraps, so it has no edge to send
    assert!(Weather::new(Climate::default(), 7).edge_strip(0).is_none());
    let mut nan = good.clone();
    nan.fields[9] = f32::NAN;
    let mut inf = good.clone();
    inf.fields[9] = f32::INFINITY;
    let mut wrong_n = good.clone();
    wrong_n.n = 7;
    let mut wrong_ny = good.clone();
    wrong_ny.ny = 3;
    let mut wrong_cell = good.clone();
    wrong_cell.cell[0] = 4.0;
    let mut short = good.clone();
    short.fields.pop();
    for bad in [nan, inf, wrong_n, wrong_ny, wrong_cell, short] {
        assert!(w.set_inflow(1, bad).is_err());
        assert!(w.inflow[1].is_none());
    }
    // out of range is clamped, not refused: wind to 30 m/s, temperature to 45 C, cloud to none
    let mut wild = good.clone();
    let (t_at, qc_at) = (3 * 32, 5 * 32);
    wild.fields[0] = 1000.0;
    wild.fields[1] = -1000.0;
    wild.fields[t_at] = 100.0;
    wild.fields[qc_at] = -1.0;
    w.set_inflow(1, wild).unwrap();
    let (sent, _) = w.inflow[1].clone().unwrap();
    assert_eq!((sent.fields[0], sent.fields[1]), (30.0, -30.0));
    assert_eq!(sent.fields[t_at], 45.0);
    assert_eq!(sent.fields[qc_at], 0.0);
    // thirty minutes with the strip sent every ten seconds: the grid stays finite
    for _ in 0..180 {
        w.set_inflow(1, sent.clone()).unwrap();
        w.step(10.0);
    }
    let fields = [&w.u, &w.v, &w.w, &w.t, &w.q, &w.qc, &w.qr];
    assert!(fields.iter().all(|f| f.iter().all(|v| v.is_finite())));
}

#[test]
fn an_inflow_strip_replaces_the_formula() {
    // cloud water and rain come in from the west, a different amount in each row of columns
    let mut w = forced_small(Flat(0.0));
    let mut s = strip_of(0.0);
    for f in [STRIP_FIELDS - 2, STRIP_FIELDS - 1] {
        for j in 0..4 {
            for k in 0..8 {
                s.fields[(f * 4 + j) * 8 + k] = (k + 1) as f32 * 1e-4;
            }
        }
    }
    w.set_inflow(1, s).unwrap();
    // 2 m/s to the east: the backtrace from the west edge leaves through the west side
    w.u.iter_mut().for_each(|u| *u = 2.0);
    w.v.iter_mut().for_each(|v| *v = 0.0);
    w.w.iter_mut().for_each(|v| *v = 0.0);
    w.advect(2.0);
    for k in 0..8 {
        for j in 0..4 {
            let c = w.idx(0, j, k);
            assert_eq!(w.qc[c], (k + 1) as f32 * 1e-4, "column 0, {j}, {k}");
        }
        // rain falls out of the bottom layer at once (`advect`), so the rain is the ground's
        let c = w.idx(0, 1, k);
        assert_eq!(w.qr[c], (k + 1) as f32 * 1e-4, "column 0, 1, {k}");
        assert!(w.rain[k * w.nx] > 0.0, "column 0, {k}: no rain on the ground");
    }
    // the cells inside the grid take their air from the grid, which had none
    assert_eq!(w.qc[w.idx(1, 1, 3)], 0.0);
    // a stale strip (older than INFLOW_FRESH) is not used: the result is the one a weather that
    // never had it gives, bit for bit
    let mut wet = strip_of(0.0);
    wet.fields[5 * 32..].iter_mut().for_each(|v| *v = 1e-3);
    let mut stale = forced_small(Flat(0.0));
    stale.inflow[1] = Some((wet, stale.time - (INFLOW_FRESH + 1.0)));
    let mut plain = forced_small(Flat(0.0));
    for x in [&mut stale, &mut plain] {
        x.u.iter_mut().for_each(|u| *u = 2.0);
        x.step(60.0);
    }
    assert_eq!(stale.time, plain.time);
    assert_eq!(stale.t, plain.t);
    assert_eq!(stale.q, plain.q);
    assert_eq!(stale.qc, plain.qc);
    assert_eq!(stale.qr, plain.qr);
    assert_eq!(stale.u, plain.u);
    assert_eq!(stale.v, plain.v);
    assert_eq!(stale.w, plain.w);
    assert_eq!(stale.rain, plain.rain);
}

#[test]
fn a_grid_over_the_cap_is_not_forced() {
    // a grid one column over the cap: nothing is attached, and the weather is left as it was
    let mut big = Weather::with_grid(Climate::default(), 7, [MAX_FORCED_SIDE + 1, 4, 8], [8.0, 5.0, 8.0], [-32.0, -32.0]);
    assert!(!big.forcing_fits());
    assert!(!big.set_forcing(Some(Forcing { sky: Arc::new(Flat(0.0)), corner: [-128, -128], t0: 0.0, every: 10.0 })));
    assert!(big.forcing.is_none());
    // the cap itself is allowed
    let mut edge = Weather::with_grid(Climate::default(), 7, [MAX_FORCED_SIDE, 4, MAX_FORCED_SIDE], [8.0, 5.0, 8.0], [-32.0, -32.0]);
    assert!(edge.forcing_fits());
    assert!(edge.set_forcing(Some(Forcing { sky: Arc::new(Flat(0.0)), corner: [-128, -128], t0: 0.0, every: 10.0 })));
    assert!(edge.forcing.is_some());
}

#[test]
fn forced_air_is_pulled_to_the_planets_sky() {
    // the air starts 20 C too warm; with one sky everywhere (no contrast, so no overturning
    // to mix it) the planet pulls every column to 10 C
    let mut w = forced_small(Flat(0.0));
    w.t.iter_mut().for_each(|t| *t = 30.0);
    w.step(9000.0);
    for k in 0..w.nz {
        for i in 0..w.nx {
            let t = w.t[w.idx(i, 0, k)];
            assert!((t - 10.0).abs() < 1.0, "column {i}, {k}: {t} C against 10 C");
        }
    }
}

/// A planet's sky for the gradient test: 10 C at the map's middle, 1 K colder at its west edge
/// and 1 K warmer at its east (2 K across the 256 m grid, `x` in blocks), the same north to
/// south, with no wind and no ground heating: a slope like the planet's own, not a front.
struct Gradient;

impl PlanetWeather for Gradient {
    fn sky(&self, x: i32, _z: i32, _t: f64) -> Sky {
        let temperature = 10.0 + x.clamp(-512, 512) as f32 / 512.0;
        sky_of(Climate { temperature, heating: 0.0, wind_speed: 0.0, ..Default::default() })
    }
}

#[test]
fn a_gentle_gradient_holds_across_the_grid_for_ten_minutes() {
    // a tile's grid at the planet's scale: 32 x 4 x 32 cells of 8 x 5 x 8 m, so 256 m across,
    // its corner at map block -512 (4 layers, not 10, to keep the test quick)
    let mut w = Weather::with_grid(Climate::default(), 7, [32, 4, 32], [8.0, 5.0, 8.0], [-128.0, -128.0]);
    w.set_forcing(Some(Forcing { sky: Arc::new(Gradient), corner: [-512, -512], t0: 0.0, every: 10.0 }));
    // the air starts at each column's target
    for k in 0..w.nz {
        for i in 0..w.nx {
            let (want, _) = w.climate_air(i, k, 0);
            assert!((w.t[w.idx(i, 0, k)] - want).abs() < 1e-4, "column {i}, {k} starts at {}", w.t[w.idx(i, 0, k)]);
        }
    }
    w.step(600.0);
    // the surface stays within 1.5 K of each column's target (the ground's own patches are at
    // most 0.6 K off it here), and the east half stays warmer than the west on average
    let (mut east, mut west) = (0.0f32, 0.0f32);
    for k in 0..w.nz {
        for i in 0..w.nx {
            let t = w.t[w.idx(i, 0, k)];
            let (want, _) = w.climate_air(i, k, 0);
            assert!((t - want).abs() < 1.5, "column {i}, {k}: {t} C against its target {want} C");
            if i < w.nx / 2 {
                west += t;
            } else {
                east += t;
            }
        }
    }
    let half = (w.nx / 2 * w.nz) as f32;
    assert!(east / half > west / half, "east {} C, west {} C on average", east / half, west / half);
}

/// How long a plain grid and a forced one take for 100 steps of 2 s, for the timing notes in
/// `docs/design/planet.md`. Run in release: `cargo test -p vox-core --release timing -- --ignored --nocapture`.
/// Ignored, so it never runs in CI (its times mean nothing in a debug build).
#[test]
#[ignore = "timing: run in release with --ignored --nocapture"]
fn timing_plain_and_forced_weather() {
    let mut plain = Weather::new(Climate::default(), 7);
    let started = std::time::Instant::now();
    for _ in 0..100 {
        plain.step(2.0);
    }
    let plain_s = started.elapsed().as_secs_f64();
    let planet = Arc::new(Planet::new(7, [200, 200], Params::default()).unwrap());
    let mut forced = Weather::new(Climate::default(), 7);
    forced.set_forcing(Some(Forcing { sky: Arc::new(Formula { planet }), corner: [-512, -512], t0: 0.0, every: 10.0 }));
    let started = std::time::Instant::now();
    for _ in 0..100 {
        forced.step(2.0);
    }
    let forced_s = started.elapsed().as_secs_f64();
    println!("100 steps of 2 s, 32x10x32: plain {:.1} ms, forced by a 200x200 planet {:.1} ms", plain_s * 1e3, forced_s * 1e3);
}

/// A week's catch-up on a server's 32 × 32 grid, under the real Formula on a 200 × 200 planet.
#[test]
#[ignore = "timing: cargo test --release -p vox-core week_catch_up -- --ignored --nocapture"]
fn week_catch_up_timing() {
    let planet = Arc::new(Planet::new(7, [200, 200], Params::default()).unwrap());
    let mut w = Weather::new(Climate::default(), 7);
    w.set_forcing(Some(Forcing { sky: Arc::new(Formula { planet }), corner: [-512, -512], t0: 0.0, every: 10.0 }));
    let started = std::time::Instant::now();
    w.catch_up(0.0, 7.0 * 86_400.0);
    let took = started.elapsed();
    println!("a week's catch-up on 32x32 columns (16 sky reads a step): {took:?}");
}

#[test]
fn air_comes_in_at_an_open_edge_as_the_edge_columns_target() {
    // 10 m/s to the east: the air at the west edge comes from beyond it
    let mut w = forced_small(Halves(10.0));
    w.u.iter_mut().for_each(|u| *u = 10.0);
    w.advect(2.0);
    let (ct, cu) = (0.0 - 0.0065 * 2.5, Halves(10.0).sky(0, 0, 0.0).climate.wind()[0] * w.profile(0));
    for k in 0..w.nz {
        let c = w.idx(0, 0, k);
        assert!((w.t[c] - ct).abs() < 1e-4, "{} against {ct}", w.t[c]);
        assert!((w.u[c] - cu).abs() < 1e-4, "{} against {cu}", w.u[c]);
    }
    // 10 m/s to the west: the air at the east edge comes from beyond the east edge
    let mut w = forced_small(Halves(10.0));
    w.u.iter_mut().for_each(|u| *u = -10.0);
    w.advect(2.0);
    for k in 0..w.nz {
        let c = w.idx(w.nx - 1, 0, k);
        assert!((w.t[c] - (12.0 - 0.0065 * 2.5)).abs() < 1e-4, "{}", w.t[c]);
    }
}

#[test]
fn a_column_on_higher_ground_has_its_lowest_cell_that_much_higher() {
    // column 0 is centred at x = z = -28 m; the flat planet's ground is 0 m or 10 m under it
    let low = forced_small(Flat(0.0));
    let high = forced_small(Flat(10.0));
    let a = low.air([-28.0, 2.5, -28.0]);
    let b = high.air([-28.0, 12.5, -28.0]);
    assert!((a.temperature - b.temperature).abs() < 1e-4, "{} against {}", a.temperature, b.temperature);
    // the pressure is the air's height above y = 0: 10 m more ground is 10 m more altitude, on
    // top of the sea's 2 m (the planet's ground is from sea level)
    let want = 1013.0 * (-(10.0 + 2.0 + 2.5) / 8400.0f32).exp();
    assert!((b.pressure - want).abs() < 0.01, "{} against {want}", b.pressure);
}

#[test]
fn neighbouring_tiles_take_the_planets_air_at_their_shared_edge() {
    let planet = Arc::new(Planet::new(7, [4, 3], Params::default()).unwrap());
    let sky: Arc<dyn PlanetWeather> = Arc::new(Formula { planet: planet.clone() });
    // a tile's grid over its whole 1024 blocks, its corner at its origin less the grid's -512
    let grid = |at: [i32; 2]| {
        let mut w = Weather::new(Climate::default(), 7);
        w.set_forcing(Some(Forcing { sky: sky.clone(), corner: [at[0] * TILE - 512, at[1] * TILE - 512], t0: 0.0, every: 10.0 }));
        w
    };
    let (a, b, far) = (grid([0, 0]), grid([1, 0]), grid([4, 0]));
    let (nx, nz) = (a.nx, a.nz);
    // four tiles round the planet is the same map: the targets repeat
    for c in 0..nx * nz {
        assert_eq!(far.col[c].temperature, a.col[c].temperature);
        assert_eq!(far.col_ground[c], a.col_ground[c]);
    }
    for k in 0..nz {
        let z = |k: usize| -512 + ((k as f32 + 0.5) * 8.0 / BLOCK_M).round() as i32;
        // tile 0's east column is map column 496; tile 1's west column is 528, the next one over
        let east = sky.sky(-512 + 31 * 32 + 16, z(k), 0.0).climate;
        assert_eq!(a.col[k * nx + 31].temperature, east.temperature);
        let west = sky.sky(512 + 16, z(k), 0.0).climate;
        assert_eq!(b.col[k * nx].temperature, west.temperature);
        assert_eq!(b.col_ground[k * nx], west.ground + crate::terrain::SEA as f32 * BLOCK_M);
    }
}

#[test]
fn a_forced_grid_starts_its_dips_as_wet_as_the_planet_keeps_each_column() {
    // the west is soaked (wetness 0.9) and the east dry (0.1): the dips start full and empty
    let w = forced_small(Halves(0.0));
    assert!((w.ground[0] - start_puddles(0.9)).abs() < 1e-6, "{}", w.ground[0]);
    assert_eq!(w.ground[w.nx - 1], 0.0);
}

#[test]
fn a_forced_hour_stays_finite_and_gentle() {
    // the planet's own sky (Formula) over a 4 x 3 planet, a tile's grid at its corner: an hour
    // of weather, in two-minute steps (each cut into 2 s pieces by `step`)
    let planet = Arc::new(Planet::new(7, [4, 3], Params::default()).unwrap());
    let mut w = Weather::with_grid(Climate::default(), 7, [8, 4, 8], [8.0, 5.0, 8.0], [-32.0, -32.0]);
    w.set_forcing(Some(Forcing { sky: Arc::new(Formula { planet }), corner: [-512, -512], t0: 0.0, every: 10.0 }));
    for _ in 0..30 {
        w.step(120.0);
    }
    assert!((w.time - 3600.0).abs() < 1e-3, "{}", w.time);
    let fields: [(&str, &Vec<f32>); 10] =
        [("t", &w.t), ("q", &w.q), ("qc", &w.qc), ("qr", &w.qr), ("u", &w.u), ("v", &w.v), ("w", &w.w), ("rain", &w.rain), ("ground", &w.ground), ("snow", &w.snow)];
    for (name, f) in fields {
        assert!(f.iter().all(|x| x.is_finite()), "{name} is not finite");
    }
    let worst = w.w.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    assert!(worst < 20.0, "vertical wind {worst} m/s");
}

#[test]
fn the_same_start_gives_the_same_weather() {
    let mut a = small(Climate::preset("mist", 0.0).unwrap());
    let mut b = small(Climate::preset("mist", 0.0).unwrap());
    a.step(40.0);
    b.step(40.0);
    assert_eq!(a.t, b.t);
    assert_eq!(a.qc, b.qc);
}

#[test]
fn keyframes_round_trip() {
    let mut w = small(Climate::preset("rain", 0.0).unwrap());
    w.step(60.0);
    let k = w.keyframe();
    let back: Keyframe = crate::wire::decode(&crate::wire::encode(&k)).unwrap();
    let w2 = Weather::from_keyframe(&back).unwrap();
    for (a, b) in w.t.iter().zip(&w2.t) {
        assert!((a - b).abs() < 0.01);
    }
    for (a, b) in w.qc.iter().zip(&w2.qc) {
        assert!((a - b).abs() < 1e-5, "{a} {b}");
    }
    let p = [3.0, 4.0, -5.0];
    assert!((w.air(p).temperature - w2.air(p).temperature).abs() < 0.02);
    // a bad keyframe is refused
    let mut bad = k.clone();
    bad.fields.pop();
    assert!(Weather::from_keyframe(&bad).is_err());
    // snow goes round the wire, one value a column (or none)
    let mut with_snow = k.clone();
    with_snow.snow = vec![1000; with_snow.rain.len()];
    let back: Keyframe = crate::wire::decode(&crate::wire::encode(&with_snow)).unwrap();
    assert_eq!(back, with_snow);
    assert!(Weather::from_keyframe(&back).is_ok());
    let mut short = k.clone();
    short.snow = vec![1000; 3];
    assert!(Weather::from_keyframe(&short).is_err());
    let mut bad = k.clone();
    bad.ground.pop();
    assert!(Weather::from_keyframe(&bad).is_err(), "the ground water must cover every column");
    // the ground water travels too
    let mut wet = w.clone();
    wet.ground.iter_mut().enumerate().for_each(|(i, g)| *g = (i % 7) as f32 / 6.0);
    let back = Weather::from_keyframe(&wet.keyframe()).unwrap();
    for (a, b) in wet.ground.iter().zip(&back.ground) {
        assert!((a - b).abs() < 1e-4);
    }
    // a full-size keyframe is a reasonable message
    let full = Weather::new(Climate::default(), 1).keyframe();
    assert!(crate::wire::encode(&full).len() < 240_000);
}

#[test]
fn rain_fills_the_puddles_and_dry_air_empties_them() {
    // steady rain of 2 mm/h everywhere, held there, under rain's own damp air: full in
    // about four minutes
    let mut w = small(Climate::preset("rain", 0.0).unwrap());
    for _ in 0..120 {
        w.rain.iter_mut().for_each(|r| *r = FILL_RAIN);
        w.puddles(2.0);
    }
    let full = w.ground.iter().sum::<f32>() / w.ground.len() as f32;
    assert!(full > 0.9, "after four minutes of rain: {full}");
    assert!(w.air([0.0, 1.0, 0.0]).puddles > 0.9);
    // then the rain stops, the sky clears, and the clear day dries them within the hour
    let mut dry = small(Climate::preset("clear", 0.0).unwrap());
    dry.ground = w.ground.clone();
    let mut w = dry;
    let mut t = 0.0;
    while w.ground.iter().any(|g| *g > 0.0) && t < 3600.0 {
        w.rain.iter_mut().for_each(|r| *r = 0.0);
        w.puddles(2.0);
        t += 2.0;
    }
    assert!(w.ground.iter().all(|g| *g == 0.0), "still wet after an hour");
    assert!(t > 120.0, "dried too fast: {t} s");
    // and the stepping keeps it in range whatever happens
    w.rain.iter_mut().for_each(|r| *r = f32::NAN);
    w.puddles(2.0);
    assert!(w.ground.iter().all(|g| (0.0..=1.0).contains(g)));
}

#[test]
fn soaked_climates_start_with_puddles() {
    assert_eq!(small(Climate::preset("clear", 0.0).unwrap()).ground[0], 0.0);
    let rain = small(Climate::preset("rain", 0.0).unwrap()).ground[0];
    assert!((0.6..=0.7).contains(&rain), "{rain}");
    assert_eq!(start_puddles(f32::NAN), 0.0);
}

#[test]
fn cold_rain_builds_snow_and_warm_air_melts_it() {
    let mut w = small(Climate::preset("clear", 0.0).unwrap());
    // steady 0.5 mm/h of cold rain (the rate SNOW_RAIN names): half a cover in ten minutes,
    // full (and no more) in twenty
    for _ in 0..300 {
        w.rain.iter_mut().for_each(|r| *r = 0.5);
        w.t.iter_mut().for_each(|t| *t = -3.0);
        w.snowpack(2.0);
    }
    assert!((w.snow[0] - 0.5).abs() < 0.01, "after ten minutes: {}", w.snow[0]);
    for _ in 0..400 {
        w.rain.iter_mut().for_each(|r| *r = 0.5);
        w.t.iter_mut().for_each(|t| *t = -3.0);
        w.snowpack(2.0);
    }
    assert!(w.snow.iter().all(|s| *s == 1.0), "clamped at a full cover");
    // heavy snow is faster
    let mut heavy = small(Climate::preset("clear", 0.0).unwrap());
    heavy.rain.iter_mut().for_each(|r| *r = 8.0);
    heavy.t.iter_mut().for_each(|t| *t = -3.0);
    heavy.snowpack(400.0);
    assert_eq!(heavy.snow[0], 1.0);
    // no rain, or rain in warm air: no snow
    let mut none = small(Climate::preset("clear", 0.0).unwrap());
    none.t.iter_mut().for_each(|t| *t = -3.0);
    none.snowpack(600.0);
    assert!(none.snow.iter().all(|s| *s == 0.0), "no rain, no snow");
    let mut warm = small(Climate::preset("clear", 0.0).unwrap());
    warm.rain.iter_mut().for_each(|r| *r = SNOW_RAIN);
    warm.t.iter_mut().for_each(|t| *t = 3.0);
    warm.snowpack(600.0);
    assert!(warm.snow.iter().all(|s| *s == 0.0), "warm rain is rain");
    // warm air melts a full cover in about fifteen minutes at +5 °C
    let mut melt = small(Climate::preset("clear", 0.0).unwrap());
    melt.snow.iter_mut().for_each(|s| *s = 1.0);
    melt.t.iter_mut().for_each(|t| *t = 5.0);
    for _ in 0..450 {
        melt.snowpack(2.0);
    }
    assert!(melt.snow.iter().all(|s| *s < 0.01), "after fifteen minutes at 5 °C: {}", melt.snow[0]);
    // whatever the air, the cover stays 0-1 and a broken value becomes bare
    w.rain.iter_mut().for_each(|r| *r = 1e6);
    w.t.iter_mut().for_each(|t| *t = -40.0);
    w.snow[1] = f32::NAN;
    w.snowpack(2.0);
    assert!(w.snow.iter().all(|s| (0.0..=1.0).contains(s)));
    assert_eq!(w.snow[1], 0.0);
    w.t.iter_mut().for_each(|t| *t = f32::NAN);
    w.snow[2] = f32::NAN;
    w.snowpack(2.0);
    assert_eq!(w.snow[2], 0.0);
}

#[test]
fn snow_is_the_same_in_two_identical_weathers() {
    let mut a = small(Climate::preset("snow", 0.0).unwrap());
    let mut b = a.clone();
    a.step(300.0);
    b.step(300.0);
    assert_eq!(a.snow, b.snow);
    assert_eq!(a.keyframe(), b.keyframe());
}

#[test]
fn snow_goes_round_the_keyframe_and_the_air() {
    let mut w = small(Climate::preset("clear", 0.0).unwrap());
    for (i, s) in w.snow.iter_mut().enumerate() {
        *s = (i % 5) as f32 / 4.0;
    }
    let k = w.keyframe();
    assert_eq!(k.snow.len(), w.snow.len());
    assert_eq!(k.snow[1], 250);
    let back = Weather::from_keyframe(&k).unwrap();
    for (a, b) in w.snow.iter().zip(&back.snow) {
        assert!((a - b).abs() <= 0.0005 + 1e-6, "{a} {b}");
    }
    // no snow in the keyframe: the field starts bare
    let mut bare = k.clone();
    bare.snow.clear();
    assert!(Weather::from_keyframe(&bare).unwrap().snow.iter().all(|s| *s == 0.0));
    // the air reports the cover of its column
    w.snow.iter_mut().for_each(|s| *s = 0.5);
    assert_eq!(w.air([0.0, 1.0, 0.0]).snow, 0.5);
}

#[test]
fn frozen_puddles_barely_dry() {
    assert!(drying(-5.0, 0.3, 5.0) < drying(5.0, 0.9, 0.0));
    assert!(drying(25.0, 0.3, 8.0) > drying(10.0, 0.3, 0.0), "warm, dry wind dries faster");
    assert!(drying(15.0, 1.0, 0.0) < drying(15.0, 0.5, 0.0), "saturated air dries slowly");
}

#[test]
fn climate_from_settings_and_sanity() {
    let c = Climate::from_settings(Some(&serde_json::json!("fog")), 2.0);
    assert_eq!(c, Climate::preset("fog", 2.0).unwrap());
    let c = Climate::from_settings(Some(&serde_json::json!({"wind_speed": 8.0, "humidity": 5.0})), 0.0);
    assert_eq!(c.wind_speed, 8.0);
    assert_eq!(c.humidity, 1.3, "clamped");
    assert_eq!(Climate::from_settings(None, 1.0).ground, 1.0);
    let wild = Climate { temperature: f32::NAN, wind_from: -90.0, ..Default::default() }.sane();
    assert_eq!(wild.temperature, 15.0);
    assert_eq!(wild.wind_from, 270.0);
}

#[test]
fn presets() {
    for n in ["clear", "haze", "mist", "fog", "luminous", "rain", "storm", "windy", "snow"] {
        assert!(Climate::preset(n, 0.0).is_some(), "{n}");
    }
    assert!(Climate::preset("hail", 0.0).is_none());
}
