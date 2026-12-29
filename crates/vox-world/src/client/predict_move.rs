//! The client's fixed step: the body advances in 1/60 s steps made from commands, and the frame
//! only draws it between its last two places.
//!
//! The accumulator turns frame time into a whole number of steps (the same number for one long
//! frame as for many short ones), each step is logged as a numbered command in a small ring (the
//! server will answer with the last number it ran), and a jump pressed in a frame that makes no
//! step is kept until the next one. All of it is plain data, so it is tested without Bevy.
//!
//! The other half is the answer to the server's body (M1 A12). Every `ToServer::Pose` is
//! preceded by a `ToServer::Input` with the commands not yet sent. Each command is sent once: the
//! link loses nothing, and a command sent again on a new link would be stepped twice. A new link
//! starts with fresh commands ([`Predict::on_link`], [`Predict::stand`]). When `ToClient::Moved`
//! says where the server's body is after command `seq`, [`on_moved`] only keeps it. The walk (`controls`) takes it up at the start of the
//! next frame: the [`Reconciler`] takes the commands up to `seq` out of the log, starts from the
//! server's state and runs the rest through the live walk's own step, so props, trunks, the biome,
//! water stop and slow the replay as they do the walk (read before each step, as the live steps and
//! the server read them), and each command is walked again with the push it was first walked with,
//! which the server is told (`vox_core::pose::Felt`). An error under [`IGNORE_M`] is ignored, one up to
//! [`SNAP_M`] is moved into the body and blended out of what is drawn over [`BLEND_S`], and a bigger
//! one is a snap.
//!
//! The server walks with `Tuning::default()` and knows nothing of edit mode's flying speed or
//! `VOX_FEEL_*`, which the client's walk and replay use. A client tuned away from the defaults, or
//! flying in edit mode, therefore differs from the server, and each `Moved` pulls it back.

use std::collections::VecDeque;

use vox_core::body::Body;
use vox_core::movement::{MoveCmd, MoveState, STEP_HZ};
use vox_core::pose::Felt;
use vox_core::wire::MAX_INPUT_CMDS;

/// One step's time, seconds.
pub const STEP_S: f32 = 1.0 / STEP_HZ as f32;

/// The longest frame time the controls add, seconds: a stall is not caught up in one go.
pub const MAX_FRAME_S: f32 = 0.25;

/// The longest time [`Predict::advance`] takes from a caller that did not hold the frame to
/// [`MAX_FRAME_S`], seconds: a bad frame time cannot make thousands of steps.
const MAX_ADVANCE_S: f32 = 1.0;

/// The most commands kept: two seconds of steps.
pub const RING_CAP: usize = 120;

/// An error between the replay and the body smaller than this is not worth a move, metres.
pub const IGNORE_M: f32 = 0.05;

/// An error bigger than this is a snap: the body is put at the replay and nothing is blended,
/// metres. Anything between this and [`IGNORE_M`] is blended out.
pub const SNAP_M: f32 = 2.0;

/// How long a blended error takes to fade out of what is drawn, seconds.
pub const BLEND_S: f64 = 0.1;

/// The most `Input` messages one [`Predict::take_input`] makes: enough for a hitch, and few enough
/// to stay under the server's cap on messages.
const MAX_INPUT_MESSAGES: usize = 2;

/// The most commands walked while a crossing's new link has not said hello. They all wait to be
/// sent, and the server's new walk steps this many in its first tick (its bank starts with 6 steps
/// and earns 2.4 a tick at 25 Hz, `world/walk.rs`). More would leave it that far behind for good, near where it
/// drops commands and `Moved` pulls the body back, so the body stands until the link is up (vox-1eg.20).
pub const HELD_CMDS: usize = 8;

/// A step's worth of slack when counting, so that sixty frames of 1/60 s make sixty steps and not
/// fifty-nine (an `f32` sum of sixty sixtieths falls a hair short of one second).
const SLACK: f32 = 1e-3;

/// The fixed step's state: the accumulator, the command log, the jump waiting for a step, and the
/// two places the frame draws between.
#[derive(Clone, Debug, Default)]
pub struct Predict {
    /// frame time not yet turned into steps, seconds (less than one step after [`Predict::advance`])
    pub accum: f32,
    /// the number the next command takes; rises by one a command (and wraps)
    pub seq: u32,
    /// the last [`RING_CAP`] commands, oldest first, each with its number and the push from the others
    /// it was walked with (`movement::quantise_push`)
    pub cmds: VecDeque<(u32, MoveCmd, [i8; 2])>,
    /// where the body was before the last step, blocks
    pub render_from: [f32; 3],
    /// where the body was after the last step, blocks
    pub render_to: [f32; 3],
    /// a jump pressed and not yet given to a step
    jump: bool,
    /// what the server's answers do to the body and the log
    pub rec: Reconciler,
}

impl Predict {
    /// Add one frame's time and return how many steps to run now. A frame time that is not a
    /// number counts as none and one over a second is held to a second (the controls add at most
    /// [`MAX_FRAME_S`]). With `enabled` false (the
    /// editor's view has the camera) there are no steps and no time is kept, so nothing is caught up
    /// afterwards.
    pub fn advance(&mut self, frame_s: f32, enabled: bool) -> u32 {
        if !enabled {
            // drawn at the body itself while nothing steps it (the editor's view, a watcher)
            self.accum = 0.0;
            self.render_from = self.render_to;
            // a jump pressed meanwhile must not fire on the first step afterwards
            self.jump = false;
            return 0;
        }
        let dt = if frame_s.is_finite() { frame_s.clamp(0.0, MAX_ADVANCE_S) } else { 0.0 };
        self.accum += dt;
        let steps = ((self.accum / STEP_S + SLACK).floor().max(0.0)) as u32;
        // (never below zero: the slack may have counted a step a hair early)
        self.accum = (self.accum - steps as f32 * STEP_S).max(0.0);
        steps
    }

    /// The steps of `steps` to walk now: with `waiting_on_link` (crossing to a world that has
    /// not been said hello to) only while no more than [`HELD_CMDS`] wait to be sent. A body held
    /// there is drawn where it stands, with no time kept, so it does not shake between its last two places.
    pub fn held_steps(&mut self, steps: u32, waiting_on_link: bool) -> u32 {
        if !waiting_on_link {
            return steps;
        }
        if self.full() {
            self.accum = 0.0;
            self.render_from = self.render_to;
            return 0;
        }
        steps.min((HELD_CMDS - self.unsent()) as u32)
    }

    /// Whether as many commands wait to be sent as a crossing may walk ahead ([`HELD_CMDS`]).
    pub fn full(&self) -> bool {
        self.unsent() >= HELD_CMDS
    }

    fn unsent(&self) -> usize {
        self.seq.wrapping_sub(self.rec.sent_next) as usize
    }

    /// How far between the last two places the frame is, 0 to 1.
    pub fn alpha(&self) -> f32 {
        (self.accum / STEP_S).clamp(0.0, 1.0)
    }

    /// Keep a jump for the next step if `pressed` (a press is never taken back by a frame
    /// that has no step).
    pub fn latch_jump(&mut self, pressed: bool) {
        self.jump |= pressed;
    }

    /// The jump waiting for a step, and let go of it: the frame that runs steps takes it.
    pub fn take_jump(&mut self) -> bool {
        std::mem::take(&mut self.jump)
    }

    /// Log a step's command, walked with no push.
    #[cfg(test)]
    pub fn push(&mut self, cmd: MoveCmd) -> u32 {
        self.push_felt(cmd, [0, 0])
    }

    /// Log a step's command and the push it was walked with, and return its number. The oldest is
    /// dropped past [`RING_CAP`].
    pub fn push_felt(&mut self, cmd: MoveCmd, felt: [i8; 2]) -> u32 {
        let seq = self.seq;
        self.seq = self.seq.wrapping_add(1);
        if self.cmds.len() >= RING_CAP {
            self.cmds.pop_front();
        }
        self.cmds.push_back((seq, cmd, felt));
        seq
    }

    /// Forget the logged commands (the body was put somewhere else), with any `Moved` waiting and
    /// the blend. A `Moved` for a command logged before this is stale (it stands for the old place)
    /// and is ignored. One number is skipped, so the server always sees the stream break and starts
    /// again from the next pose, whether or not a command was waiting to be sent.
    pub fn clear_cmds(&mut self) {
        self.cmds.clear();
        self.rec.fence = Some(self.seq);
        self.seq = self.seq.wrapping_add(1);
        self.rec.sent_next = self.seq;
        self.rec.offset = [0.0; 3];
        self.rec.pending = None;
    }

    /// Called before a frame logs any command: on another world's address, what was logged for the
    /// last one is let go ([`Predict::clear_cmds`]), so the new link gets only fresh commands.
    pub fn on_link(&mut self, url: Option<&str>) {
        if self.rec.link.as_deref() != url {
            self.rec.link = url.map(String::from);
            self.clear_cmds();
        }
    }

    /// The commands not sent yet, oldest first, as the `ToServer::Input` messages to send now: each
    /// the number of its first command and at most [`MAX_INPUT_CMDS`] of them. When more wait than
    /// [`MAX_INPUT_MESSAGES`] can hold, none is sent, and the next commands start the server's
    /// stream from there, as a break: a part of them would leave its walk short of the missing
    /// steps, with nothing to show it. A slow crossing does not come to that: the walk is held at
    /// [`HELD_CMDS`] until the link is up ([`Predict::held_steps`]).
    pub fn take_input(&mut self) -> Vec<(u32, Vec<MoveCmd>)> {
        let fresh = self.seq.wrapping_sub(self.rec.sent_next) as usize;
        self.rec.sent_next = self.seq;
        if fresh > MAX_INPUT_MESSAGES * MAX_INPUT_CMDS {
            return Vec::new();
        }
        let take = fresh.min(self.cmds.len());
        let new: Vec<(u32, MoveCmd, [i8; 2])> = self.cmds.iter().skip(self.cmds.len() - take).copied().collect();
        new.chunks(MAX_INPUT_CMDS).map(|c| (c[0].0, c.iter().map(|x| x.1).collect())).collect()
    }

    /// What was felt at the commands of `sent` (what [`Predict::take_input`] just gave), for the pose
    /// that follows them: the server walks each with the same push. `None` when none were sent.
    pub fn felt(&self, sent: &[(u32, Vec<MoveCmd>)]) -> Option<Felt> {
        let first = sent.first()?.0;
        let n = sent.iter().map(|(_, c)| c.len()).sum::<usize>().min(self.cmds.len());
        Some(Felt::new(first, self.cmds.iter().skip(self.cmds.len() - n).map(|c| c.2).collect()))
    }

    /// Whether a `Moved` waits for the walk.
    pub fn has_moved(&self) -> bool {
        self.rec.pending.is_some()
    }

    /// The body is not walking (no world ready, only watching, or held where a trip arrived): a
    /// waiting `Moved` is let go, and so are the commands not yet sent, which would otherwise be
    /// the first on a link made meanwhile.
    pub fn stand(&mut self) {
        self.rec.pending = None;
        self.rec.sent_next = self.seq;
    }

    /// Where to draw a body that is at `body` at time `now`: [`Predict::drawn`], with the error a
    /// reconciliation blended away still fading out.
    pub fn drawn_at(&self, body: [f32; 3], now: f64) -> [f32; 3] {
        let d = self.drawn(body);
        let o = self.rec.visual(now);
        [d[0] + o[0], d[1] + o[1], d[2] + o[2]]
    }

    /// Take in the server's answer for command `seq`: false (and nothing changed) if it is one to
    /// ignore, a number never issued, one from before a correction, or one older than the log.
    /// Otherwise the commands up to `seq` are dropped from the log, being run by the server.
    pub fn ack(&mut self, seq: u32) -> bool {
        if newer(seq, self.seq.wrapping_sub(1)) {
            return false;
        }
        if let Some(fence) = self.rec.fence {
            if !newer(seq, fence) {
                return false;
            }
            self.rec.fence = None;
        }
        // the log starts further on than the answer's next command: that part is lost
        if self.cmds.front().is_some_and(|c| newer(c.0, seq.wrapping_add(1))) {
            return false;
        }
        while self.cmds.front().is_some_and(|c| !newer(c.0, seq)) {
            self.cmds.pop_front();
        }
        true
    }

    /// Note that the frame's last step took the body from `from` to `to`.
    pub fn moved(&mut self, from: [f32; 3], to: [f32; 3]) {
        self.render_from = from;
        self.render_to = to;
    }

    /// Where to draw a body that is at `body` now: between the last step's two places, or at
    /// `body` itself if something else has put it elsewhere since (a correction, a crossing, a
    /// teleport), so it is never drawn sliding in from where it was.
    pub fn drawn(&self, body: [f32; 3]) -> [f32; 3] {
        if body != self.render_to {
            return body;
        }
        let a = self.alpha();
        std::array::from_fn(|i| self.render_from[i] + (self.render_to[i] - self.render_from[i]) * a)
    }
}

/// Whether the command number `a` comes after `b`, as the numbers wrap.
fn newer(a: u32, b: u32) -> bool {
    a.wrapping_sub(b) as i32 > 0
}

/// What a reconciliation did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// the error was small: the body stays as predicted
    Ignored,
    /// the body is the replay and what is drawn fades to it
    Blended,
    /// the body is the replay and what is drawn is there at once
    Snapped,
}

/// The answer to a `ToClient::Moved`: the state the body is to have, what was done and how far
/// the replay was from the body, metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reconciled {
    pub state: MoveState,
    pub outcome: Outcome,
    pub error_m: f32,
}

/// The server's `ToClient::Moved`, waiting for the walk.
#[derive(Clone, Copy, Debug)]
struct Moved {
    seq: u32,
    at: [f32; 3],
    vy: f32,
    move_v: [f32; 2],
    grounded: bool,
    /// where the predicted body was when it came: if it has been put elsewhere since, the answer is
    /// for a body that is gone
    from: [f32; 3],
}

/// The step between the prediction and the server's body: which commands were sent, the answer
/// waiting and what is owed to a blend. Plain data and a closure that runs one step, so it is
/// tested without a world.
#[derive(Clone, Debug, Default)]
pub struct Reconciler {
    /// the number of the first command not yet sent
    sent_next: u32,
    /// answers up to this number are for a body that is gone (see [`Predict::clear_cmds`])
    fence: Option<u32>,
    /// what is drawn minus where the body is, blocks, when it was blended
    offset: [f32; 3],
    /// when the blend began, seconds on the client's clock
    offset_at: f64,
    /// the newest `Moved` not yet taken up
    pending: Option<Moved>,
    /// the world address the log's commands are for
    link: Option<String>,
}

impl Reconciler {
    /// What to add to the body to draw it at `now`, blocks: the last blended error fading out.
    pub fn visual(&self, now: f64) -> [f32; 3] {
        let k = (1.0 - (now - self.offset_at) / BLEND_S).clamp(0.0, 1.0) as f32;
        self.offset.map(|v| v * k)
    }

    /// Replay `unacked` (the commands the server has not yet run, oldest first) from `server`'s
    /// state with `run` (the shared step) and judge the result against `cur`, the body as predicted.
    /// `size` is the block size in metres. The returned state is what the body becomes: `cur`
    /// itself when the error is ignored.
    pub fn reconcile(
        &mut self,
        now: f64,
        size: f32,
        cur: &MoveState,
        server: MoveState,
        unacked: &[MoveCmd],
        mut run: impl FnMut(&mut MoveState, MoveCmd),
    ) -> Reconciled {
        let mut replay = server;
        for &c in unacked {
            run(&mut replay, c);
        }
        let d = [0, 1, 2].map(|i| replay.body.pos[i] - cur.body.pos[i]);
        let error_m = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() * size;
        // (a replay that is not a number is not trusted: the body stays)
        if !error_m.is_finite() || error_m < IGNORE_M {
            return Reconciled { state: *cur, outcome: Outcome::Ignored, error_m: if error_m.is_finite() { error_m } else { 0.0 } };
        }
        if error_m > SNAP_M {
            self.offset = [0.0; 3];
            return Reconciled { state: replay, outcome: Outcome::Snapped, error_m };
        }
        // drawn where it was drawn, fading to where the body now is
        let shown = self.visual(now);
        let offset = [0, 1, 2].map(|i| cur.body.pos[i] + shown[i] - replay.body.pos[i]);
        let len = (offset[0] * offset[0] + offset[1] * offset[1] + offset[2] * offset[2]).sqrt() * size;
        if len > SNAP_M {
            // an old blend and a new one that add up to a jump: not a glide
            self.offset = [0.0; 3];
        } else {
            self.offset = offset;
            self.offset_at = now;
        }
        Reconciled { state: replay, outcome: Outcome::Blended, error_m }
    }
}

/// `ToClient::Moved`: the server's body is at `at` (blocks) after command `seq`. It is only kept,
/// the newest one, for the walk to take up ([`apply_moved`]). Anything that is not a number is
/// ignored, as is one for a world not ready or only watched.
pub(super) fn on_moved(w: &mut super::WorldClient, seq: u32, at: [f32; 3], vy: f32, move_v: [f32; 2], grounded: bool) {
    let finite = at.iter().chain([&vy]).chain(&move_v).all(|v| v.is_finite());
    if !finite || !w.ready || w.watch {
        return;
    }
    w.predict.rec.pending = Some(Moved { seq, at, vy, move_v, grounded, from: w.body.pos });
}

/// Takes up the waiting `Moved`: drops the commands the server has run from the log, replays the
/// others from its state with `run` (the walk's step) and moves the body to the result if it
/// differs enough (see the module doc).
pub(super) fn apply_moved(w: &mut super::WorldClient, mut run: impl FnMut(&super::WorldClient, &mut MoveState, MoveCmd, [i8; 2])) {
    let Some(m) = w.predict.rec.pending.take() else { return };
    // put elsewhere since it came (a waypoint, a welcome): it answers for a body that is gone
    if m.from != w.body.pos || !w.predict.ack(m.seq) {
        return;
    }
    let unacked: Vec<MoveCmd> = w.predict.cmds.iter().map(|c| c.1).collect();
    // each with the push it was first walked with, as the server walks it
    let mut felt: std::vec::IntoIter<[i8; 2]> = w.predict.cmds.iter().map(|c| c.2).collect::<Vec<_>>().into_iter();
    let cur = MoveState { body: w.body, vy: w.vy, move_v: w.move_v, grounded: w.grounded };
    let server = MoveState { body: Body { pos: m.at, ..w.body }, vy: m.vy, move_v: m.move_v, grounded: m.grounded };
    let now = w.now();
    // (taken out so the replay can read the client while it is changed)
    let mut rec = std::mem::take(&mut w.predict.rec);
    let r = {
        let wr: &super::WorldClient = w;
        rec.reconcile(now, wr.block_size, &cur, server, &unacked, |ms, cmd| run(wr, ms, cmd, felt.next().unwrap_or_default()))
    };
    w.predict.rec = rec;
    if r.outcome == Outcome::Ignored {
        return;
    }
    if r.outcome == Outcome::Snapped {
        crate::note!("[world] snapped {:.1} m to the server's body", r.error_m);
        w.predict.moved(r.state.body.pos, r.state.body.pos);
    } else if cur.body.pos == w.predict.render_to {
        // the step the frame draws between moves with the body, so it still glides
        let d = [0, 1, 2].map(|i| r.state.body.pos[i] - cur.body.pos[i]);
        let (from, to) = (w.predict.render_from, w.predict.render_to);
        w.predict.moved(std::array::from_fn(|i| from[i] + d[i]), std::array::from_fn(|i| to[i] + d[i]));
    }
    w.body = r.state.body;
    w.vy = r.state.vy;
    w.move_v = r.state.move_v;
    w.grounded = r.state.grounded;
}

impl super::WorldClient {
    /// Where the body is drawn: [`Predict::drawn_at`] its place now. The camera and the avatar use
    /// this; everything that is a rule (reach, streaming, the pose sent) uses `body.pos`.
    pub(crate) fn drawn_pos(&self) -> [f32; 3] {
        self.predict.drawn_at(self.body.pos, self.now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps_over(frames: &[f32]) -> u32 {
        let mut p = Predict::default();
        frames.iter().map(|&f| p.advance(f, true)).sum()
    }

    #[test]
    fn predict_move_one_second_frame_and_sixty_short_ones_step_alike() {
        assert_eq!(steps_over(&[1.0]), 60);
        assert_eq!(steps_over(&[1.0 / 60.0; 60]), 60);
        assert_eq!(steps_over(&[MAX_FRAME_S; 4]), 60);
        assert_eq!(steps_over(&[0.01; 100]), 60);
        // a frame over a second is held to a second
        assert_eq!(steps_over(&[5.0]), 60);
    }

    #[test]
    fn predict_move_uneven_frames_make_the_steps_their_time_is_worth() {
        let frames: Vec<f32> = (0..200).map(|i| 0.004 + 0.001 * (i % 30) as f32).collect();
        let total: f32 = frames.iter().sum();
        let steps = steps_over(&frames);
        assert!((steps as f32 - total * 60.0).abs() < 1.0, "{steps} steps for {total} s");
    }

    #[test]
    fn predict_move_a_crossing_not_yet_greeted_walks_only_what_the_server_takes() {
        let mut p = Predict::default();
        let mut walked = 0;
        // a second of frames while the new link dials
        for _ in 0..60 {
            let steps = p.advance(STEP_S, true);
            for _ in 0..p.held_steps(steps, true) {
                p.push(MoveCmd::default());
                walked += 1;
            }
        }
        assert_eq!(walked, HELD_CMDS);
        // held, it is drawn still, whatever part of a step the frames are
        p.moved([0.0; 3], [1.0, 0.0, 0.0]);
        for _ in 0..10 {
            let steps = p.advance(STEP_S * 0.4, true);
            assert_eq!(p.held_steps(steps, true), 0);
            assert!(p.full(), "on a frame too short for a step too");
            assert_eq!(p.drawn([1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]);
        }
        // what waited goes in one message, none dropped, and the walk goes on
        let sent = p.take_input();
        assert_eq!(sent.iter().map(|(_, c)| c.len()).sum::<usize>(), HELD_CMDS);
        assert_eq!(p.held_steps(3, true), 3);
        assert_eq!(p.held_steps(30, false), 30, "a link that is up is not held");
    }

    #[test]
    fn predict_move_accum_stays_under_one_step() {
        let mut p = Predict::default();
        for f in [0.003, 0.0171, 0.05, 0.0166, 0.25, 0.0] {
            p.advance(f, true);
            assert!((0.0..STEP_S).contains(&p.accum), "accum {}", p.accum);
            assert!((0.0..=1.0).contains(&p.alpha()));
        }
    }

    #[test]
    fn predict_move_bad_frame_times_make_no_steps() {
        let mut p = Predict::default();
        assert_eq!(p.advance(f32::NAN, true), 0);
        assert_eq!(p.advance(f32::INFINITY, true), 0);
        assert_eq!(p.advance(-1.0, true), 0);
        assert_eq!(p.accum, 0.0);
    }

    #[test]
    fn predict_move_disabled_makes_no_steps_and_keeps_no_time() {
        let mut p = Predict::default();
        p.moved([0.0; 3], [1.0, 2.0, 3.0]);
        p.advance(0.01, true);
        assert_eq!(p.advance(0.2, false), 0);
        assert_eq!(p.accum, 0.0);
        assert_eq!(p.advance(0.001, true), 0, "nothing is caught up after");
        // not stepping (the editor's view, a watcher): drawn exactly where the body is
        p.advance(0.0, false);
        assert_eq!(p.drawn([1.0, 2.0, 3.0]), [1.0, 2.0, 3.0]);
    }

    #[test]
    fn predict_move_ring_never_exceeds_its_cap() {
        let mut p = Predict::default();
        for _ in 0..RING_CAP * 3 {
            p.push(MoveCmd::default());
            assert!(p.cmds.len() <= RING_CAP);
        }
        assert_eq!(p.cmds.len(), RING_CAP);
        assert_eq!(p.cmds.front().map(|c| c.0), Some(RING_CAP as u32 * 2));
    }

    #[test]
    fn predict_move_seq_is_monotone_and_wraps() {
        let mut p = Predict::default();
        let seqs: Vec<u32> = (0..10).map(|_| p.push(MoveCmd::default())).collect();
        assert!(seqs.windows(2).all(|w| w[1] == w[0] + 1));
        p.clear_cmds();
        assert!(p.cmds.is_empty());
        assert_eq!(p.push(MoveCmd::default()), 11, "clearing skips one number and does not restart them");
        p.seq = u32::MAX;
        assert_eq!(p.push(MoveCmd::default()), u32::MAX);
        assert_eq!(p.push(MoveCmd::default()), 0);
    }

    #[test]
    fn predict_move_jump_survives_a_frame_with_no_step() {
        let mut p = Predict::default();
        // a frame of 5 ms makes no step
        assert_eq!(p.advance(0.005, true), 0);
        p.latch_jump(true);
        // the next frame, no press, still makes no step (5 + 5 ms) but must not lose it
        assert_eq!(p.advance(0.005, true), 0);
        p.latch_jump(false);
        // and the one after makes a step: the jump is there for it, once
        assert_eq!(p.advance(0.01, true), 1);
        assert!(p.take_jump());
        assert!(!p.take_jump());
    }

    #[test]
    fn predict_move_jump_pressed_while_disabled_is_dropped() {
        let mut p = Predict::default();
        // the controls' order each frame: advance first, then latch what was pressed (masked by
        // whether the editor's view has the body, as `controls` does)
        let view_on = true;
        assert_eq!(p.advance(0.02, !view_on), 0);
        p.latch_jump(true && !view_on);
        // the view lets go: the first step afterwards must not carry the old press
        assert_eq!(p.advance(0.02, true), 1);
        assert!(!p.take_jump());
    }

    #[test]
    fn predict_move_draws_between_the_last_two_places() {
        let mut p = Predict::default();
        p.moved([0.0, 0.0, 0.0], [1.0, 2.0, 3.0]);
        p.accum = STEP_S / 2.0;
        let d = p.drawn([1.0, 2.0, 3.0]);
        assert!((d[0] - 0.5).abs() < 1e-5 && (d[1] - 1.0).abs() < 1e-5 && (d[2] - 1.5).abs() < 1e-5, "{d:?}");
        // the body put somewhere else (a correction) is drawn where it is
        assert_eq!(p.drawn([9.0, 9.0, 9.0]), [9.0, 9.0, 9.0]);
    }

    #[test]
    fn predict_move_drawn_pos_is_the_body_when_not_predicting_and_a_correction_clears_the_log() {
        let mut w = super::super::WorldClient::new(None, "test".into());
        w.body.pos = [3.0, 4.0, 5.0];
        // nothing has stepped: drawn where the body is
        assert_eq!(w.drawn_pos(), w.body.pos);
        w.predict.moved([2.0, 4.0, 5.0], [3.0, 4.0, 5.0]);
        w.predict.accum = STEP_S / 2.0;
        assert_eq!(w.drawn_pos(), [2.5, 4.0, 5.0]);
        // stepping stops (the editor's view, a watcher): the body again
        w.predict.advance(0.0, false);
        assert_eq!(w.drawn_pos(), w.body.pos);
        w.predict.push(MoveCmd::default());
        w.corrected([9.0, 4.0, 5.0], 1.0);
        assert!(w.predict.cmds.is_empty());
        assert_eq!(w.drawn_pos(), [9.0, 4.0, 5.0]);
    }

    // --- reconcile: the answer to the server's body ---

    use super::super::WorldClient;
    use super::super::controls::Walk;
    use vox_core::body::{Occupancy, Player};
    use vox_core::movement::{MoveEnv, Tuning, step};
    use vox_core::moves::Falling;
    use vox_core::shape::Box16;
    use vox_core::world::Cell;

    const FULL: &[Box16] = &[Box16::FULL];

    fn env() -> MoveEnv {
        MoveEnv {
            falling: Falling::default(),
            biome_gravity: 1.0,
            speed_factor: 1.0,
            slow: 1.0,
            in_water: false,
            push: [0.0; 2],
            tuning: Tuning::default(),
            size: vox_core::BLOCK_M,
        }
    }

    /// Solid below y = 0.
    fn floor(c: Cell) -> Option<&'static [Box16]> {
        (c[1] < 0).then_some(FULL)
    }

    fn standing() -> MoveState {
        MoveState { body: Player::at(vox_core::Scale::Quarter).body([0.5, 0.0, 0.5]), vy: 0.0, move_v: [0.0; 2], grounded: true }
    }

    fn run(ms: &mut MoveState, cmd: MoveCmd) {
        step(ms, cmd, &env(), floor);
    }

    /// `n` commands walking along x, logged in `p`; the state after each one is returned.
    fn walk(p: &mut Predict, from: MoveState, n: usize) -> Vec<MoveState> {
        let mut ms = from;
        (0..n)
            .map(|_| {
                let cmd = MoveCmd { dir: MoveCmd::quantise([1.0, 0.0]), flags: 0 };
                run(&mut ms, cmd);
                p.push(cmd);
                ms
            })
            .collect()
    }

    fn unacked(p: &Predict) -> Vec<MoveCmd> {
        p.cmds.iter().map(|c| c.1).collect()
    }

    #[test]
    fn reconcile_replaying_ten_unacked_commands_from_an_equal_server_state_has_no_error() {
        let mut p = Predict::default();
        let states = walk(&mut p, standing(), 20);
        // the server has run the first ten commands (numbers 0 to 9) and is where the client was then
        assert!(p.ack(9));
        assert_eq!(p.cmds.len(), 10);
        let cur = states[19];
        let r = p.rec.reconcile(1.0, vox_core::BLOCK_M, &cur, states[9], &unacked(&p), run);
        assert_eq!(r.outcome, Outcome::Ignored);
        assert_eq!(r.error_m, 0.0);
        assert_eq!(r.state, cur);
        assert_eq!(p.rec.visual(1.0), [0.0; 3]);
    }

    #[test]
    fn reconcile_an_error_under_five_centimetres_is_ignored() {
        let mut p = Predict::default();
        let states = walk(&mut p, standing(), 20);
        p.ack(9);
        let mut server = states[9];
        server.body.pos[2] += 0.03 / vox_core::BLOCK_M;
        let r = p.rec.reconcile(1.0, vox_core::BLOCK_M, &states[19], server, &unacked(&p), run);
        assert_eq!(r.outcome, Outcome::Ignored);
        assert_eq!(r.state, states[19]);
        assert_eq!(p.rec.visual(1.0), [0.0; 3]);
    }

    #[test]
    fn reconcile_a_third_of_a_metre_is_blended_out_over_a_tenth_of_a_second() {
        let mut p = Predict::default();
        let states = walk(&mut p, standing(), 20);
        p.ack(9);
        let mut server = states[9];
        server.body.pos[2] += 0.3 / vox_core::BLOCK_M;
        let cur = states[19];
        let r = p.rec.reconcile(1.0, vox_core::BLOCK_M, &cur, server, &unacked(&p), run);
        assert_eq!(r.outcome, Outcome::Blended);
        assert!((r.error_m - 0.3).abs() < 0.01, "{}", r.error_m);
        // the body is the replay, but it is drawn where it was
        assert!(r.state.body.pos[2] > cur.body.pos[2] + 0.9);
        let m = |t: f64| {
            let o = p.rec.visual(t);
            (o[0] * o[0] + o[1] * o[1] + o[2] * o[2]).sqrt() * vox_core::BLOCK_M
        };
        assert!((m(1.0) - 0.3).abs() < 0.01, "{}", m(1.0));
        assert!((m(1.05) - 0.15).abs() < 0.01, "{}", m(1.05));
        assert!(m(1.0 + BLEND_S + 0.001) < 1e-6);
        assert!(m(2.0) < 1e-6);
    }

    #[test]
    fn reconcile_three_metres_is_a_snap_with_no_blend() {
        let mut p = Predict::default();
        let states = walk(&mut p, standing(), 20);
        p.ack(9);
        let mut server = states[9];
        server.body.pos[2] += 3.0 / vox_core::BLOCK_M;
        let r = p.rec.reconcile(1.0, vox_core::BLOCK_M, &states[19], server, &unacked(&p), run);
        assert_eq!(r.outcome, Outcome::Snapped);
        assert!((r.error_m - 3.0).abs() < 0.01, "{}", r.error_m);
        assert_eq!(p.rec.visual(1.0), [0.0; 3]);
    }

    /// The messages as (first number, how many).
    fn sizes(m: &[(u32, Vec<MoveCmd>)]) -> Vec<(u32, usize)> {
        m.iter().map(|(first, cmds)| (*first, cmds.len())).collect()
    }

    #[test]
    fn reconcile_input_sends_each_command_once() {
        let mut p = Predict::default();
        assert!(p.take_input().is_empty());
        walk(&mut p, standing(), 2);
        assert_eq!(sizes(&p.take_input()), [(0, 2)]);
        // nothing new: nothing sent
        assert!(p.take_input().is_empty());
        walk(&mut p, standing(), 3);
        assert_eq!(sizes(&p.take_input()), [(2, 3)], "none sent again");
        // acknowledged ones are gone, and the rest still go only once
        walk(&mut p, standing(), 1);
        assert!(p.ack(4));
        assert_eq!(sizes(&p.take_input()), [(5, 1)]);
    }

    #[test]
    fn reconcile_input_a_hitch_of_seventeen_or_eighteen_commands_leaves_no_gap() {
        for n in [17usize, 18] {
            let mut p = Predict::default();
            walk(&mut p, standing(), 1);
            p.take_input();
            walk(&mut p, standing(), n);
            let m = p.take_input();
            assert_eq!(sizes(&m), [(1, MAX_INPUT_CMDS), (1 + MAX_INPUT_CMDS as u32, n - MAX_INPUT_CMDS)]);
            assert!(p.take_input().is_empty());
        }
    }

    #[test]
    fn reconcile_input_more_than_two_messages_waiting_sends_none_and_starts_again_after_the_pose() {
        let mut p = Predict::default();
        walk(&mut p, standing(), 32);
        assert_eq!(sizes(&p.take_input()), [(0, MAX_INPUT_CMDS), (16, MAX_INPUT_CMDS)]);
        // more commands logged than two messages hold (a stall): no part of them goes
        walk(&mut p, standing(), 40);
        assert!(p.take_input().is_empty());
        let next = p.seq;
        walk(&mut p, standing(), 2);
        assert_eq!(sizes(&p.take_input()), [(next, 2)]);
    }

    #[test]
    fn reconcile_input_a_new_link_gets_no_command_sent_before_its_first_pose() {
        let mut p = Predict::default();
        p.on_link(Some("ws://one/ws"));
        walk(&mut p, standing(), 3);
        p.take_input();
        walk(&mut p, standing(), 2);
        // the next world: what was logged for the last one does not go to it
        p.on_link(Some("ws://two/ws"));
        assert!(p.take_input().is_empty());
        let next = p.seq;
        walk(&mut p, standing(), 2);
        assert_eq!(sizes(&p.take_input()), [(next, 2)]);
        // the same address again changes nothing, and what went before the first pose does not
        // go after it (the server drops a guest's `Input` that comes before the walk is made)
        p.on_link(Some("ws://two/ws"));
        walk(&mut p, standing(), 1);
        assert_eq!(sizes(&p.take_input()), [(next + 2, 1)]);
        // a redial to the same address: the world is not ready meanwhile, and what was waiting
        // to be sent does not go on the new link
        walk(&mut p, standing(), 2);
        p.stand();
        assert!(p.take_input().is_empty());
        walk(&mut p, standing(), 1);
        assert_eq!(sizes(&p.take_input()), [(next + 5, 1)]);
    }

    #[test]
    fn reconcile_input_numbers_wrap() {
        let mut p = Predict { seq: u32::MAX - 1, ..Default::default() };
        p.rec.sent_next = p.seq;
        walk(&mut p, standing(), 4);
        assert_eq!(sizes(&p.take_input()), [(u32::MAX - 1, 4)]);
        assert!(p.ack(0));
        assert_eq!(p.cmds.len(), 1);
    }

    #[test]
    fn reconcile_ack_ignores_numbers_never_issued_and_ones_from_before_a_correction() {
        let mut p = Predict::default();
        assert!(!p.ack(0), "nothing was issued");
        walk(&mut p, standing(), 5);
        assert!(!p.ack(5), "number 5 was never issued");
        assert_eq!(p.cmds.len(), 5);
        // a correction clears the log; an answer for what was logged before is stale
        p.clear_cmds();
        assert!(!p.ack(4));
        assert!(!p.ack(5), "the skipped number");
        walk(&mut p, standing(), 2);
        assert!(p.ack(6));
        assert_eq!(p.cmds.len(), 1);
        assert_eq!(p.cmds[0].0, 7);
        // and a correction takes the blend away and sends nothing it logged before
        assert_eq!(p.rec.visual(0.0), [0.0; 3]);
        p.clear_cmds();
        assert!(p.take_input().is_empty());
    }

    #[test]
    fn reconcile_ack_ignores_an_answer_older_than_the_log() {
        let mut p = Predict::default();
        walk(&mut p, standing(), RING_CAP + 10);
        // the first ten commands fell off the log: an answer for number 3 cannot be replayed from
        assert!(!p.ack(3));
        assert_eq!(p.cmds.len(), RING_CAP);
        assert!(p.ack(20));
    }

    #[test]
    fn reconcile_a_replay_that_is_not_a_number_keeps_the_body() {
        let mut rec = Reconciler::default();
        let cur = standing();
        let mut bad = cur;
        bad.body.pos[0] = f32::NAN;
        let r = rec.reconcile(1.0, vox_core::BLOCK_M, &cur, bad, &[], run);
        assert_eq!(r.outcome, Outcome::Ignored);
        assert_eq!(r.state, cur);
    }

    #[test]
    fn reconcile_a_correction_skips_a_number_with_nothing_waiting_to_be_sent() {
        let mut p = Predict::default();
        walk(&mut p, standing(), 3);
        p.take_input();
        p.clear_cmds();
        walk(&mut p, standing(), 1);
        // 3 is never sent, so the server sees a break, as it does when commands were waiting
        assert_eq!(sizes(&p.take_input()), [(4, 1)]);
    }

    #[test]
    fn reconcile_thresholds_are_metres_in_half_metre_blocks() {
        let size = 0.5;
        let judge = |off_m: f32| {
            let mut rec = Reconciler::default();
            let mut server = standing();
            server.body.pos[2] += off_m / size;
            let r = rec.reconcile(1.0, size, &standing(), server, &[], run);
            let o = rec.visual(1.0);
            (r.outcome, r.error_m, o[2].abs() * size)
        };
        assert_eq!(judge(0.04).0, Outcome::Ignored);
        let (outcome, error, shown) = judge(0.3);
        assert_eq!(outcome, Outcome::Blended);
        assert!((error - 0.3).abs() < 1e-4 && (shown - 0.3).abs() < 1e-4, "{error} {shown}");
        assert_eq!(judge(1.9).0, Outcome::Blended);
        assert_eq!(judge(2.1).0, Outcome::Snapped);
    }

    /// A ready world with an endless floor at y = 0 and a player standing on it.
    fn client() -> WorldClient {
        let mut w = WorldClient::new(None, "test".into());
        w.ready = true;
        w.floor = Some(0);
        w.block_size = vox_core::BLOCK_M;
        w.body = standing().body;
        w.grounded = true;
        w
    }

    fn walking<'a>(props: &'a Occupancy, trunks: &'a Occupancy) -> Walk<'a> {
        Walk { pal: None, props, trunks, plants: None, agents: None, tuning: Tuning::default(), edit: false }
    }

    /// The live walk's `n` steps along x, logged; the state after each is returned.
    fn live(w: &mut WorldClient, walk: &Walk, n: usize) -> Vec<MoveState> {
        let mut ms = MoveState { body: w.body, vy: w.vy, move_v: w.move_v, grounded: w.grounded };
        let states = (0..n)
            .map(|_| {
                let cmd = MoveCmd { dir: MoveCmd::quantise([1.0, 0.0]), flags: 0 };
                let from = ms.body.pos;
                walk.step(w, &mut ms, cmd, [0, 0]);
                w.predict.push(cmd);
                w.predict.moved(from, ms.body.pos);
                ms
            })
            .collect();
        (w.body, w.vy, w.move_v, w.grounded) = (ms.body, ms.vy, ms.move_v, ms.grounded);
        states
    }

    fn say(w: &mut WorldClient, seq: u32, s: MoveState) {
        on_moved(w, seq, s.body.pos, s.vy, s.move_v, s.grounded);
    }

    #[test]
    fn reconcile_on_moved_keeps_the_newest_and_only_what_it_can_use() {
        let none = Occupancy::default();
        let walk = walking(&none, &none);
        let mut w = client();
        let states = live(&mut w, &walk, 10);
        let body = w.body;
        // not ready, only watching, not a number: nothing is kept
        w.ready = false;
        say(&mut w, 4, states[4]);
        w.ready = true;
        w.watch = true;
        say(&mut w, 4, states[4]);
        w.watch = false;
        on_moved(&mut w, 4, [f32::NAN, 0.0, 0.0], 0.0, [0.0; 2], true);
        on_moved(&mut w, 4, [0.0; 3], f32::INFINITY, [0.0; 2], true);
        on_moved(&mut w, 4, [0.0; 3], 0.0, [f32::NAN, 0.0], true);
        assert!(!w.predict.has_moved());
        // a good one is only kept: the body and the log wait for the walk
        let mut off = states[2];
        off.body.pos[2] += 40.0;
        say(&mut w, 2, off);
        assert!(w.predict.has_moved());
        assert_eq!((w.body, w.predict.cmds.len()), (body, 10));
        // and the newest wins
        say(&mut w, 4, states[4]);
        walk.reconcile(&mut w);
        assert!(!w.predict.has_moved());
        assert_eq!((w.body, w.predict.cmds.len()), (body, 5));
    }

    #[test]
    fn reconcile_a_body_put_elsewhere_or_corrected_since_drops_the_waiting_answer() {
        let none = Occupancy::default();
        let walk = walking(&none, &none);
        let mut w = client();
        let states = live(&mut w, &walk, 10);
        let mut off = states[4];
        off.body.pos[2] += 40.0;
        say(&mut w, 4, off);
        // a waypoint or a welcome puts the body somewhere else before the walk runs
        w.body.pos = [100.0, 0.0, 100.0];
        walk.reconcile(&mut w);
        assert_eq!(w.body.pos, [100.0, 0.0, 100.0]);
        // a correction takes the waiting answer with it
        say(&mut w, 5, off);
        w.corrected([9.0, 0.0, 9.0], 1.0);
        assert!(!w.predict.has_moved());
    }

    #[test]
    fn reconcile_a_blend_keeps_what_is_drawn_where_it_was() {
        let none = Occupancy::default();
        let walk = walking(&none, &none);
        let mut w = client();
        let states = live(&mut w, &walk, 20);
        // half way through a step
        w.predict.accum = STEP_S / 2.0;
        let shown = w.predict.drawn_at(w.body.pos, 0.0);
        assert_ne!(shown, w.body.pos);
        let body = w.body.pos;
        let mut off = states[9];
        off.body.pos[2] += 0.3 / vox_core::BLOCK_M;
        say(&mut w, 9, off);
        walk.reconcile(&mut w);
        assert!((w.body.pos[2] - body[2]) * vox_core::BLOCK_M > 0.25, "the body is the replay");
        // at the moment the blend begins it is drawn where it was
        let begun = w.predict.drawn_at(w.body.pos, w.predict.rec.offset_at);
        assert!((0..3).all(|i| (begun[i] - shown[i]).abs() < 1e-3), "{begun:?} {shown:?}");
        // and afterwards where the body now is
        let after = w.predict.drawn_at(w.body.pos, w.predict.rec.offset_at + 1.0);
        assert!((after[2] - w.body.pos[2]).abs() < 1e-3, "{after:?}");
    }

    #[test]
    fn reconcile_one_two_and_three_steps_a_frame_cross_a_slow_edge_to_the_same_place() {
        let none = Occupancy::default();
        let mut plants = crate::plants::PlantCells::default();
        for x in 4..40 {
            for y in 0..3 {
                for z in -4..5 {
                    plants.soft.insert([x, y, z], vox_core::plants::Part::Crown);
                }
            }
        }
        // as the frame runs them: the client's body moves only once a frame's steps are done
        let end = |per_frame: usize, plants: Option<&crate::plants::PlantCells>| {
            let walk = Walk { plants, ..walking(&none, &none) };
            let mut w = client();
            let mut ms = standing();
            for i in 0..60 {
                walk.step(&w, &mut ms, MoveCmd { dir: MoveCmd::quantise([1.0, 0.0]), flags: 0 }, [0, 0]);
                if (i + 1) % per_frame == 0 {
                    w.body = ms.body;
                }
            }
            ms.body.pos
        };
        let one = end(1, Some(&plants));
        assert!(one[0] < end(1, None)[0] - 1.0, "slowed: {one:?}");
        assert_eq!(end(2, Some(&plants)), one);
        assert_eq!(end(3, Some(&plants)), one);
    }

    #[test]
    fn reconcile_replay_stops_at_a_prop_or_a_trunk_as_the_live_walk_does() {
        let wall: Vec<Cell> = (0..8).flat_map(|y| (-4..5).map(move |z| [6, y, z])).collect();
        let mut held = Occupancy::default();
        held.extend(wall);
        let none = Occupancy::default();
        for (props, trunks) in [(&held, &none), (&none, &held)] {
            let walk = walking(props, trunks);
            let mut w = client();
            let states = live(&mut w, &walk, 90);
            let stop = 6.0 - w.body.half;
            assert!((w.body.pos[0] - stop).abs() < 0.05, "the live walk is stopped: {:?}", w.body.pos);
            // the server is a little to the side, well short of the wall, with commands still to run
            let mut off = states[4];
            off.body.pos[2] += 0.3 / vox_core::BLOCK_M;
            say(&mut w, 4, off);
            walk.reconcile(&mut w);
            assert!((w.body.pos[2] - states[89].body.pos[2]).abs() > 1.0, "replayed");
            assert!((w.body.pos[0] - stop).abs() < 0.05, "{:?}", w.body.pos);
        }
    }

    #[test]
    fn reconcile_placed_layout_puts_the_feet_in_the_first_twelve_bytes() {
        // `send_pose` writes `Placed { at, yaw, pose }` (metres first): the server's `pose_blob_at`
        // reads the first three f32s, and it overwrites them with the body it simulated (A13)
        let root = crate::proto::Packed { rot: crate::proto::Rot(0, [0; 3]), pos: [0; 3], scale: [0; 3] };
        let pose = crate::proto::Pose { tick: 77, who: 1, root, camera: None, face: 3, nodes: vec![] };
        let at = [12.5, -3.25, 400.125];
        let blob = vox_core::pose::Placed { at, yaw: 1.25, pose }.blob();
        assert_eq!(vox_core::wire::pose_blob_at(&blob), Some(at));
    }
}
