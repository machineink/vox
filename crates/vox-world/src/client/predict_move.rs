//! The client's fixed step: the body advances in 1/60 s steps made from commands, and the frame
//! only draws it between its last two places.
//!
//! The accumulator turns frame time into a whole number of steps (the same number for one long
//! frame as for many short ones), each step is logged as a numbered command in a small ring (the
//! server will answer with the last number it ran), and a jump pressed in a frame that makes no
//! step is kept until the next one. All of it is plain data, so it is tested without Bevy.

use std::collections::VecDeque;

use vox_core::movement::{MoveCmd, STEP_HZ};

/// One step's time, seconds.
pub const STEP_S: f32 = 1.0 / STEP_HZ as f32;

/// The longest frame time the controls add, seconds: a stall is not caught up in one go.
pub const MAX_FRAME_S: f32 = 0.25;

/// The longest time [`Predict::advance`] takes from a caller that did not hold the frame to
/// [`MAX_FRAME_S`], seconds: a bad frame time cannot make thousands of steps.
const MAX_ADVANCE_S: f32 = 1.0;

/// The most commands kept: two seconds of steps.
pub const RING_CAP: usize = 120;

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
    /// the last [`RING_CAP`] commands, oldest first, each with its number
    pub cmds: VecDeque<(u32, MoveCmd)>,
    /// where the body was before the last step, blocks
    pub render_from: [f32; 3],
    /// where the body was after the last step, blocks
    pub render_to: [f32; 3],
    /// a jump pressed and not yet given to a step
    jump: bool,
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

    /// Log a step's command and return its number. The oldest is dropped past [`RING_CAP`].
    pub fn push(&mut self, cmd: MoveCmd) -> u32 {
        let seq = self.seq;
        self.seq = self.seq.wrapping_add(1);
        if self.cmds.len() >= RING_CAP {
            self.cmds.pop_front();
        }
        self.cmds.push_back((seq, cmd));
        seq
    }

    /// Forget the logged commands (the server put the body somewhere else). The numbering goes on.
    pub fn clear_cmds(&mut self) {
        self.cmds.clear();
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

impl super::WorldClient {
    /// Where the body is drawn: [`Predict::drawn`] at its place now. The camera and the avatar use
    /// this; everything that is a rule (reach, streaming, the pose sent) uses `body.pos`.
    pub(crate) fn drawn_pos(&self) -> [f32; 3] {
        self.predict.drawn(self.body.pos)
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
        assert_eq!(p.push(MoveCmd::default()), 10, "clearing does not restart the numbers");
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
}
