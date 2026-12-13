//! A station in orbit over a planet, seen from its ground: the Orbit world (data/worlds/orbit) as a
//! body in Home's sky (docs/design/sky-station.md). A planet lists it in `planet.ron`
//! ([`Params::station`]); a planet that lists none draws no station.
//!
//! The model. The station goes round on a circle `alt_km` over a sphere of [`PLANET_KM`], one turn
//! every `period_s` real seconds, and its ground track crosses the tile it hangs over (`over`,
//! where its Planet Gate and the fall land) heading `heading_deg` from north. The map is far
//! smaller than the sphere the sky draws (a planet of 200 tiles is 51 km across), so the track is
//! held over that tile on every turn: everyone on the planet sees the same passes, the station
//! rising, crossing nearly overhead and setting, then gone below the horizon until the next turn.
//!
//! Only where it is in its orbit lives here ([`turn`], a pure function of planet time, like the
//! moons'); where that puts it in the sky, how big it looks and whether the sun lights it are
//! display only (`vox-world::outdoors::planet_station`).

use serde::{Deserialize, Serialize};

/// The planet's radius the sky draws (km), as `sky.wesl`'s `PLANET_KM`.
pub const PLANET_KM: f64 = 6371.0;

/// The station as `planet.ron` lists it. Every number is whole and clamped by
/// [`StationSpec::sane`].
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct StationSpec {
    /// Its name, for people (logs, a map). At most 32 characters are kept.
    pub name: String,
    /// The tile `[i, j]` its ground track crosses, the one it hangs over.
    pub over: [i32; 2],
    /// Its height over the ground, km. Range 100..=2000.
    pub alt_km: u16,
    /// One turn of its orbit, real seconds. Range 60..=86_400.
    pub period_s: u32,
    /// The way its ground track runs, degrees clockwise from north. Range 0..=359.
    pub heading_deg: u16,
    /// Where it is in its orbit at the epoch, thousandths of a turn past the tile it hangs over.
    /// Range 0..=999.
    pub start_permille: u16,
    /// How wide it is drawn, metres across (the real station is about 170 m; a sky body that size
    /// would be a speck). Range 100..=50_000.
    pub span_m: u32,
}

impl Default for StationSpec {
    fn default() -> Self {
        StationSpec {
            name: String::new(),
            over: [0, 0],
            alt_km: 250,
            period_s: 540,
            heading_deg: 60,
            start_permille: 0,
            span_m: 20000,
        }
    }
}

impl StationSpec {
    /// This station with every number clamped to its range (see the field docs).
    pub fn sane(self) -> StationSpec {
        StationSpec {
            name: self.name.chars().filter(|c| !c.is_control()).take(32).collect(),
            over: self.over,
            alt_km: self.alt_km.clamp(100, 2000),
            period_s: self.period_s.clamp(60, 86_400),
            heading_deg: self.heading_deg.min(359),
            start_permille: self.start_permille.min(999),
            span_m: self.span_m.clamp(100, 50_000),
        }
    }
}

/// Where the station is in its orbit at planet time `t` (seconds): the share of a turn past the
/// tile it hangs over, 0 (overhead there) to 1.
pub fn turn(spec: &StationSpec, t: f64) -> f64 {
    (t / f64::from(spec.period_s) + f64::from(spec.start_permille) / 1000.0).rem_euclid(1.0)
}

/// The share of each turn the station is above the horizon somewhere over the tile it hangs over:
/// the arc where the planet does not hide it, `2 acos(R / (R + h))` of a full turn.
pub fn visible_share(spec: &StationSpec) -> f64 {
    let r = PLANET_KM;
    2.0 * (r / (r + f64::from(spec.alt_km))).acos() / std::f64::consts::TAU
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_counts_from_the_tile_and_wraps() {
        let s = StationSpec::default();
        assert_eq!(turn(&s, 0.0), 0.0);
        assert!((turn(&s, 270.0) - 0.5).abs() < 1e-12);
        assert!((turn(&s, 540.0 * 7.0 + 54.0) - 0.1).abs() < 1e-9);
        assert!(turn(&s, -54.0) > 0.89, "before the epoch it is still in [0, 1)");
        let later = StationSpec { start_permille: 250, ..s };
        assert!((turn(&later, 0.0) - 0.25).abs() < 1e-12);
    }

    #[test]
    fn numbers_are_clamped() {
        let s = StationSpec { alt_km: 1, period_s: 1, heading_deg: 999, start_permille: 5000, span_m: 0, ..Default::default() }.sane();
        assert_eq!((s.alt_km, s.period_s, s.heading_deg, s.start_permille, s.span_m), (100, 60, 359, 999, 100));
    }

    #[test]
    fn at_250_km_it_is_up_for_about_a_tenth_of_each_turn() {
        // acos(6371 / 6621) is 15.8 degrees, the orbit sky's rim under eye level
        let v = visible_share(&StationSpec::default());
        assert!((v - 0.0878).abs() < 0.001, "{v}");
    }
}
