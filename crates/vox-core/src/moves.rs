//! How far a player can really move: the server's check on the positions clients report.
//!
//! A client says where it stands with every pose; a modified one could say anywhere, and
//! where you stand decides what you can reach and where you can claim a plot. So the server
//! keeps a budget of distance per player, refilled at the fastest a player can go (flying,
//! with room for lag) and capped at a couple of seconds' worth, and spends it on each move.
//! A move the budget can't pay for is refused: the player is told to go back to their last
//! good position. Falling is allowed to be fast, but it draws on a banked budget like sideways
//! and up, so a stream of poses can't fall without limit; climbing and going sideways aren't.
//!
//! Positions are in blocks; speeds in metres a second, divided by the block size.

/// Sideways: flying is 7 m/s and running 6; this leaves room for lag and rounding.
pub const MAX_SPEED: f32 = 11.0;
/// Up: flying up is 7 m/s and a jump about 5.5.
pub const MAX_RISE: f32 = 9.0;
/// Down: a long fall gets fast. Falls are banked like sideways and up, not granted fresh on
/// each pose: a fresh allowance per pose would let a stream of poses fall without limit.
/// This is the default; a world's own limit is in [`Falling`].
pub const MAX_FALL: f32 = 70.0;
/// The fastest a player falls, m/s: the client caps falling here (a person tops out near 55).
/// Below MAX_FALL so lag has headroom. The default; a world's own is in [`Falling`].
pub const TERMINAL_FALL: f32 = 60.0;
/// Gravity, m/s². The default; a world's own is in [`Falling`].
pub const GRAVITY: f32 = 22.0;

/// How a world falls: its gravity, the fastest a player falls, and the fastest fall the check
/// accepts. A world's settings set these (`"falling"`), and the client's body and the server's
/// check both read them from there, so they can't disagree about a fall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Falling {
    /// m/s²
    pub gravity: f32,
    /// the fastest a player falls, m/s (the client's body stops speeding up here)
    pub terminal: f32,
    /// the fastest fall the check accepts, m/s; above `terminal` so lag has headroom
    pub max_fall: f32,
}

impl Default for Falling {
    fn default() -> Self {
        Falling { gravity: GRAVITY, terminal: TERMINAL_FALL, max_fall: MAX_FALL }
    }
}

impl Falling {
    /// The falling a world's settings give: `"falling": {"gravity", "terminal", "max_fall"}`.
    /// Each is optional. A value that is missing, not a number, or not positive keeps the
    /// default; the rest are clamped, so no world asks for a fall the check or a client can't
    /// handle: gravity 0.5 to 50, terminal 5 to 400, and max_fall at least 10 above terminal
    /// (its default is terminal + 10) and at most 500.
    pub fn from_settings(v: &serde_json::Value) -> Falling {
        let d = Falling::default();
        let Some(f) = v.get("falling") else { return d };
        let num = |key: &str| {
            f.get(key).and_then(|x| x.as_f64()).map(|x| x as f32).filter(|x| x.is_finite() && *x > 0.0)
        };
        let gravity = num("gravity").unwrap_or(d.gravity).clamp(0.5, 50.0);
        let terminal = num("terminal").unwrap_or(d.terminal).clamp(5.0, 400.0);
        let max_fall = num("max_fall").unwrap_or(terminal + 10.0).clamp(terminal + 10.0, 500.0);
        Falling { gravity, terminal, max_fall }
    }
}
/// How much unspent movement may be saved up: lag bunches moves together.
pub const SLACK_SECONDS: f32 = 2.0;
/// Arriving within a metre of the spawn is always allowed (falling out of the world puts you
/// back there). A move the budget covers is paid for as anywhere else; one it doesn't is free,
/// and leaves nothing saved up. In blocks at [`crate::Scale::Quarter`]; [`Moves::check`] uses the
/// world's.
pub const SPAWN_RADIUS: f32 = crate::in_blocks(SPAWN_RADIUS_M);
/// [`SPAWN_RADIUS`] in metres.
pub const SPAWN_RADIUS_M: f32 = 1.0;

/// The most a player may be owed for pushes at once, blocks: ten of the longest knocks (40 m).
const PUSHED_MOST: f32 = crate::in_blocks(40.0);

/// One player's movement so far.
#[derive(Clone, Debug, Default)]
pub struct Moves {
    last: Option<[f32; 3]>,
    at: f64,
    sideways: f32,
    up: f32,
    down: f32,
    falling: Falling,
    /// how far (blocks, sideways) the server has pushed them and they have not yet gone
    given: f32,
    /// when the last push is over, gone or not
    given_until: f64,
}

impl Moves {
    /// Where they last stood, as accepted.
    pub fn last(&self) -> Option<[f32; 3]> {
        self.last
    }

    /// The world's falling, which sets the fastest fall this check accepts. The default until a
    /// world says otherwise.
    pub fn set_falling(&mut self, falling: Falling) {
        self.falling = falling;
    }

    /// Start them at `at` (time `now`, seconds): where a ticket says they arrive, or the spawn.
    /// Their first reported position is then checked against it like any other move.
    pub fn start(&mut self, at: [f32; 3], now: f64) {
        self.accept(at, now);
    }

    /// The server pushed them `far` blocks along the ground at `now` (a blow's knock-back): that much
    /// more than they could walk is not held against them, for [`SLACK_SECONDS`].
    pub fn pushed(&mut self, far: f32, now: f64) {
        if far.is_finite() && far > 0.0 {
            self.given = (far + if now < self.given_until { self.given } else { 0.0 }).min(PUSHED_MOST);
            self.given_until = now + f64::from(SLACK_SECONDS);
        }
    }

    /// A reported position at time `now` (seconds). `Ok` if they could have got there; `Err`
    /// with where they should be instead. Without [`Moves::start`], the first position is taken
    /// as it is (a world with no sign-in, where a portal's arrival point isn't known).
    pub fn check(&mut self, to: [f32; 3], now: f64, block_size: f32, spawn: [f32; 3]) -> Result<(), [f32; 3]> {
        if !to.iter().all(|v| v.is_finite()) {
            return Err(self.last.unwrap_or(spawn));
        }
        let elapsed = (now - self.at).max(0.0) as f32;
        let Some(from) = self.last else {
            self.accept(to, now);
            return Ok(());
        };
        let per_block = 1.0 / block_size.max(0.01);
        let cap = SLACK_SECONDS * per_block;
        let sideways = (self.sideways + MAX_SPEED * per_block * elapsed).min(MAX_SPEED * cap);
        let up = (self.up + MAX_RISE * per_block * elapsed).min(MAX_RISE * cap);
        let down = (self.down + self.falling.max_fall * per_block * elapsed).min(self.falling.max_fall * cap);
        let flat = ((to[0] - from[0]).powi(2) + (to[2] - from[2]).powi(2)).sqrt();
        // what the server pushed them is not of their own making
        let given = if now < self.given_until { self.given.min(flat) } else { 0.0 };
        let flat = flat - given;
        let rise = to[1] - from[1];
        if flat > sideways || rise > up || -rise > down {
            // Not zeroed for every move by the spawn: that left nothing saved up to leave it with,
            // so an honest player whose poses arrived bunched was refused there. Only the free
            // move zeroes, so a teleport to the spawn gains nothing.
            let near_spawn = (0..3).map(|i| (to[i] - spawn[i]).powi(2)).sum::<f32>().sqrt() <= SPAWN_RADIUS_M * per_block;
            if near_spawn {
                self.accept(to, now);
                return Ok(());
            }
            // refused: keep what was saved up, so a later honest move isn't refused too
            self.sideways = sideways;
            self.up = up;
            self.down = down;
            self.at = now;
            return Err(from);
        }
        self.given -= given;
        self.sideways = sideways - flat;
        self.up = up - rise.max(0.0);
        self.down = down - (-rise).max(0.0);
        self.last = Some(to);
        self.at = now;
        Ok(())
    }

    fn accept(&mut self, to: [f32; 3], now: f64) {
        self.last = Some(to);
        self.at = now;
        self.sideways = 0.0;
        self.up = 0.0;
        self.down = 0.0;
        self.given = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const B: f32 = crate::BLOCK_M;
    const SPAWN: [f32; 3] = [0.5, 0.0, 0.5];

    fn walk(m: &mut Moves, from: [f32; 3], speed_ms: f32, secs: f64, step: f64) -> Result<(), [f32; 3]> {
        let mut t = 0.0;
        let mut x = from[0];
        while t < secs {
            t += step;
            x += speed_ms / B * step as f32;
            m.check([x, from[1], from[2]], 100.0 + t, B, SPAWN)?;
        }
        Ok(())
    }

    #[test]
    fn walking_running_and_flying_are_fine() {
        for speed in [3.2, 6.0, 7.0] {
            let mut m = Moves::default();
            m.check([10.0, 0.0, 0.0], 100.0, B, SPAWN).unwrap();
            assert_eq!(walk(&mut m, [10.0, 0.0, 0.0], speed, 10.0, 1.0 / 30.0), Ok(()), "{speed} m/s");
        }
    }

    #[test]
    fn going_too_fast_is_sent_back() {
        let mut m = Moves::default();
        m.check([10.0, 0.0, 0.0], 100.0, B, SPAWN).unwrap();
        assert!(walk(&mut m, [10.0, 0.0, 0.0], 30.0, 5.0, 1.0 / 30.0).is_err());
        // a teleport across the world is refused, back to where they were
        let mut m = Moves::default();
        m.check([10.0, 0.0, 0.0], 100.0, B, SPAWN).unwrap();
        assert_eq!(m.check([500.0, 0.0, 0.0], 100.1, B, SPAWN), Err([10.0, 0.0, 0.0]));
        assert_eq!(m.last(), Some([10.0, 0.0, 0.0]));
    }

    #[test]
    fn a_push_by_the_server_is_not_held_against_them_once_and_not_for_ever() {
        let start = || {
            let mut m = Moves::default();
            m.start([100.0, 0.0, 0.0], 100.0);
            m
        };
        // 4 m in a tenth of a second: far too fast to have walked
        let to = [100.0 + 4.0 / B, 0.0, 0.0];
        assert!(start().check(to, 100.1, B, SPAWN).is_err());
        let mut m = start();
        m.pushed(4.0 / B, 100.0);
        assert_eq!(m.check(to, 100.1, B, SPAWN), Ok(()));
        // used up: the same again is refused
        assert!(m.check([to[0] + 4.0 / B, 0.0, 0.0], 100.2, B, SPAWN).is_err());
        // two blows add up, and one never travelled runs out
        let mut m = start();
        m.pushed(2.0 / B, 100.0);
        m.pushed(2.0 / B, 100.0);
        assert_eq!(m.check(to, 100.1, B, SPAWN), Ok(()));
        let mut m = start();
        m.pushed(40.0 / B, 100.0);
        assert!(m.check([100.0 + 40.0 / B, 0.0, 0.0], 102.5, B, SPAWN).is_err());
    }

    #[test]
    fn a_lag_spike_is_saved_up_for() {
        let mut m = Moves::default();
        m.check([10.0, 0.0, 0.0], 100.0, B, SPAWN).unwrap();
        // a second and a half with no poses, then the whole flight at once
        assert_eq!(m.check([10.0 + 7.0 / B * 1.5, 0.0, 0.0], 101.5, B, SPAWN), Ok(()));
    }

    #[test]
    fn falls_are_fast_but_climbs_are_not() {
        let mut m = Moves::default();
        m.check([10.0, 200.0, 0.0], 100.0, B, SPAWN).unwrap();
        assert_eq!(m.check([10.0, 150.0, 0.0], 100.5, B, SPAWN), Ok(()), "a long fall");
        assert!(m.check([10.0, 250.0, 0.0], 100.6, B, SPAWN).is_err(), "no rocketing up");
    }

    #[test]
    fn the_spawn_is_always_reachable_and_nonsense_isnt() {
        let mut m = Moves::default();
        m.check([300.0, -60.0, 0.0], 100.0, B, SPAWN).unwrap();
        assert_eq!(m.check(SPAWN, 100.1, B, SPAWN), Ok(()), "fell out, back at the start");
        assert!(m.check([f32::NAN, 0.0, 0.0], 100.2, B, SPAWN).is_err());
    }

    #[test]
    fn bunched_poses_leaving_the_spawn_are_accepted() {
        // flying out at 7 m/s from the moment of arrival, 30 poses a second, three at a time:
        // the first pose past the metre is the second of its bunch, with no time since the last
        let mut m = Moves::default();
        m.start(SPAWN, 100.0);
        let mut x = SPAWN[0];
        for bunch in 1..=10 {
            for pose in 0..3 {
                x += 7.0 / 30.0 / B;
                let now = 100.0 + 0.1 * f64::from(bunch);
                assert_eq!(m.check([x, 0.0, SPAWN[2]], now, B, SPAWN), Ok(()), "bunch {bunch} pose {pose}");
            }
        }
        // and after standing there a while, a second and a half of flight all at once
        let mut m = Moves::default();
        m.start(SPAWN, 100.0);
        for i in 1..=60 {
            m.check(SPAWN, 100.0 + f64::from(i) / 30.0, B, SPAWN).unwrap();
        }
        for i in 1..=45 {
            let to = [SPAWN[0] + i as f32 * 7.0 / 30.0 / B, 0.0, SPAWN[2]];
            assert_eq!(m.check(to, 102.0, B, SPAWN), Ok(()), "pose {i}");
        }
    }

    #[test]
    fn a_free_teleport_to_the_spawn_gives_no_budget() {
        let mut m = Moves::default();
        m.start([500.0, 0.0, 0.0], 100.0);
        // long enough to have saved up all there is, which is still far short of the way
        m.check([500.0, 0.0, 0.0], 110.0, B, SPAWN).unwrap();
        assert_eq!(m.check(SPAWN, 110.0, B, SPAWN), Ok(()));
        assert_eq!((m.sideways, m.up, m.down), (0.0, 0.0, 0.0));
        // so not a step past the metre, sideways, up or down
        for axis in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, -1.0, 0.0]] {
            let to: [f32; 3] = std::array::from_fn(|i| SPAWN[i] + axis[i] * crate::in_blocks(1.1));
            assert_eq!(m.clone().check(to, 110.0, B, SPAWN), Err(SPAWN), "{to:?}");
        }
    }

    #[test]
    fn hopping_at_the_spawn_banks_no_more_than_standing_still() {
        // places round the spawn: on it, at both sides inside the metre, above, below, and outside
        let hops: [[f32; 3]; 8] = [
            [0.0, 0.0, 0.0],
            [0.9, 0.0, 0.0],
            [-0.9, 0.0, 0.0],
            [1.2, 0.0, 0.0],
            [0.0, 0.9, 0.0],
            [0.0, -0.9, 0.0],
            [0.0, 1.2, 0.0],
            [50.0, 0.0, 0.0],
        ];
        // from no time between poses to well past what fills the budget
        for step in [0.0, 0.01, 0.1, 0.5, 3.0] {
            let mut still = Moves::default();
            still.start(SPAWN, 100.0);
            let mut hopper = still.clone();
            let mut t = 100.0;
            for i in 0..400 {
                t += step;
                still.check(SPAWN, t, B, SPAWN).unwrap();
                // every place after every other, in turn (refused hops are part of it)
                let hop = hops[(i + i / hops.len()) % hops.len()];
                let to = std::array::from_fn(|a| SPAWN[a] + crate::in_blocks(hop[a]));
                let _ = hopper.check(to, t, B, SPAWN);
                assert!(
                    hopper.sideways <= still.sideways && hopper.up <= still.up && hopper.down <= still.down,
                    "step {step} hop {i}: {hopper:?} has more than {still:?}"
                );
            }
        }
    }

    #[test]
    fn a_pose_stream_cannot_fall_without_limit() {
        let mut m = Moves::default();
        m.start([10.0, 1000.0, 0.0], 100.0);
        // two seconds idle (the budget is full), then poses 0.05 s apart, each 10 m lower
        let mut y = 1000.0;
        let mut t = 102.0;
        let mut refused = false;
        for _ in 0..60 {
            t += 0.05;
            y -= 10.0 / B;
            if m.check([10.0, y, 0.0], t, B, SPAWN).is_err() {
                refused = true;
                break;
            }
        }
        assert!(refused, "200 m/s of falling was never refused");
    }

    #[test]
    fn an_honest_fall_passes() {
        let mut m = Moves::default();
        m.start([10.0, 4000.0, 0.0], 100.0);
        // 60 m/s (under MAX_FALL) in 0.05 s poses, 200 of them
        let mut y = 4000.0;
        let mut t = 100.0;
        for _ in 0..200 {
            t += 0.05;
            y -= 60.0 * 0.05 / B;
            assert_eq!(m.check([10.0, y, 0.0], t, B, SPAWN), Ok(()), "at y {y}");
        }
    }

    #[test]
    fn a_jump_and_land_passes() {
        let mut m = Moves::default();
        m.start([10.0, 0.0, 0.0], 100.0);
        let mut y = 0.0;
        let mut t = 100.0;
        // up 1.2 m over 0.3 s, then down 1.2 m over 0.3 s
        for _ in 0..6 {
            t += 0.05;
            y += 0.2;
            assert_eq!(m.check([10.0, y, 0.0], t, B, SPAWN), Ok(()), "rising at {t}");
        }
        for _ in 0..6 {
            t += 0.05;
            y -= 0.2;
            assert_eq!(m.check([10.0, y, 0.0], t, B, SPAWN), Ok(()), "falling at {t}");
        }
    }

    /// The verdicts for a walk, a teleport, a fall and a climb, pinned: collision changes must
    /// never change what the server accepts (block-state.md §1).
    #[test]
    fn the_verdicts_are_pinned() {
        let start = [10.0, 0.0, 0.0];
        // (where to, seconds after the start, accepted)
        let cases: [([f32; 3], f64, bool); 4] = [
            ([10.0 + crate::in_blocks(6.0), 0.0, 0.0], 1.0, true),
            ([10.0 + crate::in_blocks(30.0), 0.0, 0.0], 1.0, false),
            ([10.0, -crate::in_blocks(50.0), 0.0], 1.0, true),
            ([10.0, crate::in_blocks(20.0), 0.0], 1.0, false),
        ];
        for (to, secs, ok) in cases {
            let mut m = Moves::default();
            m.start(start, 100.0);
            assert_eq!(m.check(to, 100.0 + secs, B, SPAWN).is_ok(), ok, "{to:?}");
        }
    }

    #[test]
    fn terminal_fall_is_under_the_check() {
        assert!(TERMINAL_FALL < MAX_FALL);
        assert_eq!(Falling::default().max_fall, MAX_FALL);
    }

    #[test]
    fn a_world_can_allow_a_faster_fall() {
        // 100 m/s for two seconds in 0.1 s poses: over the default's 70, under this world's 130
        let fast = Falling { gravity: 9.5, terminal: 120.0, max_fall: 130.0 };
        let run = |f: Falling| {
            let mut m = Moves::default();
            m.set_falling(f);
            m.start([10.0, 0.0, 0.0], 100.0);
            let (mut y, mut t) = (0.0, 100.0);
            for _ in 0..20 {
                t += 0.1;
                y -= 100.0 * 0.1 / B;
                if m.check([10.0, y, 0.0], t, B, SPAWN).is_err() {
                    return false;
                }
            }
            true
        };
        assert!(!run(Falling::default()), "the default refuses 100 m/s");
        assert!(run(fast), "this world accepts it");
    }

    #[test]
    fn falling_settings_default_and_clamp() {
        use serde_json::json;
        assert_eq!(Falling::from_settings(&json!({})), Falling::default());
        assert_eq!(Falling::default(), Falling { gravity: 22.0, terminal: 60.0, max_fall: 70.0 });
        // max_fall follows terminal when it is not given
        let f = Falling::from_settings(&json!({"falling": {"gravity": 9.5, "terminal": 120.0}}));
        assert_eq!(f, Falling { gravity: 9.5, terminal: 120.0, max_fall: 130.0 });
        // values that are not numbers, or not positive, keep the default
        let bad = json!({"falling": {"gravity": "fast", "terminal": -4.0, "max_fall": 0}});
        assert_eq!(Falling::from_settings(&bad), Falling::default());
        assert_eq!(Falling::from_settings(&json!({"falling": 3})), Falling::default());
        // the rest are clamped
        let wild = json!({"falling": {"gravity": 500.0, "terminal": 9000.0, "max_fall": 9000.0}});
        assert_eq!(Falling::from_settings(&wild), Falling { gravity: 50.0, terminal: 400.0, max_fall: 500.0 });
        let low = json!({"falling": {"gravity": 0.01, "terminal": 1.0, "max_fall": 3.0}});
        assert_eq!(Falling::from_settings(&low), Falling { gravity: 0.5, terminal: 5.0, max_fall: 15.0 });
        // max_fall is never less than ten above terminal
        let tight = json!({"falling": {"terminal": 100.0, "max_fall": 105.0}});
        assert_eq!(Falling::from_settings(&tight).max_fall, 110.0);
    }

    #[test]
    fn a_fall_at_terminal_speed_passes_for_a_minute() {
        let mut m = Moves::default();
        m.check([10.0, 100000.0, 0.0], 0.0, B, SPAWN).unwrap();
        let mut y = 100000.0;
        let mut t = 0.0;
        // 1200 poses of 0.05 s, a minute at the fastest a client may fall
        for _ in 0..1200 {
            t += 0.05;
            y -= TERMINAL_FALL * 0.05 / B;
            assert_eq!(m.check([10.0, y, 0.0], t, B, SPAWN), Ok(()), "at t {t}");
        }
    }
}
