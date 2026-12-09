use bevy::prelude::*;
use std::collections::VecDeque;

/// Rolling window of recent frame times, in milliseconds, sampled from `Time<Real>`.
#[derive(Resource, Debug, Clone)]
pub struct FrameStats {
    frames: VecDeque<f32>,
    capacity: usize,
}

/// Summary of the frames in [`FrameStats`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameSummary {
    /// Average frame time of the slowest 1% of frames (ms).
    pub low_1: f32,
    /// Average frame time of the slowest 0.1% of frames (ms).
    pub low_01: f32,
    /// Longest frame (ms).
    pub longest: f32,
}

impl FrameStats {
    /// Keep up to `capacity` frames.
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            frames: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    /// Record one frame time in milliseconds.
    pub fn push(&mut self, ms: f32) {
        if self.frames.len() == self.capacity {
            self.frames.pop_front();
        }
        self.frames.push_back(ms);
    }

    /// The most recent `n` frame times, oldest first.
    pub fn recent(&self, n: usize) -> impl Iterator<Item = f32> + '_ {
        self.frames
            .iter()
            .skip(self.frames.len().saturating_sub(n))
            .copied()
    }

    /// Drop all recorded frames, e.g. after a loading screen.
    pub fn clear(&mut self) {
        self.frames.clear();
    }

    /// Number of frames held.
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// True when no frames are held yet.
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// 1% / 0.1% lows and the longest frame, or `None` with no frames.
    pub fn summary(&self) -> Option<FrameSummary> {
        if self.frames.is_empty() {
            return None;
        }
        let mut sorted: Vec<f32> = self.frames.iter().copied().collect();
        sorted.sort_unstable_by(|a, b| b.total_cmp(a)); // slowest first
        let worst_avg = |fraction: f32| {
            let n = ((sorted.len() as f32 * fraction).ceil() as usize).clamp(1, sorted.len());
            sorted[..n].iter().sum::<f32>() / n as f32
        };
        Some(FrameSummary {
            low_1: worst_avg(0.01),
            low_01: worst_avg(0.001),
            longest: sorted[0],
        })
    }
}

pub(crate) fn sample_frame_time(
    time: Res<Time<Real>>,
    config: Res<crate::PerfHudConfig>,
    mut stats: ResMut<FrameStats>,
) {
    let ms = time.delta_secs() * 1000.0;
    if ms > 0.0 && time.elapsed() >= config.warmup {
        stats.push(ms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lows_and_longest() {
        let mut s = FrameStats::new(1000);
        for _ in 0..990 {
            s.push(10.0);
        }
        for i in 0..10 {
            s.push(20.0 + i as f32); // 20..29
        }
        let sum = s.summary().unwrap();
        assert_eq!(sum.longest, 29.0);
        assert_eq!(sum.low_01, 29.0); // 0.1% of 1000 = 1 frame
        assert!((sum.low_1 - 24.5).abs() < 1e-4); // avg of 20..29
    }

    #[test]
    fn capacity_drops_oldest() {
        let mut s = FrameStats::new(3);
        for v in [1.0, 2.0, 3.0, 4.0] {
            s.push(v);
        }
        assert_eq!(s.recent(10).collect::<Vec<_>>(), vec![2.0, 3.0, 4.0]);
        assert_eq!(s.recent(2).collect::<Vec<_>>(), vec![3.0, 4.0]);
    }

    #[test]
    fn empty_has_no_summary() {
        assert!(FrameStats::new(10).summary().is_none());
    }
}
