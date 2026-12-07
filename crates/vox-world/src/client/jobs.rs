//! Work done away from the frame: the chunk and far-ring meshes are made on Bevy's async compute
//! threads on the desktop, and in place (within the frame's budget) in the browser, which has one
//! thread. [`Work`] hides the difference, and [`MeshBudget`] is the main thread's share of a frame
//! that the mesh systems split between them.

use bevy::prelude::*;
use std::time::Duration;

/// A piece of work started with [`Work::start`]: running on a worker, or (in the browser) done.
pub enum Work<T> {
    /// done in place; `None` once taken
    Done(Option<T>),
    #[cfg(not(target_arch = "wasm32"))]
    Running(bevy::tasks::Task<T>),
}

impl<T: Send + 'static> Work<T> {
    /// Starts `f` on the async compute threads (desktop), or runs it now (browser). Dropping the
    /// `Work` before it is taken cancels a job that has not started.
    pub fn start(f: impl FnOnce() -> T + Send + 'static) -> Work<T> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            Work::Running(bevy::tasks::AsyncComputeTaskPool::get().spawn(async move { f() }))
        }
        #[cfg(target_arch = "wasm32")]
        {
            Work::Done(Some(f()))
        }
    }

    /// The result, once, when it is ready.
    pub fn poll(&mut self) -> Option<T> {
        match self {
            Work::Done(t) => t.take(),
            #[cfg(not(target_arch = "wasm32"))]
            Work::Running(task) => bevy::tasks::futures::check_ready(task),
        }
    }
}

/// How many pieces of work may run at once: enough to keep every async compute thread busy with
/// one queued behind it. In the browser work runs in place, so this only bounds a frame's batch.
pub fn most_running() -> usize {
    #[cfg(not(target_arch = "wasm32"))]
    {
        bevy::tasks::AsyncComputeTaskPool::try_get().map_or(2, |p| p.thread_num().max(1) * 2)
    }
    #[cfg(target_arch = "wasm32")]
    {
        64
    }
}

/// The main thread's time for meshes this frame ([`crate::detail::Detail::mesh_budget_ms`]),
/// shared by the chunk meshes and the far rings: what one spends the other has not. It starts
/// again on each new frame ([`bevy::diagnostic::FrameCount`]); an app without a frame count gives
/// each system the whole budget.
#[derive(Resource, Default)]
pub struct MeshBudget {
    frame: Option<u32>,
    spent: Duration,
}

impl MeshBudget {
    /// The time left of `budget` in `frame` (a new frame starts with all of it).
    pub fn left(&mut self, frame: Option<u32>, budget: Duration) -> Duration {
        if frame.is_none() || self.frame != frame {
            self.frame = frame;
            self.spent = Duration::ZERO;
        }
        budget.saturating_sub(self.spent)
    }

    /// Counts `t` as spent this frame.
    pub fn spend(&mut self, t: Duration) {
        self.spent += t;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_budget_is_shared_within_a_frame_and_starts_again_on_the_next() {
        let mut b = MeshBudget::default();
        let ms = Duration::from_millis;
        assert_eq!(b.left(Some(1), ms(8)), ms(8));
        b.spend(ms(5));
        assert_eq!(b.left(Some(1), ms(8)), ms(3), "the second system sees what the first left");
        b.spend(ms(5));
        assert_eq!(b.left(Some(1), ms(8)), Duration::ZERO, "spent past the budget: nothing, not negative");
        assert_eq!(b.left(Some(2), ms(8)), ms(8), "a new frame");
        b.spend(ms(5));
        assert_eq!(b.left(None, ms(8)), ms(8), "no frame count: each call has the whole budget");
    }

    #[test]
    fn work_in_place_gives_its_result_once() {
        let mut w = Work::Done(Some(3));
        assert_eq!(w.poll(), Some(3));
        assert_eq!(w.poll(), None);
    }
}
