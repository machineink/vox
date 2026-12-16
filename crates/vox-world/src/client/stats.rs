//! What the link and the mesher did, for the performance record and measurement mode (moved from
//! client/mod.rs, G3): the per-second counters perf.rs folds and resets, the never-reset totals, and
//! the session's events.

use super::*;

/// The most session events kept between two drains (the desktop client's perf record takes them
/// once a second). The oldest goes first, so a long gap loses events, not the newest.
const STAT_EVENTS_MOST: usize = 64;

/// What the link and the mesher did since the client started (see [`LinkStats::total`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LinkTotals {
    pub bytes_in: u64,
    pub chunks_in: u64,
    pub light_in: u64,
    pub mesh_ms: f64,
}

/// The times of one crossing (a trip through a portal), in client seconds on the clock
/// [`WorldClient::now`] reads. `began` is when travel starts; the other times are set when they
/// come, and `None` means it never did. Logged once, at Ready, then dropped.
#[derive(Clone, Debug, PartialEq)]
pub struct CrossTimes {
    pub path: String,
    pub began: f64,
    pub open: Option<f64>,
    pub welcome: Option<f64>,
    pub first_chunk: Option<f64>,
}

impl CrossTimes {
    /// The one line a crossing logs at Ready: each time in milliseconds from `began`, `-` for
    /// one that never came.
    pub fn line(&self, ready: f64) -> String {
        let ms = |t: Option<f64>| t.map_or_else(|| "-".to_string(), |t| format!("{:.0} ms", (t - self.began) * 1000.0));
        format!(
            "[world] crossing {}: open {}, welcome {}, first chunk {}, ready {}",
            self.path,
            ms(self.open),
            ms(self.welcome),
            ms(self.first_chunk),
            ms(Some(ready))
        )
    }
}

/// What the link did since the desktop client last folded it into its performance record
/// (`bins/vox-client/src/perf.rs`): bytes and messages in, mesh work, and the session's events.
/// The counters are bumped by `receive` and `chunks::remesh`; the reader resets them each second.
/// The avatar app never reads them: its events stop at the cap and the counters just add up.
/// Event times are `WorldClient::now()`, which may differ slightly from the reader's own clock.
#[derive(Default)]
pub struct LinkStats {
    /// the size of every data message the link took in
    pub bytes_in: u64,
    /// full chunks and light updates decoded this second
    pub chunks_in: u32,
    pub light_in: u32,
    /// time spent meshing chunks this second, in milliseconds
    pub mesh_ms: f32,
    /// chunks still waiting to be meshed at the last remesh (kept, not reset: a backlog is a level)
    pub mesh_backlog: u32,
    /// the same counts since the client started, never reset: for readers that take their own
    /// differences (measurement mode), so the once-a-second reset above can't race them
    pub total: LinkTotals,
    /// session events as (seconds since the session started, kind, text), oldest first
    pub events: Vec<(f64, &'static str, String)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossing_line_gives_each_time_from_the_start_and_a_dash_for_a_missing_one() {
        let c = CrossTimes { path: "/w/7781/ws".into(), began: 1.0, open: Some(1.25), welcome: None, first_chunk: Some(1.5) };
        assert_eq!(c.line(2.0), "[world] crossing /w/7781/ws: open 250 ms, welcome -, first chunk 500 ms, ready 1000 ms");
    }
}

impl WorldClient {
    /// Notes a session event for the performance record (`kind` is a kebab name of
    /// `vox_support::perf::EventKind`). The text is kept as given; the record scrubs it when it
    /// drains the event, so a path or a token never reaches a file.
    pub(crate) fn stat_event(&mut self, kind: &'static str, text: impl Into<String>) {
        let t = self.now();
        if self.stats.events.len() >= STAT_EVENTS_MOST {
            self.stats.events.remove(0);
        }
        self.stats.events.push((t, kind, text.into()));
    }
}
