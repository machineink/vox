//! A traveller's away-simulation (docs/design/ai-navigation.md): an agent whose blackboard names a
//! `route` is not simulated while no player is near; when it wakes after a long sleep it is put
//! where a walker circling that route would be by the clock, so it costs nothing asleep.

use vox_core::brain::Value;
use vox_core::in_blocks;
use vox_core::world::Cell;

use super::{DT, Live};

/// An agent asleep this many ticks (60 s) or more has walked on by the time a player sees it again.
const AWAY_MIN: u64 = 600;

impl Live {
    /// Away-simulation for a traveller (a def whose blackboard names a `route`): nothing runs while
    /// it sleeps, so on waking it is put where a walker of its speed, circling the route since the
    /// clock began, would be now. A function of the clock alone, so it costs nothing asleep.
    pub(super) fn away(&mut self, files: &vox_format::level::AgentFiles, tick: u64) {
        if self.asleep_since.take().is_none_or(|s| tick.saturating_sub(s) < AWAY_MIN) {
            return;
        }
        let Some(Value::Str(name)) = self.mind.blackboard.get("route") else { return };
        let (Some(route), Some(def)) = (files.places.route(name), files.defs.defs.get(&self.def)) else { return };
        if let Some(at) = along(&route, tick as f32 * DT * in_blocks(def.speed)) {
            self.goal = None;
            self.mover.jump_to(at, tick);
        }
    }
}

/// The point `dist` blocks along the closed loop of `route` (its last cell joins back to its first).
pub(super) fn along(route: &[Cell], dist: f32) -> Option<[f32; 3]> {
    let pt = |c: Cell| [c[0] as f32 + 0.5, c[1] as f32, c[2] as f32 + 0.5];
    if route.len() < 2 || !dist.is_finite() {
        return None;
    }
    let legs: Vec<([f32; 3], [f32; 3])> = (0..route.len()).map(|i| (pt(route[i]), pt(route[(i + 1) % route.len()]))).collect();
    let len = |l: &([f32; 3], [f32; 3])| ((l.1[0] - l.0[0]).powi(2) + (l.1[2] - l.0[2]).powi(2)).sqrt();
    let total: f32 = legs.iter().map(len).sum();
    if total < 1.0 {
        return None;
    }
    let mut d = dist.rem_euclid(total);
    for l in &legs {
        let n = len(l);
        if d <= n {
            let t = if n > 0.0 { d / n } else { 0.0 };
            return Some([l.0[0] + (l.1[0] - l.0[0]) * t, l.0[1] + (l.1[1] - l.0[1]) * t, l.0[2] + (l.1[2] - l.0[2]) * t]);
        }
        d -= n;
    }
    None
}
