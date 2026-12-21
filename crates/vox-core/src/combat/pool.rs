//! A stamina pool, a fighter's cooldowns and the lock while one swing plays out.
//!
//! All clockless: the caller passes `now` in seconds. Arithmetic is on `f32` and `f64` only, and
//! every number that may come from outside (a cost, a duration) is refused when it is NaN or
//! negative, so a bad value never reaches the state.

use super::MAX_COOLDOWNS;

/// How early, in seconds, a cooldown or a swing may be taken as over. Durations come from data
/// as `f32` and are widened to `f64` (0.8 becomes 0.800000011920929), while the server's clock
/// is a tick count times 0.1, so a cast exactly one cooldown later would land a hair early and
/// be refused. An `f32` is off by up to 6e-8 of its size, about 2e-6 s on a 30 s cooldown; a
/// millisecond covers that and is far below the 0.1 s tick, so no cast can slip in a tick early.
pub const TIME_SLACK_S: f64 = 1e-3;

/// A pool that spends in lumps and refills with time: stamina. `cur` stays within `0..=max`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pool {
    /// points now, as of the last call that took a time
    pub cur: f32,
    /// most it holds
    pub max: f32,
    /// points back each second once regeneration has started
    pub regen_per_s: f32,
    /// quiet seconds after a spend before regeneration starts
    pub regen_after_s: f64,
    /// when points were last spent
    pub spent_at: f64,
    /// how far time has been counted into `cur`: regeneration is paid from here, so calling
    /// `regen_to` twice does not pay the same seconds twice
    regen_at: f64,
}

impl Pool {
    /// A full pool, as at a join or a respawn. `now` is the time (seconds). A `max`, rate or
    /// quiet time that is NaN, infinite or negative is taken as 0, so `cur` stays within
    /// `0..=max` and the pool never goes backwards.
    pub fn full(max: f32, regen_per_s: f32, regen_after_s: f64, now: f64) -> Pool {
        let max = if max.is_finite() { max.max(0.0) } else { 0.0 };
        let regen_per_s = if regen_per_s.is_finite() { regen_per_s.max(0.0) } else { 0.0 };
        let regen_after_s = if regen_after_s.is_finite() { regen_after_s.max(0.0) } else { 0.0 };
        Pool { cur: max, max, regen_per_s, regen_after_s, spent_at: now, regen_at: now }
    }

    /// Take `n` points at time `now`, all or nothing. Returns whether they were taken: it
    /// refuses a cost that is NaN or negative, and one more than is there (leaving `cur` as it
    /// was). Time up to `now` is counted into the pool first, so a spend is judged on what has
    /// really come back. Spending nothing is not a spend, so it does not restart the quiet time.
    pub fn spend(&mut self, n: f32, now: f64) -> bool {
        if n.is_nan() || n < 0.0 || now.is_nan() {
            return false;
        }
        self.regen_to(now);
        if n > self.cur {
            return false;
        }
        if n > 0.0 {
            self.cur -= n;
            self.spent_at = now;
        }
        true
    }

    /// Give `n` points, up to `max`. Returns whether `cur` changed; NaN and negative gain
    /// nothing.
    pub fn gain(&mut self, n: f32) -> bool {
        if n.is_nan() || n <= 0.0 {
            return false;
        }
        let before = self.cur;
        self.cur = (self.cur + n).min(self.max);
        self.cur != before
    }

    /// Count the time up to `now` into the pool. Points come back at `regen_per_s` for the
    /// seconds since the last call, but never for the first `regen_after_s` after a spend.
    /// Returns whether `cur` changed. A `now` that is NaN or not later than what was already
    /// counted does nothing.
    pub fn regen_to(&mut self, now: f64) -> bool {
        // the later of the last count and the end of the quiet time
        let from = self.regen_at.max(self.spent_at + self.regen_after_s);
        if now.is_nan() || now <= from {
            return false;
        }
        self.regen_at = now;
        if self.cur >= self.max {
            return false;
        }
        let back = ((now - from) * f64::from(self.regen_per_s)) as f32;
        let before = self.cur;
        self.cur = (self.cur + back).min(self.max);
        self.cur != before
    }

    /// How full it is, from 0.0 to 1.0, for the HUD.
    pub fn frac(&self) -> f32 {
        if self.max > 0.0 { (self.cur / self.max).clamp(0.0, 1.0) } else { 0.0 }
    }
}

/// Seconds left on each ability's cooldown, as the time it is ready at. A short list sorted by
/// ability id, at most [`MAX_COOLDOWNS`] long.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cooldowns {
    /// (ability id, ready-at time), sorted by id
    list: Vec<(String, f64)>,
}

impl Cooldowns {
    /// No cooldowns running.
    pub fn new() -> Cooldowns {
        Cooldowns::default()
    }

    /// Is `id` ready at `now`? An ability never started is. A NaN `now` is never ready.
    pub fn ready(&self, id: &str, now: f64) -> bool {
        !now.is_nan() && self.left(id, now) <= TIME_SLACK_S
    }

    /// Start `id`'s cooldown for `secs` seconds from `now`, replacing a running one. Returns
    /// whether it started: it refuses a NaN or negative time, and a new id when the list is
    /// full of cooldowns that are still running (ones that have run out make room).
    pub fn start(&mut self, id: &str, now: f64, secs: f64) -> bool {
        if secs.is_nan() || secs < 0.0 || now.is_nan() {
            return false;
        }
        let ready_at = now + secs;
        match self.list.binary_search_by(|(k, _)| k.as_str().cmp(id)) {
            Ok(i) => {
                self.list[i].1 = ready_at;
                true
            }
            Err(_) => {
                if self.list.len() >= MAX_COOLDOWNS {
                    self.prune(now);
                }
                if self.list.len() >= MAX_COOLDOWNS {
                    return false;
                }
                // the list changed if it was pruned, so find the place again
                let at = self.list.binary_search_by(|(k, _)| k.as_str().cmp(id)).unwrap_or_else(|i| i);
                self.list.insert(at, (id.to_string(), ready_at));
                true
            }
        }
    }

    /// Seconds until `id` is ready, 0.0 when it is.
    pub fn left(&self, id: &str, now: f64) -> f64 {
        match self.list.binary_search_by(|(k, _)| k.as_str().cmp(id)) {
            Ok(i) => (self.list[i].1 - now).max(0.0),
            Err(_) => 0.0,
        }
    }

    /// Drop the cooldowns that have run out by `now`, by the same slack as [`Cooldowns::ready`].
    pub fn prune(&mut self, now: f64) {
        self.list.retain(|(_, ready_at)| *ready_at > now + TIME_SLACK_S);
    }

    /// How many are held, running or not.
    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// Is the list empty?
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
}

/// The lock while an ability plays out its cast and its recovery: nothing else starts until it
/// ends. The default is idle.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Swing {
    /// the ability being played, empty when idle
    pub ability: String,
    /// when the lock ends
    pub ends_at: f64,
}

impl Swing {
    /// Is a swing still playing at `now`? One that ends within [`TIME_SLACK_S`] counts as over.
    pub fn busy(&self, now: f64) -> bool {
        now + TIME_SLACK_S < self.ends_at
    }

    /// Start `ability`, locked for `secs` (its cast and its recovery together) from `now`.
    /// Returns whether it began: it refuses while busy and a NaN or negative time.
    pub fn begin(&mut self, ability: &str, now: f64, secs: f64) -> bool {
        if self.busy(now) || secs.is_nan() || secs < 0.0 || now.is_nan() {
            return false;
        }
        self.ability.clear();
        self.ability.push_str(ability);
        self.ends_at = now + secs;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::{STAMINA_MAX, STAMINA_REGEN_AFTER_S, STAMINA_REGEN_PER_S};

    fn stamina(now: f64) -> Pool {
        Pool::full(STAMINA_MAX, STAMINA_REGEN_PER_S, STAMINA_REGEN_AFTER_S, now)
    }

    #[test]
    fn a_pool_made_from_bad_numbers_stays_sane() {
        let p = Pool::full(f32::NAN, -5.0, f64::NAN, 0.0);
        assert_eq!((p.cur, p.max, p.regen_per_s, p.regen_after_s), (0.0, 0.0, 0.0, 0.0));
        let mut q = Pool::full(10.0, -2.0, -1.0, 0.0);
        assert!(q.spend(4.0, 1.0));
        assert!(!q.regen_to(100.0), "a negative rate is no rate");
        assert_eq!(q.cur, 6.0);
        let inf = Pool::full(f32::INFINITY, 1.0, 0.0, 0.0);
        assert_eq!(inf.max, 0.0);
    }

    #[test]
    fn a_nan_time_is_never_ready() {
        let mut c = Cooldowns::new();
        assert!(c.ready("a", 0.0));
        assert!(!c.ready("a", f64::NAN));
        c.start("a", 0.0, 5.0);
        assert!(!c.ready("a", f64::NAN));
    }

    #[test]
    fn spend_refuses_when_short_and_leaves_cur_unchanged() {
        let mut p = stamina(0.0);
        assert!(p.spend(70.0, 1.0));
        assert_eq!(p.cur, 30.0);
        let before = p;
        assert!(!p.spend(31.0, 1.0));
        assert_eq!(p, before);
        assert!(p.spend(30.0, 1.0));
        assert_eq!(p.cur, 0.0);
    }

    #[test]
    fn spend_refuses_nan_and_negative() {
        let mut p = stamina(0.0);
        let before = p;
        assert!(!p.spend(f32::NAN, 1.0));
        assert!(!p.spend(-5.0, 1.0));
        assert_eq!(p, before);
        assert!(!p.spend(f32::INFINITY, 1.0));
        assert_eq!(p.cur, STAMINA_MAX);
    }

    #[test]
    fn spending_nothing_does_not_restart_the_quiet_time() {
        let mut p = stamina(0.0);
        assert!(p.spend(50.0, 1.0));
        assert!(p.spend(0.0, 1.7));
        assert_eq!(p.spent_at, 1.0);
        assert!(p.regen_to(2.8));
    }

    #[test]
    fn regeneration_waits_then_fills() {
        let mut p = stamina(0.0);
        assert!(p.spend(50.0, 10.0));
        // inside the quiet time nothing comes back
        assert!(!p.regen_to(10.7));
        assert_eq!(p.cur, 50.0);
        // one second past the quiet time: 18 points
        assert!(p.regen_to(11.8));
        assert!((p.cur - 68.0).abs() < 1e-3);
        // the same time again pays nothing twice
        assert!(!p.regen_to(11.8));
        assert!(!p.regen_to(11.0));
        // a long wait fills it and stops at max
        assert!(p.regen_to(100.0));
        assert_eq!(p.cur, STAMINA_MAX);
        assert!(!p.regen_to(200.0));
    }

    #[test]
    fn a_spend_in_the_middle_of_regeneration_restarts_the_wait() {
        let mut p = stamina(0.0);
        assert!(p.spend(100.0, 0.0));
        assert!(p.regen_to(1.8));
        assert!((p.cur - 18.0).abs() < 1e-3);
        assert!(p.spend(10.0, 2.0));
        assert!(!p.regen_to(2.5));
        // the spend counted the 0.2 s past 1.8 first (3.6 points), then took 10; the wait ends at 2.8
        assert!((p.cur - 11.6).abs() < 1e-3);
        assert!(p.regen_to(3.8));
        assert!((p.cur - 29.6).abs() < 1e-3);
    }

    #[test]
    fn a_nan_time_does_nothing() {
        let mut p = stamina(0.0);
        assert!(p.spend(50.0, 1.0));
        assert!(!p.regen_to(f64::NAN));
        assert_eq!(p.cur, 50.0);
    }

    #[test]
    fn gain_clamps_at_max_and_refuses_nan() {
        let mut p = stamina(0.0);
        assert!(p.spend(40.0, 0.0));
        assert!(!p.gain(f32::NAN));
        assert!(!p.gain(-3.0));
        assert!(p.gain(10.0));
        assert_eq!(p.cur, 70.0);
        assert!(p.gain(1000.0));
        assert_eq!(p.cur, STAMINA_MAX);
        assert!(!p.gain(1.0));
    }

    #[test]
    fn frac_runs_from_empty_to_full() {
        let mut p = stamina(0.0);
        assert_eq!(p.frac(), 1.0);
        assert!(p.spend(75.0, 0.0));
        assert_eq!(p.frac(), 0.25);
        assert_eq!(Pool::full(0.0, 1.0, 1.0, 0.0).frac(), 0.0);
    }

    #[test]
    fn a_cooldown_is_ready_until_started_then_counts_down() {
        let mut c = Cooldowns::new();
        assert!(c.ready("slash", 0.0));
        assert_eq!(c.left("slash", 0.0), 0.0);
        assert!(c.start("slash", 10.0, 2.5));
        assert!(!c.ready("slash", 10.0));
        assert!(!c.ready("slash", 12.4));
        assert!((c.left("slash", 11.0) - 1.5).abs() < 1e-9);
        assert!(c.ready("slash", 12.5));
        assert_eq!(c.left("slash", 13.0), 0.0);
        // other abilities are untouched
        assert!(c.ready("bash", 10.0));
    }

    #[test]
    fn starting_again_replaces_and_bad_times_are_refused() {
        let mut c = Cooldowns::new();
        assert!(c.start("slash", 0.0, 5.0));
        assert!(c.start("slash", 1.0, 1.0));
        assert_eq!(c.len(), 1);
        assert!(c.ready("slash", 2.0));
        assert!(!c.start("bash", 0.0, f64::NAN));
        assert!(!c.start("bash", 0.0, -1.0));
        assert_eq!(c.len(), 1);
    }

    #[test]
    fn prune_drops_only_the_finished() {
        let mut c = Cooldowns::new();
        assert!(c.start("b", 0.0, 1.0));
        assert!(c.start("a", 0.0, 5.0));
        assert!(c.start("c", 0.0, 3.0));
        c.prune(3.0);
        assert_eq!(c.len(), 1);
        assert!(!c.ready("a", 3.0));
        c.prune(5.0);
        assert!(c.is_empty());
    }

    #[test]
    fn a_full_list_refuses_new_ids_until_one_runs_out() {
        let mut c = Cooldowns::new();
        for i in 0..MAX_COOLDOWNS {
            assert!(c.start(&format!("a{i:02}"), 0.0, 10.0));
        }
        assert_eq!(c.len(), MAX_COOLDOWNS);
        assert!(!c.start("extra", 1.0, 10.0));
        // one already in the list can still be restarted
        assert!(c.start("a03", 1.0, 20.0));
        // once the others have run out there is room: only a03 (to 21.0) is still running
        assert!(c.start("extra", 11.0, 1.0));
        assert_eq!(c.len(), 2);
        assert!(!c.ready("extra", 11.5));
        assert!(!c.ready("a03", 11.5));
    }

    #[test]
    fn the_list_stays_sorted_by_id() {
        let mut c = Cooldowns::new();
        for id in ["m", "c", "x", "a"] {
            assert!(c.start(id, 0.0, 1.0));
        }
        let ids: Vec<&str> = c.list.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(ids, ["a", "c", "m", "x"]);
    }

    #[test]
    fn a_cooldown_widened_from_f32_is_ready_exactly_one_cooldown_later() {
        // the server's clock is tick * 0.1 and durations are f32 widened to f64
        let secs = f64::from(0.8_f32);
        assert!(secs > 0.8);
        for tick in 0..200_u64 {
            let mut c = Cooldowns::new();
            let t = tick as f64 * 0.1;
            assert!(c.start("slash", t, secs));
            assert!(!c.ready("slash", (tick + 7) as f64 * 0.1), "a tick early is refused");
            assert!(c.ready("slash", (tick + 8) as f64 * 0.1), "exactly one cooldown later, tick {tick}");
        }
    }

    #[test]
    fn a_swing_widened_from_f32_is_over_exactly_when_its_time_is() {
        let secs = f64::from(0.3_f32 + 0.5_f32);
        for tick in 0..200_u64 {
            let mut s = Swing::default();
            assert!(s.begin("slash", tick as f64 * 0.1, secs));
            assert!(s.busy((tick + 7) as f64 * 0.1));
            assert!(!s.busy((tick + 8) as f64 * 0.1), "tick {tick}");
        }
    }

    #[test]
    fn a_swing_locks_for_its_cast_and_recovery() {
        let mut s = Swing::default();
        assert!(!s.busy(0.0));
        assert!(s.begin("slash", 5.0, 0.6));
        assert_eq!(s.ability, "slash");
        assert!(s.busy(5.0));
        assert!(s.busy(5.59));
        assert!(!s.busy(5.6));
        // no second swing while the first plays
        assert!(!s.begin("bash", 5.3, 0.4));
        assert_eq!(s.ability, "slash");
        assert!(s.begin("bash", 5.6, 0.4));
        assert_eq!(s.ability, "bash");
        assert!(!s.begin("slash", 7.0, f64::NAN));
        assert!(!s.begin("slash", 7.0, -1.0));
    }
}
