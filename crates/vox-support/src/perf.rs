//! The performance and session record: the last hour's seconds (frame times, mesh work, what came in
//! from the world) and the session's events (connects, travel, corrections), written as
//! `perf.json` into a support bundle (design section 2). Plain data with serde and no clock: the
//! caller passes the time in seconds, so it builds for wasm32 too.
//!
//! The caps keep a bundle small however long a session ran: 3600 seconds, 500 events, 120
//! characters of text each, and 256 KiB of JSON in all. The oldest go first.

use crate::scrub::{Homes, scrub};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// The record's schema number. [`Record::from_json`] refuses any other, as the manifest does.
pub const SCHEMA: u32 = 1;
/// The most settings a [`Machine`] keeps.
pub const SETTINGS_CAP: usize = 32;
/// The most seconds kept: an hour.
pub const SECONDS_CAP: usize = 3600;
/// The most events kept.
pub const EVENTS_CAP: usize = 500;
/// The most characters of an event's text kept.
pub const TEXT_CAP: usize = 120;
/// The most JSON bytes [`Record::to_json`] returns.
pub const JSON_CAP: usize = 256 * 1024;

/// One second of the session: the frame times in it, the mesh work and what arrived from the world.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Second {
    /// Seconds since the session started, on the caller's clock.
    pub t: f64,
    /// Frames drawn in this second.
    pub frames: u32,
    /// The shortest, median and longest frame, in milliseconds. All zero when no frame was drawn.
    pub frame_ms_min: f32,
    pub frame_ms_med: f32,
    pub frame_ms_max: f32,
    /// CPU and GPU time, in milliseconds, where the platform reports it.
    pub cpu_ms: Option<f32>,
    pub gpu_ms: Option<f32>,
    /// Time spent meshing chunks this second, and the chunks still waiting for it at the end.
    pub mesh_ms: f32,
    pub mesh_backlog: u32,
    /// What arrived from the world this second: chunks, bytes and light updates.
    pub chunks_in: u32,
    pub bytes_in: u64,
    pub light_in: u32,
}

/// What a session event is. Written in kebab case (`travel-start`), as the manifest's words are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EventKind {
    Connected,
    Hello,
    Welcome,
    Ready,
    Bye,
    Reconnecting,
    Closed,
    TravelStart,
    TravelEnd,
    Respawn,
    Correction,
    Note,
}

/// One thing that happened in the session. `text` has been scrubbed and cut by [`Record::push_event`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub t: f64,
    pub kind: EventKind,
    pub text: String,
}

/// The machine's graphics side, as the caller allow-lists it: the adapter's name, its backend,
/// the detail profile in force, and any settings the caller chooses to name. Set it through
/// [`Record::set_machine`], which scrubs and cuts every string and caps the settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Machine {
    pub adapter: String,
    pub backend: String,
    pub profile: String,
    pub settings: Vec<(String, String)>,
}

/// The record itself. The rings are kept at their caps by [`push_second`](Record::push_second)
/// and [`push_event`](Record::push_event); [`to_json`](Record::to_json) applies the byte cap.
/// The fields are public for readers; writers go through the methods, which scrub and cap.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub schema: u32,
    pub machine: Option<Machine>,
    pub seconds: VecDeque<Second>,
    pub events: VecDeque<Event>,
}

impl Default for Record {
    fn default() -> Record {
        Record { schema: SCHEMA, machine: None, seconds: VecDeque::new(), events: VecDeque::new() }
    }
}

/// The record as `to_json` writes it. The fields and their order match [`Record`]'s serde form,
/// so the output reads back as a `Record`. Borrowed, so a trial render copies nothing.
#[derive(Serialize)]
struct View<'a> {
    schema: u32,
    machine: Option<&'a Machine>,
    seconds: &'a [&'a Second],
    events: &'a [&'a Event],
}

impl Record {
    /// An empty record.
    pub fn new() -> Record {
        Record::default()
    }

    /// Sets the machine part: every string scrubbed and cut to [`TEXT_CAP`], at most
    /// [`SETTINGS_CAP`] settings, so the part stays small and carries no paths or tokens.
    pub fn set_machine(&mut self, m: Machine, homes: &Homes) {
        let cut = |s: &str| clean_text(s, homes);
        self.machine = Some(Machine {
            adapter: cut(&m.adapter),
            backend: cut(&m.backend),
            profile: cut(&m.profile),
            settings: m.settings.iter().take(SETTINGS_CAP).map(|(k, v)| (cut(k), cut(v))).collect(),
        });
    }

    /// Reads a record written by [`to_json`](Record::to_json); one of another schema is refused.
    pub fn from_json(text: &str) -> Result<Record, String> {
        let r: Record = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if r.schema != SCHEMA {
            return Err(format!("perf.json schema {} is not {SCHEMA}", r.schema));
        }
        Ok(r)
    }

    /// Adds a second. Non-finite numbers become 0 (or none), since JSON writes them as `null`
    /// and the record would no longer read back; the time is kept to the millisecond. The oldest goes when the ring is full.
    pub fn push_second(&mut self, s: Second) {
        let s = Second {
            t: finite64(s.t),
            frame_ms_min: finite(s.frame_ms_min),
            frame_ms_med: finite(s.frame_ms_med),
            frame_ms_max: finite(s.frame_ms_max),
            cpu_ms: s.cpu_ms.filter(|v| v.is_finite()),
            gpu_ms: s.gpu_ms.filter(|v| v.is_finite()),
            mesh_ms: finite(s.mesh_ms),
            ..s
        };
        if self.seconds.len() >= SECONDS_CAP {
            self.seconds.pop_front();
        }
        self.seconds.push_back(s);
    }

    /// Adds an event. The text is scrubbed first, then cut to [`TEXT_CAP`] characters. Scrubbing
    /// the whole text first means a secret is recognised whole, not after the cut has split it.
    /// The oldest event goes when the ring is full.
    pub fn push_event(&mut self, t: f64, kind: EventKind, text: &str, homes: &Homes) {
        let text = clean_text(text, homes);
        if self.events.len() >= EVENTS_CAP {
            self.events.pop_front();
        }
        self.events.push_back(Event { t: finite64(t), kind, text });
    }

    /// The record as compact JSON, at most [`JSON_CAP`] bytes when the machine is of sane size.
    /// If it is over the cap, the oldest seconds go first, then the oldest events. The machine is
    /// never cut, so a machine record larger than the cap on its own comes back over it.
    pub fn to_json(&self) -> String {
        let secs: Vec<&Second> = self.seconds.iter().collect();
        let evs: Vec<&Event> = self.events.iter().collect();
        // The size grows with the number of seconds kept, so the newest run that fits with every
        // event is found by a binary search, not by dropping one second at a time.
        let k = largest_fit(secs.len(), |k| self.render(&secs[secs.len() - k..], &evs).len() <= JSON_CAP);
        let kept = self.render(&secs[secs.len() - k..], &evs);
        if kept.len() <= JSON_CAP {
            return kept;
        }
        // No seconds fit with every event: drop them all, then the oldest events.
        let e = largest_fit(evs.len(), |e| self.render(&[], &evs[evs.len() - e..]).len() <= JSON_CAP);
        self.render(&[], &evs[evs.len() - e..])
    }

    fn render(&self, seconds: &[&Second], events: &[&Event]) -> String {
        let view = View { schema: self.schema, machine: self.machine.as_ref(), seconds, events };
        // plain numbers, strings and lists: serialising it cannot fail
        serde_json::to_string(&view).unwrap_or_default()
    }
}

/// A text as the record keeps it: scrubbed whole, on one line, cut to [`TEXT_CAP`] characters.
fn clean_text(text: &str, homes: &Homes) -> String {
    scrub(text, homes).chars().map(|c| if c.is_control() { ' ' } else { c }).take(TEXT_CAP).collect()
}

/// A number JSON can write: non-finite values become 0.
fn finite(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

/// A time in seconds JSON can write, kept to the millisecond (non-finite becomes 0). A full `f64`
/// prints up to seventeen digits after the point (`0.18333333333333332`), and a run of seventeen
/// digits is what the scrubber takes for a Steam id: scrubbed, the record would no longer read
/// back and the bundle would leave `perf.json` out. `capture.json` keeps its times the same way.
fn finite64(v: f64) -> f64 {
    if v.is_finite() { (v * 1000.0).round() / 1000.0 } else { 0.0 }
}

/// The largest `k` in `0..=max` for which `fits(k)` holds, for a `fits` that only holds up to
/// some point (fewer items are never bigger). Returns 0 when nothing fits.
fn largest_fit(max: usize, fits: impl Fn(usize) -> bool) -> usize {
    let (mut lo, mut hi) = (0, max);
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if fits(mid) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

/// What [`Frames::fold`] takes from the caller beside the frame times: the timings the frame
/// loop and the world link measured this second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Extra {
    pub cpu_ms: Option<f32>,
    pub gpu_ms: Option<f32>,
    pub mesh_ms: f32,
    pub mesh_backlog: u32,
    pub chunks_in: u32,
    pub bytes_in: u64,
    pub light_in: u32,
}

/// The frame times of the current second. [`add`](Frames::add) each frame, then
/// [`fold`](Frames::fold) at the second's end to get its [`Second`] and start the next one.
#[derive(Clone, Debug, Default)]
pub struct Frames {
    ms: Vec<f32>,
}

impl Frames {
    /// Records one frame's time in milliseconds. A NaN or a negative time is not a frame and is
    /// dropped, since it would put the sort and the median out.
    pub fn add(&mut self, frame_ms: f32) {
        if frame_ms.is_finite() && frame_ms >= 0.0 {
            self.ms.push(frame_ms);
        }
    }

    /// The second's record at time `t`: the frame count, the shortest, median and longest frame
    /// (the median of an even count is the mean of the two middle frames), and `extra`. Clears
    /// the frames, so the next second starts empty.
    pub fn fold(&mut self, t: f64, extra: Extra) -> Second {
        self.ms.sort_unstable_by(f32::total_cmp);
        let n = self.ms.len();
        let min = self.ms.first().copied().unwrap_or(0.0);
        let max = self.ms.last().copied().unwrap_or(0.0);
        let med = if n == 0 {
            0.0
        } else if n % 2 == 1 {
            self.ms[n / 2]
        } else {
            // halves first: two huge frames must not add up to infinity
            self.ms[n / 2 - 1] / 2.0 + self.ms[n / 2] / 2.0
        };
        let frames = u32::try_from(n).unwrap_or(u32::MAX);
        self.ms.clear();
        Second {
            t,
            frames,
            frame_ms_min: min,
            frame_ms_med: med,
            frame_ms_max: max,
            cpu_ms: extra.cpu_ms,
            gpu_ms: extra.gpu_ms,
            mesh_ms: extra.mesh_ms,
            mesh_backlog: extra.mesh_backlog,
            chunks_in: extra.chunks_in,
            bytes_in: extra.bytes_in,
            light_in: extra.light_in,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn second(t: f64) -> Second {
        Second {
            t,
            frames: 60,
            frame_ms_min: 8.25,
            frame_ms_med: 16.5,
            frame_ms_max: 33.75,
            cpu_ms: Some(4.5),
            gpu_ms: None,
            mesh_ms: 0.5,
            mesh_backlog: 3,
            chunks_in: 2,
            bytes_in: 40_960,
            light_in: 1,
        }
    }

    fn homes() -> Homes {
        Homes { home: vec!["/home/jo".into()], ..Homes::default() }
    }

    #[test]
    fn the_seconds_ring_keeps_the_newest_hour() {
        let mut r = Record::new();
        for i in 0..=SECONDS_CAP {
            r.push_second(second(i as f64));
        }
        assert_eq!(r.seconds.len(), SECONDS_CAP);
        assert_eq!(r.seconds.front().map(|s| s.t), Some(1.0), "the oldest second went");
        assert_eq!(r.seconds.back().map(|s| s.t), Some(SECONDS_CAP as f64));
    }

    #[test]
    fn the_events_ring_keeps_the_newest_events() {
        let mut r = Record::new();
        for i in 0..=EVENTS_CAP {
            r.push_event(i as f64, EventKind::Note, "tick", &Homes::default());
        }
        assert_eq!(r.events.len(), EVENTS_CAP);
        assert_eq!(r.events.front().map(|e| e.t), Some(1.0));
        assert_eq!(r.events.back().map(|e| e.t), Some(EVENTS_CAP as f64));
    }

    #[test]
    fn event_text_is_scrubbed_and_cut_to_the_cap() {
        let mut r = Record::new();
        r.push_event(1.0, EventKind::Note, "/home/jo/vox.log token=hunter2", &homes());
        let text = &r.events[0].text;
        assert_eq!(text, "~/vox.log token=[removed]");
        assert!(!text.contains("hunter2"));

        // a long text is cut on a character boundary, not in the middle of a byte sequence
        // (z is not a hex digit: a run of 32 hex digits is a secret to the scrubber)
        r.push_event(2.0, EventKind::Note, &"é".repeat(300), &Homes::default());
        assert_eq!(r.events[1].text.chars().count(), TEXT_CAP);
        r.push_event(3.0, EventKind::Note, &"z".repeat(200), &Homes::default());
        assert_eq!(r.events[2].text.len(), TEXT_CAP);

        // the scrub runs on the whole text, so a secret that the cut would have split is still removed
        let long = format!("{} token=hunter2secretXYZ", "z".repeat(100));
        r.push_event(4.0, EventKind::Note, &long, &Homes::default());
        assert!(!r.events[3].text.contains("hunter2"), "{}", r.events[3].text);
        assert!(r.events[3].text.chars().count() <= TEXT_CAP);
    }

    #[test]
    fn json_under_the_cap_keeps_the_newest_and_reads_back() {
        let mut r = Record::new();
        r.machine = Some(Machine {
            adapter: "NVIDIA GeForce RTX 3060".into(),
            backend: "vulkan".into(),
            profile: "high".into(),
            settings: vec![("far".into(), "on".into())],
        });
        for i in 0..SECONDS_CAP {
            r.push_second(second(i as f64));
        }
        for i in 0..EVENTS_CAP {
            r.push_event(i as f64, EventKind::Note, &format!("{i} {}", "word ".repeat(40)), &homes());
        }
        let json = r.to_json();
        assert!(json.len() <= JSON_CAP, "{} bytes", json.len());
        let back: Record = serde_json::from_str(&json).expect("the JSON reads back as a record");
        assert_eq!(back.schema, SCHEMA);
        assert!(back.seconds.len() < SECONDS_CAP, "the seconds were cut to fit");
        assert_eq!(back.seconds.back().map(|s| s.t), Some((SECONDS_CAP - 1) as f64), "the newest second is kept");
        assert_eq!(back.events.len(), EVENTS_CAP, "the events fit, so none go");
        assert_eq!(back.events.back().map(|e| e.t), Some((EVENTS_CAP - 1) as f64));
        assert_eq!(back.machine, r.machine);
    }

    #[test]
    fn a_big_machine_drops_seconds_then_the_oldest_events() {
        let mut r = Record::new();
        r.machine = Some(Machine {
            adapter: "a".into(),
            backend: "b".into(),
            profile: "c".into(),
            settings: vec![("big".into(), "x".repeat(200_000))],
        });
        for i in 0..SECONDS_CAP {
            r.push_second(second(i as f64));
        }
        for i in 0..EVENTS_CAP {
            r.push_event(i as f64, EventKind::Note, &"z".repeat(TEXT_CAP), &Homes::default());
        }
        let json = r.to_json();
        assert!(json.len() <= JSON_CAP, "{} bytes", json.len());
        let back: Record = serde_json::from_str(&json).unwrap();
        assert!(back.seconds.is_empty(), "no second fits beside the machine and the events");
        assert!(!back.events.is_empty() && back.events.len() < EVENTS_CAP, "{} events", back.events.len());
        assert_eq!(back.events.back().map(|e| e.t), Some((EVENTS_CAP - 1) as f64), "the newest event is kept");
    }

    #[test]
    fn the_median_of_an_odd_and_an_even_count() {
        let mut f = Frames::default();
        for ms in [3.0, 1.0, 2.0] {
            f.add(ms);
        }
        let odd = f.fold(10.0, Extra::default());
        assert_eq!((odd.frames, odd.frame_ms_min, odd.frame_ms_med, odd.frame_ms_max), (3, 1.0, 2.0, 3.0));

        for ms in [4.0, 1.0, 3.0, 2.0] {
            f.add(ms);
        }
        f.add(f32::NAN);
        f.add(-1.0);
        let even = f.fold(11.0, Extra::default());
        assert_eq!((even.frames, even.frame_ms_min, even.frame_ms_med, even.frame_ms_max), (4, 1.0, 2.5, 4.0));
    }

    #[test]
    fn fold_resets_the_frames_and_carries_the_extra_fields() {
        let mut f = Frames::default();
        f.add(16.0);
        let extra = Extra { cpu_ms: Some(2.0), gpu_ms: None, mesh_ms: 1.5, mesh_backlog: 4, chunks_in: 7, bytes_in: 9, light_in: 5 };
        let s = f.fold(5.0, extra);
        assert_eq!((s.t, s.cpu_ms, s.gpu_ms, s.mesh_ms, s.mesh_backlog), (5.0, Some(2.0), None, 1.5, 4));
        assert_eq!((s.chunks_in, s.bytes_in, s.light_in), (7, 9, 5));
        let empty = f.fold(6.0, Extra::default());
        assert_eq!((empty.frames, empty.frame_ms_min, empty.frame_ms_med, empty.frame_ms_max), (0, 0.0, 0.0, 0.0));
    }

    #[test]
    fn non_finite_numbers_still_read_back() {
        let mut r = Record::new();
        r.push_second(Second { t: f64::NAN, mesh_ms: f32::INFINITY, gpu_ms: Some(f32::NAN), ..second(1.0) });
        r.push_event(f64::INFINITY, EventKind::Note, "x", &homes());
        let back = Record::from_json(&r.to_json()).expect("reads back");
        assert_eq!((back.seconds[0].t, back.seconds[0].mesh_ms, back.seconds[0].gpu_ms), (0.0, 0.0, None));
        assert_eq!(back.events[0].t, 0.0);
    }

    #[test]
    fn times_are_kept_to_the_millisecond_so_the_scrubber_leaves_the_record_whole() {
        // 11 / 60 prints as 0.18333333333333332: seventeen digits, which the scrubber takes for a
        // Steam id; scrubbed, the JSON no longer read back and the bundle dropped perf.json
        let t = 11.0 / 60.0;
        let mut r = Record::new();
        r.push_second(second(t));
        r.push_event(t, EventKind::Note, "x", &homes());
        let text = r.to_json();
        assert!(!text.contains("0.18333333"), "{text}");
        let back = Record::from_json(&scrub(&text, &homes())).expect("the scrubbed record reads back");
        assert_eq!((back.seconds[0].t, back.events[0].t), (0.183, 0.183));
    }

    #[test]
    fn the_machine_is_scrubbed_cut_and_capped() {
        let mut r = Record::new();
        let settings = (0..100).map(|i| (format!("k{i}"), "/home/jo/x".to_string())).collect();
        r.set_machine(Machine { adapter: "z".repeat(500), backend: "vulkan".into(), profile: "desktop".into(), settings }, &homes());
        let m = r.machine.as_ref().unwrap();
        assert_eq!(m.adapter.chars().count(), TEXT_CAP);
        assert_eq!(m.settings.len(), SETTINGS_CAP);
        assert!(!m.settings[0].1.contains("/home/jo"), "{}", m.settings[0].1);
    }

    #[test]
    fn another_schema_is_refused() {
        let mut r = Record::new();
        r.schema = SCHEMA + 1;
        assert!(Record::from_json(&r.to_json()).is_err());
    }
}
