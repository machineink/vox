//! Where a body was a moment ago: a short ring of positions by time, for rewinding a hit.
//!
//! A hit is judged where its target stood when the shooter saw them, not where they stand now.
//! The server keeps each body's last few positions on its one world clock (seconds since the world
//! started) and asks for the place at an earlier time. In between two samples the place is
//! interpolated. A time older than the oldest sample, or more than [`MAX_EXTRAP_S`] later than the
//! newest, has no answer: the ring never guesses beyond what it saw. Positions are in blocks.
//!
//! Two samples are a step, not interpolated across, when the later one is further off than the body
//! could have gone since (a teleport: a control page's goto) or more than [`MAX_EXTRAP_S`] later: the
//! body is at the earlier place until the later sample's time, and at the later one from it. The past
//! is kept, so a body that froze and then jumped can still be hit where it stood. Only a jump beyond
//! that limit (about 14 m at the default speeds) is seen; whoever moves a body itself (a `Correct`,
//! a waypoint trip) calls [`PosRing::clear`], which empties the ring.
//!
//! The times are whatever clock the caller pushes with; the server pushes and asks by the world
//! clock only, never by a combat or agent tick count.

use std::collections::VecDeque;

/// How many samples a ring holds: about 1.3 s at the fast tick's 25 Hz.
pub const CAPACITY: usize = 32;
/// How far later than its newest sample a ring still answers (the newest is returned, not guessed past).
pub const MAX_EXTRAP_S: f64 = 0.2;
/// The furthest back a hit may be rewound, seconds.
pub const MAX_REWIND_S: f64 = 0.5;

/// The time a rewind may ask for: `at_s` held to `[now_s - MAX_REWIND_S, now_s]`. A time that is not
/// a number is taken as `now_s` (no rewind), so a bad request never reaches into the past.
pub fn clamp_back(now_s: f64, at_s: f64) -> f64 {
    if !at_s.is_finite() || !now_s.is_finite() {
        return now_s;
    }
    at_s.clamp(now_s - MAX_REWIND_S, now_s)
}

/// Where the body was at one time.
#[derive(Clone, Copy, Debug)]
struct Sample {
    t: f64,
    at: [f32; 3],
    /// the body did not move here from the sample before through the places between
    step: bool,
}

/// A body's recent positions, oldest first, by time.
#[derive(Clone, Debug, Default)]
pub struct PosRing {
    samples: VecDeque<Sample>,
}

impl PosRing {
    /// Keeps `at` as the place at `t_s`, dropping the oldest sample past [`CAPACITY`]. A sample that
    /// is not finite, or older than the newest, is ignored; one at the same time replaces it.
    ///
    /// `fastest` is the fastest a body legally moves, in blocks a second. A sample further from the
    /// newest than that over the time between them, or more than [`MAX_EXTRAP_S`] after it, is a
    /// step (see the module doc). The distance allowed counts at least [`MAX_EXTRAP_S`]: poses arrive
    /// unevenly, so one tick may carry several ticks' movement.
    pub fn push(&mut self, t_s: f64, at: [f32; 3], fastest: f32) {
        if !t_s.is_finite() || !at.iter().all(|v| v.is_finite()) {
            return;
        }
        let mut step = false;
        if let Some(&last) = self.samples.back() {
            if t_s < last.t {
                return;
            }
            let since = t_s - last.t;
            let reach = f64::from(fastest) * since.max(MAX_EXTRAP_S);
            let jump = (0..3).map(|k| f64::from(at[k] - last.at[k]).powi(2)).sum::<f64>().sqrt();
            step = since > MAX_EXTRAP_S || jump > reach;
            // a jump at the same time is kept beside the one it left, so the past before it stays
            if t_s == last.t && !step {
                self.samples.pop_back();
                step = last.step;
            }
        }
        if self.samples.len() == CAPACITY {
            self.samples.pop_front();
        }
        self.samples.push_back(Sample { t: t_s, at, step });
    }

    /// Where the body was at `t_s`, linearly between the samples either side; across a step, the
    /// earlier one. None: no samples, `t_s` older than the oldest, or later than the newest by more
    /// than [`MAX_EXTRAP_S`]. A time a little past the newest gives the newest.
    pub fn at(&self, t_s: f64) -> Option<[f32; 3]> {
        let (oldest, newest) = (self.samples.front()?, self.samples.back()?);
        if !t_s.is_finite() || t_s < oldest.t || t_s > newest.t + MAX_EXTRAP_S {
            return None;
        }
        if t_s >= newest.t {
            return Some(newest.at);
        }
        // the first sample later than `t_s`; there is one, and one before it, as `oldest <= t_s < newest`
        let i = self.samples.partition_point(|s| s.t <= t_s);
        let a = self.samples.get(i.checked_sub(1)?)?;
        let b = self.samples.get(i)?;
        if b.step {
            return Some(a.at);
        }
        let f = if b.t > a.t { ((t_s - a.t) / (b.t - a.t)) as f32 } else { 0.0 };
        Some(std::array::from_fn(|k| a.at[k] + (b.at[k] - a.at[k]) * f))
    }

    /// Every place kept from `since_s` on, oldest first.
    pub fn since(&self, since_s: f64) -> impl Iterator<Item = [f32; 3]> + '_ {
        self.samples.iter().filter(move |s| s.t >= since_s).map(|s| s.at)
    }

    /// Forgets every sample (the body was moved by the server, so the past is no use).
    pub fn clear(&mut self) {
        self.samples.clear();
    }

    /// How many samples are held.
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    /// Whether no sample is held.
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::moves::{MAX_FALL, MAX_SPEED};

    /// Blocks a second: the fastest the server takes a move at, with the default falling.
    const FASTEST: f32 = crate::in_blocks(MAX_FALL);

    fn ring(n: usize) -> PosRing {
        let mut r = PosRing::default();
        for i in 0..n {
            r.push(i as f64 * 0.04, [i as f32, 0.0, 0.0], FASTEST);
        }
        r
    }

    #[test]
    fn history_interpolates_between_samples() {
        let r = ring(4);
        let mid = r.at(0.06).unwrap();
        assert!((mid[0] - 1.5).abs() < 1e-5, "{mid:?}");
        assert_eq!(r.at(0.04), Some([1.0, 0.0, 0.0]));
        assert_eq!(r.at(0.0), Some([0.0, 0.0, 0.0]));
    }

    #[test]
    fn history_midpoint_of_two_samples_is_the_mean() {
        let mut r = PosRing::default();
        r.push(1.0, [0.0, 2.0, 4.0], FASTEST);
        r.push(1.125, [2.0, 4.0, 8.0], FASTEST);
        assert_eq!(r.at(1.0625), Some([1.0, 3.0, 6.0]));
    }

    #[test]
    fn history_does_not_extrapolate() {
        let r = ring(4);
        // the newest is at 0.12
        assert_eq!(r.at(0.12 + 0.1), Some([3.0, 0.0, 0.0]), "a little later: the newest, not a guess past it");
        assert_eq!(r.at(0.12 + MAX_EXTRAP_S + 0.01), None, "too late");
        assert_eq!(r.at(-0.01), None, "older than the oldest");
        assert_eq!(PosRing::default().at(0.0), None, "empty");
        assert_eq!(r.at(f64::NAN), None);
    }

    #[test]
    fn history_wraps_at_its_capacity() {
        let r = ring(CAPACITY + 10);
        assert_eq!(r.len(), CAPACITY);
        // the first ten are gone, the eleventh is the oldest
        assert_eq!(r.at(9.0 * 0.04), None);
        assert_eq!(r.at(10.0 * 0.04), Some([10.0, 0.0, 0.0]));
        let newest = (CAPACITY + 9) as f64 * 0.04;
        assert_eq!(r.at(newest), Some([(CAPACITY + 9) as f32, 0.0, 0.0]));
    }

    #[test]
    fn history_ignores_bad_and_older_samples_and_replaces_equal_times() {
        let mut r = PosRing::default();
        r.push(1.0, [1.0; 3], FASTEST);
        r.push(f64::NAN, [2.0; 3], FASTEST);
        r.push(2.0, [f32::NAN, 0.0, 0.0], FASTEST);
        r.push(0.5, [3.0; 3], FASTEST);
        assert_eq!(r.len(), 1);
        r.push(1.0, [4.0; 3], FASTEST);
        assert_eq!(r.len(), 1);
        assert_eq!(r.at(1.0), Some([4.0; 3]));
    }

    #[test]
    fn history_clear_empties_the_ring() {
        let mut r = ring(5);
        r.clear();
        assert!(r.is_empty());
        assert_eq!(r.at(0.04), None);
    }

    #[test]
    fn history_clamp_holds_a_request_to_the_rewind_window() {
        assert_eq!(clamp_back(10.0, 9.9), 9.9);
        assert_eq!(clamp_back(10.0, 0.0), 10.0 - MAX_REWIND_S);
        assert_eq!(clamp_back(10.0, 11.0), 10.0, "never later than now");
        assert_eq!(clamp_back(10.0, f64::NAN), 10.0);
        assert_eq!(clamp_back(10.0, f64::NEG_INFINITY), 10.0);
        assert_eq!(clamp_back(10.0, f64::INFINITY), 10.0);
    }

    /// A ring fed a body going at `speed` (blocks a second) along `axis`: one sample per 0.04 s tick,
    /// each tick having moved for `moved[i % len]` seconds (uneven poses). Returns it and the places.
    fn moving(speed: f32, axis: usize, moved: &[f64]) -> (PosRing, Vec<[f32; 3]>) {
        let mut r = PosRing::default();
        let mut at = [0.0f32; 3];
        let mut places = Vec::new();
        for i in 0..20 {
            at[axis] += speed * moved[i % moved.len()] as f32;
            r.push(i as f64 * 0.04, at, FASTEST);
            places.push(at);
        }
        (r, places)
    }

    #[test]
    fn history_interpolates_the_fastest_legal_flight_and_fall() {
        // 30 Hz poses on a 25 Hz tick (some ticks carry two), and a 0.2 s bunch after a hitch
        let uneven: [f64; 5] = [1.0 / 30.0, 1.0 / 30.0, 1.0 / 30.0, 1.0 / 30.0, 2.0 / 30.0];
        let bunched: [f64; 5] = [0.0, 0.0, 0.0, 0.0, 0.2];
        for (speed, axis) in [(crate::in_blocks(MAX_SPEED), 0), (-FASTEST, 1)] {
            for moved in [&[0.04][..], &uneven, &bunched] {
                let (r, places) = moving(speed, axis, moved);
                assert_eq!(r.len(), places.len());
                for (i, pair) in places.windows(2).enumerate() {
                    let got = r.at((i as f64 + 0.5) * 0.04).unwrap()[axis];
                    let mean = 0.5 * (pair[0][axis] + pair[1][axis]);
                    assert!((got - mean).abs() < 0.01, "speed {speed} moved {moved:?} at {i}: {got} not {mean}");
                }
            }
        }
    }

    #[test]
    fn history_steps_over_a_jump_no_body_could_make_and_keeps_the_past() {
        let mut r = ring(5);
        // the newest is x = 4 at 0.16; a place 200 blocks off one tick later is a teleport
        r.push(0.2, [204.0, 0.0, 0.0], FASTEST);
        assert_eq!(r.len(), 6);
        for t in [0.16, 0.17, 0.18, 0.19999] {
            assert_eq!(r.at(t), Some([4.0, 0.0, 0.0]), "at {t}");
        }
        assert_eq!(r.at(0.2), Some([204.0, 0.0, 0.0]));
        assert_eq!(r.at(0.04), Some([1.0, 0.0, 0.0]), "the past is kept");
        // one at the same time is a jump too: the later place from that time, the past as it was
        r.push(0.2, [204.0, -200.0, 0.0], FASTEST);
        assert_eq!(r.at(0.19), Some([4.0, 0.0, 0.0]));
        assert_eq!(r.at(0.2), Some([204.0, -200.0, 0.0]));
        r.push(0.24, [204.0, -200.0, 200.0], FASTEST);
        assert_eq!(r.at(0.22), Some([204.0, -200.0, 0.0]));
        assert_eq!(r.at(0.24), Some([204.0, -200.0, 200.0]));
    }

    #[test]
    fn history_a_small_move_at_the_time_of_a_jump_keeps_the_step() {
        let mut r = ring(5);
        r.push(0.2, [204.0, 0.0, 0.0], FASTEST);
        r.push(0.2, [205.0, 0.0, 0.0], FASTEST);
        assert_eq!(r.len(), 6, "replaced, not added");
        assert_eq!(r.at(0.18), Some([4.0, 0.0, 0.0]), "no place between the two sides");
        assert_eq!(r.at(0.2), Some([205.0, 0.0, 0.0]));
    }

    #[test]
    fn history_steps_over_a_gap_longer_than_it_extrapolates() {
        let mut r = PosRing::default();
        r.push(0.0, [0.0; 3], FASTEST);
        // 8 blocks in 0.4 s is an easy walk, but nothing says where the body was in between
        r.push(0.4, [8.0, 0.0, 0.0], FASTEST);
        for t in [0.0, 0.1, 0.3, 0.39999] {
            assert_eq!(r.at(t), Some([0.0; 3]), "at {t}");
        }
        assert_eq!(r.at(0.4), Some([8.0, 0.0, 0.0]));
        // a gap within it is interpolated
        r.push(0.6, [10.0, 0.0, 0.0], FASTEST);
        assert!((r.at(0.5).unwrap()[0] - 9.0).abs() < 1e-4);
    }

    #[test]
    fn history_counts_the_time_between_samples_for_a_jump() {
        // 50 blocks in 0.2 s is a legal fall (280 blocks a second); 60 is not
        for (far, between) in [(50.0, 25.0), (60.0, 0.0)] {
            let mut r = PosRing::default();
            r.push(0.0, [0.0; 3], FASTEST);
            r.push(0.2, [far, 0.0, 0.0], FASTEST);
            assert!((r.at(0.1).unwrap()[0] - between).abs() < 1e-3, "{far}: {:?}", r.at(0.1));
        }
    }
}
