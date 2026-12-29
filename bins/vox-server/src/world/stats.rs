//! The world's stats for the operator: who is connected and what each is still owed (chunks, far
//! tiles), the light's queues, how long the sim ticks and the fast ticks took (the last, and the average and worst of the window), and the worst time of each step of the tick (`governor::Stepper`). Made on the world thread and
//! published every ten seconds for readers on other threads (`Server::stats`, `vox-host`'s
//! `/api/host/stats`), with one log line of the totals a minute. A player is named by its connection
//! number and player id only: no names, no accounts.

use super::governor::{STEP_COUNT, STEP_NAMES};
use super::*;

/// How often the stats are published; a reader sees one at most this old.
const PUBLISH_EVERY: Duration = Duration::from_secs(10);
/// How often the totals go to the log.
const LOG_EVERY: Duration = Duration::from_secs(60);

/// One world's stats at one moment. A snapshot: a tick may move the counts before a reader sees them.
#[derive(Debug, Clone, PartialEq)]
pub struct Stats {
    /// the world's name (its id)
    pub world: String,
    /// seconds since the world started
    pub uptime_s: u64,
    /// how long the last sim tick took, in milliseconds
    pub sim_ms: f32,
    /// the average sim tick time over the window since the last publish, in milliseconds (0 when no tick ran)
    pub sim_ms_avg: f32,
    /// the longest sim tick in that window, in milliseconds
    pub sim_ms_max: f32,
    /// how many sim ticks ran in that window
    pub ticks: u32,
    /// the average fast tick time over the same window, in milliseconds (0 when none ran)
    pub fast_ms_avg: f32,
    /// the longest fast tick in that window, in milliseconds
    pub fast_ms_max: f32,
    /// the longest each step of the sim tick took in the window, in milliseconds, in `governor::Step` order
    pub step_ms_max: [f32; STEP_COUNT],
    /// whether the tick governor is skipping the optional steps now
    pub shedding: bool,
    /// the farthest the server's shadow walk (`walk.rs`) ended from a client's own pose in the window, in metres
    pub walk_diverge_max_m: f32,
    /// the mean of those distances over the window, in metres (0 when none were measured)
    pub walk_diverge_avg_m: f32,
    /// walks that started again from the pose in the window. A distance over 3 m is not counted in the two figures above, so
    /// `walk_diverge_max_m` never shows more than 3 m: read this count with it, because a real disagreement (a stair taken for a
    /// cube) also ends as a reseed
    pub walk_reseeds: u32,
    /// shadow mode: times a walk was put back at the pose for ending 5 cm or more from it (how often a player would be corrected)
    pub walk_corrections: u32,
    /// poses the walk was measured against in the window. A divergence of 0 means the two walks agreed
    /// exactly only when this is not 0
    pub walk_measured: u32,
    /// steps walked in the window with a push from others that the client said it felt
    pub walk_pushed: u32,
    /// move commands the walk dropped in the window: for waiting more than 12 steps past what the clock allows (a client that sends in bursts or floods), or because 120 already waited
    pub walk_dropped: u32,
    /// connections playing (witnesses included)
    pub players: usize,
    /// connections watching without playing
    pub watchers: usize,
    pub light: LightStats,
    /// one entry per playing connection, by connection number
    pub per_player: Vec<PlayerStats>,
}

/// What one playing connection is owed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerStats {
    pub conn: u64,
    pub player: u32,
    /// chunks with blocks in view that wait to be sent to them
    pub chunks_pending: usize,
    /// chunks they hold
    pub chunks_sent: usize,
    /// far tiles still owed to them
    pub far_pending: usize,
}

/// The light's queues: the edits and whole chunks the relight owes, and the chunks whose light is
/// waiting to go out (`light_sends` for moved light, `edit_sends` for edits' chunks).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LightStats {
    /// edits waiting or in progress
    pub edits_waiting: usize,
    /// chunks owed a whole relight that no edit waits on (a chunk owed both is counted as an edit's)
    pub whole_chunks_waiting: usize,
    pub light_sends: usize,
    pub edit_sends: usize,
}

impl Stats {
    /// The stats as JSON, for `/api/host/stats`. Built with `serde_json::json!`, field by field, so nothing is added by accident.
    pub fn to_json(&self) -> serde_json::Value {
        let per_player: Vec<serde_json::Value> = self
            .per_player
            .iter()
            .map(|p| {
                serde_json::json!({
                    "conn": p.conn,
                    "player": p.player,
                    "chunks_pending": p.chunks_pending,
                    "chunks_sent": p.chunks_sent,
                    "far_pending": p.far_pending,
                })
            })
            .collect();
        let step_ms_max: serde_json::Map<String, serde_json::Value> =
            STEP_NAMES.iter().zip(self.step_ms_max).map(|(name, ms)| (name.to_string(), serde_json::json!(ms))).collect();
        serde_json::json!({
            "world": self.world,
            "uptime_s": self.uptime_s,
            "sim_ms": self.sim_ms,
            "sim_ms_avg": self.sim_ms_avg,
            "sim_ms_max": self.sim_ms_max,
            "ticks": self.ticks,
            "fast_ms_avg": self.fast_ms_avg,
            "fast_ms_max": self.fast_ms_max,
            "step_ms_max": step_ms_max,
            "shedding": self.shedding,
            "walk_diverge_max_m": self.walk_diverge_max_m,
            "walk_diverge_avg_m": self.walk_diverge_avg_m,
            "walk_reseeds": self.walk_reseeds,
            "walk_corrections": self.walk_corrections,
            "walk_measured": self.walk_measured,
            "walk_pushed": self.walk_pushed,
            "walk_dropped": self.walk_dropped,
            "players": self.players,
            "watchers": self.watchers,
            "light": {
                "edits_waiting": self.light.edits_waiting,
                "whole_chunks_waiting": self.light.whole_chunks_waiting,
                "light_sends": self.light.light_sends,
                "edit_sends": self.light.edit_sends,
            },
            "per_player": per_player,
        })
    }
}

impl WorldState {
    /// The world's stats now. `sim_ms` is the last sim tick's time, which the run loop measures;
    /// `window` is the ticks since the last publish.
    pub(super) fn stats(&mut self, sim_ms: f32, window: TickWindow) -> Stats {
        let now = self.started.elapsed().as_secs_f64();
        let walk = self.walk_window();
        let mut per_player: Vec<PlayerStats> = self
            .players
            .iter()
            .map(|(conn, p)| PlayerStats {
                conn: *conn,
                player: p.id,
                chunks_pending: p.interest.as_ref().map_or(0, |i| i.pending_len()),
                chunks_sent: p.interest.as_ref().map_or(0, |i| i.sent_len()),
                far_pending: p.far.as_ref().map_or(0, |f| f.pending_len(now, &self.far)),
            })
            .collect();
        // a map has no order; the log and the JSON should read the same from one stats to the next
        per_player.sort_by_key(|p| p.conn);
        let (edits_waiting, whole_chunks_waiting) = self.relights.waiting();
        Stats {
            world: self.cfg.name.clone(),
            uptime_s: self.started.elapsed().as_secs(),
            sim_ms,
            sim_ms_avg: window.avg(),
            sim_ms_max: window.max,
            ticks: window.n,
            fast_ms_avg: window.fast_avg(),
            fast_ms_max: window.fast_max,
            step_ms_max: window.step_max,
            shedding: self.governor.shedding(),
            walk_diverge_max_m: walk.max_m,
            walk_diverge_avg_m: walk.avg_m(),
            walk_reseeds: walk.reseeds,
            walk_corrections: walk.corrections,
            walk_measured: walk.n,
            walk_pushed: walk.pushed,
            walk_dropped: walk.dropped,
            players: self.players.len(),
            watchers: self.watchers.len(),
            light: LightStats { edits_waiting, whole_chunks_waiting, light_sends: self.light_sends.len(), edit_sends: self.relights.edit_sends.len() },
            per_player,
        }
    }
}

/// The sim ticks' times since the last publish: their sum, the longest and how many. A load test
/// needs these, because the last tick alone says little about ten seconds of them.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct TickWindow {
    sum: f32,
    max: f32,
    n: u32,
    /// the same for the fast ticks
    fast_sum: f32,
    fast_max: f32,
    fast_n: u32,
    /// the longest each step of the tick took
    step_max: [f32; STEP_COUNT],
}

impl TickWindow {
    /// The average tick time in milliseconds; 0 with no ticks.
    fn avg(&self) -> f32 {
        if self.n == 0 { 0.0 } else { self.sum / self.n as f32 }
    }

    /// The average fast tick time in milliseconds; 0 with none.
    fn fast_avg(&self) -> f32 {
        if self.fast_n == 0 { 0.0 } else { self.fast_sum / self.fast_n as f32 }
    }
}

/// Publishes the stats from the world thread on a timer, and logs their totals once a minute.
pub(crate) struct Publish {
    out: Arc<Mutex<Option<Stats>>>,
    window: TickWindow,
    next: Instant,
    next_log: Instant,
}

impl Publish {
    pub(crate) fn new(out: Arc<Mutex<Option<Stats>>>) -> Publish {
        // the first stats go out at the first tick, so a reader is not kept waiting ten seconds
        let now = Instant::now();
        Publish { out, window: TickWindow::default(), next: now, next_log: now + LOG_EVERY }
    }

    /// Adds one sim tick's time, in milliseconds, and each of its steps' times, to the window being collected.
    pub(crate) fn record(&mut self, sim_ms: f32, steps: &[f32; STEP_COUNT]) {
        for (max, ms) in self.window.step_max.iter_mut().zip(steps) {
            *max = max.max(*ms);
        }
        self.window.sum += sim_ms;
        self.window.max = self.window.max.max(sim_ms);
        self.window.n = self.window.n.saturating_add(1);
    }

    /// Adds one fast tick's time, in milliseconds, to the window being collected.
    pub(crate) fn record_fast(&mut self, ms: f32) {
        self.window.fast_sum += ms;
        self.window.fast_max = self.window.fast_max.max(ms);
        self.window.fast_n = self.window.fast_n.saturating_add(1);
    }

    /// Makes and publishes the stats when one is due at `now`; `make` is not called otherwise. It is
    /// given the window of ticks since the last publish, and the window starts again after it.
    pub(crate) fn step(&mut self, now: Instant, make: impl FnOnce(TickWindow) -> Stats) {
        if now < self.next {
            return;
        }
        let s = make(std::mem::take(&mut self.window));
        if now >= self.next_log {
            self.next_log = now + LOG_EVERY;
            let chunks: usize = s.per_player.iter().map(|p| p.chunks_pending).sum();
            let far: usize = s.per_player.iter().map(|p| p.far_pending).sum();
            tracing::info!(
                "stats {}: {} players, {} watchers, {} chunks waiting to send, {} far tiles owed, {} edits and {} whole chunks waiting for light, {} light sends, {} edit sends, last tick {:.1} ms, {:.1} ms on average and {:.1} ms at most over {} ticks",
                s.world,
                s.players,
                s.watchers,
                chunks,
                far,
                s.light.edits_waiting,
                s.light.whole_chunks_waiting,
                s.light.light_sends,
                s.light.edit_sends,
                s.sim_ms,
                s.sim_ms_avg,
                s.sim_ms_max,
                s.ticks,
            );
        }
        self.next = now + PUBLISH_EVERY;
        *self.out.lock().unwrap_or_else(|e| e.into_inner()) = Some(s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Stats {
        Stats {
            world: "unit".into(),
            uptime_s: 7,
            sim_ms: 1.5,
            sim_ms_avg: 1.25,
            sim_ms_max: 3.0,
            ticks: 8,
            fast_ms_avg: 0.5,
            fast_ms_max: 1.0,
            step_ms_max: [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7],
            shedding: false,
            walk_diverge_max_m: 0.5,
            walk_diverge_avg_m: 0.25,
            walk_reseeds: 1,
            walk_corrections: 0,
            walk_measured: 0,
            walk_pushed: 0,
            walk_dropped: 2,
            players: 1,
            watchers: 2,
            light: LightStats { edits_waiting: 3, whole_chunks_waiting: 4, light_sends: 5, edit_sends: 6 },
            per_player: vec![PlayerStats { conn: 9, player: 4, chunks_pending: 10, chunks_sent: 11, far_pending: 12 }],
        }
    }

    /// Every key in the JSON, at any depth.
    fn keys(v: &serde_json::Value, out: &mut Vec<String>) {
        match v {
            serde_json::Value::Object(m) => {
                for (k, x) in m {
                    out.push(k.clone());
                    keys(x, out);
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| keys(x, out)),
            _ => {}
        }
    }

    #[test]
    fn stats_json_has_no_names_or_accounts() {
        let json = sample().to_json();
        let mut all = Vec::new();
        keys(&json, &mut all);
        all.sort();
        all.dedup();
        assert_eq!(
            all,
            ["agent", "chunks_pending", "chunks_sent", "conn", "edit_sends", "edits_waiting", "far_pending", "fast_ms_avg", "fast_ms_max", "light", "light_sends", "per_player", "player", "players", "rest", "script", "shedding", "sim", "sim_ms", "sim_ms_avg", "sim_ms_max", "step_ms_max", "stream", "ticks", "uptime_s", "walk_corrections", "walk_diverge_avg_m", "walk_diverge_max_m", "walk_dropped", "walk_measured", "walk_pushed", "walk_reseeds", "watchers", "weather", "whole_chunks_waiting", "world"]
        );
        let text = json.to_string();
        assert!(!text.contains("name") && !text.contains("account") && !text.contains("avatar"), "{text}");
    }

    #[test]
    fn stats_of_an_empty_world_name_the_world_and_nobody() {
        let dir = std::env::temp_dir().join(format!("vox-stats-unit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("stats.db");
        let _ = std::fs::remove_file(&p);
        let mut c = Config::new(p.to_str().unwrap(), vec!["grass".into()]);
        c.name = "unit".into();
        let mut s = WorldState::open(c).unwrap();
        let st = s.stats(2.5, TickWindow::default());
        assert_eq!(st.world, "unit");
        assert_eq!((st.players, st.watchers), (0, 0));
        assert!(st.per_player.is_empty());
        assert_eq!(st.light, LightStats { edits_waiting: 0, whole_chunks_waiting: 0, light_sends: 0, edit_sends: 0 });
        assert_eq!(st.sim_ms, 2.5);
        assert_eq!((st.sim_ms_avg, st.sim_ms_max, st.ticks), (0.0, 0.0, 0));
        assert_eq!((st.fast_ms_avg, st.fast_ms_max), (0.0, 0.0));
    }

    #[test]
    fn stats_publish_every_ten_seconds_and_not_between() {
        let out = Arc::new(Mutex::new(None));
        let mut p = Publish::new(out.clone());
        let t0 = Instant::now();
        let mut made = 0;
        p.step(t0, |_| {
            made += 1;
            sample()
        });
        assert_eq!(made, 1);
        assert_eq!(out.lock().unwrap().as_ref().map(|s| s.world.clone()), Some("unit".to_string()));
        p.step(t0 + Duration::from_secs(5), |_| {
            made += 1;
            sample()
        });
        assert_eq!(made, 1, "no stats between two publishes");
        p.step(t0 + PUBLISH_EVERY, |_| {
            made += 1;
            sample()
        });
        assert_eq!(made, 2);
    }

    #[test]
    fn stats_window_averages_and_resets() {
        let out = Arc::new(Mutex::new(None));
        let mut p = Publish::new(out);
        let t0 = Instant::now();
        for ms in [1.0, 2.0, 6.0] {
            p.record(ms, &[0.0; STEP_COUNT]);
        }
        let mut seen = None;
        p.step(t0, |w| {
            seen = Some(w);
            sample()
        });
        let w = seen.expect("the first publish is due at once");
        assert_eq!((w.avg(), w.max, w.n), (3.0, 6.0, 3));
        // the window starts again after a publish
        p.record(4.0, &[0.0; STEP_COUNT]);
        p.step(t0 + PUBLISH_EVERY, |w| {
            seen = Some(w);
            sample()
        });
        let w = seen.unwrap();
        assert_eq!((w.avg(), w.max, w.n), (4.0, 4.0, 1));
        // a publish with no ticks reports zeros, not NaN
        p.step(t0 + PUBLISH_EVERY * 2, |w| {
            seen = Some(w);
            sample()
        });
        let w = seen.unwrap();
        assert_eq!((w.avg(), w.max, w.n), (0.0, 0.0, 0));
        // ticks between publishes are kept for the next one
        p.record(5.0, &[0.0; STEP_COUNT]);
        p.step(t0 + PUBLISH_EVERY * 2 + Duration::from_secs(1), |_| unreachable!("not due"));
        p.step(t0 + PUBLISH_EVERY * 3, |w| {
            seen = Some(w);
            sample()
        });
        assert_eq!(seen.unwrap().n, 1);
    }

    #[test]
    fn fast_tick_window_averages_apart_from_the_sim_ticks() {
        let out = Arc::new(Mutex::new(None));
        let mut p = Publish::new(out);
        p.record(10.0, &[0.0; STEP_COUNT]);
        p.record_fast(1.0);
        p.record_fast(3.0);
        let mut seen = None;
        p.step(Instant::now(), |w| {
            seen = Some(w);
            sample()
        });
        let w = seen.unwrap();
        assert_eq!((w.fast_avg(), w.fast_max, w.fast_n), (2.0, 3.0, 2));
        assert_eq!((w.avg(), w.n), (10.0, 1));
    }
}
