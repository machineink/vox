//! The fast tick: `Event::Fast`, a 25 Hz beat on the world thread beside the 100 ms `Event::Tick`
//! (`--fast-hz`, 10 to 60). It steps the walks and combat and sends the poses on
//! (`replicate::pose_flush`). Also the world's one clock (`clock_s`), the history of positions, and
//! the guard that keeps a stalled thread from getting a pile of ticks.
//!
//! The tick governor does not count fast-tick time, on purpose: it sheds only optional steps of the
//! 100 ms tick, and nothing done here (movement, hits, poses) is optional. The time is in the
//! stats' `fast_ms_avg` and `fast_ms_max`.

use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use vox_core::combat::Who;

/// The longest step a fast tick is told, in seconds: after a stall the steps that follow are not
/// made to catch up with the wall time lost.
pub(crate) const FAST_DT_MAX: f32 = 0.25;

/// A tick that is queued for the world thread and not yet handled. The ticker holds the flag set
/// from [`Beat::claim`] until this token is dropped, which the world thread does when it has
/// handled the event; so at most one of each kind is ever waiting in the queue.
pub(crate) struct Beat(Arc<AtomicBool>);

impl Beat {
    /// Takes the flag if no tick of this kind is waiting. None: one is, so the ticker sends nothing.
    pub(crate) fn claim(flag: &Arc<AtomicBool>) -> Option<Beat> {
        // `swap` is the whole guard: only the caller that turned it on may send
        if flag.swap(true, Ordering::AcqRel) { None } else { Some(Beat(flag.clone())) }
    }
}

impl Drop for Beat {
    fn drop(&mut self) {
        // also runs if the event is dropped unhandled (the queue closing), so the flag never sticks
        self.0.store(false, Ordering::Release);
    }
}

/// The step a fast tick is given: the wall time since the previous one, at most [`FAST_DT_MAX`].
pub(super) fn fast_dt(prev: Instant, now: Instant) -> f32 {
    now.saturating_duration_since(prev).as_secs_f32().min(FAST_DT_MAX)
}

impl WorldState {
    /// One fast tick. `dt` is the seconds since the previous one (see [`fast_dt`]).
    pub(super) fn fast_step(&mut self, dt: f32) {
        // an idle world (a vox-host keeps many) must not run a 25 Hz tick for nothing
        let here = !self.players.is_empty();
        if here {
            // Hooks hang here, each as one call, in this order:
            //   A11 the walk (`walk::walk_step`); with `--authoritative-moves` it moves the players
            //   A13 what is read from where owned players stand (`walk::owned_reads`)
            //   A14 the history of positions kept for rewind (below)
            //   A18 combat: the blows and the shots (`combat::combat_step`)
            //   A13 what owned players are told (`walk::owned_tell`): `Moved`, and their place in the pose
            //   A6  the poses, latest wins (`replicate::pose_flush`)
            self.walk_step(dt);
            self.owned_reads();
            // after the steps: the place a player is in when the poses go out is the place kept
            let (t, fastest) = (self.clock_s(), self.fastest_speed());
            for p in self.players.values_mut() {
                if let Some(at) = p.at {
                    p.history.push(t, at, fastest);
                }
            }
        }
        // outside the guard: a shot or a wind-up outlives the players who made it (and with nothing
        // of either, this does next to nothing)
        self.combat_step(dt);
        if here {
            // the poses go out last, so they carry what this tick's steps settled
            self.owned_tell();
            self.pose_flush();
        }
    }

    /// The world's one clock, in seconds since it started. Rewind takes its times from here: the
    /// position history and `BodyView::bodies(at_time)`. The agents' own time
    /// (`tick * DT`) is not used for rewind, and neither is combat's (`CombatWorld::now_s` is
    /// `tick * 0.1`, which falls behind this clock after a stall): look up by `clock_s()` only.
    pub(crate) fn clock_s(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    /// The fastest a body legally moves here, in blocks a second (the world's fastest fall, or going
    /// on foot if that is more): the speed past which `walk::here` and the witness log call a jump a
    /// teleport. A history push beyond it is a step, not interpolated across (`vox_core::history`).
    pub(super) fn fastest_speed(&self) -> f32 {
        let scale = self.cfg.scale();
        scale.blocks(vox_core::moves::Falling::from_settings(&self.applied).max_fall).max(scale.blocks(FOOT_SPEED_M))
    }

    /// Keeps where each agent that can be hit stands, at the world clock, after the agents' tick
    /// (10 Hz, which is as often as they move). An agent that is gone or down is forgotten, so the
    /// map holds only those standing.
    pub(super) fn record_agents(&mut self) {
        let (t, fastest) = (self.clock_s(), self.fastest_speed());
        let bodies = self.agents.agents.bodies();
        let live: HashSet<u32> = bodies.iter().filter_map(|b| match b.who {
            Who::Agent(id) => Some(id),
            Who::Player(_) => None,
        }).collect();
        self.agent_history.retain(|id, _| live.contains(id));
        for b in bodies {
            if let Who::Agent(id) = b.who {
                self.agent_history.entry(id).or_default().push(t, b.feet, fastest);
            }
        }
    }

    /// Where every body that may be hit stood at `at_s` (world seconds), held to the last
    /// [`MAX_REWIND_S`](vox_core::history::MAX_REWIND_S) by `clamp_back`. A body with no sample for
    /// that time (it just joined, or a `Correct` or a waypoint trip emptied its ring) is given at its place now, not
    /// left out. Witnesses, the dead and a player with no place yet are not bodies, as in
    /// `BodyView::bodies`; the order is fixed (players, then agents, by id).
    pub(crate) fn rewound(&self, at_s: f64) -> Vec<(Who, [f32; 3])> {
        let t = vox_core::history::clamp_back(self.clock_s(), at_s);
        let mut out: Vec<(Who, [f32; 3])> = self
            .players
            .values()
            .filter(|p| !p.witness && !p.dead)
            .filter_map(|p| Some((Who::Player(p.id), p.history.at(t).or(p.at)?)))
            .collect();
        for b in self.agents.agents.bodies() {
            let Who::Agent(id) = b.who else { continue };
            out.push((b.who, self.agent_history.get(&id).and_then(|r| r.at(t)).unwrap_or(b.feet)));
        }
        out.sort_by_key(|(who, _)| match who {
            Who::Player(id) => (0, *id),
            Who::Agent(id) => (1, *id),
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(name: &str) -> WorldState {
        let dir = std::env::temp_dir().join(format!("vox-fast-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("fast.db");
        let _ = std::fs::remove_file(&p);
        let mut c = Config::new(p.to_str().unwrap(), vec!["grass".into()]);
        c.name = "unit".into();
        WorldState::open(c).unwrap()
    }

    #[test]
    fn fast_tick_is_coalesced_when_the_thread_is_busy() {
        let flag = Arc::new(AtomicBool::new(false));
        let first = Beat::claim(&flag).expect("nothing waits: the first is sent");
        // the thread has not handled it: no second, however many beats pass
        for _ in 0..10 {
            assert!(Beat::claim(&flag).is_none());
        }
        // handled (dropped): the next beat sends again
        drop(first);
        let second = Beat::claim(&flag).expect("the thread caught up");
        assert!(Beat::claim(&flag).is_none());
        drop(second);
        // two kinds do not hold each other up
        let other = Arc::new(AtomicBool::new(false));
        let a = Beat::claim(&flag).unwrap();
        assert!(Beat::claim(&other).is_some());
        drop(a);
    }

    #[test]
    fn fast_tick_step_is_clamped() {
        let t = Instant::now();
        assert_eq!(fast_dt(t, t), 0.0);
        assert_eq!(fast_dt(t, t + Duration::from_millis(40)), 0.04);
        assert_eq!(fast_dt(t, t + Duration::from_secs(5)), FAST_DT_MAX);
        // a clock that reads earlier is not a negative step
        assert_eq!(fast_dt(t + Duration::from_secs(1), t), 0.0);
    }

    #[test]
    fn fast_tick_step_is_a_no_op_without_players() {
        let mut s = open("noop");
        assert!(s.players.is_empty());
        let seq = s.seq;
        s.fast_step(0.04);
        assert_eq!(s.seq, seq);
        assert!(s.players.is_empty());
    }

    #[test]
    fn fast_tick_clock_is_monotonic() {
        let s = open("clock");
        let mut last = s.clock_s();
        for _ in 0..1000 {
            let now = s.clock_s();
            assert!(now >= last, "{now} < {last}");
            last = now;
        }
    }

    /// The poses a connection was sent, as the blobs they carry.
    fn poses(rx: &mut mpsc::Receiver<Message>) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        while let Ok(Message::Binary(b)) = rx.try_recv() {
            if let Ok(ToClient::Pose { blob, .. }) = wire::decode::<ToClient>(&b) {
                out.push(blob);
            }
        }
        out
    }

    #[test]
    fn pose_interest_flush_sends_only_the_newest_pose_once() {
        let dir = std::env::temp_dir().join(format!("vox-fast-pose-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("pose.db");
        let _ = std::fs::remove_file(&p);
        let mut c = Config::new(p.to_str().unwrap(), vec!["grass".into()]);
        c.name = "unit".into();
        c.trust_moves = true;
        let mut s = WorldState::open(c).unwrap();
        let view = View { centre: ChunkKey([0, 0, 0]), radius: 4, rings: 0, budget_kbps: 0 };
        let (tx1, _rx1) = mpsc::channel(16_384);
        let (tx2, mut rx2) = mpsc::channel(16_384);
        s.join_as(1, tx1, vox_core::wire::PROTOCOL, "Ann".into(), vec![], None, None, Some(view), false);
        s.join_as(2, tx2, vox_core::wire::PROTOCOL, "Ben".into(), vec![], None, None, Some(view), false);
        let at = s.spawn;
        // a player with a view is sent poses once it has a place of its own
        s.message(2, ToServer::Pose { at, blob: vec![] });
        s.fast_step(0.04);
        let _ = poses(&mut rx2);
        for i in 0..10u8 {
            s.message(1, ToServer::Pose { at, blob: vec![i] });
        }
        assert!(poses(&mut rx2).is_empty(), "a pose waits for the flush");
        s.fast_step(0.04);
        assert_eq!(poses(&mut rx2), vec![vec![9u8]], "one pose, the newest");
        s.fast_step(0.04);
        assert!(poses(&mut rx2).is_empty(), "nothing new, nothing sent");
    }
}
