//! The tick governor: when the 100 ms tick keeps running over its budget, the optional steps (the
//! weather's keyframes, the light, and fire, snow, wetness, decay and water) are skipped for a while,
//! and the log and the stats say so. Also the per-step timing of the tick (`Stepper`). The budget
//! and the subsystem switches come from a world's settings (`settings_rules`). Mandatory work never sheds: joins,
//! messages, edits, circuits and reactions (a lever and a door must work under load), scripts,
//! agents, streaming, health and saves.
//!
//! The fast tick (`world/fast.rs`: walks, combat, poses) is not counted, on purpose: the governor
//! sheds only optional steps of the 100 ms tick, and nothing the fast tick does is optional. Its time
//! is in the stats' `fast_ms_avg` and `fast_ms_max`.

use std::time::Instant;

/// The budget a world's tick is held to when its settings give none, in milliseconds.
pub(crate) const DEFAULT_BUDGET_MS: f32 = 60.0;
/// The least and most a world's `tick_budget_ms` may be. The tick is 100 ms: above 90 the governor
/// could never act in time, and under 10 an ordinary tick would trip it.
pub(crate) const MIN_BUDGET_MS: f32 = 10.0;
pub(crate) const MAX_BUDGET_MS: f32 = 90.0;
/// Consecutive ticks over the budget before the optional steps are shed. One slow tick (a save, a
/// big join) is not load.
pub(crate) const ENTER_AFTER: u32 = 5;
/// Consecutive ticks under `LEAVE_BELOW` of the budget before they come back. Longer than the way
/// in, and under a margin, so a world on the edge does not flap.
pub(crate) const LEAVE_AFTER: u32 = 20;
/// The fraction of the budget a tick must stay under to count as quiet.
pub(crate) const LEAVE_BELOW: f32 = 0.7;

/// What one tick's time did to the governor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Change {
    None,
    /// the optional steps are shed from now on
    Entered,
    /// the optional steps run again
    Left,
}

/// Counts ticks over and under the budget. No clock inside: the caller says how long each tick took.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Governor {
    pub(crate) budget_ms: f32,
    over: u32,
    under: u32,
    shedding: bool,
}

impl Default for Governor {
    fn default() -> Governor {
        Governor { budget_ms: DEFAULT_BUDGET_MS, over: 0, under: 0, shedding: false }
    }
}

impl Governor {
    /// Whether the optional steps are being skipped now.
    pub(crate) fn shedding(&self) -> bool {
        self.shedding
    }

    /// Sets the budget, clamped to `MIN_BUDGET_MS..=MAX_BUDGET_MS`. A value that is not a number
    /// leaves the default.
    pub(crate) fn set_budget(&mut self, ms: f32) {
        self.budget_ms = if ms.is_finite() { ms.clamp(MIN_BUDGET_MS, MAX_BUDGET_MS) } else { DEFAULT_BUDGET_MS };
    }

    /// Takes one tick's time in milliseconds and says whether the governor changed state.
    pub(crate) fn observe(&mut self, sim_ms: f32) -> Change {
        if self.shedding {
            if sim_ms < self.budget_ms * LEAVE_BELOW {
                self.under += 1;
                if self.under >= LEAVE_AFTER {
                    self.shedding = false;
                    self.over = 0;
                    self.under = 0;
                    return Change::Left;
                }
            } else {
                self.under = 0;
            }
        } else if sim_ms > self.budget_ms {
            self.over += 1;
            if self.over >= ENTER_AFTER {
                self.shedding = true;
                self.over = 0;
                self.under = 0;
                return Change::Entered;
            }
        } else {
            self.over = 0;
        }
        Change::None
    }
}

/// The steps of the tick that are timed apart. Everything not named is `Rest`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Weather,
    Light,
    Sim,
    Script,
    Agent,
    Stream,
    Rest,
}

/// How many steps there are (the length of the stats' array).
pub(crate) const STEP_COUNT: usize = 7;
/// Each step's name in the stats' JSON, in `Step` order.
pub(crate) const STEP_NAMES: [&str; STEP_COUNT] = ["weather", "light", "sim", "script", "agent", "stream", "rest"];

/// A tick's time per step: each `lap` charges the time since the one before to the step it names.
pub(crate) struct Stepper {
    at: Instant,
    pub(crate) ms: [f32; STEP_COUNT],
}

impl Stepper {
    pub(crate) fn new(at: Instant) -> Stepper {
        Stepper { at, ms: [0.0; STEP_COUNT] }
    }

    /// Charges the time since the last lap (or the start) to `step`.
    pub(crate) fn lap(&mut self, step: Step) {
        let now = Instant::now();
        self.ms[step as usize] += now.saturating_duration_since(self.at).as_secs_f32() * 1000.0;
        self.at = now;
    }
}
