//! Status effects on a fighter: a slow that cuts walking speed, and a knock-back that carries
//! them along a vector and fades.
//!
//! Clockless: the caller passes `now` (seconds). Nothing here moves anyone; `speed_factor`
//! says how much of their speed they have, and `take_knock` says how far this step shoves
//! them (in blocks, for the caller to run through the body rules).

/// The least speed a slow leaves, as a fraction of walking speed. A starting value.
pub const SLOW_FLOOR: f32 = 0.1;
/// Seconds for a knock-back's speed to halve. A starting value.
pub const KNOCK_HALF_LIFE_S: f32 = 0.15;
/// How many half-lives a knock set by [`Status::knock_by`] lasts: the speed is down to a sixty-fourth by then.
const KNOCK_HALF_LIVES: f32 = 6.0;

/// What is on a fighter now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Status {
    /// a slow: (the fraction of speed left, `SLOW_FLOOR` to 1.0, and when it ends)
    pub slow: Option<(f32, f64)>,
    /// a knock-back: (velocity in blocks a second, and when it ends)
    pub knock: Option<([f32; 3], f64)>,
}

impl Status {
    /// Slow to `factor` of walking speed until `until`. It clamps `factor` to
    /// `SLOW_FLOOR..=1.0`, refuses NaN, and joins one already held by keeping the stronger
    /// factor (the lower) and the later end. Call [`Status::prune`] first so one that has run
    /// out does not join a new one.
    pub fn apply_slow(&mut self, factor: f32, until: f64) {
        if factor.is_nan() || until.is_nan() {
            return;
        }
        let factor = factor.clamp(SLOW_FLOOR, 1.0);
        self.slow = Some(match self.slow {
            Some((f, u)) => (f.min(factor), u.max(until)),
            None => (factor, until),
        });
    }

    /// Knock back along `vel` (blocks a second) until `until`, replacing any knock held.
    /// A velocity with a NaN or infinite part, or an end that is NaN, is refused.
    pub fn apply_knock(&mut self, vel: [f32; 3], until: f64) {
        if until.is_nan() || vel.iter().any(|v| !v.is_finite()) {
            return;
        }
        self.knock = Some((vel, until));
    }

    /// Knock back `distance` blocks along the ground direction `dir` (its length does not matter;
    /// the height is ignored), starting at `now`. This is the way to turn a [`Hit`]'s `knock`
    /// (a distance) into a status: it sets the speed so the whole knock, run to its end through
    /// [`Status::take_knock`], covers `distance`, whatever the step. Refused for a distance that is
    /// not finite, negative or zero, a NaN time, and a `dir` that is not finite or has no
    /// ground part.
    ///
    /// [`Hit`]: super::resolve::Hit
    pub fn knock_by(&mut self, dir: [f32; 3], distance: f32, now: f64) {
        let len = (dir[0] * dir[0] + dir[2] * dir[2]).sqrt();
        if !dir.iter().all(|v| v.is_finite()) || !distance.is_finite() || distance <= 0.0 || now.is_nan() || len <= 1e-6 {
            return;
        }
        // Over `T` the speed `v` carries a body `v * (h / ln 2) * (1 - 2^(-T / h))`; solve for `v`.
        let reached = 1.0 - 0.5f32.powf(KNOCK_HALF_LIVES);
        let speed = distance * std::f32::consts::LN_2 / (KNOCK_HALF_LIFE_S * reached);
        let secs = f64::from(KNOCK_HALF_LIFE_S * KNOCK_HALF_LIVES);
        self.apply_knock([dir[0] / len * speed, 0.0, dir[2] / len * speed], now + secs);
    }

    /// The fraction of walking speed they have at `now`, `SLOW_FLOOR` to 1.0.
    pub fn speed_factor(&self, now: f64) -> f32 {
        match self.slow {
            Some((f, until)) if now < until => f.clamp(SLOW_FLOOR, 1.0),
            _ => 1.0,
        }
    }

    /// The shove for one step of `dt` seconds ending at `now`, in blocks. The knock's speed
    /// halves every [`KNOCK_HALF_LIFE_S`]; the step is the exact distance that speed covers in
    /// `dt`, not speed times `dt`, so the total does not depend on the tick rate. A step that
    /// reaches the knock's end counts only the time up to it, and drops the knock; after that
    /// this is zero. A `dt` that is NaN or not positive gives zero and leaves the knock alone.
    pub fn take_knock(&mut self, dt: f32, now: f64) -> [f32; 3] {
        let Some((vel, until)) = self.knock else {
            return [0.0; 3];
        };
        if !dt.is_finite() || dt <= 0.0 {
            if now >= until {
                self.knock = None;
            }
            return [0.0; 3];
        }
        // The step covers `now - dt..now`; only the part before `until` is counted.
        let dt = if now >= until {
            self.knock = None;
            let left = (until - (now - f64::from(dt))) as f32;
            if left <= 0.0 {
                return [0.0; 3];
            }
            left.min(dt)
        } else {
            dt
        };
        let keep = 0.5f32.powf(dt / KNOCK_HALF_LIFE_S);
        // The integral of `vel * 2^(-t / h)` over the step.
        let run = KNOCK_HALF_LIFE_S / std::f32::consts::LN_2 * (1.0 - keep);
        if self.knock.is_some() {
            self.knock = Some(([vel[0] * keep, vel[1] * keep, vel[2] * keep], until));
        }
        [vel[0] * run, vel[1] * run, vel[2] * run]
    }

    /// Drop the effects that have ended by `now`.
    pub fn prune(&mut self, now: f64) {
        if matches!(self.slow, Some((_, until)) if now >= until) {
            self.slow = None;
        }
        if matches!(self.knock, Some((_, until)) if now >= until) {
            self.knock = None;
        }
    }

    /// Take every effect off, as at a death or a respawn.
    pub fn clear(&mut self) {
        *self = Status::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_lasts_until_its_end() {
        let mut s = Status::default();
        assert_eq!(s.speed_factor(0.0), 1.0);
        s.apply_slow(0.6, 5.0);
        assert_eq!(s.speed_factor(4.9), 0.6);
        assert_eq!(s.speed_factor(5.0), 1.0);
    }

    #[test]
    fn a_slow_keeps_the_stronger_factor_and_the_later_end() {
        let mut s = Status::default();
        s.apply_slow(0.5, 4.0);
        s.apply_slow(0.8, 9.0);
        assert_eq!(s.slow, Some((0.5, 9.0)));
        s.apply_slow(0.3, 2.0);
        assert_eq!(s.slow, Some((0.3, 9.0)));
    }

    #[test]
    fn the_speed_factor_stays_between_a_tenth_and_one() {
        let mut s = Status::default();
        s.apply_slow(0.0, 10.0);
        assert_eq!(s.speed_factor(0.0), 0.1);
        let mut t = Status::default();
        t.apply_slow(7.0, 10.0);
        assert_eq!(t.speed_factor(0.0), 1.0);
        let mut u = Status::default();
        u.apply_slow(f32::NAN, 10.0);
        assert_eq!(u.slow, None);
        u.apply_slow(0.5, f64::NAN);
        assert_eq!(u.slow, None);
    }

    #[test]
    fn knock_decays_to_zero_and_ends() {
        let mut s = Status::default();
        assert_eq!(s.take_knock(0.05, 0.0), [0.0; 3]);
        s.apply_knock([8.0, 0.0, -4.0], 1.0);
        let mut last = f32::MAX;
        let mut total = [0.0f32; 3];
        let mut now = 0.0;
        while now < 0.95 {
            now += 0.05;
            let d = s.take_knock(0.05, now);
            assert!(d[0].abs() < last, "each step is shorter than the one before");
            last = d[0].abs();
            for (t, x) in total.iter_mut().zip(d) {
                *t += x;
            }
        }
        // the first step alone is about 0.36 blocks; the steps shrink geometrically, so the sum is
        // bounded by 8 * h / ln 2, about 1.73
        assert!(total[0] > 0.36 && total[0] < 1.74, "{}", total[0]);
        assert!((total[2] * 2.0 + total[0]).abs() < 1e-4, "the direction holds");
        assert!(last < 0.01);
        // past its end, nothing, and the knock is dropped
        assert_eq!(s.take_knock(0.05, 1.5), [0.0; 3]);
        assert_eq!(s.knock, None);
    }

    /// The distance a knock from `knock_by` covers, stepping by `dt` until it is gone.
    fn run_knock(distance: f32, dt: f32) -> [f32; 3] {
        let mut s = Status::default();
        s.knock_by([3.0, 5.0, -4.0], distance, 10.0);
        let mut total = [0.0f32; 3];
        let mut k = 1u32;
        while s.knock.is_some() {
            let d = s.take_knock(dt, 10.0 + f64::from(k) * f64::from(dt));
            for (t, x) in total.iter_mut().zip(d) {
                *t += x;
            }
            k += 1;
            assert!(k < 1000, "the knock must end");
        }
        total
    }

    #[test]
    fn knock_by_covers_its_distance_whatever_the_tick() {
        for dt in [0.01f32, 0.033, 0.05, 0.1, 0.25] {
            let t = run_knock(2.0, dt);
            let ground = (t[0] * t[0] + t[2] * t[2]).sqrt();
            assert!((ground - 2.0).abs() < 0.02, "dt {dt}: {ground}");
            assert_eq!(t[1], 0.0, "level with the ground");
            // along the direction given, ignoring its height: (3, -4) / 5
            assert!((t[0] / ground - 0.6).abs() < 1e-3 && (t[2] / ground + 0.8).abs() < 1e-3);
        }
    }

    #[test]
    fn knock_by_refuses_bad_input() {
        let mut s = Status::default();
        s.knock_by([1.0, 0.0, 0.0], 0.0, 0.0);
        s.knock_by([1.0, 0.0, 0.0], -1.0, 0.0);
        s.knock_by([1.0, 0.0, 0.0], f32::NAN, 0.0);
        s.knock_by([1.0, 0.0, 0.0], 1.0, f64::NAN);
        s.knock_by([0.0, 3.0, 0.0], 1.0, 0.0);
        s.knock_by([f32::NAN, 0.0, 1.0], 1.0, 0.0);
        assert_eq!(s.knock, None);
    }

    #[test]
    fn a_new_knock_replaces_and_bad_ones_are_refused() {
        let mut s = Status::default();
        s.apply_knock([1.0, 0.0, 0.0], 2.0);
        s.apply_knock([0.0, 3.0, 0.0], 5.0);
        assert_eq!(s.knock, Some(([0.0, 3.0, 0.0], 5.0)));
        s.apply_knock([f32::NAN, 0.0, 0.0], 9.0);
        s.apply_knock([f32::INFINITY, 0.0, 0.0], 9.0);
        s.apply_knock([1.0, 0.0, 0.0], f64::NAN);
        assert_eq!(s.knock, Some(([0.0, 3.0, 0.0], 5.0)));
        // a step with no time moves nothing and keeps the knock
        assert_eq!(s.take_knock(0.0, 1.0), [0.0; 3]);
        assert_eq!(s.take_knock(f32::NAN, 1.0), [0.0; 3]);
        assert_eq!(s.knock, Some(([0.0, 3.0, 0.0], 5.0)));
    }

    #[test]
    fn prune_and_clear_take_effects_off() {
        let mut s = Status::default();
        s.apply_slow(0.5, 3.0);
        s.apply_knock([1.0, 0.0, 0.0], 6.0);
        s.prune(4.0);
        assert_eq!(s.slow, None);
        assert!(s.knock.is_some());
        s.apply_slow(0.5, 9.0);
        s.clear();
        assert_eq!(s, Status::default());
    }
}
