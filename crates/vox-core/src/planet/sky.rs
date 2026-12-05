//! The planet's large-scale weather as a pure function (ADR 0008 decisions 8 and 11,
//! `docs/design/planet.md`, "Planet weather" and "The clock"): what the air is like at map column
//! `(x, z)` at planet time `t`, from the planet's base climate, the season, the time of day and a
//! lattice of moving highs and lows. Nothing is stored and nothing is stepped, so the server, the
//! client and the orbit view agree, and a tile that wakes can ask about any moment it missed.
//!
//! The clock. [`planet_time`] is seconds since the planet's epoch; a day is `day_s` seconds and a
//! year `year_days` days ([`Params`]). Time zero is the spring equinox in the north. The local
//! solar hour grows eastwards, a whole day round the map.
//!
//! Determinism. As the rest of `planet`: the same inputs give the same bits on every machine and
//! in wasm. Integers, or floats using only `+ - * /`, `sqrt`, `floor`, `abs`, `min`, `max` and
//! comparisons (all exact in IEEE 754). No `sin`, `cos`, `exp`, `powf` or `ln`: the sine is a
//! rational approximation ([`wave`]), the arc tangent a polynomial ([`atan2_deg`]). Time is an
//! argument, never read from the system, and nothing iterates a `HashMap`.
//!
//! The trait. [`PlanetWeather`] is what the rest of the game asks. [`Formula`] answers it from
//! the function above; a global simulation stepped by `vox-host` can answer it later (decision 11)
//! without changing the callers.

use std::sync::Arc;

use super::{Params, Planet};
use crate::terrain::{SEA, mix};
use crate::weather::Climate;

/// The large-scale air at one map column and moment (see [`PlanetWeather`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sky {
    /// What the local weather simulation is pulled towards. Callers put it through
    /// `Climate::sane` before use (its temperature and pressure can be outside sane's range, and
    /// its ground is a planet's, which can be past sane's ±100 m: `weather.rs` keeps that).
    pub climate: Climate,
    /// How much of the sky is cloud, 0..=1.
    pub cloud: f32,
    /// Rain (or snow's water) falling, mm an hour.
    pub rain: f32,
    /// Whether what falls is snow.
    pub snow: bool,
    /// How strong a storm is overhead, 0..=1 (warm air only).
    pub storm: f32,
    /// How strong a blizzard is overhead, 0..=1 (cold, windy air only).
    pub blizzard: f32,
    /// Lightning strikes per square kilometre a minute.
    pub lightning: f32,
    /// The sine of the sun's elevation: 1 overhead, 0 on the horizon, negative at night.
    pub sun: f32,
}

/// The planet's weather as a function of place and time. A global simulation can implement it
/// later; [`Formula`] does today. `t` is planet seconds (see [`planet_time`]).
pub trait PlanetWeather: Send + Sync {
    /// The large-scale air at map column `(x, z)` at time `t`.
    fn sky(&self, x: i32, z: i32, t: f64) -> Sky;
}

/// Seconds since the planet's epoch, for `unix_s` seconds since 1970. Negative before it.
pub fn planet_time(params: &Params, unix_s: f64) -> f64 {
    unix_s - params.epoch as f64
}

/// Triangle wave of period 1: 0 at whole numbers, 1 at halves, straight lines between.
pub fn tri(x: f32) -> f32 {
    let f = x - x.floor();
    1.0 - (2.0 * f - 1.0).abs()
}

/// A sine of one cycle in `phase` (1 is a whole turn): 0 at 0, 1 at a quarter, 0 at a half, -1 at
/// three quarters. Bhaskara's rational approximation, off by less than 0.002.
pub fn wave(phase: f32) -> f32 {
    let f = phase - phase.floor();
    let (x, sign) = if f < 0.5 { (2.0 * f, 1.0) } else { (2.0 * f - 1.0, -1.0) };
    let y = x * (1.0 - x);
    sign * 16.0 * y / (5.0 - 4.0 * y)
}

/// A cosine of one cycle in `phase`, the same approximation shifted a quarter turn.
fn wave_cos(phase: f32) -> f32 {
    wave(phase + 0.25)
}

/// The arc tangent of `x` in -1..=1, in radians. Error under 0.0016.
fn atan_unit(x: f32) -> f32 {
    let a = x.abs();
    core::f32::consts::FRAC_PI_4 * x - x * (a - 1.0) * (0.2447 + 0.0663 * a)
}

/// The angle of the vector `(x, y)` from the x axis, anticlockwise, in degrees -180..=180; 0 for
/// the zero vector. A polynomial, off by less than 0.1 degree.
pub fn atan2_deg(y: f32, x: f32) -> f32 {
    let (ax, ay) = (x.abs(), y.abs());
    if ax == 0.0 && ay == 0.0 {
        return 0.0;
    }
    let r = if ax >= ay {
        atan_unit(ay / ax)
    } else {
        core::f32::consts::FRAC_PI_2 - atan_unit(ax / ay)
    };
    let r = if x < 0.0 { core::f32::consts::PI - r } else { r };
    let deg = r * (180.0 / core::f32::consts::PI);
    if y < 0.0 { -deg } else { deg }
}

/// The year's phase at planet time `t`: 0..1, 0 the northern spring equinox, a quarter the
/// northern summer.
fn year_phase(params: &Params, t: f64) -> f32 {
    let year_s = f64::from(params.year_days) * f64::from(params.day_s);
    (t / year_s).rem_euclid(1.0) as f32
}

/// The sun's declination in degrees at planet time `t`: the axis's tilt times the year's wave.
pub fn declination_deg(params: &Params, t: f64) -> f32 {
    f32::from(params.tilt_deg) * wave(year_phase(params, t))
}

/// The sine of the sun's elevation at latitude `lat_deg` and local solar hour `local_hour`
/// (0..24, noon 12) at planet time `t`: `sin(lat) sin(dec) + cos(lat) cos(dec) cos(h)`, with `h`
/// the hour angle.
pub fn sun_height(params: &Params, lat_deg: f32, local_hour: f32, t: f64) -> f32 {
    let dec = declination_deg(params, t) / 360.0;
    let lat = lat_deg / 360.0;
    // cos of the hour angle: 1 at noon
    let hour = wave_cos((local_hour - 12.0) / 24.0);
    wave(lat) * wave(dec) + wave_cos(lat) * wave_cos(dec) * hour
}

/// Blends `value` between the four cell centres round `(u, v)`, as the ground layer does (a
/// smoothstep in whole numbers): columns wrap east to west, rows clamp at the ends.
fn blend(p: &Planet, value: impl Fn(usize) -> i64, u: i64, v: i64) -> i64 {
    let c = i64::from(p.cell);
    let (gx, gy) = (p.grid[0] as i64, p.grid[1] as i64);
    let (px, py) = (u - c / 2, v - c / 2);
    let (x0, y0) = (px.div_euclid(c), py.div_euclid(c));
    let ease = |t: i64| t * t * (3 * 1024 - 2 * t) / (1024 * 1024);
    let (fx, fy) = (ease(px.rem_euclid(c) * 1024 / c), ease(py.rem_euclid(c) * 1024 / c));
    let at = |i: i64, j: i64| {
        let cx = i.rem_euclid(gx) as usize;
        let cy = j.clamp(0, gy - 1) as usize;
        value(cy * p.grid[0] + cx)
    };
    let lerp = |a: i64, b: i64, w: i64| a + (b - a) * w / 1024;
    let top = lerp(at(x0, y0), at(x0 + 1, y0), fx);
    let bottom = lerp(at(x0, y0 + 1), at(x0 + 1, y0 + 1), fx);
    lerp(top, bottom, fy)
}

/// Prevailing wind speeds, m/s, towards the east (negative: towards the west): trade winds in
/// the tropics, stronger westerlies in the middle latitudes, weaker polar easterlies.
const TROPIC_WIND: f32 = -8.0;
const MID_WIND: f32 = 12.0;
const POLAR_WIND: f32 = -6.0;
/// The band edges (30 and 60 degrees) are eased over this many degrees either side, so the wind
/// does not jump along a line.
const BAND_EASE_DEG: f32 = 4.0;

/// The prevailing wind at a latitude in millidegrees, m/s towards the east.
fn band_wind(lat_mdeg: i32) -> f32 {
    let lat = lat_mdeg.abs() as f32 / 1000.0;
    let ramp = |edge: f32| ((lat - (edge - BAND_EASE_DEG)) / (2.0 * BAND_EASE_DEG)).clamp(0.0, 1.0);
    TROPIC_WIND + (MID_WIND - TROPIC_WIND) * ramp(30.0) + (POLAR_WIND - MID_WIND) * ramp(60.0)
}

/// A system's reach as a share of a lattice cell.
const REACH: f32 = 0.8;
/// A system's pressure at its centre, hPa.
const PEAK_HPA: f32 = 25.0;
/// Metres a second of geostrophic wind for each hPa across one lattice cell: a strong low's
/// steepest slope (about 48 hPa a cell) blows about 20 m/s.
const GEO_PER_HPA: f32 = 0.4;
/// Most the pressure pattern adds to the wind, m/s.
const GEO_MAX: f32 = 25.0;
/// The wind the weather simulation takes at most (`Climate::sane`).
const WIND_MAX: f32 = 30.0;
/// Temperature falls this much per block of height (6.5 C a kilometre; a block is 0.25 m).
const LAPSE_PER_BLOCK: f32 = 0.001_625;
/// Blocks upwind that the rise of the ground is read over.
const UPLIFT_RUN: f32 = 64.0;

const SALT_SYSTEM: u64 = 0x5359_535f_4c41_5454;
const SALT_STORM: u64 = 0x5354_4f52_4d5f_4944;

/// What the systems add at one point: pressure, and how strongly lows and storms are there.
#[derive(Clone, Copy, Default)]
struct Anomaly {
    /// hPa; negative under lows.
    p: f32,
    /// 0..=1: the strongest low's local strength, with its life's rise and fall.
    low: f32,
    /// 0..=1: the same for storm systems.
    storm: f32,
}

/// The planet's weather from a formula: the base climate of its map cells, shifted by season and
/// time of day, with moving highs and lows (see the module doc). A planet shared by `Arc`, so a
/// server and its worlds hold one.
#[derive(Clone)]
pub struct Formula {
    pub planet: Arc<Planet>,
}

impl Formula {
    /// What the systems add at lattice position `(qu, qv)` (in cells, `qu` in `0..systems`
    /// round the map, `qv` from the north edge) at time `t`.
    ///
    /// The lattice has a cell of `W / systems` blocks both ways and a slot of half a system's life
    /// in time. Each `(i, j, slot)` holds one system: a centre in its cell, a sign (low 60%,
    /// high 40%), a strength 0.4 to 1, and for lows a chance of being a storm. A system is carried
    /// along its row by that row's prevailing wind from the start of its slot, and lives two
    /// slots, rising and falling as a triangle, so each slot's systems fade in as the last
    /// slot's fade out. A system moves along its row only, so to find those that reach a point
    /// the point is taken back along each neighbouring row's wind to where they began: only the
    /// 3 cells either side of that place, in 3 rows, in the 2 slots alive, can reach it.
    fn anomaly(&self, qu: f64, qv: f64, t: f64) -> Anomaly {
        // a bad time reads as the epoch, as in `sky`
        let t = if t.is_finite() { t } else { 0.0 };
        let planet = &*self.planet;
        let params = &planet.params;
        let n = i64::from(params.systems);
        let cell = planet.width() as f64 / n as f64;
        let life = f64::from(params.system_days) * f64::from(params.day_s);
        let step = life / 2.0;
        let slot = (t / step).floor() as i64;
        let row = qv.floor() as i64;
        // each row's prevailing wind, in blocks a second, does not depend on the slot: worked out
        // once here, not once per slot
        let rows: [(i64, f64); 3] = std::array::from_fn(|r| {
            let j = row - 1 + r as i64;
            let z = (((j as f64 + 0.5) * cell) as i64 - 512).clamp(-(1 << 30), 1 << 30) as i32;
            (j, f64::from(band_wind(planet.latitude_mdeg(z))) * 4.0)
        });
        let mut out = Anomaly::default();
        for m in slot - 1..=slot {
            let age = t - m as f64 * step;
            let phase = (age / life) as f32;
            let rise = tri(phase);
            // smoothed, so the pressure's change in time has no kinks
            let env = rise * rise * (3.0 - 2.0 * rise);
            if env <= 0.0 {
                continue;
            }
            for &(j, blocks_per_s) in &rows {
                let shifted = qu - blocks_per_s * age / cell;
                let first = shifted.floor() as i64;
                for i in first - 1..=first + 1 {
                    let h = system_hash(planet.seed, i.rem_euclid(n), j, m);
                    let centre_u = i as f64 + f64::from((h & 0xffff) as u16) / 65536.0;
                    let centre_v = j as f64 + f64::from(((h >> 16) & 0xffff) as u16) / 65536.0;
                    let (du, dv) = ((shifted - centre_u) as f32, (qv - centre_v) as f32);
                    let k = 1.0 - (du * du + dv * dv) / (REACH * REACH);
                    if k <= 0.0 {
                        continue;
                    }
                    let low = ((h >> 32) & 0xffff) * 100 / 65536 < 60;
                    let strength = 0.4 + 0.6 * ((h >> 48) & 0xffff) as f32 / 65535.0;
                    let local = strength * env * k * k;
                    if low {
                        out.p -= PEAK_HPA * local;
                        out.low += local;
                        let s = mix(h ^ SALT_STORM);
                        if (s & 0xffff) * 1000 / 65536 < u64::from(params.storm_permille) {
                            out.storm += local;
                        }
                    } else {
                        out.p += PEAK_HPA * local;
                    }
                }
            }
        }
        out.low = out.low.min(1.0);
        out.storm = out.storm.min(1.0);
        out
    }
}

/// The hash that decides lattice system `(i, j)` of slot `m`.
fn system_hash(seed: u64, i: i64, j: i64, m: i64) -> u64 {
    let h = mix(seed ^ SALT_SYSTEM);
    let h = mix(h ^ (i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    let h = mix(h ^ (j as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f));
    mix(h ^ (m as u64).wrapping_mul(0x1656_67b1_9e37_79f9))
}

impl PlanetWeather for Formula {
    fn sky(&self, x: i32, z: i32, t: f64) -> Sky {
        // a bad time (a NaN from a clock) reads as the epoch: a NaN would spread into every field
        let t = if t.is_finite() { t } else { 0.0 };
        let planet = &*self.planet;
        let params = &planet.params;
        let (u, v) = (planet.u_of(x), planet.v_of(z));
        let width = planet.width() as f64;

        // the sun
        let lat = planet.latitude_mdeg(z);
        let lat_deg = lat as f32 / 1000.0;
        let day_s = f64::from(params.day_s);
        let hour = (t / day_s * 24.0 + u as f64 / width * 24.0).rem_euclid(24.0) as f32;
        let sun = sun_height(params, lat_deg, hour, t);

        // the ground, and the base climate blended from the cells round it
        let ground = planet.column(x, z);
        let moist = blend(planet, |c| i64::from(planet.moist[c]), u, v) as f32 / 1000.0;
        // The cells' temperature already has the lapse of their own height in it, so only the
        // difference between this column and the blended cell height is taken off.
        let above = |h: i32| i64::from((h - SEA).max(0));
        let cell_above = blend(planet, |c| above(planet.height[c]), u, v);
        let lapse = (above(ground.height) - cell_above) as f32 * LAPSE_PER_BLOCK;
        let base = blend(planet, |c| i64::from(planet.temp[c]), u, v) as f32 / 10.0;
        // summer in the north is winter in the south: the latitude carries the sign
        let season = 12.0 * (lat_deg / 90.0) * wave(year_phase(params, t));
        let diurnal = 4.0 * sun.max(-0.3);
        let temperature = base + season + diurnal - lapse;

        // the systems, and the wind they turn
        let cell = width / f64::from(params.systems);
        let (qu, qv) = (u as f64 / cell, v as f64 / cell);
        let here = self.anomaly(qu, qv, t);
        let d = (REACH / 4.0) as f64;
        let de = (self.anomaly(qu + d, qv, t).p - self.anomaly(qu - d, qv, t).p) / (2.0 * d as f32);
        let dn = -(self.anomaly(qu, qv + d, t).p - self.anomaly(qu, qv - d, t).p) / (2.0 * d as f32);
        // anticlockwise round lows in the north, clockwise in the south, none on the equator
        let coriolis = (lat_deg / 15.0).clamp(-1.0, 1.0);
        let (mut ge, mut gn) = (-dn * coriolis * GEO_PER_HPA, de * coriolis * GEO_PER_HPA);
        let geo = (ge * ge + gn * gn).sqrt();
        if geo > GEO_MAX {
            let s = GEO_MAX / geo;
            ge *= s;
            gn *= s;
        }
        let (mut we, mut wn) = (band_wind(lat) + ge, gn);
        let mut speed = (we * we + wn * wn).sqrt();
        if speed > WIND_MAX {
            let s = WIND_MAX / speed;
            we *= s;
            wn *= s;
            speed = WIND_MAX;
        }
        // where the wind comes from, as a bearing: the opposite of where it blows to
        let wind_from = atan2_deg(-we, -wn).rem_euclid(360.0);

        // cloud: more over wet ground and under lows, and where the ground rises into the wind
        let uplift = if speed > 0.01 {
            let (fe, fn_) = (-we / speed, -wn / speed);
            let up_x = x.saturating_add((fe * UPLIFT_RUN + 0.5).floor() as i32);
            let up_z = z.saturating_sub((fn_ * UPLIFT_RUN + 0.5).floor() as i32);
            let rise = (ground.height - planet.column(up_x, up_z).height).max(0) as f32;
            rise / UPLIFT_RUN * 0.5
        } else {
            0.0
        };
        let cloud = (0.25 + moist * 0.4 - here.p / 40.0 + uplift).clamp(0.0, 1.0);
        let wet = ((cloud - 0.6) / 0.4).clamp(0.0, 1.0);

        let storm = if temperature > 12.0 { here.storm } else { 0.0 };
        let blizzard = if temperature < 0.0 && speed > 10.0 { here.low } else { 0.0 };
        let rain = (8.0 + 17.0 * storm) * wet * moist;
        let humidity = 0.4 + 0.6 * moist;

        Sky {
            climate: Climate {
                temperature,
                humidity: humidity + (1.05 - humidity) * cloud,
                wind_speed: speed,
                wind_from,
                gusts: 0.3 + 0.6 * storm,
                heating: 2.0 * sun.max(0.0),
                wetness: moist,
                pressure: 1013.0 + here.p,
                ground: (ground.height - SEA) as f32 / 4.0,
            },
            cloud,
            rain,
            snow: temperature < 0.5,
            storm,
            blizzard,
            // a full storm strikes about 2 per km² a minute: a 256 m tile (0.0655 km²) about every 8 minutes
            lightning: storm * storm * 2.0,
            sun,
        }
    }
}

/// A hash of the sky over a 16 × 16 grid of `planet`'s columns at three times (0, one day,
/// fifteen days), folding every field's bits: the fifth value of [`super::golden`].
pub(super) fn golden_hash(planet: Planet) -> u64 {
    let day = f64::from(planet.params.day_s);
    let (w, span) = (planet.width(), planet.height());
    let formula = Formula { planet: Arc::new(planet) };
    let mut hash = 0u64;
    for t in [0.0, day, 15.0 * day] {
        for b in 0..16i64 {
            for a in 0..16i64 {
                let x = ((2 * a + 1) * w / 32 - 512) as i32;
                let z = ((2 * b + 1) * span / 32 - 512) as i32;
                let s = formula.sky(x, z, t);
                let c = &s.climate;
                for f in [
                    c.temperature,
                    c.humidity,
                    c.wind_speed,
                    c.wind_from,
                    c.gusts,
                    c.heating,
                    c.wetness,
                    c.pressure,
                    c.ground,
                    s.cloud,
                    s.rain,
                    s.storm,
                    s.blizzard,
                    s.lightning,
                    s.sun,
                ] {
                    hash = mix(hash.rotate_left(7) ^ u64::from(f.to_bits()));
                }
                hash = mix(hash.rotate_left(7) ^ u64::from(s.snow));
            }
        }
    }
    hash
}

/// What [`golden_hash`] gives for seed 7, 64 × 32 tiles, the default numbers. Changing the
/// weather means changing this with it (and raising [`super::VERSION`] if the planet's own
/// output moves).
#[cfg(test)]
pub(super) const GOLDEN: u64 = 0x4a35_dcc9_f354_632e;

#[cfg(test)]
mod tests {
    use super::*;

    fn formula(size: [i32; 2]) -> Formula {
        Formula { planet: Arc::new(Planet::new(7, size, Params::default()).unwrap()) }
    }

    #[test]
    fn wave_follows_a_sine() {
        let mut worst = 0.0f32;
        for k in -400..=400 {
            let p = k as f32 / 100.0;
            let want = (p as f64 * std::f64::consts::TAU).sin() as f32;
            worst = worst.max((wave(p) - want).abs());
        }
        assert!(worst < 0.01, "worst error {worst}");
        assert_eq!(wave(0.0), 0.0);
        assert_eq!(wave(0.25), 1.0);
        assert_eq!(wave(0.75), -1.0);
    }

    #[test]
    fn tri_is_a_triangle() {
        assert_eq!(tri(0.0), 0.0);
        assert_eq!(tri(0.25), 0.5);
        assert_eq!(tri(0.5), 1.0);
        assert_eq!(tri(0.75), 0.5);
        assert_eq!(tri(1.0), 0.0);
        assert_eq!(tri(-0.5), 1.0);
    }

    #[test]
    fn atan2_is_close() {
        let mut worst = 0.0f32;
        for k in 0..720 {
            let a = (k as f32 * 0.5).to_radians();
            let (y, x) = (a.sin() * 3.0, a.cos() * 3.0);
            let mut diff = (atan2_deg(y, x) - y.atan2(x).to_degrees()).abs();
            if diff > 180.0 {
                diff = 360.0 - diff;
            }
            worst = worst.max(diff);
        }
        assert!(worst < 0.1, "worst error {worst} degrees");
        assert_eq!(atan2_deg(0.0, 0.0), 0.0);
    }

    #[test]
    fn the_sun_rises_and_sets() {
        let p = Params::default();
        // equinox, equator: overhead at noon, 0 at six, below the horizon at midnight
        assert!((sun_height(&p, 0.0, 12.0, 0.0) - 1.0).abs() < 0.01);
        assert!(sun_height(&p, 0.0, 6.0, 0.0).abs() < 0.01);
        assert!(sun_height(&p, 0.0, 0.0, 0.0) < -0.99);
        // northern midsummer at 45 degrees: the sun's elevation is 90 - 45 + 23 = 68 degrees
        let summer = f64::from(p.year_days) * f64::from(p.day_s) / 4.0;
        let h = sun_height(&p, 45.0, 12.0, summer);
        let want = (68.0f64).to_radians().sin() as f32;
        assert!((h - want).abs() < 0.01, "{h} vs {want}");
        // the declination follows the year
        assert!((declination_deg(&p, summer) - 23.0).abs() < 0.1);
        assert!((declination_deg(&p, 3.0 * summer) + 23.0).abs() < 0.1);
    }

    #[test]
    fn planet_time_counts_from_the_epoch() {
        let p = Params::default();
        assert_eq!(planet_time(&p, p.epoch as f64), 0.0);
        assert_eq!(planet_time(&p, p.epoch as f64 + 90.5), 90.5);
    }

    #[test]
    fn the_map_wraps_exactly() {
        let f = formula([64, 32]);
        let w = f.planet.width() as i32;
        for (k, z) in [-500, 3000, 9000, 14_000, 20_000].into_iter().enumerate() {
            for t in [0.0, 5000.0, 123_456.0] {
                let x = k as i32 * 7919 - 400;
                assert_eq!(f.sky(x, z, t), f.sky(x + w, z, t), "x {x} z {z} t {t}");
                assert_eq!(f.sky(x, z, t), f.sky(x - w, z, t), "x {x} z {z} t {t}");
            }
        }
    }

    #[test]
    fn pressure_is_continuous_in_time() {
        let f = formula([200, 200]);
        let mut worst = 0.0f32;
        for k in 0..100i32 {
            let x = k * 40_009 % 204_800 - 512;
            let z = (k * 7919 % 150) * 1000 + 20_000;
            let t = f64::from(k) * 913.7;
            let (a, b) = (f.sky(x, z, t), f.sky(x, z, t + 1.0));
            let d = (a.climate.pressure - b.climate.pressure).abs();
            worst = worst.max(d);
            assert!(d < 0.1, "point {k}: {d} hPa in a second");
        }
        println!("worst pressure change in a second: {worst} hPa");
    }

    #[test]
    fn seasons_are_opposite_in_the_two_hemispheres() {
        let f = formula([64, 32]);
        let p = &f.planet;
        let day = f64::from(p.params.day_s);
        // whole days apart, so the local hour is the same: northern summer and winter
        let (summer, winter) = (7.0 * day, 22.0 * day);
        let z_at = |lat: i32| (-512..p.height() as i32 - 512).step_by(64).find(|&z| p.latitude_mdeg(z) <= lat * 1000).unwrap();
        let north = z_at(45);
        let south = z_at(-45);
        for x in [0, 20_000, 40_000] {
            let n = |t| f.sky(x, north, t).climate.temperature;
            let s = |t| f.sky(x, south, t).climate.temperature;
            assert!(n(summer) > n(winter) + 4.0, "north {} vs {}", n(summer), n(winter));
            assert!(s(winter) > s(summer) + 4.0, "south {} vs {}", s(summer), s(winter));
        }
    }

    #[test]
    fn storms_and_blizzards_come_in_a_year() {
        let f = formula([200, 200]);
        let p = &f.planet;
        let year = f64::from(p.params.year_days) * f64::from(p.params.day_s);
        let (mut storms, mut blizzards, mut samples) = (0, 0, 0);
        let (mut cold, mut warm) = (f32::MAX, f32::MIN);
        let mut peak = 0.0f32;
        for k in 0..60 {
            let t = year * f64::from(k) / 60.0;
            for b in 0..16 {
                for a in 0..16 {
                    let x = a * 12_800 - 512;
                    let z = b * 12_800 - 512;
                    let s = f.sky(x, z, t);
                    samples += 1;
                    storms += i32::from(s.storm > 0.3);
                    blizzards += i32::from(s.blizzard > 0.3);
                    cold = cold.min(s.climate.temperature);
                    warm = warm.max(s.climate.temperature);
                    peak = peak.max(s.climate.wind_speed);
                    assert!(s.climate.temperature.is_finite() && s.climate.pressure > 900.0);
                    assert!(s.climate.wind_speed <= WIND_MAX + 0.001);
                    assert!((0.0..=1.0).contains(&s.cloud));
                }
            }
        }
        println!("{samples} samples: {storms} stormy, {blizzards} blizzards, {cold:.1} to {warm:.1} C, wind up to {peak:.1} m/s");
        assert!(storms > 0, "no storm in a year");
        assert!(blizzards > 0, "no blizzard in a year");
    }

    /// Across a tile edge the sky is one field: the two columns either side of an edge differ by
    /// no more than a small step of weather. Seeds 7, 11 and 23 on a 4 × 3 planet, four edges
    /// (the wrap included), 64 rows and 64 moments spread over a year. The edge is between map
    /// columns `edge - 1` and `edge` (`u_of` puts a tile's first column at `x = 512 + 1024 i`).
    /// Each bound is twice the worst step seen on the first run, rounded up (see the `measure_edge`
    /// lines); a seam that jumps fails here.
    #[test]
    fn sky_is_continuous_across_a_tile_edge() {
        const NAMES: [&str; 6] = ["temperature", "wind_speed", "humidity", "pressure", "cloud", "rain"];
        // first run: temperature 0.109, wind_speed 0.183, humidity 0.0552, pressure 0.139,
        // cloud 0.0859, rain 0.953 (twice each, rounded up to two figures)
        const BOUND: [f32; 6] = [0.22, 0.37, 0.12, 0.28, 0.18, 2.0];
        let fields = |s: &Sky| {
            [s.climate.temperature, s.climate.wind_speed, s.climate.humidity, s.climate.pressure, s.cloud, s.rain]
        };
        let mut worst = [0.0f32; 6];
        for seed in [7u64, 11, 23] {
            let planet = Arc::new(Planet::new(seed, [4, 3], Params::default()).unwrap());
            let year = f64::from(planet.params.year_days) * f64::from(planet.params.day_s);
            let f = Formula { planet: planet.clone() };
            let span = planet.height();
            for i in 0..4i32 {
                let edge = 512 + 1024 * i;
                for k in 0..64i64 {
                    let z = (-512 + k * span / 64) as i32;
                    for m in 0..64 {
                        let t = year * (f64::from(m) + 0.5) / 64.0;
                        let (a, b) = (fields(&f.sky(edge - 1, z, t)), fields(&f.sky(edge, z, t)));
                        for n in 0..6 {
                            let d = (a[n] - b[n]).abs();
                            assert!(d.is_finite(), "seed {seed} edge {edge} z {z} t {t}: {} is not finite", NAMES[n]);
                            worst[n] = worst[n].max(d);
                        }
                    }
                }
            }
        }
        for n in 0..6 {
            println!("measure_edge: sky seam {} = {}", NAMES[n], worst[n]);
            assert!(worst[n] < BOUND[n], "{}: a step of {} across an edge", NAMES[n], worst[n]);
        }
    }

    #[test]
    fn sky_is_pinned() {
        let planet = Planet::new(7, [64, 32], Params::default()).unwrap();
        let got = golden_hash(planet);
        println!("golden sky hash (seed 7, 64x32 tiles): {got:#x}");
        assert_eq!(got, GOLDEN);
    }
}
