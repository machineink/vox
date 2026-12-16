//! Crossings between worlds (ADR 0004, `docs/decisions/0004-seamless-transitions.md`): how two
//! worlds' coordinates meet ([`Frame`]), how a crossing carries you on moving as you were
//! ([`Motion`], checked by [`Motion::sane`]), and what a doorway shows about where it leads
//! ([`DoorState`]).
//!
//! The world you leave works out the frame and your motion; the directory signs your motion
//! into the ticket ([`crate::auth::Ticket`]); the client is told both in
//! [`crate::wire::ToClient::Travel`] (and, ahead of time, the frame in
//! [`crate::wire::ToClient::Prepare`]), so it can draw the far side in place and arrive still
//! moving. Positions are in blocks; velocities in blocks a second.

use serde::{Deserialize, Serialize};

use crate::moves::{MAX_FALL, MAX_RISE, MAX_SPEED};

/// Farthest a frame may move a point, blocks (a billion: far past any world, but finite, so a
/// hostile frame can't make positions infinite).
pub const MAX_OFFSET: f32 = 1.0e9;

/// How the world you are in meets another: a point `p` here is `turn(p) + offset` there, where
/// `turn` is a rotation about y by `turn` radians (as `glam::Quat::from_rotation_y` applies it).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub offset: [f32; 3],
    /// radians about y
    pub turn: f32,
}

impl Frame {
    /// The two worlds share their coordinates.
    pub const SAME: Frame = Frame { offset: [0.0; 3], turn: 0.0 };

    /// Just moved, not turned (an atlas's tiles, a stack of worlds).
    pub fn moved(offset: [f32; 3]) -> Frame {
        Frame { offset, turn: 0.0 }
    }

    /// Finite, and moving points no farther than [`MAX_OFFSET`]: a frame from the network is
    /// checked with this before it is used.
    pub fn valid(&self) -> bool {
        self.turn.is_finite() && self.offset.iter().all(|v| v.is_finite() && v.abs() <= MAX_OFFSET)
    }

    /// A direction here (a velocity) as the same direction there.
    pub fn direction(&self, v: [f32; 3]) -> [f32; 3] {
        let (s, c) = self.turn.sin_cos();
        [c * v[0] + s * v[2], v[1], -s * v[0] + c * v[2]]
    }

    /// A point here as the same point there.
    pub fn point(&self, p: [f32; 3]) -> [f32; 3] {
        let d = self.direction(p);
        [d[0] + self.offset[0], d[1] + self.offset[1], d[2] + self.offset[2]]
    }

    /// A facing here (radians; forward is `(sin yaw, cos yaw)` on x and z, as the client has
    /// it) as the same facing there.
    pub fn facing(&self, yaw: f32) -> f32 {
        yaw + self.turn
    }
}

impl Default for Frame {
    fn default() -> Self {
        Frame::SAME
    }
}

/// How you were moving as you crossed: carried into the world you arrive in.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
pub struct Motion {
    /// blocks a second
    pub velocity: [f32; 3],
    /// which way you face, radians (forward is `(sin yaw, cos yaw)` on x and z)
    pub yaw: f32,
}

impl Motion {
    /// Standing still, facing `yaw`.
    pub fn still(yaw: f32) -> Motion {
        Motion { velocity: [0.0; 3], yaw }
    }

    /// Within what a player can really do (the same limits as the server's move check,
    /// [`crate::moves`]), in a world of blocks `block_size` metres across: sideways at most
    /// [`MAX_SPEED`], up at most [`MAX_RISE`], down at most [`MAX_FALL`] (metres a second). Not
    /// finite is still; the facing is brought into 0..2π. Motion from a client, or carried in a
    /// ticket, goes through this before anything uses it.
    pub fn sane(self, block_size: f32) -> Motion {
        let per_block = 1.0 / block_size.max(0.01);
        let v = if self.velocity.iter().all(|x| x.is_finite()) { self.velocity } else { [0.0; 3] };
        let flat = (v[0] * v[0] + v[2] * v[2]).sqrt();
        let most = MAX_SPEED * per_block;
        let k = if flat > most { most / flat } else { 1.0 };
        let y = v[1].clamp(-MAX_FALL * per_block, MAX_RISE * per_block);
        let yaw = if self.yaw.is_finite() { self.yaw.rem_euclid(std::f32::consts::TAU) } else { 0.0 };
        Motion { velocity: [v[0] * k, y, v[2] * k], yaw }
    }

    /// This motion as it is on the other side of `frame`.
    pub fn through(self, frame: &Frame) -> Motion {
        Motion { velocity: frame.direction(self.velocity), yaw: frame.facing(self.yaw) }
    }
}

/// What a doorway shows about where it leads (ADR 0004 decision 11). Each looks different in
/// colour and in motion. It describes only that doorway's own destination.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DoorState {
    /// not checked yet: today's faint look
    #[default]
    Unknown,
    /// running, and it will take you
    Open,
    /// stopped and starting (or its host is): you are held at the sill until it opens
    Waking,
    /// nothing answers: you bump back, "the way is closed"
    Unlinked,
    /// there, but not for you; the reason in general terms
    Restricted(Restriction),
}

/// Why a doorway is restricted, in general terms only.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restriction {
    /// a dungeon for a raid party you are not in
    Party,
    /// the world is full
    Full,
    /// the world needs you signed in
    SignIn,
}

impl DoorState {
    /// Whether walking into the doorway takes you through now.
    pub fn lets_through(self) -> bool {
        matches!(self, DoorState::Open | DoorState::Unknown)
    }

    /// The line shown close to the doorway, for a destination called `name`; None for an open
    /// or unchecked one.
    pub fn line(self, name: &str) -> Option<String> {
        match self {
            DoorState::Open | DoorState::Unknown => None,
            DoorState::Waking => Some(format!("The way to {name} is opening")),
            DoorState::Unlinked => Some(format!("The way to {name} is closed")),
            DoorState::Restricted(Restriction::Party) => Some(format!("The way to {name} is for a raid party")),
            DoorState::Restricted(Restriction::Full) => Some(format!("{name} is full")),
            DoorState::Restricted(Restriction::SignIn) => Some(format!("Sign in to go to {name}")),
        }
    }
}

/// The orbit world's descent below the station, in blocks: 8 km at a quarter metre a block. Falling
/// this far takes you from [`ORBIT_KM`] down to [`DESCENT_END_KM`] of true altitude (ADR 0004
/// decision 7).
pub const DESCENT_BLOCKS: i32 = 32_000;

/// The station's true altitude, km: where the descent starts (height 0).
pub const ORBIT_KM: f32 = 250.0;

/// The true altitude at the bottom of the descent, km: where `edge:down` leads on.
pub const DESCENT_END_KM: f32 = 2.0;

/// True altitude in km at height `y` (blocks) in the orbit world. The descent is compressed on a
/// log scale: each equal step down passes the same ratio of air, so you lose altitude fast where
/// the air is thin and more slowly as it thickens. Heights above the station count as
/// [`ORBIT_KM`], and below the descent as [`DESCENT_END_KM`]. For display only (the sky and the
/// horizon), so floats are fine.
pub fn descent_altitude_km(y: f32) -> f32 {
    let t = (-y / DESCENT_BLOCKS as f32).clamp(0.0, 1.0);
    ORBIT_KM * (DESCENT_END_KM / ORBIT_KM).powf(t)
}

/// The height in blocks at which the orbit world shows true altitude `km`: the inverse of
/// [`descent_altitude_km`]. Altitudes outside 2 to 250 km are clamped to the descent's ends.
pub fn descent_y(km: f32) -> f32 {
    let k = km.clamp(DESCENT_END_KM, ORBIT_KM);
    -(DESCENT_BLOCKS as f32) * (k / ORBIT_KM).ln() / (DESCENT_END_KM / ORBIT_KM).ln()
}

/// Where a trip to a planet from the Worlds menu leads ([`crate::wire::ToServer::GoWorld`]):
/// the planet's name as the menu shows it, its address as a level's doorway gives it (`":7783"`,
/// which the directory and the client read as they read a portal's), and the arrival point there,
/// blocks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanetWay {
    pub name: &'static str,
    pub url: &'static str,
    pub arrive: [f32; 3],
}

/// The planets the Worlds menu can take you to. The addresses and arrival points are the doorways'
/// (Orbit's doors to each planet, and the yard's station door to Orbit), so a trip from the menu
/// ends where a walk through the station would: the menu is a shortcut, not a new way in.
pub const PLANET_WAYS: [PlanetWay; 6] = [
    PlanetWay { name: "Home", url: ":7781", arrive: [0.0, 21.0, 19.0] },
    PlanetWay { name: "Tempest", url: ":7783", arrive: [17.0, 0.0, 0.0] },
    PlanetWay { name: "Ember", url: ":7782", arrive: [-27.0, 286.0, 0.0] },
    PlanetWay { name: "Lumen", url: ":7785", arrive: [0.0, 60.0, 6.0] },
    PlanetWay { name: "Moon", url: ":7786", arrive: [0.0, 316.0, -18.0] },
    PlanetWay { name: "Orbit", url: ":7784", arrive: [0.0, 0.0, -23.0] },
];

/// How long after arriving in a world a player may make one trip to any waypoint they found without
/// standing at one, seconds: choosing where to spawn (the owner's rule, 2026-12-16: any arrival, once).
pub const SPAWN_JUMP_S: f64 = 15.0;

/// The way to the planet called `name`, if there is one.
pub fn planet_way(name: &str) -> Option<&'static PlanetWay> {
    PLANET_WAYS.iter().find(|w| w.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, PI};

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-3)
    }

    #[test]
    fn a_frame_moves_and_turns_points_and_turns_directions_only() {
        let f = Frame { offset: [10.0, 0.0, 0.0], turn: FRAC_PI_2 };
        // a quarter turn takes +x to -z, as glam's rotation about y does
        assert!(close(f.direction([1.0, 0.0, 0.0]), [0.0, 0.0, -1.0]));
        assert!(close(f.point([1.0, 2.0, 0.0]), [10.0, 2.0, -1.0]));
        assert!(close(Frame::SAME.point([3.0, 4.0, 5.0]), [3.0, 4.0, 5.0]));
        assert!(close(Frame::moved([0.0, -5.0, 0.0]).direction([1.0, 2.0, 3.0]), [1.0, 2.0, 3.0]), "a move doesn't change a velocity");
    }

    #[test]
    fn a_facing_turns_with_the_frame_as_its_forward_direction_does() {
        for turn in [0.3, FRAC_PI_2, PI, -2.0] {
            let f = Frame { offset: [0.0; 3], turn };
            for yaw in [0.0f32, 1.0, -2.5] {
                let fwd = [yaw.sin(), 0.0, yaw.cos()];
                let there = f.facing(yaw);
                assert!(close(f.direction(fwd), [there.sin(), 0.0, there.cos()]), "turn {turn} yaw {yaw}");
            }
        }
    }

    #[test]
    fn a_frame_from_the_network_must_be_finite_and_near() {
        assert!(Frame::SAME.valid());
        assert!(!Frame { offset: [f32::NAN, 0.0, 0.0], turn: 0.0 }.valid());
        assert!(!Frame { offset: [0.0; 3], turn: f32::INFINITY }.valid());
        assert!(!Frame::moved([0.0, 2.0e9, 0.0]).valid());
    }

    #[test]
    fn motion_is_held_to_what_a_player_can_do() {
        let b = crate::BLOCK_M;
        let per = 1.0 / b;
        // a fast fall is kept up to the most a fall may be
        let fall = Motion { velocity: [0.0, -500.0 * per, 0.0], yaw: 0.0 }.sane(b);
        assert!((fall.velocity[1] + MAX_FALL * per).abs() < 1e-3);
        // sideways is scaled down along its own direction
        let side = Motion { velocity: [30.0 * per, 0.0, 40.0 * per], yaw: 0.0 }.sane(b);
        let flat = (side.velocity[0].powi(2) + side.velocity[2].powi(2)).sqrt();
        assert!((flat - MAX_SPEED * per).abs() < 1e-2);
        assert!((side.velocity[0] / side.velocity[2] - 0.75).abs() < 1e-4, "same direction");
        // rising is capped
        assert!((Motion { velocity: [0.0, 100.0 * per, 0.0], yaw: 0.0 }.sane(b).velocity[1] - MAX_RISE * per).abs() < 1e-3);
        // a walk is left alone
        let walk = Motion { velocity: [3.2 * per, 0.0, 0.0], yaw: 1.0 };
        assert_eq!(walk.sane(b), walk);
        // nonsense is still
        let bad = Motion { velocity: [f32::NAN, 1.0, 1.0], yaw: f32::INFINITY }.sane(b);
        assert_eq!(bad, Motion::still(0.0));
        assert!((Motion::still(-FRAC_PI_2).sane(b).yaw - 3.0 * FRAC_PI_2).abs() < 1e-5, "facing in 0..2π");
    }

    #[test]
    fn doorway_states_say_whether_you_go_through_and_why_not() {
        assert!(DoorState::Open.lets_through() && DoorState::Unknown.lets_through());
        assert!(!DoorState::Waking.lets_through() && !DoorState::Unlinked.lets_through());
        assert!(!DoorState::Restricted(Restriction::Full).lets_through());
        assert_eq!(DoorState::Open.line("the yard"), None);
        assert_eq!(DoorState::Unlinked.line("the yard").as_deref(), Some("The way to the yard is closed"));
        assert_eq!(DoorState::Restricted(Restriction::Party).line("the crypt").as_deref(), Some("The way to the crypt is for a raid party"));
    }

    #[test]
    fn the_descent_runs_from_the_station_to_two_km_on_a_log_scale() {
        assert!((descent_altitude_km(0.0) - 250.0).abs() < 1e-3);
        assert!((descent_altitude_km(-32_000.0) - 2.0).abs() < 1e-3);
        // halfway down (on a log scale) is the geometric mean of the two ends
        assert!((descent_altitude_km(-16_000.0) - (250.0f32 * 2.0).sqrt()).abs() < 1e-2);
        // outside the descent it is clamped
        assert_eq!(descent_altitude_km(100.0), 250.0);
        assert!((descent_altitude_km(-50_000.0) - 2.0).abs() < 1e-3);
        // the air thins up high, so the first 1000 blocks lose far more altitude than the last 1000
        let top = descent_altitude_km(0.0) - descent_altitude_km(-1_000.0);
        let bottom = descent_altitude_km(-31_000.0) - descent_altitude_km(-32_000.0);
        assert!(top > 10.0 * bottom, "top {top} bottom {bottom}");
    }

    #[test]
    fn descent_heights_and_altitudes_round_trip() {
        for y in [-32_000.0, -20_000.0, -1_000.0, -1.0, 0.0] {
            assert!((descent_y(descent_altitude_km(y)) - y).abs() < 0.05, "height {y}");
        }
        for km in [2.0, 10.0, 100.0, 250.0] {
            assert!((descent_altitude_km(descent_y(km)) - km).abs() < 1e-3 * km, "altitude {km}");
        }
        assert!((descent_y(250.0)).abs() < 1e-3);
        assert!((descent_y(1.0) + 32_000.0).abs() < 0.05, "below 2 km is the bottom");
        assert!((descent_y(300.0)).abs() < 1e-3, "above the station is the top");
    }

    #[test]
    fn planet_ways_are_distinct_and_found_by_name() {
        for (i, a) in PLANET_WAYS.iter().enumerate() {
            assert!(a.arrive.iter().all(|v| v.is_finite()));
            assert_eq!(planet_way(a.name), Some(a));
            for b in &PLANET_WAYS[i + 1..] {
                assert_ne!(a.name, b.name);
                assert_ne!(a.url, b.url);
            }
        }
        assert_eq!(planet_way("Nowhere"), None);
    }
}
