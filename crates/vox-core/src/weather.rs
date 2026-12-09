//! Weather: a small atmosphere simulated over a world.
//!
//! The air over a world is a grid of cells (8 m across, 5 m tall, 32 × 10 × 32 by default)
//! holding temperature, water vapour, cloud and fog water, rain, and wind in three directions.
//! Each step:
//!
//! 0. **Convection.** The grid is 50 m of air, and a thermal climbs hundreds of metres and a
//!    cumulus starts a kilometre up, so convection is worked out past the grid's top: the
//!    warmest quarter of the air by the ground is lifted through the air above (mixed by the sun
//!    up to 1.5 km by day, then the standard atmosphere, drier aloft), dry until it saturates
//!    (the cloud's base) and then moist, mixing in the air round it, until it is no lighter
//!    ([`sounding`], [`Convection`]). That gives how fast the thermals rise, the cumulus's cover,
//!    and a shower from a deep one. The cloud's shade drifts over the ground on the wind and
//!    takes the sun off it; showers fall in at the top of the grid under the shade; thermals
//!    lift the air over the warmest sunlit ground (in step 3). Nothing of it is stored: it is
//!    worked out from the air each step, so keyframes carry none of it.
//! 1. **Forcing.** The wind is pulled towards the world's prevailing wind (slower near the
//!    ground: a log profile) with gusts from moving noise. The ground warms or cools the air
//!    just above it (the sun by day, losing heat at night, warmer and cooler patches), and wet
//!    ground breathes moisture into it. The whole air mass is nudged slowly towards the world's
//!    climate so it never wanders off.
//! 2. **Advection.** Everything is carried along by the wind (semi-Lagrangian, so any time step
//!    is stable); rain also falls through the air at its own speed.
//! 3. **Buoyancy.** Air warmer (or moister) than its layer rises; cloud and rain weigh it down.
//!    Rising air cools as it expands (the dry lapse rate) and sinking air warms.
//! 4. **Projection.** The wind is made divergence-free (air can't pile up), by solving for the
//!    pressure that pushes it apart: this is what turns rising warm air into a circulation.
//! 5. **Moisture.** Vapour past saturation (Tetens' formula) condenses into cloud or fog,
//!    warming the air by its latent heat; cloud in dry air evaporates and cools it. Cloud water
//!    turns into rain (Kessler's scheme: autoconversion and accretion); rain evaporates as it
//!    falls through dry air and what reaches the ground is the rain rate.
//! 6. **Ground water.** Rain reaching the ground fills the dips in it (puddles, drawn over the
//!    ground's relief: `docs/design/ground-relief.md`) and warm, dry, windy air dries them.
//!    It runs at a game's pace, not nature's: steady rain fills them in minutes, not hours.
//!
//! A plain grid repeats across x and z, so its weather has no edge (like the world's fog). A
//! planet tile's grid (with forcing, see [`Forcing`]) has open edges instead: the air from beyond
//! the grid is the planet's air at the nearest edge column, and each column is pulled to the
//! planet's sky there, not to one climate. Either way it is deterministic: the same climate,
//! start and steps give the same weather. A world server runs it and sends keyframes; players run
//! it too between keyframes.

use serde::{Deserialize, Serialize};

use crate::BLOCK_M;
use crate::noise::value_noise_periodic;

const G: f32 = 9.81;
/// latent heat of vaporisation, J/kg
const LV: f32 = 2.5e6;
/// specific heat of air, J/(kg K)
const CP: f32 = 1004.0;
/// gas constant for water vapour, J/(kg K)
const RV: f32 = 461.5;
/// air density near the ground, kg/m³
const RHO: f32 = 1.2;
/// rain falls this fast, m/s
const RAIN_FALL: f32 = 5.0;
/// roughness length of the ground, m
const Z0: f32 = 0.1;
/// The grid is 50 m of air; a rain cloud is far deeper. What falls out of the grid's cloud is
/// scaled by this to stand for the cloud above it.
const CLOUD_ABOVE: f32 = 25.0;

/// A world's climate: the weather it tends towards.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct Climate {
    /// air temperature near the ground, °C
    pub temperature: f32,
    /// relative humidity of the air mass, 0-1 (1 or more: fog and cloud will form)
    pub humidity: f32,
    /// prevailing wind at 10 m, m/s
    pub wind_speed: f32,
    /// where the wind comes from, degrees clockwise from north (-z): 90 = from the east
    pub wind_from: f32,
    /// how gusty, 0-1
    pub gusts: f32,
    /// how much the ground warms the air at the warmest time, °C above the air
    pub heating: f32,
    /// how wet the ground is (how much it breathes out), 0-1
    pub wetness: f32,
    /// sea-level pressure, hPa
    pub pressure: f32,
    /// where the ground is, m (the grid starts here)
    pub ground: f32,
}

impl Default for Climate {
    fn default() -> Self {
        Climate {
            temperature: 15.0,
            humidity: 0.6,
            wind_speed: 3.0,
            wind_from: 225.0,
            gusts: 0.4,
            heating: 2.0,
            wetness: 0.4,
            pressure: 1013.0,
            ground: -0.5,
        }
    }
}

impl Climate {
    /// Named weather: clear, haze, mist, fog, luminous (the void's bright standing fog),
    /// rain, storm, windy, snow.
    pub fn preset(name: &str, ground: f32) -> Option<Climate> {
        let base = Climate { ground, ..Default::default() };
        Some(match name {
            "clear" => Climate { humidity: 0.45, wind_speed: 2.5, gusts: 0.3, heating: 3.0, wetness: 0.2, ..base },
            "haze" => Climate { humidity: 0.78, wind_speed: 1.5, gusts: 0.2, heating: 2.5, ..base },
            "mist" => Climate { humidity: 0.97, wind_speed: 1.5, gusts: 0.25, heating: 0.5, wetness: 0.8, temperature: 11.0, ..base },
            "fog" => Climate { humidity: 1.04, wind_speed: 1.2, gusts: 0.2, heating: -0.5, wetness: 1.0, temperature: 9.0, ..base },
            // just short of saturated: a bright haze to see a long way through, not a fog bank
            "luminous" => {
                Climate { humidity: 0.98, wind_speed: 1.6, gusts: 0.5, heating: 0.4, wetness: 1.0, temperature: 12.0, ..base }
            }
            "rain" => Climate { humidity: 1.08, wind_speed: 5.0, gusts: 0.5, heating: 1.0, wetness: 1.0, temperature: 13.0, ..base },
            "storm" => Climate { humidity: 1.25, wind_speed: 13.0, gusts: 0.9, heating: 4.0, wetness: 1.0, temperature: 17.0, ..base },
            "windy" => Climate { humidity: 0.55, wind_speed: 11.0, gusts: 0.8, heating: 2.0, wetness: 0.3, ..base },
            "snow" => Climate { humidity: 1.06, wind_speed: 3.0, gusts: 0.4, heating: 0.0, wetness: 0.6, temperature: -3.0, ..base },
            _ => return None,
        })
    }

    /// Within what the simulation handles (anything a player sends is put through this).
    pub fn sane(self) -> Climate {
        let f = |v: f32, lo: f32, hi: f32, d: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
        Climate {
            temperature: f(self.temperature, -40.0, 45.0, 15.0),
            humidity: f(self.humidity, 0.0, 1.3, 0.6),
            wind_speed: f(self.wind_speed, 0.0, 30.0, 3.0),
            wind_from: f(self.wind_from, -720.0, 720.0, 225.0).rem_euclid(360.0),
            gusts: f(self.gusts, 0.0, 1.0, 0.4),
            heating: f(self.heating, -5.0, 10.0, 2.0),
            wetness: f(self.wetness, 0.0, 1.0, 0.4),
            pressure: f(self.pressure, 900.0, 1080.0, 1013.0),
            ground: f(self.ground, -100.0, 100.0, 0.0),
        }
    }

    /// A world's climate from its settings' `"weather"`: a preset's name, or an object with any
    /// of the fields (over the defaults). `ground` is where the ground is, m.
    pub fn from_settings(v: Option<&serde_json::Value>, ground: f32) -> Climate {
        match v {
            Some(serde_json::Value::String(name)) => Climate::preset(name, ground).unwrap_or(Climate { ground, ..Default::default() }),
            Some(obj @ serde_json::Value::Object(_)) => {
                let mut base = serde_json::to_value(Climate { ground, ..Default::default() }).unwrap_or_default();
                if let (Some(b), Some(o)) = (base.as_object_mut(), obj.as_object()) {
                    for (k, v) in o {
                        b.insert(k.clone(), v.clone());
                    }
                }
                serde_json::from_value::<Climate>(base).map(Climate::sane).unwrap_or(Climate { ground, ..Default::default() })
            }
            _ => Climate { ground, ..Default::default() },
        }
    }

    /// The prevailing wind as a vector (x, z), m/s: where it blows to.
    pub fn wind(&self) -> [f32; 2] {
        let a = self.wind_from.to_radians();
        // from the north (0°) blows towards +z (south); from the east (90°) towards -x
        [-a.sin() * self.wind_speed, a.cos() * self.wind_speed]
    }
}

/// Saturation vapour pressure over water (Tetens), hPa, at °C.
pub fn saturation_pressure(t: f32) -> f32 {
    6.112 * (17.67 * t / (t + 243.5)).exp()
}

/// Saturation specific humidity, kg/kg, at °C and hPa.
pub fn saturation(t: f32, p: f32) -> f32 {
    let es = saturation_pressure(t).min(p * 0.5);
    0.622 * es / (p - 0.378 * es)
}

/// Dew point, °C, from temperature (°C) and relative humidity (0-1).
pub fn dew_point(t: f32, rh: f32) -> f32 {
    let g = (rh.max(1e-3)).ln() + 17.67 * t / (t + 243.5);
    243.5 * g / (17.67 - g)
}

/// How far you can see (m) through cloud water (g/m³) and humid haze: Kunkel's fog formula,
/// with a haze term that thickens as the air nears saturation.
pub fn visibility(lwc: f32, rh: f32) -> f32 {
    let fog = if lwc > 1e-4 { 27.0 / lwc.powf(0.88) } else { f32::INFINITY };
    let haze = 60_000.0 * (1.0 - rh.clamp(0.0, 0.995)).powf(0.6);
    (1.0 / (1.0 / fog + 1.0 / haze)).clamp(5.0, 60_000.0)
}

/// Rain this heavy (mm/h) fills the ground's dips in [`FILL_SECS`] (game time: real puddles take
/// hours, which no one would see).
const FILL_RAIN: f32 = 2.0;
const FILL_SECS: f32 = 240.0;
/// Full puddles dry in about this long on a mild (15 °C), half-dry, still day.
const DRY_SECS: f32 = 900.0;
/// Snow builds at this rate (mm/h) to a full cover in [`SNOW_FILL_SECS`]: 0.5 mm/h of cold rain
/// fills a column in twenty minutes of game time, heavier falls faster.
const SNOW_RAIN: f32 = 0.5;
const SNOW_FILL_SECS: f32 = 1200.0;
/// Snow melts (a share of full, a second) per degree above 0.5 °C: a full cover goes in about
/// fifteen minutes at +5 °C, which is 4.5 degrees above the line.
const MELT_PER_DEG: f32 = 1.0 / (900.0 * 4.5);
/// A planet tile's catch-up (`Weather::catch_up`) walks the closed time in steps of this many
/// planet seconds, and looks back at most a week: a longer closed time keeps only the last week's.
const CATCH_UP_STEP: f64 = 600.0;
const CATCH_UP_MAX: f64 = 7.0 * 86_400.0;
/// A catch-up reads the planet's sky on a coarse grid of this many columns a side, 16 reads a step
/// on any grid: a week on a full 32 × 32 grid would be about a million reads otherwise, on every open.
const CATCH_UP_SAMPLES: usize = 4;

/// Dry air cools this fast as it rises, K/m (g / cp).
const DRY_LAPSE: f32 = G / CP;
/// The air above the grid cools this fast with height (the standard atmosphere), K/m: the same
/// lapse `Weather::climate_air` gives the grid's own layers.
const ENV_LAPSE: f32 = 0.0065;
/// By day the sun stirs the lowest air into a mixed layer up to this deep, m: in it the air cools
/// as fast as a rising parcel does (it is mixed by them), so the thermals rise through it freely.
/// At night, or with little heating, it is this shallow.
const MIXED_DEEP: f32 = 1500.0;
const MIXED_SHALLOW: f32 = 100.0;
/// Above the mixed layer the air is drier than near the ground: this share of the climate's
/// humidity, except in rain and storms (a climate over saturation), when it is this wet.
const ALOFT_RH: f32 = 0.6;
const ALOFT_RH_WET: f32 = 0.9;
/// Above this the air above the grid stops cooling (the tropopause), m above the ground.
const TROPOPAUSE: f32 = 11_000.0;
/// A rising parcel is followed this high at most, m above the ground, in steps of this many metres.
const SOUNDING_TOP: f32 = 14_000.0;
const SOUNDING_STEP: f32 = 100.0;
/// A rising cloud mixes in this share of the air round it a metre: it is what keeps a fair-weather
/// cumulus small and makes a tower need moist air to grow.
const ENTRAIN: f32 = 0.6e-3;
/// Showers fall from cumulus deeper than the first of these (m), at full strength (mm/h, in air
/// holding 10 g/kg of vapour) from the second.
const SHOWER_DEPTH: [f32; 2] = [2500.0, 8000.0];
const SHOWER_MAX: f32 = 30.0;
/// Air near the ground must be at least this much warmer than the air round it (K) for thermals
/// to rise off it: below that a morning's mist or a fog stays lying where it is.
const MIN_EXCESS: f32 = 0.5;
/// The fastest a thermal rises, m/s.
const UPDRAFT_MAX: f32 = 5.0;
/// Shade from a cumulus takes this share of the sun's warmth off the ground under it.
const SHADE_SUN: f32 = 0.75;

/// Convection over a grid: how the sun-warmed air near the ground rises past the top of the grid
/// (50 m of air, where a thermal climbs hundreds of metres and a cumulus starts a kilometre up).
/// Worked out every step from the warmest air near the ground, lifted through the air above the
/// grid (see [`Weather::convection`]); nothing of it is stored in a keyframe.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
pub struct Convection {
    /// how much warmer the rising air is than the air round it near the ground, K (0 when none rises)
    pub excess: f32,
    /// how high the thermals reach, m above the ground: the cloud's base, or where they stop
    pub thermals: f32,
    /// the cumulus's base and top, m above the ground; both 0 when no cloud forms
    pub base: f32,
    pub top: f32,
    /// the share of the sky the cumulus covers, 0-1
    pub cover: f32,
    /// rain falling under the cumulus, mm/h (0 for a cloud too shallow to rain)
    pub shower: f32,
    /// how fast the thermals rise, m/s
    pub updraft: f32,
}

fn smoothstep(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The depth of the mixed layer (m) under a sun this high (0-1) over ground that warms the air by
/// up to `heating` K.
pub fn mixed_depth(sun: f32, heating: f32) -> f32 {
    let f = if sun.is_finite() && heating.is_finite() { (sun * heating / 2.0).clamp(0.0, 1.0) } else { 0.0 };
    MIXED_SHALLOW + (MIXED_DEEP - MIXED_SHALLOW) * f
}

/// Lifts a parcel of air (°C and kg/kg, `h0` m above the ground) through still air whose
/// temperature is `env_t` (°C) at the ground at relative humidity `env_rh`, under sea-level
/// pressure `p0` (hPa) over ground `ground` m high. That air is mixed `mixed` m deep (it cools as
/// a dry parcel does and holds the ground's vapour), then cools by [`ENV_LAPSE`] to the tropopause
/// and is drier ([`ALOFT_RH`]).
/// The parcel cools dry-adiabatically until it saturates (the cloud's base), then
/// moist-adiabatically (its vapour condensing and warming it) while it mixes in the air round it
/// ([`ENTRAIN`]); it stops where it is no lighter than that air. A parcel less than
/// [`MIN_EXCESS`] warmer than the air round it does not rise at all.
pub fn sounding(t0: f32, q0: f32, h0: f32, env_t: f32, env_rh: f32, mixed: f32, p0: f32, ground: f32) -> Convection {
    let none = Convection::default();
    if ![t0, q0, h0, env_t, env_rh, mixed, p0, ground].iter().all(|v| v.is_finite()) {
        return none;
    }
    let mixed = mixed.clamp(0.0, TROPOPAUSE);
    let env = |z: f32| {
        let z = z.min(TROPOPAUSE);
        env_t - DRY_LAPSE * z.min(mixed) - ENV_LAPSE * (z - mixed).max(0.0)
    };
    let pres = |z: f32| p0 * (-(ground + z) / 8400.0).exp();
    let ground_q = env_rh.clamp(0.0, 1.0) * saturation(env_t, pres(0.0));
    let aloft_rh = if env_rh > 1.0 { ALOFT_RH_WET } else { env_rh.clamp(0.0, 1.0) * ALOFT_RH };
    // the mixed layer holds the ground's vapour (but no more than saturates it); above, drier air
    let env_q = |z: f32| {
        let qs = saturation(env(z), pres(z));
        if z <= mixed { ground_q.min(qs) } else { aloft_rh * qs }
    };
    // virtual temperature, K: moist air is lighter
    let tv = |t: f32, q: f32| (t + 273.15) * (1.0 + 0.61 * q);
    let q0 = q0.max(0.0);
    let excess = tv(t0, q0) - tv(env(h0), env_q(h0));
    if !(excess >= MIN_EXCESS) {
        return none;
    }
    let (mut tp, mut qp, mut z) = (t0, q0, h0);
    let mut base: Option<f32> = None;
    let mut top = h0;
    while z < SOUNDING_TOP {
        let z2 = z + SOUNDING_STEP;
        let p = pres(z2);
        tp -= DRY_LAPSE * SOUNDING_STEP;
        let qs = saturation(tp, p);
        if qp > qs {
            // condensing: the vapour past saturation turns to cloud, warming the parcel
            let tk = tp + 273.15;
            let d = (qp - qs) / (1.0 + LV * LV * qs / (CP * RV * tk * tk));
            qp -= d;
            tp += LV / CP * d;
            base.get_or_insert(z2);
        }
        let (te, qe) = (env(z2), env_q(z2));
        if base.is_some() {
            let mix = ENTRAIN * SOUNDING_STEP;
            tp += mix * (te - tp);
            qp += mix * (qe - qp);
        }
        if tv(tp, qp) <= tv(te, qe) {
            break;
        }
        top = z2;
        z = z2;
    }
    let Some(base) = base.filter(|b| top >= b + SOUNDING_STEP) else {
        // dry thermals only: they stop at `top` (a cloud that cannot rise past its base is none)
        let thermals = base.unwrap_or(top).min(top);
        return Convection { excess, thermals, updraft: updraft(excess, t0, thermals, 0.0), ..none };
    };
    let depth = top - base;
    let cover = (0.15 + 0.7 * smoothstep(0.0, 4000.0, depth)).min(0.85);
    let shower = SHOWER_MAX * smoothstep(SHOWER_DEPTH[0], SHOWER_DEPTH[1], depth) * (q0 / 0.010).clamp(0.3, 1.5);
    Convection { excess, thermals: base, base, top, cover, shower, updraft: updraft(excess, t0, base, depth) }
}

/// Cumulus shadows are about this wide, m, and change shape over about this many seconds.
const CLOUD_SIZE: f32 = 500.0;
const CLOUD_LIFE: f32 = 900.0;

/// The pattern cumulus shade is cut from, at a place (m, drifted by the wind) and time (s): two
/// octaves of smooth noise, about [`CLOUD_SIZE`] across. Not periodic within any world.
fn cloud_noise(x: f32, t: f32, z: f32, seed: u32) -> f32 {
    let (x, y, z) = (x / CLOUD_SIZE, t / CLOUD_LIFE, z / CLOUD_SIZE);
    // the lattice repeats every 4096 cells, 2,000 km: far past any world
    let a = value_noise_periodic(x, y, z, 4096, seed ^ 0xc0c0);
    let b = value_noise_periodic(2.0 * x + 17.0, 2.0 * y, 2.0 * z - 31.0, 4096, seed ^ 0x5eed);
    (a + 0.35 * b) / 1.35
}

/// The level of [`cloud_noise`] above which `cover` of the ground is in a cumulus's shade: its
/// quantile, read off a fixed sample of the noise made once.
fn shade_threshold(cover: f32) -> f32 {
    static SAMPLE: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    let s = SAMPLE.get_or_init(|| {
        let mut v: Vec<f32> = (0..64 * 64).map(|n| cloud_noise((n % 64) as f32 * 137.0, (n / 64) as f32 * 53.0, (n / 64) as f32 * 211.0 + (n % 7) as f32 * 61.0, 1)).collect();
        v.sort_by(f32::total_cmp);
        v
    });
    let at = ((1.0 - cover.clamp(0.0, 1.0)) * s.len() as f32) as usize;
    s[at.min(s.len() - 1)]
}

/// How fast thermals rise, m/s: about the convective velocity of a mixed layer `height` m deep
/// whose air starts `excess` K warm, faster under a deep cloud drawing air up into it.
fn updraft(excess: f32, t0: f32, height: f32, depth: f32) -> f32 {
    let w = 0.25 * (G * excess / (t0 + 273.15) * height).max(0.0).sqrt() * (1.0 + depth / 4000.0);
    w.min(UPDRAFT_MAX)
}

/// The column a catch-up reads for coarse block `a` of `m` blocks over `n` columns: the block's middle.
fn coarse_column(n: usize, m: usize, a: usize) -> usize {
    ((2 * a + 1) * n / (2 * m)).min(n - 1)
}

/// The coarse block (of `m`) that column `i` of `n` is in.
fn coarse_block(n: usize, m: usize, i: usize) -> usize {
    (i * m / n).min(m - 1)
}

/// How fast puddles dry (a share of full, a second) in air this warm (°C), this damp (0-1) and
/// this windy (m/s). Frozen ones barely do.
fn drying(t: f32, rh: f32, wind: f32) -> f32 {
    if t < 0.0 {
        return 0.05 / DRY_SECS;
    }
    let warm = 0.4 + 0.04 * t.min(40.0);
    let dry = ((1.0 - rh) / 0.5).clamp(0.05, 2.0);
    warm * dry * (1.0 + 0.05 * wind.min(40.0)) / DRY_SECS
}

/// How full the dips are when a world starts, from how wet its climate keeps the ground (0-1):
/// none below half, up to 0.7 for soaked ground (rain, fog, the sea).
fn start_puddles(wetness: f32) -> f32 {
    if !wetness.is_finite() {
        return 0.0;
    }
    ((wetness - 0.5) * 1.4).clamp(0.0, 0.7)
}

/// The air at one place.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
pub struct Air {
    /// °C
    pub temperature: f32,
    /// 0-1
    pub humidity: f32,
    /// °C
    pub dew_point: f32,
    /// m/s (x, y, z)
    pub wind: [f32; 3],
    /// cloud or fog water, g/m³
    pub cloud: f32,
    /// rain reaching the ground here, mm/h
    pub rain: f32,
    /// how full the ground's dips are here, 0 (dry) to 1 (brimming)
    #[serde(default)]
    pub puddles: f32,
    /// snow cover on the ground here, 0 (bare) to 1 (covered)
    #[serde(default)]
    pub snow: f32,
    /// m
    pub visibility: f32,
    /// hPa
    pub pressure: f32,
    /// the share of the sky the cumulus over the grid covers, 0-1 (see [`Convection`])
    #[serde(default)]
    pub cumulus: f32,
    /// how much that cumulus shades the ground here, 0 (sun) to 1
    #[serde(default)]
    pub shade: f32,
}

/// The most columns a side a forced grid may have (64 × 64 in all). Each column's planet sky is
/// worked out every `Forcing::every` seconds, so a grid from a bad server's keyframe must not make
/// the client compute a million columns. A server's own tile grid is 32 × 32, well under this.
pub const MAX_FORCED_SIDE: usize = 64;

/// A planet tile's forcing (ADR 0008 decision 8, `docs/design/planet.md` "Local weather"): the
/// planet's sky over the grid, so each column is pulled to the planet's weather there instead of
/// one climate, and the grid's edges take in the planet's air instead of wrapping. Attached with
/// [`Weather::set_forcing`]; keyframes do not carry it.
#[derive(Clone)]
pub struct Forcing {
    /// the planet's large-scale air by map column and planet time
    pub sky: std::sync::Arc<dyn crate::planet::PlanetWeather>,
    /// the map block of the grid's corner (x, z): the tile's origin plus the grid's origin, in
    /// blocks. Column `i` is centred at `corner + (i + 0.5) * cell` (cell in m, a block is `BLOCK_M`).
    pub corner: [i32; 2],
    /// planet time at `Weather.time == 0`
    pub t0: f64,
    /// the column targets are worked out again every this many seconds of weather time
    pub every: f32,
}

impl std::fmt::Debug for Forcing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Forcing").field("corner", &self.corner).field("t0", &self.t0).field("every", &self.every).finish_non_exhaustive()
    }
}

/// How many fields a [`Strip`] carries: `u, v, w, t, q, qc, qr`, in that order.
pub const STRIP_FIELDS: usize = 7;

/// An inflow strip older than this many seconds of weather time is not used: the formula's air is
/// (see `Weather::advect`). A neighbour sends its edge every few seconds, so a strip that is this old
/// has stopped coming (its neighbour is closed, or the link is down).
pub const INFLOW_FRESH: f64 = 10.0;

/// The wind a strip may carry, m/s: the same limit as the sky's (`planet/sky.rs`, `WIND_MAX`, which is
/// private there).
const STRIP_WIND_MAX: f32 = 30.0;

/// One edge column of a grid, sent to the neighbour whose air it becomes at that edge (E5a,
/// `docs/design/planet-edges.md`). `fields` holds the seven fields `u, v, w, t, q, qc, qr` (see
/// [`STRIP_FIELDS`]); each is `ny` levels of `n` columns along the edge, so the value of field `f`
/// at level `j` and column `k` is `fields[(f * ny + j) * n + k]`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Strip {
    /// columns along the edge
    pub n: u16,
    /// levels
    pub ny: u16,
    /// cell size (x, y, z), m: a strip only fits a grid of the same cell
    pub cell: [f32; 3],
    pub fields: Vec<f32>,
}

/// The simulated air over a world.
#[derive(Clone, Debug)]
pub struct Weather {
    pub climate: Climate,
    pub nx: usize,
    pub ny: usize,
    pub nz: usize,
    /// cell size (x, y, z), m
    pub cell: [f32; 3],
    /// the grid's corner (x, z), m; y is `climate.ground`
    pub origin: [f32; 2],
    /// seconds simulated
    pub time: f64,
    /// how strongly the sun heats the ground now, 0-1 (set by the world's time of day)
    pub sun: f32,
    pub t: Vec<f32>,
    pub q: Vec<f32>,
    pub qc: Vec<f32>,
    pub qr: Vec<f32>,
    pub u: Vec<f32>,
    pub v: Vec<f32>,
    pub w: Vec<f32>,
    /// rain reaching the ground per column, mm/h
    pub rain: Vec<f32>,
    /// how full the ground's dips are per column, 0-1 (puddles)
    pub ground: Vec<f32>,
    /// snow cover on the ground per column, 0-1 (the block-state snow field)
    pub snow: Vec<f32>,
    /// the planet's forcing, when this is a planet tile's air (see [`Forcing`])
    pub forcing: Option<Forcing>,
    /// per column, the Climate the air is pulled to (the planet's sky there); with forcing only
    col: Vec<Climate>,
    /// per column, the ground's height there, m; with forcing only
    col_ground: Vec<f32>,
    /// the weather time the column targets were last worked out
    col_at: f64,
    /// the air coming in through each side (0 east, 1 west, 2 south, 3 north, as `terrain::EDGES`),
    /// as the neighbour sent it and the weather time it arrived; `advect` uses it while it is fresh
    inflow: [Option<(Strip, f64)>; 4],
    /// the convection over the grid now, worked out each step from the air (see [`Convection`])
    pub convection: Convection,
    /// per column, how much a cumulus shades it, 0 (sun) to 1 (under the cloud); worked out with
    /// `convection`, drifting on the wind
    shade: Vec<f32>,
    seed: u32,
}

/// Smooth value noise, -1..1, periodic in x and z with `period` lattice cells.
fn noise(x: f32, y: f32, z: f32, period: i32, seed: u32) -> f32 {
    value_noise_periodic(x, y, z, period, seed) * 2.0 - 1.0
}

impl Weather {
    /// A world's weather: 32 × 10 × 32 cells of 8 × 5 × 8 m over x and z in
    /// [-128, 128) m, starting from the climate's own air.
    pub fn new(climate: Climate, seed: u32) -> Weather {
        Weather::with_grid(climate, seed, [32, 10, 32], [8.0, 5.0, 8.0], [-128.0, -128.0])
    }

    pub fn with_grid(climate: Climate, seed: u32, n: [usize; 3], cell: [f32; 3], origin: [f32; 2]) -> Weather {
        let len = n[0] * n[1] * n[2];
        let mut w = Weather {
            climate,
            nx: n[0],
            ny: n[1],
            nz: n[2],
            cell,
            origin,
            time: 0.0,
            sun: 0.5,
            t: vec![0.0; len],
            q: vec![0.0; len],
            qc: vec![0.0; len],
            qr: vec![0.0; len],
            u: vec![0.0; len],
            v: vec![0.0; len],
            w: vec![0.0; len],
            rain: vec![0.0; n[0] * n[2]],
            // a world whose climate keeps its ground soaked starts with water in its dips
            ground: vec![start_puddles(climate.wetness); n[0] * n[2]],
            snow: vec![0.0; n[0] * n[2]],
            forcing: None,
            col: Vec::new(),
            col_ground: Vec::new(),
            col_at: f64::NEG_INFINITY,
            inflow: Default::default(),
            convection: Convection::default(),
            shade: vec![0.0; n[0] * n[2]],
            seed,
        };
        w.reset_air();
        w
    }

    pub fn idx(&self, i: usize, j: usize, k: usize) -> usize {
        (k * self.ny + j) * self.nx + i
    }

    /// Height of a layer's middle above the ground, m.
    fn height(&self, j: usize) -> f32 {
        (j as f32 + 0.5) * self.cell[1]
    }

    /// The column's Climate: its target with forcing (the planet's sky there), the one climate
    /// without. Callers ask for a column, so a hand-built world and a planet's tile share one path.
    fn climate_of(&self, i: usize, k: usize) -> &Climate {
        if self.forcing.is_some() {
            // a column with no target yet reads the climate (`set_forcing` makes them first)
            self.col.get(k * self.nx + i).unwrap_or(&self.climate)
        } else {
            &self.climate
        }
    }

    /// Where the ground is under a column, m: the planet's with forcing, the climate's without.
    fn ground_of(&self, i: usize, k: usize) -> f32 {
        if self.forcing.is_some() {
            self.col_ground.get(k * self.nx + i).copied().unwrap_or(self.climate.ground)
        } else {
            self.climate.ground
        }
    }

    /// Pressure at a layer of a column, hPa: the column's surface pressure, lowered by the height
    /// of the layer above the column's ground.
    fn pressure(&self, i: usize, k: usize, j: usize) -> f32 {
        self.climate_of(i, k).pressure * (-(self.ground_of(i, k) + self.height(j)) / 8400.0).exp()
    }

    /// The column nearest a cell position (in cell units), as (i, k). Without forcing the grid
    /// wraps in x and z. With forcing its edge columns are the nearest: the air beyond them is the
    /// planet's, not the far side's.
    fn nearest_column(&self, x: f32, z: f32) -> (usize, usize) {
        let (i, k) = (x.round(), z.round());
        if self.forcing.is_some() {
            (i.clamp(0.0, (self.nx - 1) as f32) as usize, k.clamp(0.0, (self.nz - 1) as f32) as usize)
        } else {
            (i.rem_euclid(self.nx as f32) as usize, k.rem_euclid(self.nz as f32) as usize)
        }
    }

    /// Whether this grid is small enough to be forced: at most [`MAX_FORCED_SIDE`] columns a side.
    pub fn forcing_fits(&self) -> bool {
        self.nx <= MAX_FORCED_SIDE && self.nz <= MAX_FORCED_SIDE
    }

    /// Attaches a planet's forcing, or takes it off (`None`, which leaves the air as it is). With
    /// forcing the column targets are worked out now and the air starts at them, as a new weather
    /// starts at its climate's air: call it on a new weather, before it steps. A grid over
    /// [`MAX_FORCED_SIDE`] (see [`Weather::forcing_fits`]) is refused: nothing is attached, and this
    /// returns false so the caller can log it. Otherwise it returns true.
    pub fn set_forcing(&mut self, forcing: Option<Forcing>) -> bool {
        if forcing.is_some() && !self.forcing_fits() {
            return false;
        }
        self.forcing = forcing;
        if self.forcing.is_some() {
            self.refresh_columns();
            // the dips start as full as the planet keeps each column (its own wetness, not one climate's)
            for (g, c) in self.ground.iter_mut().zip(&self.col) {
                *g = start_puddles(c.wetness);
            }
            self.reset_air();
        }
        true
    }

    /// The edge column along `side` (0 east, 1 west, 2 south, 3 north, as `terrain::EDGES`): the air
    /// a neighbour on that side takes in from this grid. `None` without forcing: a plain grid wraps
    /// and has no edge to send.
    pub fn edge_strip(&self, side: usize) -> Option<Strip> {
        if self.forcing.is_none() || side >= 4 {
            return None;
        }
        // an east or west edge runs along z, a south or north edge along x
        let n = if side < 2 { self.nz } else { self.nx };
        let column = |a: usize| match side {
            0 => (self.nx - 1, a),
            1 => (0, a),
            2 => (a, self.nz - 1),
            _ => (a, 0),
        };
        let grids = [&self.u, &self.v, &self.w, &self.t, &self.q, &self.qc, &self.qr];
        let mut fields = Vec::with_capacity(STRIP_FIELDS * n * self.ny);
        for g in grids {
            for j in 0..self.ny {
                for a in 0..n {
                    let (i, k) = column(a);
                    fields.push(g[self.idx(i, j, k)]);
                }
            }
        }
        Some(Strip { n: u16::try_from(n).ok()?, ny: u16::try_from(self.ny).ok()?, cell: self.cell, fields })
    }

    /// Takes in a neighbour's edge column as the air coming in through `side` of this grid (the
    /// neighbour's opposite side: `side ^ 1`). The strip is refused whole, and nothing changes, if its
    /// size or cell is not this grid's, its field count is wrong, or any value is not finite. Otherwise
    /// its values are clamped to the ranges the simulation keeps, and it is kept with the current
    /// weather time: `advect` uses it for [`INFLOW_FRESH`] seconds.
    pub fn set_inflow(&mut self, side: usize, mut s: Strip) -> Result<(), String> {
        if side >= 4 {
            return Err(format!("no side {side}"));
        }
        let n = if side < 2 { self.nz } else { self.nx };
        if usize::from(s.n) != n || usize::from(s.ny) != self.ny {
            return Err(format!("strip is {} by {}, the grid's edge is {n} by {}", s.n, s.ny, self.ny));
        }
        if s.cell.map(f32::to_bits) != self.cell.map(f32::to_bits) {
            return Err(format!("strip cell {:?} is not the grid's {:?}", s.cell, self.cell));
        }
        let m = n * self.ny;
        if s.fields.len() != STRIP_FIELDS * m {
            return Err(format!("strip has {} values, want {}", s.fields.len(), STRIP_FIELDS * m));
        }
        if !s.fields.iter().all(|v| v.is_finite()) {
            return Err("strip has a value that is not finite".to_string());
        }
        // the wind is held to the sky's limit (`STRIP_WIND_MAX`). Temperature to `Climate::sane`'s
        // range (-40 to 45 °C). Vapour to `Climate::sane`'s humidity (1.3) times the saturation at its
        // lowest pressure (900 hPa, `Climate::sane`), so `saturation` gives the bound at that
        // temperature. Cloud and rain no more than that saturation.
        for v in &mut s.fields[..3 * m] {
            *v = v.clamp(-STRIP_WIND_MAX, STRIP_WIND_MAX);
        }
        for idx in 0..m {
            let t = s.fields[3 * m + idx].clamp(-40.0, 45.0);
            let sat = saturation(t, 900.0);
            s.fields[3 * m + idx] = t;
            s.fields[4 * m + idx] = s.fields[4 * m + idx].clamp(0.0, 1.3 * sat);
            s.fields[5 * m + idx] = s.fields[5 * m + idx].clamp(0.0, sat);
            s.fields[6 * m + idx] = s.fields[6 * m + idx].clamp(0.0, sat);
        }
        self.inflow[side] = Some((s, self.time));
        Ok(())
    }

    /// Forgets the air coming in through `side`: the formula's air is used there again.
    pub fn clear_inflow(&mut self, side: usize) {
        if let Some(slot) = self.inflow.get_mut(side) {
            *slot = None;
        }
    }

    /// The fresh strip for the air leaving the grid at `(bx, bz)` (cell units), and its side. The side
    /// is the one the backtrace leaves through: x before z, so a corner exit tries the x side first;
    /// if that side has no fresh strip, the z side is tried.
    fn fresh_inflow(&self, bx: f32, bz: f32) -> Option<(&Strip, usize)> {
        let (xmax, zmax) = ((self.nx - 1) as f32, (self.nz - 1) as f32);
        let leaving = [(bx < 0.0, 1), (bx > xmax, 0), (bz < 0.0, 3), (bz > zmax, 2)];
        leaving.into_iter().filter(|&(out, _)| out).find_map(|(_, side)| {
            let (s, arrived) = self.inflow[side].as_ref()?;
            (self.time - *arrived <= INFLOW_FRESH).then_some((s, side))
        })
    }

    /// The map block a grid column is centred on, for a forcing whose corner is `corner`.
    fn column_block(&self, corner: [i32; 2], i: usize, k: usize) -> (i32, i32) {
        // map blocks: the cell's size in metres over a block's length
        let x = corner[0] + ((i as f32 + 0.5) * self.cell[0] / BLOCK_M).round() as i32;
        let z = corner[1] + ((k as f32 + 0.5) * self.cell[2] / BLOCK_M).round() as i32;
        (x, z)
    }

    /// Works the column targets out again once they are `every` seconds old, or when missing.
    fn refresh_columns_if_due(&mut self) {
        let Some(f) = &self.forcing else { return };
        let due = self.time - self.col_at >= f64::from(f.every);
        if due || self.col.len() != self.nx * self.nz {
            self.refresh_columns();
        }
    }

    /// The planet's sky at each column's centre, now, put through `Climate::sane`. The ground is
    /// kept as the planet gives it: `sane` holds the ground to ±100 m, and a planet's ground runs
    /// higher; the air is measured from the ground there (`ground_of`). The planet gives the ground
    /// from sea level, but the air's heights (`to_cells`, the client's and the server's) are from
    /// y = 0, so the ground is moved up by the sea's height here: or the air would sit that much low.
    fn refresh_columns(&mut self) {
        let Some(f) = &self.forcing else { return };
        let t = f.t0 + self.time;
        let sea = crate::terrain::SEA as f32 * BLOCK_M;
        let mut col = Vec::with_capacity(self.nx * self.nz);
        let mut col_ground = Vec::with_capacity(self.nx * self.nz);
        for k in 0..self.nz {
            for i in 0..self.nx {
                let (x, z) = self.column_block(f.corner, i, k);
                let raw = f.sky.sky(x, z, t).climate;
                let ground = (if raw.ground.is_finite() { raw.ground } else { 0.0 }) + sea;
                col.push(Climate { ground, ..raw.sane() });
                col_ground.push(ground);
            }
        }
        self.col = col;
        self.col_ground = col_ground;
        self.col_at = self.time;
    }

    /// Sets the air to the targets (with forcing) or to the climate's own air (without): where a
    /// new weather starts.
    fn reset_air(&mut self) {
        for k in 0..self.nz {
            for j in 0..self.ny {
                for i in 0..self.nx {
                    let c = self.idx(i, j, k);
                    let (t, q) = self.climate_air(i, k, j);
                    self.t[c] = t;
                    self.q[c] = q;
                    let f = self.profile(j);
                    let wind = self.climate_of(i, k).wind();
                    self.u[c] = wind[0] * f;
                    self.v[c] = wind[1] * f;
                }
            }
        }
    }

    /// The prevailing wind's share at a layer (a log profile, 1 at 10 m).
    fn profile(&self, j: usize) -> f32 {
        ((self.height(j) + Z0) / Z0).ln() / ((10.0 + Z0) / Z0).ln()
    }

    /// The column's temperature and vapour at a layer (its target's, see `climate_of`).
    fn climate_air(&self, i: usize, k: usize, j: usize) -> (f32, f32) {
        let c = self.climate_of(i, k);
        let t = c.temperature - 0.0065 * self.height(j);
        let q = c.humidity * saturation(t, self.pressure(i, k, j));
        (t, q)
    }

    /// Trilinear sample of a field at a position in cells: periodic in x and z for a plain grid,
    /// clamped to the edge columns with forcing (open edges, see the module doc).
    fn sample_field(&self, f: &[f32], x: f32, y: f32, z: f32) -> f32 {
        let y = y.clamp(0.0, (self.ny - 1) as f32);
        let (i0, j0, k0) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
        let (fx, fy, fz) = (x - x.floor(), y - y.floor(), z - z.floor());
        let (nx, ny, nz) = (self.nx as i32, self.ny as i32, self.nz as i32);
        // with forcing the grid does not wrap: the edge column stands for the air beyond it
        let forced = self.forcing.is_some();
        let at = |i: i32, j: i32, k: i32| {
            let (i, k) = if forced { (i.clamp(0, nx - 1), k.clamp(0, nz - 1)) } else { (i.rem_euclid(nx), k.rem_euclid(nz)) };
            f[self.idx(i as usize, j.clamp(0, ny - 1) as usize, k as usize)]
        };
        let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let c00 = l(at(i0, j0, k0), at(i0 + 1, j0, k0), fx);
        let c10 = l(at(i0, j0 + 1, k0), at(i0 + 1, j0 + 1, k0), fx);
        let c01 = l(at(i0, j0, k0 + 1), at(i0 + 1, j0, k0 + 1), fx);
        let c11 = l(at(i0, j0 + 1, k0 + 1), at(i0 + 1, j0 + 1, k0 + 1), fx);
        l(l(c00, c10, fy), l(c01, c11, fy), fz)
    }

    /// Where a world position (m) is in cell units (cell centres at whole numbers).
    fn to_cells(&self, p: [f32; 3]) -> [f32; 3] {
        let x = (p[0] - self.origin[0]) / self.cell[0] - 0.5;
        let z = (p[2] - self.origin[1]) / self.cell[2] - 0.5;
        // the height is measured from the ground under the column (the planet's, with forcing)
        let (i, k) = self.nearest_column(x, z);
        [x, (p[1] - self.ground_of(i, k)) / self.cell[1] - 0.5, z]
    }

    /// The air at a world position (m).
    pub fn air(&self, p: [f32; 3]) -> Air {
        let [x, y, z] = self.to_cells(p);
        let t = self.sample_field(&self.t, x, y, z);
        let q = self.sample_field(&self.q, x, y, z);
        let qc = self.sample_field(&self.qc, x, y, z).max(0.0);
        let j = y.clamp(0.0, (self.ny - 1) as f32) as usize;
        let (i, k) = self.nearest_column(x, z);
        let pr = self.pressure(i, k, j);
        let rh = (q / saturation(t, pr)).clamp(0.0, 1.0);
        let lwc = qc * RHO * 1000.0;
        let column = k * self.nx + i;
        let col = self.rain.get(column).copied().unwrap_or(0.0);
        Air {
            temperature: t,
            humidity: rh,
            dew_point: dew_point(t, rh),
            wind: [self.sample_field(&self.u, x, y, z), self.sample_field(&self.w, x, y, z), self.sample_field(&self.v, x, y, z)],
            cloud: lwc,
            rain: col,
            puddles: self.ground.get(column).copied().unwrap_or(0.0),
            snow: self.snow.get(column).copied().unwrap_or(0.0),
            visibility: visibility(lwc, rh),
            pressure: pr,
            cumulus: self.convection.cover,
            shade: self.shade.get(column).copied().unwrap_or(0.0),
        }
    }

    /// Cloud and fog water at a world position, g/m³ (for drawing fog).
    pub fn cloud_at(&self, p: [f32; 3]) -> f32 {
        let [x, y, z] = self.to_cells(p);
        if y < -0.5 || y > self.ny as f32 - 0.5 {
            return 0.0;
        }
        self.sample_field(&self.qc, x, y, z).max(0.0) * RHO * 1000.0
    }

    /// Relative humidity at a world position, 0-1.
    pub fn humidity_at(&self, p: [f32; 3]) -> f32 {
        let [x, y, z] = self.to_cells(p);
        let t = self.sample_field(&self.t, x, y, z);
        let q = self.sample_field(&self.q, x, y, z);
        let j = y.clamp(0.0, (self.ny - 1) as f32) as usize;
        let (i, k) = self.nearest_column(x, z);
        (q / saturation(t, self.pressure(i, k, j))).clamp(0.0, 1.0)
    }

    /// Advance by `dt` seconds (any size; long steps are cut into pieces of at most 2 s).
    pub fn step(&mut self, dt: f32) {
        let n = (dt / 2.0).ceil().max(1.0) as usize;
        for _ in 0..n {
            self.substep(dt / n as f32);
        }
    }

    fn substep(&mut self, dt: f32) {
        self.refresh_columns_if_due();
        self.update_convection();
        self.force(dt);
        self.advect(dt);
        self.buoyancy(dt);
        self.project(24);
        self.moisture(dt);
        self.puddles(dt);
        self.snowpack(dt);
        self.time += dt as f64;
    }

    /// Brings the snow and puddles up to planet time `to_t`, as if a forced weather had run on from
    /// planet time `from_t`: a planet's tile that was closed snowed and rained while nobody was
    /// there. Walks at most a week back (`CATCH_UP_MAX`) in steps of `CATCH_UP_STEP`. The planet's
    /// sky is read on a coarse grid of `CATCH_UP_SAMPLES` by `CATCH_UP_SAMPLES` columns (the middle
    /// of each block of columns), and each column takes the reading of the block it is in: its rain
    /// (mm/h) and whether it falls as snow, and the air just above the ground, under the same rules
    /// and constants as `snowpack` and `puddles`, so a short catch-up and a long run agree in kind.
    /// The air itself is not moved on. Pure: no clock.
    /// Without forcing, or with `to_t` not after `from_t`, it does nothing.
    pub fn catch_up(&mut self, from_t: f64, to_t: f64) {
        let Some(f) = &self.forcing else { return };
        if !from_t.is_finite() || !to_t.is_finite() || to_t <= from_t {
            return;
        }
        let (sky, corner) = (f.sky.clone(), f.corner);
        let start = from_t.max(to_t - CATCH_UP_MAX);
        let steps = ((to_t - start) / CATCH_UP_STEP).ceil() as u64;
        // the lowest layer, as `substep` reads it
        let air_height = self.height(0);
        let wind_scale = self.profile(0);
        let (sx, sz) = (CATCH_UP_SAMPLES.min(self.nx), CATCH_UP_SAMPLES.min(self.nz));
        // one reading a coarse block a step, rows of x within rows of z: climate, rain, snow
        let mut samples: Vec<(Climate, f32, bool)> = Vec::with_capacity(sx * sz);
        for n in 0..steps {
            let t = start + n as f64 * CATCH_UP_STEP;
            let dt = (to_t - t).min(CATCH_UP_STEP) as f32;
            samples.clear();
            for b in 0..sz {
                for a in 0..sx {
                    let (x, z) = self.column_block(corner, coarse_column(self.nx, sx, a), coarse_column(self.nz, sz, b));
                    let s = sky.sky(x, z, t);
                    let rain = if s.rain.is_finite() { s.rain.max(0.0) } else { 0.0 };
                    samples.push((s.climate.sane(), rain, s.snow));
                }
            }
            for k in 0..self.nz {
                for i in 0..self.nx {
                    let (c, rain, falls_snow) = samples[coarse_block(self.nz, sz, k) * sx + coarse_block(self.nx, sx, i)];
                    let air = c.temperature - 0.0065 * air_height;
                    let col = k * self.nx + i;
                    // snow builds in falling snow and melts in air above the line (`snowpack`)
                    let change = if falls_snow && rain > 0.05 {
                        rain / SNOW_RAIN / SNOW_FILL_SECS * dt
                    } else if air > 0.5 {
                        -(air - 0.5) * MELT_PER_DEG * dt
                    } else {
                        0.0
                    };
                    let snow = self.snow[col] + change;
                    self.snow[col] = if snow.is_finite() { snow.clamp(0.0, 1.0) } else { 0.0 };
                    // rain fills the dips and the air dries them (`puddles`)
                    let w = c.wind();
                    let wind = w[0].hypot(w[1]) * wind_scale;
                    let fill = rain / FILL_RAIN / FILL_SECS;
                    let g = self.ground[col] + (fill - drying(air, c.humidity.clamp(0.0, 1.0), wind)) * dt;
                    self.ground[col] = if g.is_finite() { g.clamp(0.0, 1.0) } else { 0.0 };
                }
            }
        }
    }

    /// Rain fills the ground's dips; warm, dry, windy air empties them (step 6).
    fn puddles(&mut self, dt: f32) {
        for k in 0..self.nz {
            for i in 0..self.nx {
                let c = self.idx(i, 0, k);
                let (t, q) = (self.t[c], self.q[c]);
                let pr = self.pressure(i, k, 0);
                let rh = (q / saturation(t, pr)).clamp(0.0, 1.0);
                let wind = self.u[c].hypot(self.v[c]);
                let col = k * self.nx + i;
                let fill = self.rain[col].max(0.0) / FILL_RAIN / FILL_SECS;
                let g = self.ground[col] + (fill - drying(t, rh, wind)) * dt;
                self.ground[col] = if g.is_finite() { g.clamp(0.0, 1.0) } else { 0.0 };
            }
        }
    }

    /// The wind the gust noise is carried along by: the mean of the column targets with forcing,
    /// the climate's own without. One wind for the whole grid keeps the gusts from tearing apart
    /// where the planet's winds differ.
    fn gust_wind(&self) -> [f32; 2] {
        if self.forcing.is_none() || self.col.is_empty() {
            let w = self.climate.wind();
            return [w[0], w[1]];
        }
        let mut sum = [0.0f32; 2];
        for c in &self.col {
            let w = c.wind();
            sum[0] += w[0];
            sum[1] += w[1];
        }
        let n = self.col.len() as f32;
        [sum[0] / n, sum[1] / n]
    }

    fn force(&mut self, dt: f32) {
        let t = self.time as f32;
        let gust_scale = 48.0; // m across a gust
        let px = (self.nx as f32 * self.cell[0] / gust_scale).round().max(1.0) as i32;
        let pz = (self.nz as f32 * self.cell[2] / gust_scale).round().max(1.0) as i32;
        let relax_wind = (dt / 40.0).min(1.0);
        let relax_climate = (dt / 1800.0).min(1.0);
        let relax_ground = (dt / 240.0).min(1.0);
        let relax_moist = (dt / 600.0).min(1.0);
        let mean = self.gust_wind();
        for k in 0..self.nz {
            for j in 0..self.ny {
                for i in 0..self.nx {
                    // the column's own target with forcing (the planet's sky there), else the climate
                    let c = *self.climate_of(i, k);
                    let wind = c.wind();
                    // moist air keeps coming in when the climate is wetter than saturation (rain, storms)
                    let relax_inflow = (dt / if c.humidity > 1.0 { 400.0 } else { 1800.0 }).min(1.0);
                    let ci = self.idx(i, j, k);
                    // gusts: noise carried along with the grid's mean wind (see `gust_wind`)
                    let gx = i as f32 / self.nx as f32 * px as f32 - mean[0] * t / gust_scale;
                    let gz = k as f32 / self.nz as f32 * pz as f32 - mean[1] * t / gust_scale;
                    let gy = j as f32 * 0.3 + t / 25.0;
                    let g1 = noise(gx, gy, gz, px.max(pz), self.seed);
                    let g2 = noise(gx + 7.3, gy + 3.1, gz - 2.2, px.max(pz), self.seed ^ 0x9e37);
                    let gust = c.gusts * c.wind_speed.max(0.8) * 0.6;
                    let f = self.profile(j);
                    let tu = wind[0] * f + g1 * gust;
                    let tv = wind[1] * f + g2 * gust;
                    self.u[ci] += (tu - self.u[ci]) * relax_wind;
                    self.v[ci] += (tv - self.v[ci]) * relax_wind;
                    // the air mass drifts back towards the climate
                    let (ct, cq) = self.climate_air(i, k, j);
                    self.t[ci] += (ct - self.t[ci]) * relax_climate;
                    self.q[ci] += (cq - self.q[ci]) * relax_inflow;
                    if j == 0 {
                        // the ground: warmer and cooler patches that stay put
                        let patch = noise(i as f32 * 0.25, 0.5, k as f32 * 0.25, (self.nx / 4).max(1) as i32, self.seed ^ 0x51ed);
                        // a cumulus's shade takes most of the sun off the ground under it
                        let sun = self.sun * (1.0 - SHADE_SUN * self.shade.get(k * self.nx + i).copied().unwrap_or(0.0));
                        let ground_t = c.temperature + c.heating * (0.3 + 0.7 * sun) + patch * (0.6 + 0.4 * c.heating.abs());
                        self.t[ci] += (ground_t - self.t[ci]) * relax_ground;
                        let qs = saturation(ground_t, self.pressure(i, k, 0));
                        let target = c.wetness * qs;
                        if target > self.q[ci] {
                            self.q[ci] += (target - self.q[ci]) * relax_moist;
                        }
                        // friction
                        self.u[ci] *= 1.0 - (dt / 120.0).min(0.5);
                        self.v[ci] *= 1.0 - (dt / 120.0).min(0.5);
                    }
                }
            }
        }
    }

    fn advect(&mut self, dt: f32) {
        let (nx, ny, nz) = (self.nx, self.ny, self.nz);
        let mut out: [Vec<f32>; 7] = std::array::from_fn(|_| vec![0.0; nx * ny * nz]);
        for k in 0..nz {
            for j in 0..ny {
                for i in 0..nx {
                    let c = self.idx(i, j, k);
                    let bx = i as f32 - self.u[c] * dt / self.cell[0];
                    let by = j as f32 - self.w[c] * dt / self.cell[1];
                    let bz = k as f32 - self.v[c] * dt / self.cell[2];
                    // Open edges (with forcing): air from beyond the grid in x or z is the planet's air
                    // at the nearest edge column, not the air from the far side (which wrapping would give)
                    if self.forcing.is_some() && (bx < 0.0 || bx > (nx - 1) as f32 || bz < 0.0 || bz > (nz - 1) as f32) {
                        // a fresh strip from the neighbour on the side the air comes through is the
                        // real air there (E5a): its column along the edge, at this level
                        if let Some((s, side)) = self.fresh_inflow(bx, bz) {
                            let along = if side < 2 { bz } else { bx };
                            let a = along.round().clamp(0.0, f32::from(s.n.saturating_sub(1))) as usize;
                            let (n, ny) = (usize::from(s.n), self.ny);
                            for (f, o) in out.iter_mut().enumerate() {
                                o[c] = s.fields[(f * ny + j) * n + a];
                            }
                            continue;
                        }
                        let (ei, ek) = self.nearest_column(bx, bz);
                        let (et, eq) = self.climate_air(ei, ek, j);
                        let wind = self.climate_of(ei, ek).wind();
                        let f = self.profile(j);
                        out[0][c] = wind[0] * f;
                        out[1][c] = wind[1] * f;
                        out[2][c] = 0.0;
                        out[3][c] = et;
                        out[4][c] = eq;
                        out[5][c] = 0.0;
                        out[6][c] = 0.0;
                        continue;
                    }
                    out[0][c] = self.sample_field(&self.u, bx, by, bz);
                    out[1][c] = self.sample_field(&self.v, bx, by, bz);
                    out[2][c] = self.sample_field(&self.w, bx, by, bz);
                    out[3][c] = self.sample_field(&self.t, bx, by, bz);
                    out[4][c] = self.sample_field(&self.q, bx, by, bz);
                    out[5][c] = self.sample_field(&self.qc, bx, by, bz);
                    // rain also falls
                    let ry = j as f32 - (self.w[c] - RAIN_FALL) * dt / self.cell[1];
                    // from above the grid falls only a cumulus's shower
                    out[6][c] = if ry > (ny - 1) as f32 { self.rain_in(i, k) } else { self.sample_field(&self.qr, bx, ry, bz) };
                }
            }
        }
        let [u, v, w, t, q, qc, qr] = out;
        self.u = u;
        self.v = v;
        self.w = w;
        self.t = t;
        self.q = q;
        self.qc = qc;
        self.qr = qr;
        // rain in the bottom layer falls out onto the ground: its rate is the flux there
        // (kg/m² a second is mm a second)
        for k in 0..nz {
            for i in 0..nx {
                let c = self.idx(i, 0, k);
                self.rain[k * nx + i] = self.qr[c] * RAIN_FALL * RHO * 3600.0 * CLOUD_ABOVE;
                let frac = (RAIN_FALL * dt / self.cell[1]).min(1.0);
                self.qr[c] *= 1.0 - frac;
            }
        }
    }

    /// Snow builds on the ground in cold rain and melts in warm air: cover (0-1) per column,
    /// from the lowest layer's air and the rain falling there.
    fn snowpack(&mut self, dt: f32) {
        for k in 0..self.nz {
            for i in 0..self.nx {
                let t = self.t[self.idx(i, 0, k)];
                let col = k * self.nx + i;
                let rain = self.rain[col];
                let change = if t <= 0.5 && rain > 0.05 {
                    rain / SNOW_RAIN / SNOW_FILL_SECS * dt
                } else if t > 0.5 {
                    -(t - 0.5) * MELT_PER_DEG * dt
                } else {
                    0.0
                };
                let s = self.snow[col] + change;
                self.snow[col] = if s.is_finite() { s.clamp(0.0, 1.0) } else { 0.0 };
            }
        }
    }

    /// Works out the convection over the grid (step 0, before the forcing reads the shade): the
    /// warmest quarter of the air next to the ground is lifted through the air above the grid
    /// ([`sounding`]), as the first thermals rise off the warmest ground. Then the cumulus's shade
    /// is laid over the columns: smooth noise about a cloud's size, drifting on the wind aloft and
    /// slowly changing shape, cut so that `cover` of the columns are under it.
    fn update_convection(&mut self) {
        let (nx, nz) = (self.nx, self.nz);
        let mut warm: Vec<(f32, usize, usize)> = Vec::with_capacity(nx * nz);
        for k in 0..nz {
            for i in 0..nx {
                let c = self.idx(i, 0, k);
                warm.push((self.t[c] - self.climate_air(i, k, 0).0, i, k));
            }
        }
        // warmest first; ties by position, so the pick never depends on the sort
        warm.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        let take = (warm.len() / 4).max(1);
        let (mut t0, mut q0, mut et, mut eh, mut ep, mut eg) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        for &(_, i, k) in &warm[..take] {
            let c = self.idx(i, 0, k);
            let cl = self.climate_of(i, k);
            t0 += self.t[c];
            q0 += self.q[c];
            et += cl.temperature;
            eh += cl.humidity;
            ep += cl.pressure;
            eg += self.ground_of(i, k);
        }
        let n = take as f32;
        let heating = (0..nz).flat_map(|k| (0..nx).map(move |i| (i, k))).map(|(i, k)| self.climate_of(i, k).heating).sum::<f32>() / (nx * nz) as f32;
        let mixed = mixed_depth(self.sun, heating);
        self.convection = sounding(t0 / n, q0 / n, self.height(0), et / n, eh / n, mixed, ep / n, eg / n);

        let cover = self.convection.cover;
        if self.shade.len() != nx * nz {
            self.shade = vec![0.0; nx * nz];
        }
        if cover <= 0.0 {
            self.shade.iter_mut().for_each(|s| *s = 0.0);
            return;
        }
        // the shade drifts with the wind; the grid is smaller than one cloud, so it is often all in
        // the sun or all in the shade, and `cover` of the time under a cloud
        let [wu, wv] = self.gust_wind();
        let t = self.time as f32;
        let (ox, oz) = (self.origin[0] + self.forcing.as_ref().map_or(0.0, |f| f.corner[0] as f32 * BLOCK_M), self.origin[1] + self.forcing.as_ref().map_or(0.0, |f| f.corner[1] as f32 * BLOCK_M));
        let th = shade_threshold(cover);
        for k in 0..nz {
            for i in 0..nx {
                let x = ox + (i as f32 + 0.5) * self.cell[0] - wu * t;
                let z = oz + (k as f32 + 0.5) * self.cell[2] - wv * t;
                let v = cloud_noise(x, t, z, self.seed);
                self.shade[k * nx + i] = smoothstep(th - 0.03, th + 0.03, v);
            }
        }
    }

    /// The rain falling into the top of a column from a deep cumulus above the grid, kg/kg: the
    /// water that, falling out of the grid's bottom, rains `shower` mm/h (as `advect` measures it),
    /// under the cloud's shade only. It falls through the grid's air from there (evaporating in dry
    /// air, which cools it and so stills the thermals under the shower) and reaches the ground as
    /// `rain`.
    fn rain_in(&self, i: usize, k: usize) -> f32 {
        let shower = self.convection.shower;
        if !(shower > 0.0) {
            return 0.0;
        }
        shower / (RAIN_FALL * RHO * 3600.0 * CLOUD_ABOVE) * self.shade.get(k * self.nx + i).copied().unwrap_or(0.0)
    }

    /// The convection now (see [`Convection`]).
    pub fn convection(&self) -> Convection {
        self.convection
    }

    /// How much a cumulus shades the ground at a world position (m), 0 (sun) to 1.
    pub fn shade_at(&self, p: [f32; 3]) -> f32 {
        let [x, _, z] = self.to_cells(p);
        let (i, k) = self.nearest_column(x, z);
        self.shade.get(k * self.nx + i).copied().unwrap_or(0.0)
    }

    fn buoyancy(&mut self, dt: f32) {
        // thermals: over ground warmer than the layer's mean, in the sun, the air is drawn up
        // towards the convection's updraft (the projection then brings the air round down)
        let updraft = self.convection.updraft;
        let mut lift = vec![0.0f32; self.nx * self.nz];
        if updraft > 0.0 {
            let n = (self.nx * self.nz) as f32;
            let mean = (0..self.nz).flat_map(|k| (0..self.nx).map(move |i| (i, k))).map(|(i, k)| self.t[self.idx(i, 0, k)]).sum::<f32>() / n;
            for k in 0..self.nz {
                for i in 0..self.nx {
                    let col = k * self.nx + i;
                    let warm = ((self.t[self.idx(i, 0, k)] - mean) / 0.5).clamp(0.0, 1.0);
                    lift[col] = updraft * warm * (1.0 - self.shade.get(col).copied().unwrap_or(0.0));
                }
            }
        }
        let relax_lift = (dt / 5.0).min(1.0);
        for j in 0..self.ny {
            let (mut tm, mut qm, mut n) = (0.0, 0.0, 0.0);
            for k in 0..self.nz {
                for i in 0..self.nx {
                    let c = self.idx(i, j, k);
                    tm += self.t[c];
                    qm += self.q[c];
                    n += 1.0;
                }
            }
            let (tm, qm) = (tm / n, qm / n);
            for k in 0..self.nz {
                for i in 0..self.nx {
                    let c = self.idx(i, j, k);
                    let b = G * ((self.t[c] - tm) / (tm + 273.15) + 0.61 * (self.q[c] - qm) - self.qc[c] - self.qr[c]);
                    self.w[c] += b * dt;
                    // a thermal is strongest mid-way up the grid (the ground and the top are walls)
                    let want = lift[k * self.nx + i] * (std::f32::consts::PI * (j as f32 + 0.5) / self.ny as f32).sin();
                    if want > self.w[c] {
                        self.w[c] += (want - self.w[c]) * relax_lift;
                    }
                    // rising air cools as it expands, sinking air warms
                    self.t[c] -= DRY_LAPSE * self.w[c] * dt;
                    // nothing comes up through the ground or goes out of the top
                    if j == 0 && self.w[c] < 0.0 {
                        self.w[c] = 0.0;
                    }
                    if j == self.ny - 1 && self.w[c] > 0.0 {
                        self.w[c] = 0.0;
                    }
                }
            }
        }
    }

    /// Make the wind divergence-free: solve ∇²p = ∇·u by Jacobi iteration, then subtract ∇p.
    fn project(&mut self, iterations: usize) {
        let (nx, ny, nz) = (self.nx as i32, self.ny as i32, self.nz as i32);
        let [dx, dy, dz] = self.cell;
        // Without forcing the grid wraps in x and z. With forcing its edges are walls for the
        // pressure: a neighbour past an edge is the edge cell itself (no gradient there). Wrapping
        // would meet a planet tile's warm east edge with its cold west edge and drive a circulation
        // between them; the edges' air is set from the planet at every step (`force`, `advect`).
        let open = self.forcing.is_some();
        let at = |i: i32, j: i32, k: i32| -> Option<usize> {
            if j < 0 || j >= ny {
                None
            } else if open {
                Some(((k.clamp(0, nz - 1) * ny + j) * nx + i.clamp(0, nx - 1)) as usize)
            } else {
                Some(((k.rem_euclid(nz) * ny + j) * nx + i.rem_euclid(nx)) as usize)
            }
        };
        let len = self.u.len();
        let mut div = vec![0.0f32; len];
        for k in 0..nz {
            for j in 0..ny {
                for i in 0..nx {
                    let c = at(i, j, k).unwrap();
                    let uxp = self.u[at(i + 1, j, k).unwrap()];
                    let uxm = self.u[at(i - 1, j, k).unwrap()];
                    let vzp = self.v[at(i, j, k + 1).unwrap()];
                    let vzm = self.v[at(i, j, k - 1).unwrap()];
                    let wyp = at(i, j + 1, k).map_or(0.0, |n| self.w[n]);
                    let wym = at(i, j - 1, k).map_or(0.0, |n| self.w[n]);
                    div[c] = (uxp - uxm) / (2.0 * dx) + (vzp - vzm) / (2.0 * dz) + (wyp - wym) / (2.0 * dy);
                }
            }
        }
        let mut p = vec![0.0f32; len];
        let mut next = vec![0.0f32; len];
        let (ax, ay, az) = (1.0 / (dx * dx), 1.0 / (dy * dy), 1.0 / (dz * dz));
        for _ in 0..iterations {
            for k in 0..nz {
                for j in 0..ny {
                    for i in 0..nx {
                        let c = at(i, j, k).unwrap();
                        // the ground and the top are walls: the pressure there mirrors the cell's
                        let py = |n: Option<usize>| n.map_or(p[c], |n| p[n]);
                        let sum = ax * (p[at(i + 1, j, k).unwrap()] + p[at(i - 1, j, k).unwrap()])
                            + az * (p[at(i, j, k + 1).unwrap()] + p[at(i, j, k - 1).unwrap()])
                            + ay * (py(at(i, j + 1, k)) + py(at(i, j - 1, k)));
                        next[c] = (sum - div[c]) / (2.0 * ax + 2.0 * ay + 2.0 * az);
                    }
                }
            }
            std::mem::swap(&mut p, &mut next);
        }
        for k in 0..nz {
            for j in 0..ny {
                for i in 0..nx {
                    let c = at(i, j, k).unwrap();
                    let py = |n: Option<usize>| n.map_or(p[c], |n| p[n]);
                    self.u[c] -= (p[at(i + 1, j, k).unwrap()] - p[at(i - 1, j, k).unwrap()]) / (2.0 * dx);
                    self.v[c] -= (p[at(i, j, k + 1).unwrap()] - p[at(i, j, k - 1).unwrap()]) / (2.0 * dz);
                    self.w[c] -= (py(at(i, j + 1, k)) - py(at(i, j - 1, k))) / (2.0 * dy);
                }
            }
        }
    }

    fn moisture(&mut self, dt: f32) {
        for k in 0..self.nz {
            for j in 0..self.ny {
                for i in 0..self.nx {
                    let c = self.idx(i, j, k);
                    let p = self.pressure(i, k, j);
                    let t = self.t[c];
                    let tk = t + 273.15;
                    let qs = saturation(t, p);
                    let factor = 1.0 + LV * LV * qs / (CP * RV * tk * tk);
                    if self.q[c] > qs {
                        // condense into cloud or fog, warming the air
                        let d = (self.q[c] - qs) / factor;
                        self.q[c] -= d;
                        self.qc[c] += d;
                        self.t[c] += LV / CP * d;
                    } else if self.qc[c] > 0.0 {
                        // cloud in dry air evaporates, cooling it
                        let d = ((qs - self.q[c]) / factor).min(self.qc[c]);
                        self.q[c] += d;
                        self.qc[c] -= d;
                        self.t[c] -= LV / CP * d;
                    }
                    // cloud into rain (Kessler's scheme: autoconversion and accretion). The air
                    // here is 50 m deep where a real rain cloud is kilometres, so its rate is
                    // scaled up twentyfold to rain like one
                    let qc = self.qc[c];
                    let auto = if qc > 2e-4 { 2e-2 * (qc - 2e-4) } else { 0.0 };
                    let accrete = 2.2 * qc * self.qr[c].max(0.0).powf(0.875);
                    let to_rain = ((auto + accrete) * dt).min(qc);
                    self.qc[c] -= to_rain;
                    self.qr[c] += to_rain;
                    // rain evaporates falling through dry air
                    let rh = self.q[c] / qs;
                    if rh < 1.0 && self.qr[c] > 0.0 {
                        let d = (3e-4 * (1.0 - rh) * self.qr[c].sqrt() * dt).min(self.qr[c]).min((qs - self.q[c]).max(0.0));
                        self.qr[c] -= d;
                        self.q[c] += d;
                        self.t[c] -= LV / CP * d;
                    }
                    self.qc[c] = self.qc[c].max(0.0);
                    self.qr[c] = self.qr[c].max(0.0);
                    self.q[c] = self.q[c].max(0.0);
                }
            }
        }
    }

    /// Averages over the whole grid: temperature (°C), relative humidity, cloud water (g/m³),
    /// wind speed (m/s), rain (mm/h).
    pub fn summary(&self) -> [f32; 5] {
        let n = self.t.len() as f32;
        let mut s = [0.0f32; 5];
        for c in 0..self.t.len() {
            let (i, j, k) = (c % self.nx, (c / self.nx) % self.ny, c / (self.nx * self.ny));
            s[0] += self.t[c];
            s[1] += (self.q[c] / saturation(self.t[c], self.pressure(i, k, j))).min(1.0);
            s[2] += self.qc[c] * RHO * 1000.0;
            s[3] += (self.u[c] * self.u[c] + self.v[c] * self.v[c] + self.w[c] * self.w[c]).sqrt();
        }
        s[4] = self.rain.iter().sum::<f32>() / self.rain.len() as f32;
        [s[0] / n, s[1] / n, s[2] / n, s[3] / n, s[4]]
    }

    /// The whole state, quantised to bytes, for sending: a server sends these as keyframes.
    pub fn keyframe(&self) -> Keyframe {
        let q8 = |v: f32, lo: f32, hi: f32| (((v - lo) / (hi - lo)).clamp(0.0, 1.0) * 65535.0).round() as u16;
        let mut fields = Vec::with_capacity(self.t.len() * 7);
        for c in 0..self.t.len() {
            fields.push(q8(self.t[c], -60.0, 60.0));
            fields.push(q8(self.q[c].sqrt(), 0.0, 0.25));
            fields.push(q8(self.qc[c].sqrt(), 0.0, 0.12));
            fields.push(q8(self.qr[c].sqrt(), 0.0, 0.12));
            fields.push(q8(self.u[c], -60.0, 60.0));
            fields.push(q8(self.v[c], -60.0, 60.0));
            fields.push(q8(self.w[c], -60.0, 60.0));
        }
        Keyframe {
            climate: self.climate,
            time: self.time,
            sun: self.sun,
            size: [self.nx as u16, self.ny as u16, self.nz as u16],
            cell: self.cell,
            origin: self.origin,
            seed: self.seed,
            fields,
            rain: self.rain.iter().map(|r| q8(r.sqrt(), 0.0, 20.0)).collect(),
            ground: self.ground.iter().map(|g| q8(*g, 0.0, 1.0)).collect(),
            snow: self.snow.iter().map(|s| (s * 1000.0).round().clamp(0.0, 1000.0) as u16).collect(),
        }
    }

    /// Weather from a keyframe.
    pub fn from_keyframe(k: &Keyframe) -> Result<Weather, String> {
        let n = [k.size[0] as usize, k.size[1] as usize, k.size[2] as usize];
        let bad = || "a weather keyframe of the wrong size".to_string();
        let len = n[0].checked_mul(n[1]).and_then(|v| v.checked_mul(n[2])).ok_or_else(bad)?;
        let rain = n[0].checked_mul(n[2]).ok_or_else(bad)?;
        if len == 0 || len > 1 << 20 || k.fields.len() != len * 7 || k.rain.len() != rain || k.ground.len() != rain {
            return Err(bad());
        }
        // snow is one value a column, or none (protocol 13)
        if !k.snow.is_empty() && k.snow.len() != rain {
            return Err(bad());
        }
        let mut w = Weather::with_grid(k.climate.sane(), k.seed, n, k.cell, k.origin);
        let d = |b: u16, lo: f32, hi: f32| lo + (b as f32 / 65535.0) * (hi - lo);
        for c in 0..len {
            let f = &k.fields[c * 7..c * 7 + 7];
            w.t[c] = d(f[0], -60.0, 60.0);
            w.q[c] = d(f[1], 0.0, 0.25).powi(2);
            w.qc[c] = d(f[2], 0.0, 0.12).powi(2);
            w.qr[c] = d(f[3], 0.0, 0.12).powi(2);
            w.u[c] = d(f[4], -60.0, 60.0);
            w.v[c] = d(f[5], -60.0, 60.0);
            w.w[c] = d(f[6], -60.0, 60.0);
        }
        w.rain = k.rain.iter().map(|r| d(*r, 0.0, 20.0).powi(2)).collect();
        w.ground = k.ground.iter().map(|g| d(*g, 0.0, 1.0)).collect();
        if !k.snow.is_empty() {
            w.snow = k.snow.iter().map(|s| (*s).min(1000) as f32 / 1000.0).collect();
        }
        w.time = k.time;
        w.sun = k.sun;
        // the convection is not sent: it is worked out from the air, as each step does
        w.update_convection();
        Ok(w)
    }
}

/// A weather state for sending.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Keyframe {
    pub climate: Climate,
    pub time: f64,
    pub sun: f32,
    pub size: [u16; 3],
    pub cell: [f32; 3],
    pub origin: [f32; 2],
    pub seed: u32,
    pub fields: Vec<u16>,
    pub rain: Vec<u16>,
    /// how full the ground's dips are per column, 0-1 (protocol 8)
    pub ground: Vec<u16>,
    /// snow cover per column in thousandths of a block-depth, 0-1000; empty when there is none
    /// (protocol 13); [`Weather::keyframe`] fills it from the snow field.
    pub snow: Vec<u16>,
}

#[cfg(test)]
mod tests {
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
}


#[cfg(test)]
mod catch_up_tests {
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

}

#[cfg(test)]
mod convection_tests {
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
}
