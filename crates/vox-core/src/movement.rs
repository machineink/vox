//! The walk step, pure and shared: one fixed step of a body's horizontal velocity, its fall and
//! its move through the blocks, and the push from other bodies. The client predicts with it and
//! the server replays with it, so the two cannot disagree about how a command moves a body.
//!
//! It reads nothing but its arguments: no world resource, no clock. The caller gives the
//! cells' boxes (`boxes`), the body's surroundings ([`MoveEnv`]) and the command ([`MoveCmd`]), and
//! gets the body, its velocities and whether it stands on something back in the [`MoveState`].
//!
//! The walk's numbers ([`Tuning`], [`AIR_FACTOR`], [`biome_speed`], [`approach`]) live here, written
//! with `[f32; 2]` where Bevy has `Vec2` since this crate has no engine; the client's `client::feel`
//! re-exports them, so client and server cannot drift apart.

use crate::Scale;
use crate::body::{Body, Contact, push_apart};
use crate::moves::Falling;
use crate::shape::Box16;
use crate::world::Cell;
use serde::{Deserialize, Serialize};

/// Steps a second. A command is one step long, so a client and a server that both run
/// [`step`] once a command agree on the time as well as the rules.
pub const STEP_HZ: u32 = 60;

/// One step's time, seconds.
const DT: f32 = 1.0 / STEP_HZ as f32;
/// The longest step [`step_dt`] takes, seconds: a longer (or not-a-number) `dt` is held to this
/// (or to none), so a bad frame time cannot throw a body across the world.
pub const MAX_DT: f32 = 0.05;

/// Walking, running and flying sideways, m/s (the defaults; see [`Tuning`]).
pub const WALK: f32 = 4.5;
pub const RUN: f32 = 7.5;
pub const FLY: f32 = 9.0;
/// Flying up and down, m/s.
pub const FLY_UP: f32 = 8.0;
/// A jump clears this many metres.
pub const JUMP_HEIGHT: f32 = 0.9;
/// How fast the body turns to face where it walks, per second.
pub const TURN_RATE: f32 = 25.0;
/// Ground acceleration and deceleration, m/s². Stopping is quicker than starting.
pub const ACCEL: f32 = 40.0;
pub const DECEL: f32 = 60.0;
/// In the air the speed changes this share as fast as on the ground.
pub const AIR_FACTOR: f32 = 0.35;
/// A biome's walking factor is never below this, so sand and snow are milder.
pub const BIOME_SPEED_FLOOR: f32 = 0.9;

/// How a body falls in water: no faster than this, m/s (a sinking pace), so a fall from the sky
/// into the sea ends in the sea, not on its floor at full speed.
pub const WATER_FALL: f32 = 4.0;

/// The walk's numbers. Defaults are the constants above.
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
        Tuning { walk: WALK, run: RUN, fly: FLY, fly_up: FLY_UP, jump: JUMP_HEIGHT, turn: TURN_RATE, accel: ACCEL, decel: DECEL }
    }
}

/// A biome's walking factor, held at no less than [`BIOME_SPEED_FLOOR`].
pub fn biome_speed(factor: f32) -> f32 {
    factor.max(BIOME_SPEED_FLOOR)
}

/// The horizontal velocity one step on: from `v` toward `target` by at most `accel * dt` when
/// it speeds up in the direction it goes, and by at most `decel * dt` when it slows or turns.
/// It never overshoots, and lands on `target` once it is that near.
pub fn approach(v: [f32; 2], target: [f32; 2], accel: f32, decel: f32, dt: f32) -> [f32; 2] {
    // plain sqrt (not hypot, a libm call) so client and server agree bit for bit
    let len = |a: [f32; 2]| (a[0] * a[0] + a[1] * a[1]).sqrt();
    let speeding_up = len(target) > len(v) && v[0] * target[0] + v[1] * target[1] >= 0.0;
    let rate = if speeding_up { accel } else { decel };
    let d = [target[0] - v[0], target[1] - v[1]];
    let max = rate * dt;
    let l = len(d);
    if l <= max { target } else { [v[0] + d[0] * (max / l), v[1] + d[1] * (max / l)] }
}

/// A body's motion between steps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoveState {
    pub body: Body,
    /// vertical speed, blocks a second
    pub vy: f32,
    /// the walk's own horizontal velocity (x, z), blocks a second, eased toward what the command
    /// asks; the push from others is not part of it
    pub move_v: [f32; 2],
    /// standing on something at the end of the last step
    pub grounded: bool,
}

/// One step's command: the direction asked and what is held. It crosses the wire in
/// `ToServer::Input`, so a received one is checked with `wire::sane_input`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveCmd {
    /// the direction on the ground (x, z) in 127ths, a length of at most 127 (see [`MoveCmd::quantise`])
    pub dir: [i8; 2],
    /// [`MoveCmd::JUMP`] and the others, or-ed together
    pub flags: u8,
}

impl MoveCmd {
    /// Jump, if standing on something.
    pub const JUMP: u8 = 1;
    /// Run, not walk.
    pub const RUN: u8 = 2;
    /// Fly: no gravity, through no ground but the blocks, at the flying speed.
    pub const FLY: u8 = 4;
    /// Fly up.
    pub const UP: u8 = 8;
    /// Fly down.
    pub const DOWN: u8 = 16;

    /// Is `flag` set?
    pub const fn has(self, flag: u8) -> bool {
        self.flags & flag != 0
    }

    /// A direction (length 1 is a full ask) as the bytes a command holds: each part in 127ths,
    /// rounded; a longer one is scaled down to length 1 first, and one that is not a number is
    /// no ask at all, so a bad value from the network cannot speed a body up.
    pub fn quantise(dir: [f32; 2]) -> [i8; 2] {
        if !dir.iter().all(|v| v.is_finite()) {
            return [0, 0];
        }
        let n = dir[0].hypot(dir[1]);
        let k = if n > 1.0 { 1.0 / n } else { 1.0 };
        dir.map(|v| (v * k * 127.0).round().clamp(-127.0, 127.0) as i8)
    }

    /// The direction the bytes of [`MoveCmd::quantise`] stand for. A byte of -128 (which
    /// `quantise` never makes) is read as -127, so a received command is never longer than 1
    /// on an axis.
    pub fn dequantise(dir: [i8; 2]) -> [f32; 2] {
        let d = dir.map(|v| f32::from(v.max(-127)) / 127.0);
        // a crafted (or rounded) diagonal can be longer than 1: never faster than straight on
        let n = (d[0] * d[0] + d[1] * d[1]).sqrt();
        if n > 1.0 { d.map(|v| v / n) } else { d }
    }
}

/// What a step needs to know about the body's surroundings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoveEnv {
    /// the world's fall
    pub falling: Falling,
    /// the biome's factor on gravity
    pub biome_gravity: f32,
    /// the biome's walking factor (held at [`BIOME_SPEED_FLOOR`] or more here)
    pub speed_factor: f32,
    /// the share of speed left in a crown or cover (1.0 for none); not used when flying
    pub slow: f32,
    /// in water deep enough to hold a fall to a sinking pace
    pub in_water: bool,
    /// the push from others, blocks a second (x, z), from [`push_from_others`]; not used when flying
    pub push: [f32; 2],
    pub tuning: Tuning,
    /// the world's block size in metres
    pub size: f32,
}

/// A fall held to a sinking pace ([`WATER_FALL`]) where the body is in water deep enough.
pub fn water_falling(f: Falling) -> Falling {
    Falling { terminal: f.terminal.min(WATER_FALL), ..f }
}

/// Vertical speed after one step of gravity, in blocks a second, never falling faster than the
/// world's terminal speed. `biome_gravity` is the biome's factor on gravity.
pub fn fall_step(vy: f32, falling: Falling, biome_gravity: f32, dt: f32, size: f32) -> f32 {
    (vy - falling.gravity * biome_gravity / size * dt).max(-falling.terminal / size)
}

/// One fixed step ([`STEP_HZ`]) of `s` under `cmd`: the walk's velocity eased toward what the
/// command asks (slower in the air), the jump, gravity, then the move through `boxes` (climbing
/// up to the player's step when standing), `vy` held at 0 on a vertical hit, and `grounded` taken
/// again from what is under the feet. `boxes` gives a cell's boxes, `None` for air, as
/// [`Body::travel_shaped`] reads them. Returns what the move ran into.
///
/// `boxes` is read for the whole step, so the ground check after the move sees the cells as the
/// caller built them before it. The old client loop rebuilt them after the move, which counted a
/// body that climbed out of a trunk it started inside as grounded one step sooner. That is
/// accepted: one step late, and the server's replay (A11) is to use this same closure form, so both agree.
pub fn step<'a>(s: &mut MoveState, cmd: MoveCmd, env: &MoveEnv, boxes: impl Fn(Cell) -> Option<&'a [Box16]>) -> Contact {
    step_dt(s, cmd, env, boxes, DT)
}

/// [`step`] for a step `dt` seconds long (the fixed step is this with `1 / STEP_HZ`; only tests call it
/// with another). `dt` is held between 0 and [`MAX_DT`]; one that is not a number is 0, so the
/// body does not move and its walk velocity does not ease, but a jump asked of a grounded body
/// still takes off (`vy` is set to the launch speed and `grounded` clears).
pub fn step_dt<'a>(s: &mut MoveState, cmd: MoveCmd, env: &MoveEnv, boxes: impl Fn(Cell) -> Option<&'a [Box16]>, dt: f32) -> Contact {
    let dt = if dt.is_finite() { dt.clamp(0.0, MAX_DT) } else { 0.0 };
    let (tune, size) = (&env.tuning, env.size);
    let fly = cmd.has(MoveCmd::FLY);
    let dir = MoveCmd::dequantise(cmd.dir);
    let falling = if env.in_water { water_falling(env.falling) } else { env.falling };

    let speed = if fly { tune.fly } else { (if cmd.has(MoveCmd::RUN) { tune.run } else { tune.walk }) * biome_speed(env.speed_factor) } / size;
    let slow = if fly { 1.0 } else { env.slow };
    let want = [dir[0] * speed * slow, dir[1] * speed * slow];
    // flying takes the ask at once; a walk eases toward it
    s.move_v = if fly {
        want
    } else {
        let air = if s.grounded { 1.0 } else { AIR_FACTOR };
        approach(s.move_v, want, tune.accel * air / size, tune.decel * air / size, dt)
    };
    let push = if fly { [0.0; 2] } else { env.push };
    let mut vel = [s.move_v[0] + push[0], 0.0, s.move_v[1] + push[1]];
    if fly {
        let up = i32::from(cmd.has(MoveCmd::UP)) - i32::from(cmd.has(MoveCmd::DOWN));
        vel[1] = up as f32 * tune.fly_up / size;
    } else {
        if s.grounded && cmd.has(MoveCmd::JUMP) {
            // the launch speed for the tuned height: at a fixed 60 Hz step the gravity step
            // below takes its share before the first move, so the peak is a few per cent short
            // of the tuned height
            s.vy = (2.0 * env.falling.gravity * tune.jump).sqrt() / size;
        }
        // a jump leaves the ground as fast anywhere, so where gravity is light it goes higher
        s.vy = fall_step(s.vy, falling, env.biome_gravity, dt, size);
        vel[1] = s.vy;
    }
    let step_up = if s.grounded && !fly { crate::body::Player::at(Scale::of(size).unwrap_or_default()).step_up } else { 0.0 };
    let contact = s.body.travel_shaped(&boxes, vel.map(|v| v * dt), step_up);
    if contact.hit[1] {
        s.vy = 0.0;
    }
    s.grounded = !fly && (contact.ground || (s.vy <= 0.0 && s.body.on_ground_shaped(&boxes)));
    contact
}

/// The most a body is pushed by the others, in metres a second, and the overlap it takes before
/// the push starts (a dead zone of 0.1 m, so players can stand close). In metres; a world reads
/// them in its own blocks.
pub const PUSH_MAX_M: f32 = 1.0;
pub const PUSH_DEAD_ZONE_M: f32 = 0.1;
/// Bodies farther apart than this are not looked at for a push (3 m).
pub const PUSH_REACH_M: f32 = 3.0;

/// The push (blocks a second, horizontal) the other bodies give `me` (id `my_id`): each one's
/// `push_apart`, summed and capped at [`PUSH_MAX_M`]. Positions are in blocks of `scale`. The
/// lower id breaks a tie when two stand on the same spot, so they part instead of moving together.
pub fn push_from_others(me: [f32; 3], my_id: u32, others: &[(u32, [f32; 3])], scale: Scale) -> [f32; 2] {
    let p = crate::body::Player::at(scale);
    let (push_max, dead, reach) = (scale.blocks(PUSH_MAX_M), scale.blocks(PUSH_DEAD_ZONE_M), scale.blocks(PUSH_REACH_M));
    let mut sum = [0.0f32; 2];
    for &(id, o) in others {
        // the cheap test first: nobody farther than 3 m away is looked at
        let (dx, dz) = (o[0] - me[0], o[2] - me[2]);
        if dx * dx + dz * dz > reach * reach {
            continue;
        }
        let [px, pz] = push_apart(me, o, 2.0 * p.half, dead, push_max, my_id < id, p.height);
        sum[0] += px;
        sum[1] += pz;
    }
    let n = sum[0].hypot(sum[1]);
    if n > push_max {
        sum = sum.map(|v| v * push_max / n);
    }
    sum
}

/// A push (blocks a second) as the bytes a pose carries it in ([`crate::pose::Felt`]): each part in
/// 127ths of [`PUSH_MAX_M`]. The client walks with what these bytes say ([`push_of`]), not with
/// what it worked out, so its walk and the server's take the same push to the last bit.
pub fn quantise_push(push: [f32; 2], scale: Scale) -> [i8; 2] {
    MoveCmd::quantise(push.map(|v| v / scale.blocks(PUSH_MAX_M)))
}

/// The push (blocks a second) of the bytes `q`, never more than [`PUSH_MAX_M`] whatever they are.
pub fn push_of(q: [i8; 2], scale: Scale) -> [f32; 2] {
    let v = q.map(|b| f32::from(b) / 127.0);
    let long = (v[0] * v[0] + v[1] * v[1]).sqrt().max(1.0);
    v.map(|c| c / long * scale.blocks(PUSH_MAX_M))
}

/// Metres past touching at which a body may still be taken to have given a push ([`may_push`]): its
/// places are known a few times a second, and it moved between them.
const PUSH_SLACK_M: f32 = 0.5;
/// Two bodies this near (metres) are on one spot: which side a push came from cannot be told, as the
/// places kept are a step or so apart.
const PUSH_SPOT_M: f32 = 0.2;

/// Whether a body at `o` can have pushed `me` along `push`: near enough to touch, on the same level,
/// and on the side the push comes from.
pub fn may_push(me: [f32; 3], o: [f32; 3], push: [f32; 2], scale: Scale) -> bool {
    let p = crate::body::Player::at(scale);
    let (dx, dz) = (me[0] - o[0], me[2] - o[2]);
    let near = 2.0 * p.half + scale.blocks(PUSH_SLACK_M);
    let on_top = dx * dx + dz * dz < scale.blocks(PUSH_SPOT_M).powi(2);
    (me[1] - o[1]).abs() <= p.height && dx * dx + dz * dz <= near * near && (on_top || dx * push[0] + dz * push[1] > 0.0)
}

/// The id an agent takes among the bodies a player is pushed off: `u32::MAX - 1 - agent`. Players
/// are numbered from 1 up, so this top of the range never meets one; it is never `u32::MAX`, which
/// stands for a player with no number yet. Saturating, so an agent id of `u32::MAX` gives 0
/// rather than wrapping.
pub fn push_id(agent: u32) -> u32 {
    (u32::MAX - 1).saturating_sub(agent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movement_a_claimed_push_needs_a_body_that_could_have_given_it() {
        let (me, s) = ([10.0, 0.0, 10.0], Scale::Quarter);
        let from_west = [1.0, 0.0];
        assert!(may_push(me, [8.0, 0.0, 10.0], from_west, s));
        assert!(!may_push(me, [12.0, 0.0, 10.0], from_west, s), "from the wrong side");
        assert!(!may_push(me, [11.0, 0.0, 10.0], from_west, s), "from the wrong side, close by");
        assert!(!may_push(me, [8.0, 12.0, 10.0], from_west, s), "from the floor above");
        assert!(!may_push(me, [0.0, 0.0, 10.0], from_west, s), "from out of reach");
        assert!(may_push(me, me, from_west, s), "on the same spot, any way");
        // what the shared rule gives is always one of these, and the bytes keep it
        for o in [[8.5, 0.0, 10.4], [10.3, 1.0, 9.0], [11.0, -1.0, 11.0]] {
            let v = push_from_others(me, 1, &[(2, o)], s);
            assert!(v != [0.0; 2] && may_push(me, o, v, s), "{o:?}: {v:?}");
            let back = push_of(quantise_push(v, s), s);
            assert!((0..2).all(|i| (back[i] - v[i]).abs() < 0.02), "{back:?} for {v:?}");
        }
    }

    const FULL: &[Box16] = &[Box16::FULL];
    const SLAB: &[Box16] = &[Box16::new([0, 0, 0], [16, 8, 16])];

    fn env() -> MoveEnv {
        MoveEnv {
            falling: Falling::default(),
            biome_gravity: 1.0,
            speed_factor: 1.0,
            slow: 1.0,
            in_water: false,
            push: [0.0; 2],
            tuning: Tuning::default(),
            size: crate::BLOCK_M,
        }
    }

    fn standing(pos: [f32; 3]) -> MoveState {
        MoveState { body: crate::body::Player::at(Scale::Quarter).body(pos), vy: 0.0, move_v: [0.0; 2], grounded: true }
    }

    /// Solid below y = 0.
    fn floor(c: Cell) -> Option<&'static [Box16]> {
        (c[1] < 0).then_some(FULL)
    }

    fn bits(s: &MoveState) -> Vec<u32> {
        let b = s.body;
        let mut v: Vec<u32> = b.pos.iter().chain([&b.half, &b.height, &s.vy, &s.move_v[0], &s.move_v[1]]).map(|f| f.to_bits()).collect();
        v.push(u32::from(s.grounded));
        v
    }

    #[test]
    fn movement_walk_reaches_speed_and_distance() {
        let (e, mut s) = (env(), standing([0.5, 0.0, 0.5]));
        let cmd = MoveCmd { dir: MoveCmd::quantise([0.0, 1.0]), flags: 0 };
        for _ in 0..STEP_HZ {
            step(&mut s, cmd, &e, floor);
        }
        let want = e.tuning.walk / e.size;
        assert!((s.move_v[1] - want).abs() <= 0.01 * want, "{} vs {want}", s.move_v[1]);
        assert_eq!(s.move_v[0], 0.0);
        // a hand calculation: a ramp of walk / accel seconds at half speed, then walk speed
        let t0 = e.tuning.walk / e.tuning.accel;
        let metres = 0.5 * e.tuning.walk * t0 + e.tuning.walk * (1.0 - t0);
        let walked = (s.body.pos[2] - 0.5) * e.size;
        assert!((walked - metres).abs() <= 0.05 * metres, "{walked} m vs {metres} m");
        assert!(s.grounded);
    }

    #[test]
    fn movement_run_is_faster_and_slow_cover_is_slower() {
        let go = |flags: u8, slow: f32| {
            let mut e = env();
            e.slow = slow;
            let mut s = standing([0.5, 0.0, 0.5]);
            for _ in 0..STEP_HZ {
                step(&mut s, MoveCmd { dir: [0, 127], flags }, &e, floor);
            }
            s.body.pos[2]
        };
        assert!(go(MoveCmd::RUN, 1.0) > go(0, 1.0));
        assert!(go(0, 0.6) < go(0, 1.0));
    }

    #[test]
    fn movement_jump_peaks_at_the_tuned_height() {
        let (e, mut s) = (env(), standing([0.5, 0.0, 0.5]));
        let mut peak = 0.0f32;
        for i in 0..STEP_HZ {
            let flags = if i == 0 { MoveCmd::JUMP } else { 0 };
            step(&mut s, MoveCmd { dir: [0, 0], flags }, &e, floor);
            peak = peak.max(s.body.pos[1]);
        }
        let metres = peak * e.size;
        // the client's exact launch peaks about 6 % short at a fixed 60 Hz step (0.848 m for 0.9 m)
        assert!((metres - e.tuning.jump).abs() <= 0.07 * e.tuning.jump, "peaked at {metres} m");
        // and it came down again
        assert!(s.grounded && s.body.pos[1] < 0.01);
    }

    #[test]
    fn movement_diagonal_is_never_faster_than_straight() {
        for dir in [[127i8, 127], [-128, -128], [127, -128]] {
            let d = MoveCmd::dequantise(dir);
            assert!((d[0] * d[0] + d[1] * d[1]).sqrt() <= 1.0 + 1e-6, "{dir:?}");
        }
    }

    #[test]
    fn movement_no_jump_in_the_air() {
        let (e, mut s) = (env(), standing([0.5, 10.0, 0.5]));
        s.grounded = false;
        step(&mut s, MoveCmd { dir: [0, 0], flags: MoveCmd::JUMP }, &e, floor);
        assert!(s.vy < 0.0);
    }

    #[test]
    fn movement_wall_stops_and_a_half_block_is_climbed() {
        let e = env();
        // a tall wall from x = 5
        let wall = |c: Cell| if c[0] >= 5 && c[1] >= 0 && c[1] < 6 { Some(FULL) } else { floor(c) };
        let mut s = standing([0.5, 0.0, 0.5]);
        for _ in 0..180 {
            step(&mut s, MoveCmd { dir: [127, 0], flags: 0 }, &e, wall);
        }
        assert!(s.body.pos[0] + s.body.half <= 5.0 + 1e-2, "x {}", s.body.pos[0]);
        assert!(s.body.pos[0] > 3.7, "x {}", s.body.pos[0]);
        assert!(s.body.pos[1] < 0.01);
        // a slab (half a block, 0.125 m) across the path is walked up and over
        let slab = |c: Cell| if c[0] == 3 && c[1] == 0 { Some(SLAB) } else { floor(c) };
        let mut s = standing([0.5, 0.0, 0.5]);
        let mut top = 0.0f32;
        for _ in 0..60 {
            step(&mut s, MoveCmd { dir: [127, 0], flags: 0 }, &e, slab);
            top = top.max(s.body.pos[1]);
        }
        assert!(top >= 0.49, "never got onto the slab: {top}");
        assert!(s.body.pos[0] > 5.0, "stuck at {}", s.body.pos[0]);
    }

    #[test]
    fn movement_replay_is_bit_identical() {
        let run = |seed: u32| {
            let mut x = seed;
            let mut next = move || {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x
            };
            // a floor with posts and a step or two to meet
            let world = |c: Cell| if c[1] < 0 || (c[1] == 0 && (c[0] * 7 + c[2] * 3) % 11 == 0) { Some(FULL) } else if c[1] == 0 && c[0] % 5 == 0 { Some(SLAB) } else { None };
            let mut s = standing([0.5, 0.0, 0.5]);
            let mut e = env();
            let mut trail = Vec::new();
            for _ in 0..2000 {
                let r = next();
                let cmd = MoveCmd { dir: [(r & 0xff) as u8 as i8, ((r >> 8) & 0xff) as u8 as i8], flags: ((r >> 16) & 0x1f) as u8 & !MoveCmd::FLY };
                e.push = [(r >> 24) as f32 / 255.0 - 0.5, 0.0];
                step(&mut s, cmd, &e, world);
                trail.push(bits(&s));
            }
            trail
        };
        assert_eq!(run(0x1234_5678), run(0x1234_5678));
        assert_ne!(run(0x1234_5678), run(0x9e37_79b9));
    }

    #[test]
    fn movement_fall_stops_speeding_up_at_terminal() {
        let mut e = env();
        let mut s = standing([0.5, 5000.0, 0.5]);
        s.grounded = false;
        let want = -e.falling.terminal / e.size;
        let mut lowest = 0.0f32;
        for _ in 0..20 * STEP_HZ {
            step(&mut s, MoveCmd::default(), &e, floor);
            lowest = lowest.min(s.vy);
        }
        assert_eq!(s.vy, want);
        assert_eq!(lowest, want);
        // in water the fall is held to a sinking pace
        e.in_water = true;
        step(&mut s, MoveCmd::default(), &e, floor);
        assert_eq!(s.vy, -WATER_FALL / e.size);
    }

    #[test]
    fn movement_fly_ignores_gravity_and_ground() {
        let e = env();
        let mut s = standing([0.5, 10.0, 0.5]);
        s.grounded = false;
        for _ in 0..STEP_HZ {
            step(&mut s, MoveCmd { dir: [0, 0], flags: MoveCmd::FLY | MoveCmd::UP }, &e, floor);
        }
        let metres = (s.body.pos[1] - 10.0) * e.size;
        assert!((metres - e.tuning.fly_up).abs() < 0.05, "{metres}");
        assert!(!s.grounded);
    }

    #[test]
    fn movement_quantise_round_trips() {
        assert_eq!(MoveCmd::quantise([0.0, 1.0]), [0, 127]);
        assert_eq!(MoveCmd::quantise([-1.0, 0.0]), [-127, 0]);
        // longer than 1 is scaled down, and not a number is no ask
        assert_eq!(MoveCmd::quantise([1.0, 1.0]), [90, 90]);
        assert_eq!(MoveCmd::quantise([f32::NAN, 1.0]), [0, 0]);
        assert_eq!(MoveCmd::quantise([f32::INFINITY, 0.0]), [0, 0]);
        // a full diagonal is scaled back to length 1
        let d = MoveCmd::dequantise([127, -127]);
        assert!((d[0] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6 && (d[1] + std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6);
        assert_eq!(MoveCmd::dequantise([-128, 0]), [-1.0, 0.0]);
        for v in [[0.3, -0.4], [0.0, 0.0], [0.6, 0.8]] {
            let back = MoveCmd::dequantise(MoveCmd::quantise(v));
            assert!((back[0] - v[0]).abs() <= 0.5 / 127.0 + 1e-6 && (back[1] - v[1]).abs() <= 0.5 / 127.0 + 1e-6);
        }
    }

    #[test]
    fn movement_approach_never_overshoots() {
        assert_eq!(approach([0.0, 0.0], [1.0, 0.0], 100.0, 100.0, 1.0), [1.0, 0.0]);
        // too far to reach in one step: by exactly `rate * dt`
        let v = approach([0.0, 0.0], [100.0, 0.0], 60.0, 60.0, 0.5);
        assert!((v[0] - 30.0).abs() < 1e-4 && v[1] == 0.0, "{v:?}");
    }

    #[test]
    fn movement_push_parts_two_bodies_on_one_spot() {
        let at = [10.0, 0.0, 10.0];
        let low = push_from_others(at, 1, &[(2, at)], Scale::Quarter);
        let high = push_from_others(at, 2, &[(1, at)], Scale::Quarter);
        let max = Scale::Quarter.blocks(PUSH_MAX_M);
        assert_eq!(low, [-max, 0.0]);
        assert_eq!(high, [max, 0.0]);
    }

    #[test]
    fn movement_push_none_beyond_reach() {
        let me = [10.0, 0.0, 10.0];
        let far = Scale::Quarter.blocks(PUSH_REACH_M) + 1.0;
        assert_eq!(push_from_others(me, 1, &[(2, [10.0 + far, 0.0, 10.0])], Scale::Quarter), [0.0, 0.0]);
        // nor from far above
        assert_eq!(push_from_others(me, 1, &[(2, [10.0, 100.0, 10.0])], Scale::Quarter), [0.0, 0.0]);
        // and none from nobody, or from a body at a distance clear of the dead zone
        assert_eq!(push_from_others(me, 1, &[], Scale::Quarter), [0.0, 0.0]);
        assert_eq!(push_from_others(me, 1, &[(2, [14.0, 0.0, 10.0])], Scale::Quarter), [0.0, 0.0]);
    }

    #[test]
    fn movement_push_sum_is_capped() {
        let me = [10.0, 0.0, 10.0];
        let crowd: Vec<(u32, [f32; 3])> = (2..8).map(|id| (id, me)).collect();
        let max = Scale::Quarter.blocks(PUSH_MAX_M);
        let p = push_from_others(me, 1, &crowd, Scale::Quarter);
        assert!((p[0].hypot(p[1]) - max).abs() < 1e-4, "{p:?}");
        // a half-metre world reads the same metres in fewer blocks
        let p = push_from_others(me, 1, &crowd, Scale::Half);
        assert!((p[0].hypot(p[1]) - Scale::Half.blocks(PUSH_MAX_M)).abs() < 1e-4, "{p:?}");
    }

    #[test]
    fn movement_push_id_counts_down_from_the_top() {
        assert_eq!(push_id(0), u32::MAX - 1);
        assert_eq!(push_id(1), u32::MAX - 2);
        assert_eq!(push_id(u32::MAX), 0);
    }

    #[test]
    fn movement_step_is_step_dt_at_the_fixed_step() {
        let mut e = env();
        e.push = [0.3, -0.2];
        let world = |c: Cell| if c[1] < 0 || (c[1] == 0 && c[0] % 6 == 0) { Some(FULL) } else { None };
        for (dir, flags) in [([0i8, 127], 0u8), ([90, -90], MoveCmd::RUN), ([0, 0], MoveCmd::JUMP), ([127, 0], MoveCmd::JUMP | MoveCmd::RUN), ([5, 5], MoveCmd::FLY | MoveCmd::UP)] {
            let (mut a, mut b) = (standing([0.5, 0.0, 0.5]), standing([0.5, 0.0, 0.5]));
            let cmd = MoveCmd { dir, flags };
            for _ in 0..90 {
                step(&mut a, cmd, &e, world);
                step_dt(&mut b, cmd, &e, world, DT);
                assert_eq!(bits(&a), bits(&b), "{cmd:?}");
            }
        }
    }

    #[test]
    fn movement_step_dt_holds_a_bad_dt() {
        let e = env();
        let cmd = MoveCmd { dir: [0, 127], flags: 0 };
        for dt in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, 0.0] {
            let mut s = standing([0.5, 0.0, 0.5]);
            step_dt(&mut s, cmd, &e, floor, dt);
            assert_eq!(s.body.pos, [0.5, 0.0, 0.5], "dt {dt}");
            assert_eq!(s.move_v, [0.0; 2], "dt {dt}");
        }
        // a huge dt is the longest step, no more
        let (mut a, mut b) = (standing([0.5, 0.0, 0.5]), standing([0.5, 0.0, 0.5]));
        step_dt(&mut a, cmd, &e, floor, 100.0);
        step_dt(&mut b, cmd, &e, floor, MAX_DT);
        assert_eq!(bits(&a), bits(&b));
    }

    #[test]
    fn movement_push_moves_a_walker() {
        let mut e = env();
        e.push = [-4.0, 0.0];
        let mut s = standing([10.5, 0.0, 10.5]);
        for _ in 0..30 {
            step(&mut s, MoveCmd::default(), &e, floor);
        }
        assert!(s.body.pos[0] < 10.0, "{}", s.body.pos[0]);
    }
}
