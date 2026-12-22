//! When frame generation may run: the part of it that is only arithmetic.
//!
//! Frame generation here is vsync-only. The world is drawn on every second update and the update
//! between shows a frame made from the two before it, so the output runs at the display's rate and
//! the real frames at half of it. That only holds while a real frame (with the interpolation after
//! it) fits in two refresh intervals. The [`Governor`] watches the updates' intervals and turns
//! generation off when it does not (a stretched interval means the display repeated a frame, and a
//! frame made from stale neighbours looks worse than none), then tries again later, further apart
//! each time it fails, so a scene that cannot hold the cap is not flipped on and off at the player.

/// How many real frames the judgement looks at.
pub const WINDOW: usize = 40;
/// It does not judge on fewer than this many (the first frames after a start are slow).
pub const MIN_SAMPLES: usize = 20;
/// A real frame and the generated one after it take longer than this many refresh intervals when
/// the cap was missed (two is the cap; the intervals are whole vblanks, so 2.5 is "a vblank lost").
pub const MISS_ABOVE: f32 = 2.5;
/// Generation is turned off when this share of the window missed.
pub const MISS_SHARE: f32 = 0.3;
/// How long to wait before trying again after the first failure, and the longest wait (seconds).
pub const RETRY_FIRST_S: f32 = 10.0;
pub const RETRY_MAX_S: f32 = 120.0;
/// A run this long (seconds) without failing makes the next failure the first again.
pub const STABLE_S: f32 = 60.0;
/// The refresh interval is read from the cheap half of the updates (the generated ones): this many
/// intervals are kept, and the interval is their lower quartile.
const INTERVALS: usize = 120;

/// What the governor says to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// generation runs
    On,
    /// generation is off because the cap was not held; it tries again after a wait
    Backoff,
}

#[derive(Clone, Debug)]
pub struct Governor {
    verdict: Verdict,
    /// the real-plus-generated period (in refresh intervals) of the last [`WINDOW`] pairs
    periods: Vec<f32>,
    /// the generated updates' intervals, seconds
    intervals: Vec<f32>,
    /// seconds until the next try, while backing off
    wait: f32,
    /// the wait the next failure sets
    next_wait: f32,
    /// seconds it has run since it last went on
    ran: f32,
}

impl Default for Governor {
    fn default() -> Self {
        Governor { verdict: Verdict::On, periods: Vec::new(), intervals: Vec::new(), wait: 0.0, next_wait: RETRY_FIRST_S, ran: 0.0 }
    }
}

impl Governor {
    pub fn verdict(&self) -> Verdict {
        self.verdict
    }

    pub fn running(&self) -> bool {
        self.verdict == Verdict::On
    }

    /// Starts over, as when the player turns generation on: no wait, no memory.
    pub fn reset(&mut self) {
        *self = Governor::default();
    }

    /// The refresh interval the updates show, seconds: the lower quartile of the generated updates'
    /// intervals (they cost next to nothing, so they run at the display's pace; the lower quartile
    /// keeps one slow one from stretching it). None before there are a few.
    pub fn refresh_interval(&self) -> Option<f32> {
        if self.intervals.len() < 8 {
            return None;
        }
        let mut v = self.intervals.clone();
        v.sort_by(f32::total_cmp);
        Some(v[v.len() / 4])
    }

    /// One real update and the generated one after it: how long each took (seconds from the start
    /// of one update to the start of the next), and the display's refresh interval where the system
    /// reports it. Without it the interval is read from the updates (see [`Governor::refresh_interval`]),
    /// which is only right where the generated updates really are the cheap ones: with the renderer
    /// pipelined the wait for a real frame's GPU work lands on the update after it, and the
    /// "generated" intervals then run long. Returns the verdict after it.
    pub fn pair(&mut self, real: f32, generated: f32, refresh: Option<f32>) -> Verdict {
        if self.verdict != Verdict::On {
            return self.verdict;
        }
        self.ran += real + generated;
        self.intervals.push(generated);
        if self.intervals.len() > INTERVALS {
            self.intervals.remove(0);
        }
        let Some(v) = refresh.filter(|r| r.is_finite() && *r > 0.0).or_else(|| self.refresh_interval()) else { return self.verdict };
        self.periods.push((real + generated) / v.max(1.0e-4));
        if self.periods.len() > WINDOW {
            self.periods.remove(0);
        }
        if self.periods.len() >= MIN_SAMPLES {
            let missed = self.periods.iter().filter(|p| **p > MISS_ABOVE).count() as f32;
            if missed / self.periods.len() as f32 >= MISS_SHARE {
                self.fail();
            }
        }
        self.verdict
    }

    fn fail(&mut self) {
        if self.ran >= STABLE_S {
            self.next_wait = RETRY_FIRST_S;
        }
        self.verdict = Verdict::Backoff;
        self.wait = self.next_wait;
        self.next_wait = (self.next_wait * 2.0).min(RETRY_MAX_S);
        self.periods.clear();
        self.intervals.clear();
        self.ran = 0.0;
    }

    /// Time passes while generation is off (`seconds` since the last call). When the wait is over it
    /// turns generation back on, to be judged again from nothing.
    pub fn idle(&mut self, seconds: f32) -> Verdict {
        if self.verdict == Verdict::Backoff {
            self.wait -= seconds;
            if self.wait <= 0.0 {
                self.verdict = Verdict::On;
            }
        }
        self.verdict
    }

    /// Seconds left before the next try (0 unless backing off).
    pub fn wait_left(&self) -> f32 {
        if self.verdict == Verdict::Backoff { self.wait.max(0.0) } else { 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const V: f32 = 1.0 / 60.0;

    fn run(g: &mut Governor, pairs: usize, real: f32) {
        for _ in 0..pairs {
            g.pair(real, V, None);
        }
    }

    #[test]
    fn holds_while_a_real_frame_fits_in_two_intervals() {
        let mut g = Governor::default();
        run(&mut g, 300, V);
        run(&mut g, 300, V * 1.05);
        assert!(g.running());
        assert!((g.refresh_interval().unwrap() - V).abs() < 1.0e-6);
    }

    #[test]
    fn turns_off_when_most_pairs_lose_a_vblank() {
        let mut g = Governor::default();
        run(&mut g, 60, V);
        // real updates that take two intervals: a pair is three
        run(&mut g, WINDOW, V * 2.0);
        assert_eq!(g.verdict(), Verdict::Backoff);
        assert!(g.wait_left() > 0.0);
    }

    #[test]
    fn an_occasional_slow_frame_does_not_turn_it_off() {
        let mut g = Governor::default();
        for i in 0..400 {
            g.pair(if i % 10 == 0 { V * 3.0 } else { V }, V, None);
        }
        assert!(g.running(), "one in ten is under the share");
    }

    #[test]
    fn does_not_judge_before_it_has_enough_to_go_on() {
        let mut g = Governor::default();
        run(&mut g, MIN_SAMPLES - 5, V * 3.0);
        assert!(g.running());
    }

    #[test]
    fn tries_again_after_the_wait_and_waits_longer_each_time() {
        let mut g = Governor::default();
        let mut waits = Vec::new();
        for _ in 0..6 {
            // fails fast: every pair misses
            while g.running() {
                g.pair(V * 3.0, V, None);
            }
            waits.push(g.wait_left());
            // not yet
            assert_eq!(g.idle(1.0), Verdict::Backoff);
            // the rest of the wait
            let left = g.wait_left();
            assert_eq!(g.idle(left + 0.01), Verdict::On);
        }
        assert_eq!(waits[0], RETRY_FIRST_S);
        assert_eq!(waits[1], RETRY_FIRST_S * 2.0);
        assert!(waits.windows(2).all(|w| w[1] >= w[0]));
        assert_eq!(*waits.last().unwrap(), RETRY_MAX_S);
    }

    #[test]
    fn a_long_good_run_forgives_earlier_failures() {
        let mut g = Governor::default();
        while g.running() {
            g.pair(V * 3.0, V, None);
        }
        assert_eq!(g.wait_left(), RETRY_FIRST_S);
        g.idle(RETRY_FIRST_S + 1.0);
        // runs well for more than STABLE_S
        let pairs = (STABLE_S / (2.0 * V)) as usize + 10;
        run(&mut g, pairs, V);
        assert!(g.running());
        while g.running() {
            g.pair(V * 3.0, V, None);
        }
        assert_eq!(g.wait_left(), RETRY_FIRST_S, "the wait started over");
    }

    #[test]
    fn reset_clears_the_wait() {
        let mut g = Governor::default();
        while g.running() {
            g.pair(V * 3.0, V, None);
        }
        g.reset();
        assert!(g.running());
        assert_eq!(g.wait_left(), 0.0);
    }

    #[test]
    fn the_refresh_interval_follows_the_display_not_the_slow_frames() {
        let mut g = Governor::default();
        for i in 0..100 {
            g.pair(V, if i % 5 == 0 { V * 2.0 } else { V }, None);
        }
        let v = g.refresh_interval().unwrap();
        assert!((v - V).abs() < 1.0e-6, "{v}");
    }

    /// 100 updates of the real game (Home, FSR 2, a 59.88 Hz display) with generation on, as the client's
    /// frame log recorded them: `real` is 1 for a real update, the interval is the time since the update
    /// before. The renderer is pipelined, so a real update's cost shows up in the generated update after
    /// it: the "real" intervals run about 14 ms and the "generated" ones about 31 ms, a pair about 45 ms.
    const HOME_ON: &str = include_str!("testdata/home_on.csv");
    const DISPLAY: f32 = 1.0 / 59.88;

    /// Feeds the recorded updates as the driver does: at each real update, how long the real update
    /// before it took (the interval the generated update's row records) and how long this took.
    fn feed_home(g: &mut Governor, refresh: Option<f32>) -> usize {
        let mut last = 0.0_f32;
        let mut pairs = 0;
        for (i, line) in HOME_ON.lines().skip(1).enumerate() {
            let (real, ms) = line.split_once(',').unwrap();
            let dt = ms.parse::<f32>().unwrap() / 1000.0;
            if real == "0" {
                last = dt;
            } else if i >= 2 {
                g.pair(last, dt, refresh);
                pairs += 1;
            }
        }
        pairs
    }

    #[test]
    fn the_recorded_home_run_turns_it_off() {
        // the pairs took about 45 ms against a 33 ms cap: nearly every one lost a vblank
        let mut g = Governor::default();
        let pairs = feed_home(&mut g, Some(DISPLAY));
        assert!(pairs >= MIN_SAMPLES, "{pairs}");
        assert_eq!(g.verdict(), Verdict::Backoff);
        assert!(g.wait_left() > 0.0);
    }

    #[test]
    fn a_steady_33_ms_run_stays_on_however_the_renderer_splits_it() {
        for (real, generated) in [(DISPLAY, DISPLAY), (0.008, 2.0 * DISPLAY - 0.008), (0.014, 2.0 * DISPLAY - 0.014)] {
            let mut g = Governor::default();
            for _ in 0..600 {
                g.pair(real, generated, Some(DISPLAY));
            }
            assert!(g.running(), "{real} + {generated}");
        }
    }
}
