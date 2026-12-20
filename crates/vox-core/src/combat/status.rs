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

    /// The fraction of walking speed they have at `now`, `SLOW_FLOOR` to 1.0.
    pub fn speed_factor(&self, now: f64) -> f32 {
        match self.slow {
            Some((f, until)) if now < until => f.clamp(SLOW_FLOOR, 1.0),
            _ => 1.0,
        }
    }

    /// The shove for one step of `dt` seconds ending at `now`, in blocks. The knock's speed
    /// halves every [`KNOCK_HALF_LIFE_S`], and it is gone at its end, after which this is
    /// zero. A `dt` that is NaN or not positive gives zero and leaves the knock alone.
    pub fn take_knock(&mut self, dt: f32, now: f64) -> [f32; 3] {
        let Some((vel, until)) = self.knock else {
            return [0.0; 3];
        };
        if now >= until {
            self.knock = None;
            return [0.0; 3];
        }
        if !dt.is_finite() || dt <= 0.0 {
            return [0.0; 3];
        }
        let step = [vel[0] * dt, vel[1] * dt, vel[2] * dt];
        let keep = 0.5f32.powf(dt / KNOCK_HALF_LIFE_S);
        self.knock = Some(([vel[0] * keep, vel[1] * keep, vel[2] * keep], until));
        step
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
        // the first step alone is 0.4 blocks; the steps shrink geometrically, so the sum is
        // bounded by 0.4 / (1 - keep), about 1.94
        assert!(total[0] > 0.4 && total[0] < 2.0, "{}", total[0]);
        assert!((total[2] * 2.0 + total[0]).abs() < 1e-4, "the direction holds");
        assert!(last < 0.01);
        // past its end, nothing, and the knock is dropped
        assert_eq!(s.take_knock(0.05, 1.0), [0.0; 3]);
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
