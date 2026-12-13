//! The station in orbit drawn in a planet's sky (docs/design/sky-station.md): where it is over the
//! player, how big it looks, which way it faces and whether the sun lights it. The orbit itself is
//! `vox_core::planet::station`'s; this is display only, plain `f32`/`f64` trigonometry.
//!
//! Two places see it. On a planet's tile it passes over on its orbit ([`planet_station`]). Falling
//! from the Orbit world to the planet below it hangs straight overhead, shrinking as you fall away
//! from it ([`descent_station`]).

use bevy::prelude::*;
use vox_core::planet::Planet;
use vox_core::planet::station::{PLANET_KM, StationSpec, turn};
use vox_core::terrain::TILE;

/// The station in the sky this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StationView {
    /// towards its middle (y up, east +x, south +z)
    pub dir: Vec3,
    /// its drawn half-span as an angle, radians
    pub radius: f32,
    /// along its truss (the long axis, east to west in the Orbit world), in the sky's frame
    pub axis: Vec3,
    /// its deck's normal, away from the planet: the side you see from the ground is its underside
    pub up: Vec3,
    /// where it is, km, from the planet's middle, in the same frame (the ground the eye stands on
    /// is at y = `PLANET_KM`): for the planet's shadow ([`sunlit`])
    pub pos_km: Vec3,
    /// how much of it the air lets through, 0-1: it fades into the haze as it nears the horizon
    pub clear: f32,
}

/// Blocks per km.
fn blocks_per_km() -> f64 {
    1000.0 / f64::from(vox_core::BLOCK_M)
}

/// The station over map column `(x, z)` (blocks) at planet time `t` (or at `pinned`, a share of
/// its turn set by hand), or None when the planet lists none or it is below the horizon.
pub fn planet_station(planet: &Planet, x: i32, z: i32, t: f64, pinned: Option<f64>) -> Option<StationView> {
    let spec = planet.params.station.as_ref()?;
    // the eye's offset from the middle of the tile the track crosses, km (east wraps round)
    let width = f64::from(planet.size[0]) * f64::from(TILE);
    let hx = f64::from(spec.over[0]) * f64::from(TILE) + f64::from(TILE) / 2.0;
    let hz = f64::from(spec.over[1]) * f64::from(TILE) + f64::from(TILE) / 2.0;
    let mut dx = f64::from(x) - hx;
    if width > 0.0 {
        dx = (dx + width / 2.0).rem_euclid(width) - width / 2.0;
    }
    let dz = f64::from(z) - hz;
    let eye = [dx / blocks_per_km(), PLANET_KM, dz / blocks_per_km()];
    orbit_view(spec, eye, pinned.unwrap_or_else(|| turn(spec, t)))
}

/// Where the station of `spec` is seen from `eye` (km, the planet's middle at the origin, the
/// tile it hangs over straight up the y axis) a share `turn` of its orbit past that tile.
pub fn orbit_view(spec: &StationSpec, eye: [f64; 3], turn: f64) -> Option<StationView> {
    let h = PLANET_KM + f64::from(spec.alt_km);
    let th = turn * std::f64::consts::TAU;
    // the way the track runs over the tile: north is -z, east +x
    let head = f64::from(spec.heading_deg).to_radians();
    let along = [head.sin(), 0.0, -head.cos()];
    let pos = [h * th.sin() * along[0], h * th.cos(), h * th.sin() * along[2]];
    let v = [pos[0] - eye[0], pos[1] - eye[1], pos[2] - eye[2]];
    let dist = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if dist <= 0.0 {
        return None;
    }
    let dir = Vec3::new((v[0] / dist) as f32, (v[1] / dist) as f32, (v[2] / dist) as f32);
    let radius = (f64::from(spec.span_m) / 2000.0 / dist) as f32;
    // under the horizon the planet hides it (the eye stands on the ground, near the tile)
    if dir.y < -radius {
        return None;
    }
    let up = Vec3::new((pos[0] / h) as f32, (pos[1] / h) as f32, (pos[2] / h) as f32);
    // the truss across the track, as a station's solar wings face across its way
    let travel = Vec3::new(along[0] as f32, 0.0, along[2] as f32);
    let axis = up.cross(travel).normalize_or(Vec3::X);
    let clear = smooth(-0.01, 0.12, dir.y);
    Some(StationView { dir, radius, axis, up, pos_km: Vec3::new(pos[0] as f32, pos[1] as f32, pos[2] as f32), clear })
}

/// Falling from the Orbit world (`"planet_below"`): the station straight over where it hangs,
/// `alt_km` up, the eye at altitude `alt` (km) and `(x, z)` blocks across the Orbit world from its
/// middle. None while you stand on it (within half a kilometre).
pub fn descent_station(spec: &StationSpec, alt: f32, x: f32, z: f32) -> Option<StationView> {
    let up_km = f32::from(spec.alt_km) - alt;
    if up_km < 0.5 {
        return None;
    }
    let km = vox_core::BLOCK_M / 1000.0;
    let v = Vec3::new(-x * km, up_km, -z * km);
    let dist = v.length();
    let dir = v / dist;
    let radius = spec.span_m as f32 / 2000.0 / dist;
    // its real size (85 m each way from the middle), not the drawn one, when that is bigger
    let radius = radius.min(0.0855 / dist);
    let ground = Vec3::new(0.0, PLANET_KM as f32 + alt, 0.0);
    Some(StationView { dir, radius, axis: Vec3::X, up: Vec3::Y, pos_km: ground + v, clear: 1.0 })
}

/// How much of the station the sun lights, 0 (in the planet's shadow) to 1, with the sun towards
/// `sun` in the same frame as `pos_km`. The shadow's edge is softened over 60 km of air.
pub fn sunlit(pos_km: Vec3, sun: Vec3) -> f32 {
    let s = sun.normalize_or(Vec3::Y);
    let along = pos_km.dot(s);
    if along >= 0.0 {
        return 1.0;
    }
    let off = (pos_km - s * along).length();
    smooth(PLANET_KM as f32, PLANET_KM as f32 + 60.0, off)
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> StationSpec {
        StationSpec { over: [10, 10], heading_deg: 90, ..Default::default() }
    }

    const EYE: [f64; 3] = [0.0, PLANET_KM, 0.0];

    #[test]
    fn overhead_at_the_start_of_a_turn() {
        let v = orbit_view(&spec(), EYE, 0.0).expect("up");
        assert!(v.dir.y > 0.999, "{:?}", v.dir);
        // 20 km drawn from 250 km: 4.6 degrees across
        assert!((v.radius.to_degrees() * 2.0 - 4.58).abs() < 0.02, "{}", v.radius.to_degrees());
        assert!(v.up.y > 0.999);
        // heading east, its truss lies north to south
        assert!(v.axis.z.abs() > 0.999, "{:?}", v.axis);
    }

    #[test]
    fn it_rises_and_sets_along_its_heading() {
        // a little after the tile it is east of the zenith (heading east), lower and smaller
        let v = orbit_view(&spec(), EYE, 0.02).expect("still up");
        assert!(v.dir.x > 0.5 && v.dir.y > 0.0 && v.dir.y < 0.85, "{:?}", v.dir);
        assert!(v.radius < orbit_view(&spec(), EYE, 0.0).unwrap().radius);
        // just before the tile, west
        let w = orbit_view(&spec(), EYE, 0.98).expect("up");
        assert!(w.dir.x < -0.5);
        // round the far side of the planet, gone
        assert!(orbit_view(&spec(), EYE, 0.5).is_none());
        assert!(orbit_view(&spec(), EYE, 0.06).is_none(), "past the horizon at 15.8 degrees of arc");
    }

    #[test]
    fn the_planet_shadows_it_at_night() {
        let v = orbit_view(&spec(), EYE, 0.0).unwrap();
        assert_eq!(sunlit(v.pos_km, Vec3::Y), 1.0, "noon");
        assert_eq!(sunlit(v.pos_km, -Vec3::Y), 0.0, "midnight");
        // just after sunset on the ground the station, 250 km up, still has the sun
        let dusk = Vec3::new(1.0, -0.15, 0.0).normalize();
        assert!(sunlit(v.pos_km, dusk) > 0.99);
    }

    #[test]
    fn falling_away_from_it_it_shrinks_overhead() {
        let s = StationSpec::default();
        assert!(descent_station(&s, 250.0, 0.0, 0.0).is_none(), "standing on it");
        let near = descent_station(&s, 248.0, 0.0, 0.0).unwrap();
        let far = descent_station(&s, 50.0, 0.0, 0.0).unwrap();
        assert!(near.dir.y > 0.999 && far.dir.y > 0.999);
        assert!(near.radius > far.radius * 10.0);
    }

    #[test]
    fn a_planet_without_one_draws_none() {
        let p = Planet::new(7, [8, 8], Default::default()).unwrap();
        assert!(planet_station(&p, 0, 0, 0.0, Some(0.0)).is_none());
    }
}
