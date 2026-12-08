//! How the walk feels: the speeds, the turn, the acceleration and the jump, and the pure rules
//! that use them. Set after the 2026-12-06 playtest, which found the walk slow and like skating
//! on ice (the velocity was set outright from the keys, and the turn was slow).
//!
//! Every speed here must stay inside the server's move check (`vox_core::moves`: 11 m/s
//! sideways and 9 m/s up, with the bank of seconds it allows), with room for the push from other
//! players (1 m/s). The tests check that.
//!
//! For playtesting without a rebuild, the native client reads `VOX_FEEL_<NAME>` once at start:
//! `WALK`, `RUN`, `FLY` (sideways, m/s), `FLY_UP` (up, m/s), `JUMP` (metres), `TURN` (the turn's
//! rate, per second), `ACCEL` and `DECEL` (m/s²). A value that does not parse is ignored, and a
//! value out of range is clamped: a speed never goes past [`MAX_GROUND`] (10.5 m/s), a climb
//! never past [`MAX_UP`] (8.5 m/s). The wasm client always uses the defaults.

use bevy::math::Vec2;
use std::sync::OnceLock;

/// Walking, running and flying sideways, m/s (the defaults; see [`Tuning`]).
pub const WALK: f32 = 4.5;
pub const RUN: f32 = 7.5;
pub const FLY: f32 = 9.0;
/// Flying up and down, m/s. Its own number: the server's climb budget is 9 m/s, below its
/// sideways 11.
pub const FLY_UP: f32 = 8.0;
/// A jump clears this many metres.
pub const JUMP_HEIGHT: f32 = 0.9;
/// How fast the body turns to face where it walks, per second (`1 - e^(-rate * dt)` of the way).
pub const TURN_RATE: f32 = 25.0;
/// Ground acceleration and deceleration, m/s². Stopping is quicker than starting, so the walk
/// is quick to answer and does not carry on like ice.
pub const ACCEL: f32 = 40.0;
pub const DECEL: f32 = 60.0;
/// In the air the speed changes this share as fast as on the ground.
pub const AIR_FACTOR: f32 = 0.35;
/// A biome's walking factor is never below this (its data may ask for less; see
/// `vox_core::biome::Rules`), so sand and snow are milder.
pub const BIOME_SPEED_FLOOR: f32 = 0.9;
/// Ground cover (grass, flowers) slows a walk to this share, and a crown to the next.
pub const COVER_SLOW: f32 = 0.9;
pub const CROWN_SLOW: f32 = 0.6;

/// The most a walk may be sped up to by an override, m/s (the move check allows 11 with the
/// push from others on top, which is 1 m/s).
pub const MAX_GROUND: f32 = 10.0;
/// The most a climb may be sped up to by an override, m/s.
pub const MAX_UP: f32 = 8.0;

/// The walk's numbers, read once. Defaults are the constants above.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    pub walk: f32,
    pub run: f32,
    pub fly: f32,
    pub fly_up: f32,
    pub jump: f32,
    pub turn: f32,
    pub accel: f32,
    pub decel: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning {
            walk: WALK,
            run: RUN,
            fly: FLY,
            fly_up: FLY_UP,
            jump: JUMP_HEIGHT,
            turn: TURN_RATE,
            accel: ACCEL,
            decel: DECEL,
        }
    }
}

/// The walk's numbers from `get` (a lookup of `VOX_FEEL_<NAME>`): a value that parses and is
/// finite is clamped to its range; anything else keeps the default. Pure, so the environment
/// is read only by [`tuning`].
pub fn tuned(get: impl Fn(&str) -> Option<String>) -> Tuning {
    let d = Tuning::default();
    let num = |name: &str, default: f32, lo: f32, hi: f32| {
        get(&format!("VOX_FEEL_{name}"))
            .and_then(|s| s.trim().parse::<f32>().ok())
            .filter(|x| x.is_finite())
            .map(|x| x.clamp(lo, hi))
            .unwrap_or(default)
    };
    Tuning {
        walk: num("WALK", d.walk, 0.5, MAX_GROUND),
        run: num("RUN", d.run, 0.5, MAX_GROUND),
        fly: num("FLY", d.fly, 0.5, MAX_GROUND),
        fly_up: num("FLY_UP", d.fly_up, 0.5, MAX_UP),
        jump: num("JUMP", d.jump, 0.2, 1.5),
        turn: num("TURN", d.turn, 1.0, 60.0),
        accel: num("ACCEL", d.accel, 5.0, 200.0),
        decel: num("DECEL", d.decel, 5.0, 200.0),
    }
}

/// The walk's numbers for this run. Read once, so a change needs a restart. The wasm client has
/// no environment and always uses the defaults.
pub fn tuning() -> &'static Tuning {
    static TUNING: OnceLock<Tuning> = OnceLock::new();
    TUNING.get_or_init(|| {
        #[cfg(not(target_arch = "wasm32"))]
        let get = |k: &str| std::env::var(k).ok();
        #[cfg(target_arch = "wasm32")]
        let get = |_: &str| None;
        tuned(get)
    })
}

/// A biome's walking factor, held at no less than [`BIOME_SPEED_FLOOR`].
pub fn biome_speed(factor: f32) -> f32 {
    factor.max(BIOME_SPEED_FLOOR)
}

/// The horizontal velocity one step on: from `v` toward `target` by at most `accel * dt` when
/// it speeds up in the direction it goes, and by at most `decel * dt` when it slows or turns.
/// It never overshoots, and lands on `target` once it is that near.
pub fn approach(v: Vec2, target: Vec2, accel: f32, decel: f32, dt: f32) -> Vec2 {
    let speeding_up = target.length() > v.length() && v.dot(target) >= 0.0;
    let rate = if speeding_up { accel } else { decel };
    let d = target - v;
    let max = rate * dt;
    let len = d.length();
    if len <= max { target } else { v + d * (max / len) }
}

/// Which clip the character plays: chosen from how the body really moves (see [`gait`]), so the
/// legs match the walk and not the keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gait {
    #[default]
    Idle,
    Walk,
    Run,
    /// in the air and rising or falling fast: the Fall clip, or the Jump clip if a model has no
    /// Fall
    Fall,
}

/// Below this ground speed, m/s, the character stands.
pub const IDLE_BELOW: f32 = 0.3;
/// Vertical speed, m/s, past which an airborne body is falling or jumping and not just stepping
/// off a ledge.
pub const FALL_ABOVE: f32 = 2.0;

/// The gait for a body that moves `ground_speed_mps` sideways, is `grounded` or not, moves
/// `vertical_mps` up (+) or down (-), and is `flying` or not. Returns the gait and the playback
/// rate of its clip (1 is the clip's own pace). Pure: the caller measures the speeds.
///
/// A walker in the air and not flying is falling when it moves up or down over
/// [`FALL_ABOVE`]. A flyer climbing or diving keeps the standing pose, as before; a flyer that
/// is level (or low) animates by its ground speed like a walker.
pub fn gait(ground_speed_mps: f32, grounded: bool, vertical_mps: f32, flying: bool) -> (Gait, f32) {
    let fast_vertical = vertical_mps.abs() > FALL_ABOVE;
    if !flying && !grounded && fast_vertical {
        return (Gait::Fall, 1.0);
    }
    if flying && fast_vertical {
        return (Gait::Idle, 1.0);
    }
    // a speed that is not a number stands still, so a bad measurement cannot start a stride
    let speed = if ground_speed_mps.is_finite() { ground_speed_mps.max(0.0) } else { 0.0 };
    if speed < IDLE_BELOW {
        (Gait::Idle, 1.0)
    } else if speed < (WALK + RUN) / 2.0 {
        (Gait::Walk, (speed / WALK).clamp(0.6, 1.6))
    } else {
        (Gait::Run, (speed / RUN).clamp(0.7, 1.5))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vox_core::moves::{MAX_RISE, MAX_SPEED};

    /// What the push from other players can add, m/s (`controls::PUSH_MAX`).
    const PUSH: f32 = 1.0;
    // the override's ceiling on its own is inside the check (checked at compile time)
    const _: () = assert!(MAX_GROUND < MAX_SPEED);
    // the push players give each other (controls.rs PUSH_MAX, 1 m) rides on top of a walk
    const _: () = assert!(MAX_GROUND + 1.0 <= MAX_SPEED);

    #[test]
    fn every_speed_stays_inside_the_move_check() {
        // the defaults with the push from others on top; the override's ceiling on its own (an
        // override at its ceiling can be pushed past it, and the check's bank of seconds covers that)
        for v in [WALK, RUN, FLY] {
            assert!(v + PUSH < MAX_SPEED, "{v} m/s with the push is more than the check allows");
        }
        for v in [FLY_UP, MAX_UP] {
            assert!(v < MAX_RISE, "{v} m/s up is more than the check allows");
        }
        // a jump's launch speed (sqrt(2 g h), at the default gravity) is inside the climb limit
        let launch = (2.0 * vox_core::moves::GRAVITY * JUMP_HEIGHT).sqrt();
        assert!(launch < MAX_RISE, "a jump launches at {launch} m/s");
    }

    #[test]
    fn the_defaults_are_inside_their_own_clamps() {
        let d = Tuning::default();
        assert_eq!(tuned(|_| None), d);
        assert!(d.walk <= MAX_GROUND && d.run <= MAX_GROUND && d.fly <= MAX_GROUND);
        assert!(d.fly_up <= MAX_UP);
        assert_eq!(tuned(|_| Some("not a number".into())), d, "a value that does not parse keeps the default");
        assert_eq!(tuned(|_| Some("inf".into())), d, "a value that is not finite keeps the default");
    }

    #[test]
    fn overrides_parse_and_are_clamped() {
        let get = |k: &str| match k {
            "VOX_FEEL_WALK" => Some(" 5.5 ".to_string()),
            "VOX_FEEL_RUN" => Some("40".to_string()),
            "VOX_FEEL_FLY_UP" => Some("9.5".to_string()),
            "VOX_FEEL_JUMP" => Some("1.2".to_string()),
            "VOX_FEEL_DECEL" => Some("0.1".to_string()),
            _ => None,
        };
        let t = tuned(get);
        assert_eq!(t.walk, 5.5, "parsed, trimmed");
        assert_eq!(t.run, MAX_GROUND, "a speed never goes past 10.5 m/s");
        assert_eq!(t.fly_up, MAX_UP, "a climb never goes past 8.5 m/s");
        assert_eq!(t.jump, 1.2);
        assert_eq!(t.decel, 5.0, "clamped to its floor");
        assert_eq!(t.fly, FLY, "not set: the default");
    }

    #[test]
    fn approach_reaches_the_target_and_never_overshoots() {
        let target = Vec2::new(0.0, 4.5);
        let mut v = Vec2::ZERO;
        for _ in 0..200 {
            v = approach(v, target, ACCEL, DECEL, 0.01);
            assert!(v.length() <= target.length() + 1e-5, "overshot: {v:?}");
        }
        assert_eq!(v, target);
    }

    #[test]
    fn approach_stops_faster_than_it_starts() {
        let dt = 0.01;
        let steps_to = |from: Vec2, to: Vec2, accel: f32, decel: f32| {
            let mut v = from;
            let mut n = 0;
            while v.distance(to) > 1e-5 && n < 10_000 {
                v = approach(v, to, accel, decel, dt);
                n += 1;
            }
            n
        };
        let up = steps_to(Vec2::ZERO, Vec2::new(0.0, WALK), ACCEL, DECEL);
        let down = steps_to(Vec2::new(0.0, WALK), Vec2::ZERO, ACCEL, DECEL);
        assert!(down < up, "stopping took {down} steps, starting {up}");
    }

    #[test]
    fn a_turn_slows_before_it_comes_round() {
        // a quarter turn at full speed: the speed drops on the way, it is not kept
        let v = Vec2::new(WALK, 0.0);
        let next = approach(v, Vec2::new(0.0, WALK), ACCEL, DECEL, 0.05);
        assert!(next.length() < WALK, "the turn took no speed: {next:?}");
        assert!(next.y > 0.0, "the turn made no progress: {next:?}");
    }

    #[test]
    fn a_biome_is_never_slower_than_the_floor() {
        assert_eq!(biome_speed(0.2), BIOME_SPEED_FLOOR);
        assert_eq!(biome_speed(0.75), BIOME_SPEED_FLOOR);
        assert_eq!(biome_speed(1.0), 1.0);
    }

    #[test]
    fn standing_still_is_idle_at_normal_pace() {
        assert_eq!(gait(0.0, true, 0.0, false), (Gait::Idle, 1.0));
        assert_eq!(gait(0.2, true, 0.0, false), (Gait::Idle, 1.0), "under 0.3 m/s stands");
        assert_eq!(gait(f32::NAN, true, 0.0, false), (Gait::Idle, 1.0), "a bad speed stands");
    }

    #[test]
    fn a_slow_walk_plays_walk_at_its_own_pace() {
        assert_eq!(gait(WALK, true, 0.0, false), (Gait::Walk, 1.0));
        // a crawl is slowed to the clip's floor, not stretched further
        assert_eq!(gait(1.0, true, 0.0, false), (Gait::Walk, 0.6));
        // the rate follows the measured speed
        let (g, rate) = gait(3.6, true, 0.0, false);
        assert_eq!(g, Gait::Walk);
        assert!((rate - 0.8).abs() < 1e-5, "rate {rate}");
    }

    #[test]
    fn running_starts_halfway_between_walk_and_run() {
        let half = (WALK + RUN) / 2.0;
        assert_eq!(gait(half - 0.01, true, 0.0, false).0, Gait::Walk);
        assert_eq!(gait(half, true, 0.0, false).0, Gait::Run);
        let (g, rate) = gait(RUN, true, 0.0, false);
        assert_eq!((g, rate), (Gait::Run, 1.0));
        assert_eq!(gait(20.0, true, 0.0, false), (Gait::Run, 1.5), "the run's rate is capped");
    }

    #[test]
    fn a_body_in_the_air_and_falling_or_rising_fast_plays_fall() {
        assert_eq!(gait(0.0, false, -5.0, false), (Gait::Fall, 1.0));
        assert_eq!(gait(3.0, false, 3.0, false), (Gait::Fall, 1.0), "a jump keeps its fall whatever the speed");
        // over the ground and not moving up or down fast: the ground rule
        assert_eq!(gait(WALK, false, 1.0, false).0, Gait::Walk, "a step off a ledge is not a fall");
        // on the ground a vertical speed is not a fall
        assert_eq!(gait(0.0, true, -5.0, false), (Gait::Idle, 1.0));
    }

    #[test]
    fn a_flyer_low_and_level_animates_by_ground_speed() {
        assert_eq!(gait(WALK, false, 0.5, true), (Gait::Walk, 1.0));
        assert_eq!(gait(0.0, false, 0.0, true), (Gait::Idle, 1.0));
        assert_eq!(gait(FLY, false, 0.0, true).0, Gait::Run, "flying fast and level runs");
    }

    #[test]
    fn a_flyer_climbing_or_diving_stands() {
        assert_eq!(gait(RUN, false, 6.0, true), (Gait::Idle, 1.0));
        assert_eq!(gait(RUN, false, -6.0, true), (Gait::Idle, 1.0));
        // flying is never a fall, however fast it drops
        assert_ne!(gait(0.0, false, -8.0, true).0, Gait::Fall);
    }
}
