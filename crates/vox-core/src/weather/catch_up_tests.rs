//! `Weather::catch_up`: a planet tile that was closed gets the snow and puddles its planet's
//! weather would have left. The sky is a fake (one sky everywhere, counting its calls).

use super::*;
use crate::planet::{PlanetWeather, Sky};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// One sky everywhere: `temperature` °C, `rain` mm/h, and that rain as snow when `snow`.
struct Fixed {
    temperature: f32,
    rain: f32,
    snow: bool,
    calls: AtomicUsize,
}

impl Fixed {
    fn new(temperature: f32, rain: f32, snow: bool) -> Arc<Fixed> {
        Arc::new(Fixed { temperature, rain, snow, calls: AtomicUsize::new(0) })
    }
}

impl PlanetWeather for Fixed {
    fn sky(&self, _x: i32, _z: i32, _t: f64) -> Sky {
        self.calls.fetch_add(1, Ordering::Relaxed);
        let climate = Climate { temperature: self.temperature, ..Default::default() };
        Sky { climate, cloud: 0.0, rain: self.rain, snow: self.snow, storm: 0.0, blizzard: 0.0, lightning: 0.0, sun: 0.0 }
    }
}

/// A small forced weather (4 × 4 columns) under `sky`, dry at the start.
fn forced(sky: Arc<dyn PlanetWeather>) -> Weather {
    let mut w = Weather::with_grid(Climate::default(), 7, [4, 4, 4], [8.0, 5.0, 8.0], [-16.0, -16.0]);
    w.set_forcing(Some(Forcing { sky, corner: [-512, -512], t0: 0.0, every: 10.0 }));
    w.snow.iter_mut().for_each(|s| *s = 0.0);
    w
}

#[test]
fn six_hours_of_snow_at_minus_five_cover_every_column() {
    let sky = Fixed::new(-5.0, 1.0, true);
    let mut w = forced(sky.clone());
    w.catch_up(0.0, 6.0 * 3600.0);
    assert!(w.snow.iter().all(|&s| s > 0.0), "{:?}", w.snow);
    assert!(w.snow.iter().all(|&s| s <= 1.0));
    assert!(w.ground.iter().all(|&g| g > 0.0), "rain should fill the dips too: {:?}", w.ground);
}

#[test]
fn two_days_of_thaw_clear_the_snow_and_dry_the_ground() {
    let mut w = forced(Fixed::new(-5.0, 1.0, true));
    w.catch_up(0.0, 6.0 * 3600.0);
    // the same columns, now at +10 °C with no rain: the sky is swapped in the forcing
    if let Some(f) = w.forcing.as_mut() {
        f.sky = Fixed::new(10.0, 0.0, false);
    }
    w.catch_up(6.0 * 3600.0, 6.0 * 3600.0 + 2.0 * 86_400.0);
    assert!(w.snow.iter().all(|&s| s == 0.0), "{:?}", w.snow);
    assert!(w.ground.iter().all(|&g| g == 0.0), "{:?}", w.ground);
}

#[test]
fn a_year_costs_no_more_sky_than_a_week() {
    // `forced` samples each column once at setup: the counts start after that
    let week = Fixed::new(-5.0, 1.0, true);
    let mut a = forced(week.clone());
    week.calls.store(0, Ordering::Relaxed);
    a.catch_up(0.0, 7.0 * 86_400.0);
    let year = Fixed::new(-5.0, 1.0, true);
    let mut b = forced(year.clone());
    year.calls.store(0, Ordering::Relaxed);
    b.catch_up(0.0, 365.0 * 86_400.0);
    let (w, y) = (week.calls.load(Ordering::Relaxed), year.calls.load(Ordering::Relaxed));
    // 16 coarse samples, one sky each, 10-minute steps over a week: 1008 steps
    assert_eq!(w, 16 * 1008);
    assert_eq!(y, w, "a year's catch-up must look back a week at most");
}

#[test]
fn a_full_grid_reads_the_sky_on_the_coarse_grid_only() {
    // 16 × 16 columns: 16 reads a step, not one per column (256 a step)
    let sky = Fixed::new(-5.0, 1.0, true);
    let mut w = Weather::with_grid(Climate::default(), 7, [16, 4, 16], [8.0, 5.0, 8.0], [-64.0, -64.0]);
    w.set_forcing(Some(Forcing { sky: sky.clone(), corner: [-512, -512], t0: 0.0, every: 10.0 }));
    w.snow.iter_mut().for_each(|s| *s = 0.0);
    sky.calls.store(0, Ordering::Relaxed);
    w.catch_up(0.0, 7.0 * 86_400.0);
    assert_eq!(sky.calls.load(Ordering::Relaxed), 16 * 1008);
    assert!(w.snow.iter().all(|&s| s > 0.0), "every column is in the snowing block: {:?}", w.snow);
}

#[test]
fn without_forcing_nothing_changes() {
    let mut w = Weather::with_grid(Climate::default(), 7, [4, 4, 4], [8.0, 5.0, 8.0], [-16.0, -16.0]);
    w.snow.iter_mut().for_each(|s| *s = 0.5);
    w.ground.iter_mut().for_each(|g| *g = 0.25);
    let before = (w.snow.clone(), w.ground.clone());
    w.catch_up(0.0, 86_400.0);
    assert_eq!((w.snow, w.ground), before);
}

#[test]
fn a_time_not_after_the_start_changes_nothing() {
    let mut w = forced(Fixed::new(-5.0, 1.0, true));
    w.catch_up(100.0, 100.0);
    w.catch_up(100.0, 50.0);
    assert!(w.snow.iter().all(|&s| s == 0.0));
}
